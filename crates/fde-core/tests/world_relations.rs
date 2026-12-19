//! Composed E08/I07 characterization: directed relation views over actual World logistics.
//!
//! Demand, supply and alternatives are explicit caller assumptions; nothing here derives
//! them from unwitnessed historical supply. Delivery trust and shared risk come only from
//! shipments performed through `World::apply_logistics`. Relation axes are plain data:
//! no organization colour or affinity is read as diplomacy.
use fde_core::{
    economy::{
        AccountId, AccountOwner, Balance, DependenceAssessment, Economy, RouteSummary, ShipmentId,
        StockLocation, TariffSettlement,
    },
    institutions::{GovernancePolicy, Institutions, Membership, Organization, Relation},
    justice::{Justice, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig, Individual, Relations},
    resources::{Catalogue, ResourceDefinition},
    world::{LogisticsCommand, LogisticsInput, RouteAvailability, RouteEvidence, World},
};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};
use std::collections::BTreeMap;

const A: OrganizationId = OrganizationId(1);
const B: OrganizationId = OrganizationId(2);
const VENDOR: PersonId = PersonId(7);
const BYSTANDER: PersonId = PersonId(8);
const MEMBER: PersonId = PersonId(9);
const CREDITS: ResourceId = ResourceId(1);
const FOOD: ResourceId = ResourceId(2);
const TOLL: AccountId = AccountId(3);

#[derive(Clone, Copy)]
struct Ids {
    a: AccountId,
    b: AccountId,
    c: AccountId,
    vendor: AccountId,
    bystander: AccountId,
}

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}

fn owner(org: OrganizationId) -> AccountOwner {
    AccountOwner::Organization(org)
}

/// Org A (accounts at 1 and 3), org B (account at 2 plus the toll account at 1), two
/// independent living people (VENDOR on location 2, BYSTANDER off every route at 9) and
/// one real member of A, so membership snapshots are never vacuously empty.
fn build(relations: bool) -> (World, Ids) {
    let mut catalogue = Catalogue::new(1);
    for (id, name) in [(CREDITS, "credits"), (FOOD, "food")] {
        let mut resource = ResourceDefinition::stock(id, name, "goods", "unit");
        resource.transferable = true;
        catalogue.insert(resource).unwrap();
    }
    let mut economy = Economy::new(catalogue);
    let mut open = |who: AccountOwner, at: u64| {
        economy
            .create_account(who, Some(StockLocation(at)))
            .unwrap()
    };
    let a = open(owner(A), 1);
    let b = open(owner(B), 2);
    assert_eq!(open(owner(B), 1), TOLL);
    let vendor = open(AccountOwner::Person(VENDOR), 2);
    let bystander = open(AccountOwner::Person(BYSTANDER), 9);
    let c = open(owner(A), 3);
    for (account, resource, amount) in [(a, CREDITS, 20), (a, FOOD, 4), (b, CREDITS, 5)] {
        economy
            .initialize(account, resource, q(amount), "seed")
            .unwrap();
    }
    let organizations = [A, B].map(|id| {
        let policy = GovernancePolicy::Decentralized { local_limit: 1 };
        let mut org = Organization::new(id, format!("Organization {}", id.0), policy).unwrap();
        if id == A {
            // One real member, so the membership snapshots below are not vacuous.
            org.members = vec![Membership {
                person: MEMBER,
                joined: Tick::ZERO,
                left: None,
                felt: None,
            }];
        }
        if relations {
            // Directed and deliberately unequal on every axis.
            let (target, trust, hostility, dependence, legal_cooperation) = if id == A {
                (B, 70, 10, 40, 55)
            } else {
                (A, 20, 60, 5, 0)
            };
            org.relations = vec![Relation {
                target,
                trust,
                hostility,
                dependence,
                legal_cooperation,
            }];
        }
        org
    });
    let mut member = Individual::new(MEMBER, "Member of organization 1");
    member.relations.membership = Some(A);
    let people = BTreeMap::from([
        (VENDOR, Individual::new(VENDOR, "Independent vendor")),
        (BYSTANDER, Individual::new(BYSTANDER, "Off-route bystander")),
        (MEMBER, member),
    ]);
    let world = World::new(
        Tick::ZERO,
        people,
        economy,
        Institutions::new(organizations).unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
    )
    .unwrap();
    let ids = Ids {
        a,
        b,
        c,
        vendor,
        bystander,
    };
    (world, ids)
}

fn route(locations: &[u64], risk: u16) -> RouteSummary {
    RouteSummary {
        locations: locations.iter().map(|l| StockLocation(*l)).collect(),
        duration: 3,
        capacity: q(10),
        risk,
        maximum_accepted_risk: 10,
    }
}

fn evidence(route: RouteSummary) -> RouteEvidence {
    RouteEvidence {
        route,
        claims: vec![],
        availability: RouteAvailability::Open,
        expires_at: Tick::new(100),
    }
}

fn tariff(payer: AccountId, amount: Quantity) -> TariffSettlement {
    TariffSettlement {
        payer,
        recipient: TOLL,
        resource: CREDITS,
        amount,
    }
}

fn step(w: &mut World, id: &str, at: u64, command: LogisticsCommand) -> ShipmentId {
    w.set_tick(Tick::new(at)).unwrap();
    let input = LogisticsInput {
        input_id: id.into(),
        observed_at: Tick::new(at),
        source: "host".into(),
        proof: format!("proof-{id}"),
        command,
    };
    w.apply_logistics(input).unwrap().shipment
}

fn send(
    w: &mut World,
    id: &str,
    at: u64,
    (by, from, to): (AccountOwner, AccountId, AccountId),
    quantity: i64,
    locations: &[u64],
    tariff: TariffSettlement,
) -> ShipmentId {
    let command = LogisticsCommand::Dispatch {
        by,
        from,
        to,
        resource: FOOD,
        quantity: q(quantity),
        evidence: evidence(route(locations, 0)),
        tariff,
    };
    step(w, id, at, command)
}

fn arrive(w: &mut World, id: &str, at: u64, shipment: ShipmentId) {
    step(w, id, at, LogisticsCommand::Arrive { shipment });
}

fn lose(w: &mut World, id: &str, at: u64, shipment: ShipmentId) {
    let cause = "bandits".into();
    step(w, id, at, LogisticsCommand::Lose { shipment, cause });
}

/// Read-only Economy view through the immutable World accessor.
fn assess(
    w: &World,
    dependent: AccountId,
    supplier: AccountId,
    (demand, supply): (i64, i64),
    alternatives: u32,
) -> DependenceAssessment {
    let economy = w.economy();
    economy
        .assess_dependence(
            dependent,
            supplier,
            FOOD,
            q(demand),
            q(supply),
            alternatives,
        )
        .unwrap()
}

/// Raw (successful, failed, score) of one directed DeliveryTrust row.
fn row(w: &World, provider: AccountId, customer: AccountId) -> Option<(u64, u64, u16)> {
    let rows = &w.economy().delivery_trust;
    let found = rows
        .iter()
        .find(|t| t.provider == provider && t.customer == customer);
    found.map(|t| (t.successful, t.failed, t.score))
}

fn affiliation(w: &World) -> (Vec<Vec<Membership>>, Vec<Relations>) {
    let organizations = w.institutions().organizations.values();
    let people = w.people().values();
    (
        organizations.map(|o| o.members.clone()).collect(),
        people.map(|p| p.relations.clone()).collect(),
    )
}

fn total_food(w: &World) -> i64 {
    let balances = w
        .economy()
        .accounts
        .values()
        .filter_map(|a| a.balances.get(&FOOD));
    balances
        .map(|b| b.available.scaled() + b.reserved.scaled() + b.in_transit.scaled())
        .sum()
}

fn roundtrip(w: &World) -> World {
    serde_json::from_value(serde_json::to_value(w).unwrap()).unwrap()
}

#[test]
fn opposite_dependence_on_one_resource_is_asymmetric_and_alternatives_keep_membership() {
    let (mut w, ids) = build(false);
    let (a, b) = (ids.a, ids.b);
    let members = affiliation(&w);
    // Observed a -> b history: one arrival and one loss gives provider a a 500 score.
    let ok = send(
        &mut w,
        "s1",
        0,
        (owner(A), a, b),
        1,
        &[1, 2],
        tariff(a, q(2)),
    );
    let lost = send(
        &mut w,
        "s2",
        0,
        (owner(A), a, b),
        1,
        &[1, 2],
        tariff(a, q(2)),
    );
    arrive(&mut w, "a1", 3, ok);
    lose(&mut w, "l1", 3, lost);
    assert_eq!(row(&w, a, b), Some((1, 1, 500)));
    assert_eq!(row(&w, b, a), None);

    let frozen = w.clone();
    // Same resource, opposite directions, different caller-stated demand and supply.
    let b_needs_a = assess(&w, b, a, (6, 8), 0);
    let a_needs_b = assess(&w, a, b, (2, 8), 0);
    assert_eq!((b_needs_a.dependent, b_needs_a.supplier), (b, a));
    assert_eq!((a_needs_b.dependent, a_needs_b.supplier), (a, b));
    assert_eq!((b_needs_a.resource, a_needs_b.resource), (FOOD, FOOD));
    let strong = (b_needs_a.base_strength, b_needs_a.delivery_trust);
    assert_eq!((strong, b_needs_a.influence), ((750, Some(500)), 375));
    let weak = (a_needs_b.base_strength, a_needs_b.delivery_trust);
    assert_eq!((weak, a_needs_b.influence), ((250, None), 250));
    for (alternatives, base, influence) in [(1, 375, 187), (2, 250, 125)] {
        let x = assess(&w, b, a, (6, 8), alternatives);
        assert_eq!(x.alternatives, alternatives);
        assert_eq!((x.base_strength, x.influence), (base, influence));
    }
    assert_eq!(w, frozen, "assessment is a read-only Economy view");
    assert_eq!(
        affiliation(&w),
        members,
        "alternatives never touch membership"
    );
    assert!(
        w.institutions().organizations[&A]
            .members
            .iter()
            .any(|m| m.person == MEMBER && m.left.is_none()),
        "the membership snapshot is non-empty, so the guard above is meaningful"
    );
    let organizations = w.institutions().organizations.values();
    assert!(
        organizations.into_iter().all(|o| o.relations.is_empty()),
        "shipping alone declares no diplomatic relation"
    );
    w.validate().unwrap();
}

#[test]
fn successful_delivery_trust_is_exact_provider_to_customer_until_actual_reverse_flow() {
    let (mut w, ids) = build(false);
    let (a, b) = (ids.a, ids.b);
    let first = send(
        &mut w,
        "s1",
        0,
        (owner(A), a, b),
        3,
        &[1, 2],
        tariff(a, q(2)),
    );
    assert_eq!(
        w.economy().delivery_trust(a, b),
        None,
        "dispatch is not a delivery"
    );
    arrive(&mut w, "a1", 3, first);
    assert_eq!(row(&w, a, b), Some((1, 0, 1000)));
    assert_eq!(w.economy().delivery_trust(a, b), Some(1000));
    assert_eq!(w.economy().delivery_trust(b, a), None);

    let frozen = w.clone();
    let forward = assess(&w, b, a, (3, 6), 0);
    let reverse = assess(&w, a, b, (3, 6), 0);
    assert_eq!(
        (forward.delivery_trust, reverse.delivery_trust),
        (Some(1000), None)
    );
    assert_eq!((forward.base_strength, reverse.base_strength), (500, 500));
    assert_eq!((forward.influence, reverse.influence), (500, 500));
    assert_eq!(w, frozen);

    // Only an actual b -> a delivery creates the reverse row, with a free tariff.
    let free = tariff(b, Quantity::ZERO);
    let back = send(&mut w, "s2", 3, (owner(B), b, a), 1, &[2, 1], free);
    assert_eq!(
        w.economy().delivery_trust(b, a),
        None,
        "reverse cargo still in transit"
    );
    arrive(&mut w, "a2", 6, back);
    assert_eq!(row(&w, a, b), Some((1, 0, 1000)));
    assert_eq!(row(&w, b, a), Some((1, 0, 1000)));
    assert_eq!(w.economy().delivery_trust.len(), 2);

    // A later failure on the a -> b lane lowers only that directed score, which shows the
    // influence multiplier really is the directed trust and not the symmetric base.
    let spoiled = send(
        &mut w,
        "s3",
        6,
        (owner(A), a, b),
        1,
        &[1, 2],
        tariff(a, q(2)),
    );
    lose(&mut w, "l1", 7, spoiled);
    assert_eq!(row(&w, a, b), Some((1, 1, 500)));
    assert_eq!(row(&w, b, a), Some((1, 0, 1000)));
    let dampened = assess(&w, b, a, (3, 6), 0);
    let intact = assess(&w, a, b, (3, 6), 0);
    assert_eq!((dampened.base_strength, intact.base_strength), (500, 500));
    assert_eq!(
        (
            dampened.delivery_trust,
            dampened.influence,
            intact.delivery_trust,
            intact.influence,
        ),
        (Some(500), 250, Some(1000), 500)
    );
    w.validate().unwrap();
    assert_eq!(roundtrip(&w), w);
}

#[test]
fn loss_only_history_keeps_known_zero_trust_distinct_from_unknown() {
    let (mut w, ids) = build(false);
    let (a, b) = (ids.a, ids.b);
    let ship = send(
        &mut w,
        "s1",
        0,
        (owner(A), a, b),
        1,
        &[1, 2],
        tariff(a, q(2)),
    );
    lose(&mut w, "l1", 1, ship);
    assert_eq!(row(&w, a, b), Some((0, 1, 0)));

    let frozen = w.clone();
    let known_zero = assess(&w, b, a, (4, 8), 0);
    let unknown = assess(&w, a, b, (4, 8), 0);
    let zero = (known_zero.base_strength, known_zero.delivery_trust);
    assert_eq!((zero, known_zero.influence), ((500, Some(0)), 0));
    let none = (unknown.base_strength, unknown.delivery_trust);
    assert_eq!((none, unknown.influence), ((500, None), 500));
    // A stated zero demand is a known zero strength; it must not turn trust into a score.
    let no_need = assess(&w, a, b, (0, 8), 0);
    assert_eq!(
        (
            no_need.base_strength,
            no_need.delivery_trust,
            no_need.influence
        ),
        (0, None, 0)
    );
    assert_eq!(w, frozen);

    let restored = roundtrip(&w);
    assert_eq!(restored, w);
    assert_eq!(restored.economy().delivery_trust(a, b), Some(0));
    assert_eq!(restored.economy().delivery_trust(b, a), None);
}

#[test]
fn independent_person_on_shared_route_gets_risk_without_membership_or_instant_stock() {
    let (mut w, ids) = build(false);
    let Ids {
        a,
        b,
        c,
        vendor,
        bystander,
    } = ids;
    let members = affiliation(&w);
    let load = |w: &World, who: AccountId, supplier: AccountId| {
        assess(w, who, supplier, (2, 8), 1).shared_risk_load
    };

    let ship = send(
        &mut w,
        "s1",
        0,
        (owner(A), a, b),
        3,
        &[1, 2],
        tariff(a, q(2)),
    );
    let first = &w.economy().risk_exposures[0];
    assert_eq!(first.affected_accounts, vec![a, b, TOLL, vendor]);
    assert!(!first.affected_accounts.contains(&bystander));
    assert_eq!((load(&w, vendor, a), load(&w, bystander, a)), (0, 0));

    let block = LogisticsCommand::Block {
        shipment: ship,
        cause: "washout".into(),
    };
    step(&mut w, "b1", 1, block);
    let detour = LogisticsCommand::Divert {
        by: owner(A),
        shipment: ship,
        to: c,
        evidence: evidence(route(&[2, 3], 5)),
        tariff: tariff(a, q(2)),
    };
    step(&mut w, "v1", 2, detour);
    let risks = w.economy().risk_exposures.clone();
    assert_eq!(risks.len(), 2);
    assert_eq!((risks[1].risk, risks[1].realized_loss), (5, false));
    assert_eq!(risks[1].affected_accounts, vec![b, vendor, c]);
    // The vendor depends on both organizations without joining either.
    for supplier in [a, b] {
        let x = assess(&w, vendor, supplier, (2, 8), 1);
        assert_eq!((x.delivery_trust, x.shared_risk_load), (None, 5));
        assert_eq!((x.base_strength, x.influence), (125, 125));
    }
    assert_eq!(load(&w, bystander, a), 0);
    assert!(
        w.people()[&VENDOR].relations.membership.is_none()
            && w.people()[&VENDOR].relations.employment.is_none(),
        "the vendor is independent before and after the shared risk"
    );
    for account in [vendor, c] {
        assert_eq!(
            w.economy().try_balance(account, FOOD).unwrap(),
            Balance::default()
        );
    }
    assert_eq!(
        w.economy().try_balance(vendor, CREDITS).unwrap(),
        Balance::default()
    );
    assert_eq!(w.economy().try_balance(a, FOOD).unwrap().in_transit, q(3));

    lose(&mut w, "l1", 3, ship);
    let risks = &w.economy().risk_exposures;
    assert!(risks.iter().all(|x| x.shipment == ship && x.realized_loss));
    assert_eq!(
        load(&w, vendor, a),
        5,
        "loss realizes risk, it does not add load"
    );
    assert_eq!(
        w.economy().delivery_trust(a, c),
        Some(0),
        "failure follows the diverted target"
    );
    assert_eq!(w.economy().delivery_trust(a, b), None);
    assert_eq!(
        w.economy().try_balance(vendor, FOOD).unwrap(),
        Balance::default()
    );
    assert_eq!(total_food(&w), 1, "only the lost cargo left the system");
    assert_eq!(affiliation(&w), members);
    w.validate().unwrap();
    assert_eq!(roundtrip(&w), w);
}

#[test]
fn directed_relation_axes_coexist_with_economic_flow_and_roundtrip() {
    let (mut w, ids) = build(true);
    let (a, b) = (ids.a, ids.b);
    let axes = |w: &World, from: OrganizationId| {
        let relations = &w.institutions().organizations[&from].relations;
        let row = |r: &Relation| {
            (
                r.target,
                r.trust,
                r.hostility,
                r.dependence,
                r.legal_cooperation,
            )
        };
        relations.iter().map(row).collect::<Vec<_>>()
    };
    let (a_to_b, b_to_a) = (vec![(B, 70, 10, 40, 55)], vec![(A, 20, 60, 5, 0)]);
    assert_eq!((axes(&w, A), axes(&w, B)), (a_to_b.clone(), b_to_a.clone()));

    let ship = send(
        &mut w,
        "s1",
        0,
        (owner(A), a, b),
        3,
        &[1, 2],
        tariff(a, q(2)),
    );
    arrive(&mut w, "a1", 3, ship);
    // The 0..=1000 delivery score is a separate axis from the 0..=100 organization axes.
    let view = assess(&w, b, a, (6, 8), 0);
    assert_eq!(
        (view.delivery_trust, view.base_strength, view.influence),
        (Some(1000), 750, 750)
    );
    // Organization dependence is a declared 0..=100 axis and is not recomputed from the
    // caller-stated 0..=1000 economic assessment, nor vice versa.
    let declared = w.institutions().organizations[&A].relations[0].dependence;
    assert_eq!((declared, view.base_strength), (40, 750));
    assert_eq!((axes(&w, A), axes(&w, B)), (a_to_b.clone(), b_to_a.clone()));
    assert_eq!(
        row(&w, b, a),
        None,
        "flow never derives the opposite relation or trust"
    );

    w.validate().unwrap();
    let restored = roundtrip(&w);
    assert_eq!(restored, w);
    assert_eq!((axes(&restored, A), axes(&restored, B)), (a_to_b, b_to_a));
    assert_eq!(restored.economy().delivery_trust(a, b), Some(1000));
}
