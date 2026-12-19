//! Bounded composed characterization of supply disruption and recovery.
//!
//! Four connected tests use only committed World APIs (`apply_logistics`,
//! `apply_contract`, `register_capacity_pool`, `apply_production`,
//! `assess_operation`, `execute_operation`, `set_tick`, `validate`) over real
//! Economy accounts, ledger rows, reservations and shipments:
//!
//! 1. a shipment is blocked, its route is explicitly refreshed, it is diverted
//!    with a new tariff and an explicit shared-capacity claim, resumed, and only
//!    its real arrival credits the depot and raises measured patrol capacity;
//! 2. a shipment is lost, so the cargo leaves through the established `loss`
//!    Sink row (never `inaccessible` and never a destination credit), the
//!    contract keeps its earned period and arrears, and a later real dispatch
//!    plus real arrival recovers local supply;
//! 3. local wage obligations stay independently auditable through that
//!    disruption: two periods settle successfully, then the durable line retains
//!    its funded one-period hold but cannot fund the remaining catch-up, so the
//!    all-or-nothing catch-up records the uncovered periods as arrears and moves
//!    nothing; a separately funded thin line settles its one funded period and
//!    then fails funding explicitly. The employer then genuinely *produces* the
//!    missing credits through an FDE-authority recipe (one real `production`
//!    Source row) and the next period settles, clearing the arrears. Neither
//!    independent person acquires membership, employment, desertion, hostility or
//!    a legal case.
//!
//! # What the evidence does and does not establish
//!
//! - **Conservation is aggregate, not per-account.** For each resource the test
//!   compares the sum of all four buckets over every account against the total of
//!   real `Source` minus `Sink` ledger rows. It does not reconstruct each
//!   account's balance from its own ledger history; `Economy::validate` and the
//!   `Economy` decode enforce that stronger per-account identity.
//! - **JSON roundtrips cover the checkpoints each scenario actually reaches**, and
//!   every snapshot taken is asserted to decode to the exact same `World`. The
//!   blocked, lost/destruction, diverted and recovered checkpoints are covered;
//!   the wage scenario has genuine intermediate snapshots (after settlement and
//!   after arrears) rather than only a final one.
//! - **Blocked time is scoped to what is asserted.** The specific claim proved is
//!   that a diversion re-bases arrival on the diversion tick (`tick + duration`)
//!   rather than the original dispatch, and that waiting while `Blocked` credits
//!   nothing. This is not a general pause/resume travel policy claim: no global
//!   "blocked ticks are subtracted" rule is tested or implied.
//! - **Whole-`World` atomicity** is asserted for every rejected attempt
//!   (`assert_eq!(*world, before)`), with positive controls so a rejection cannot
//!   be blamed on an illegal fixture.
//!
//! Quantities are `Quantity` scaled integers; `q(30_000)` is 30.000 units.
//!
//! Declared limitations: `source`/`proof` are consistency provenance, not
//! authentication; route capacity is scoped to the exact ordered location
//! vector plus explicit claims (`CapacityClaim`), and core never infers a shared
//! bottleneck from overlapping geometry; no UI/offer surface is exercised. The
//! ingress test distinguishes four labelled attack variants: one that isolates
//! semantic cause consistency (via two derived cause checks, not one guard), one
//! that is structural+semantic combined, one that only World replay can catch,
//! and one that isolates the duplicate-pool guard by contrast.

use std::collections::{BTreeMap, BTreeSet};

use fde_core::{
    assets::{AssetDescription, AssetId, AssetLabelBinding, AssetRegistry},
    economy::{
        AccountId, AccountOwner, Balance, CapacityClaim, CapacityPoolId, ContractEventKind,
        ContractId, Economy, EconomyError, LedgerMovement, RouteSummary, ShipmentStatus,
        StockLocation, TariffSettlement,
    },
    institutions::{GovernancePolicy, Institutions, Organization},
    justice::{AuthorityGrant, Competency, Justice, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig, Individual, LegalStatus, LifeState},
    resources::{Catalogue, ProductionAuthority, ResourceDefinition},
    world::{
        AssetRole, CapacityPoolInput, CapacityReceipt, ContractCommand, ContractInput,
        LogisticsCommand, LogisticsInput, LogisticsReceipt, OperationAssessment,
        OperationAssessmentRequest, OperationRequest, OperationTemplate, OperationalConfig,
        ProductionAvailability, ProductionCommand, ProductionEvidence, ProductionInput,
        ProductionOutcome, RouteAvailability, RouteEvidence, World, WorldError,
    },
};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};
use serde_json::{Value, json};

const GUARD: OrganizationId = OrganizationId(1);
const SUPPLIER: OrganizationId = OrganizationId(2);

const CREW: [PersonId; 6] = [
    PersonId(1),
    PersonId(2),
    PersonId(3),
    PersonId(4),
    PersonId(5),
    PersonId(6),
];

/// Independents who are paid a wage and never become members of any faction.
const HAULER: PersonId = PersonId(10);
const HAND: PersonId = PersonId(11);

const CREDITS: ResourceId = ResourceId(1);
const FUEL: ResourceId = ResourceId(2);

/// Supplier fuel worksite and the origin of every route.
const SUPPLY: AccountId = AccountId(1);
/// Guard depot: the route destination, the patrol stock account.
const DEPOT: AccountId = AccountId(2);
/// Guard-owned contract escrow, held at the route origin.
const ESCROW: AccountId = AccountId(3);
/// Supplier toll collector, so disruption tariffs are real transfers.
const TOLL: AccountId = AccountId(4);
/// Supplier payroll account, co-located with the independent haulers.
const PAYROLL: AccountId = AccountId(5);
const HAULER_ACCOUNT: AccountId = AccountId(6);
const HAND_ACCOUNT: AccountId = AccountId(7);
/// A second payroll line funded for exactly one period.
const PAYROLL_THIN: AccountId = AccountId(8);
/// Guard holding at a third site, the destination of the control route.
const FORWARD_DEPOT: AccountId = AccountId(9);

const ORIGIN_SITE: StockLocation = StockLocation(1);
const DEPOT_SITE: StockLocation = StockLocation(2);
const FORWARD_SITE: StockLocation = StockLocation(3);

fn q(scaled: i64) -> Quantity {
    Quantity::from_scaled(scaled).expect("nonnegative scaled quantity")
}

fn owner(org: OrganizationId) -> AccountOwner {
    AccountOwner::Organization(org)
}

fn pattern(route: RouteSummary) -> RouteEvidence {
    RouteEvidence {
        route,
        claims: vec![],
        availability: RouteAvailability::Open,
        expires_at: Tick::new(100),
    }
}

/// Two sites, four ticks of travel, room for the shipped load.
fn direct() -> RouteSummary {
    RouteSummary {
        locations: vec![ORIGIN_SITE, DEPOT_SITE],
        duration: 4,
        capacity: q(60_000),
        risk: 0,
        maximum_accepted_risk: 10,
    }
}

/// The same origin, a third destination: a geometrically different route.
fn forward() -> RouteSummary {
    RouteSummary {
        locations: vec![ORIGIN_SITE, FORWARD_SITE],
        duration: 6,
        capacity: q(60_000),
        risk: 0,
        maximum_accepted_risk: 10,
    }
}

fn tariff(payer: AccountId, amount: i64) -> TariffSettlement {
    TariffSettlement {
        payer,
        recipient: TOLL,
        resource: CREDITS,
        amount: q(amount),
    }
}

fn free() -> TariffSettlement {
    TariffSettlement {
        payer: SUPPLY,
        recipient: TOLL,
        resource: CREDITS,
        amount: Quantity::ZERO,
    }
}

fn claim(pool: u64, load: i64) -> CapacityClaim {
    CapacityClaim {
        pool: CapacityPoolId(pool),
        normalized_quantity: q(load),
        unit_profile: "load".into(),
    }
}

fn logistics(id: &str, at: u64, command: LogisticsCommand) -> LogisticsInput {
    LogisticsInput {
        input_id: id.into(),
        observed_at: Tick::new(at),
        source: "host".into(),
        proof: format!("proof-{id}"),
        command,
    }
}

fn contract(id: &str, at: u64, command: ContractCommand) -> ContractInput {
    ContractInput {
        input_id: id.into(),
        observed_at: Tick::new(at),
        source: "host".into(),
        proof: format!("proof-{id}"),
        command,
    }
}

fn dispatch(
    id: &str,
    at: u64,
    to: AccountId,
    quantity: i64,
    tariff: TariffSettlement,
) -> LogisticsInput {
    logistics(
        id,
        at,
        LogisticsCommand::Dispatch {
            by: owner(SUPPLIER),
            from: SUPPLY,
            to,
            resource: FUEL,
            quantity: q(quantity),
            evidence: pattern(direct()),
            tariff,
        },
    )
}

/// An unclaimed plain-cargo dispatch on the direct corridor.
fn dispatch_unclaimed(id: &str, at: u64) -> LogisticsInput {
    dispatch(id, at, DEPOT, 2_000, free())
}

fn production_input(id: &str, at: u64, command: ProductionCommand) -> ProductionInput {
    ProductionInput {
        input_id: id.into(),
        observed_at: Tick::new(at),
        source: "host".into(),
        proof: format!("proof-{id}"),
        command,
    }
}

fn remote_contract() -> ContractInput {
    contract(
        "remote supply",
        0,
        ContractCommand::CreateRemote {
            customer_by: owner(GUARD),
            provider_by: owner(SUPPLIER),
            customer: DEPOT,
            provider: SUPPLY,
            escrow: ESCROW,
            resource: FUEL,
            payment_resource: CREDITS,
            quantity_per_period: q(30_000),
            wage_per_period: q(10_000),
            period_ticks: 10,
            evidence: pattern(direct()),
            late: None,
        },
    )
}

fn wage_contract(
    id: &str,
    customer: AccountId,
    provider: AccountId,
    provider_owner: AccountOwner,
    wage: i64,
) -> ContractInput {
    contract(
        id,
        0,
        ContractCommand::CreateLocal {
            customer_by: owner(SUPPLIER),
            provider_by: provider_owner,
            customer,
            provider,
            resource: CREDITS,
            payment_resource: CREDITS,
            quantity_per_period: Quantity::ZERO,
            wage_per_period: q(wage),
            period_ticks: 10,
            late: None,
        },
    )
}

struct Fixture {
    world: World,
    vehicles: Vec<AssetId>,
}

/// Two organizations, **three** stock locations and **two** live independents.
///
/// Locations are the supplier origin site, the guard depot site and the guard
/// forward site (`FORWARD_SITE`), which is only used by the geometry control
/// route. Seeds are declared opening state (`initialization` Source rows):
/// 120.000 supplier fuel, 20.000 supplier credits, 20.000 depot fuel, 100.000
/// escrow credits, 10.000 payroll credits and 3.000 thin-line credits.
///
/// The fixture itself creates nothing further. The wage scenario *later* creates
/// 12.000 credits through the audited production surface (`apply_production`),
/// which writes one real `production` Source row; that is deliberate scenario
/// content, not fixture seeding, so totals after that point are 145.000 credits.
fn fixture() -> Fixture {
    let mut people = BTreeMap::new();
    let mut guard = Organization::new(
        GUARD,
        "district guard",
        GovernancePolicy::Decentralized { local_limit: 100 },
    )
    .expect("valid guard organization");
    for member in CREW {
        guard.add_member(member, Tick::ZERO).expect("crew joins");
        let mut person = Individual::new(member, "guard");
        person.relations.membership = Some(GUARD);
        people.insert(person.id, person);
    }
    let supplier = Organization::new(
        SUPPLIER,
        "fuel supplier",
        GovernancePolicy::Decentralized { local_limit: 100 },
    )
    .expect("valid supplier organization");
    for (id, name) in [(HAULER, "independent hauler"), (HAND, "independent hand")] {
        people.insert(id, Individual::new(id, name));
    }

    let mut catalogue = Catalogue::new(1);
    for (id, name) in [(CREDITS, "credits"), (FUEL, "fuel")] {
        let mut resource = ResourceDefinition::stock(id, name, "value", "unit");
        resource.transferable = true;
        catalogue.insert(resource).expect("unique resource");
    }
    let mut economy = Economy::new(catalogue);
    for (expected, who, at) in [
        (SUPPLY, owner(SUPPLIER), ORIGIN_SITE),
        (DEPOT, owner(GUARD), DEPOT_SITE),
        (ESCROW, owner(GUARD), ORIGIN_SITE),
        (TOLL, owner(SUPPLIER), ORIGIN_SITE),
        (PAYROLL, owner(SUPPLIER), DEPOT_SITE),
        (HAULER_ACCOUNT, AccountOwner::Person(HAULER), DEPOT_SITE),
        (HAND_ACCOUNT, AccountOwner::Person(HAND), DEPOT_SITE),
        (PAYROLL_THIN, owner(SUPPLIER), DEPOT_SITE),
        (FORWARD_DEPOT, owner(GUARD), FORWARD_SITE),
    ] {
        let created = economy
            .create_account(who, Some(at))
            .expect("create scenario account");
        assert_eq!(created, expected, "fixture account order is pinned");
    }
    for (account, resource, amount, cause) in [
        (SUPPLY, FUEL, 120_000, "seed supplier fuel"),
        (SUPPLY, CREDITS, 20_000, "seed supplier funds"),
        (DEPOT, FUEL, 20_000, "seed depot fuel"),
        (ESCROW, CREDITS, 100_000, "seed treasury"),
        (PAYROLL, CREDITS, 10_000, "seed payroll"),
        (PAYROLL_THIN, CREDITS, 3_000, "seed thin payroll"),
    ] {
        economy
            .initialize(account, resource, q(amount), cause)
            .expect("seed opening stock");
    }

    let vehicles: Vec<AssetId> = ["v1", "v2", "v3"]
        .map(|name| AssetId::new(name).expect("valid asset id"))
        .into();
    let known: BTreeSet<OrganizationId> = BTreeSet::from([GUARD, SUPPLIER]);
    let mut assets = AssetRegistry::new();
    for vehicle in &vehicles {
        assets
            .declare_asset(
                vehicle.clone(),
                GUARD,
                None,
                AssetDescription {
                    type_name: "vehicle".into(),
                    metadata: json!({}),
                },
                Tick::ZERO,
                "seed vehicle",
                0,
            )
            .expect("declare vehicle");
    }
    for (label, vehicle) in ["v1", "v2", "v3"].into_iter().zip(&vehicles) {
        assets
            .bind_asset_label(
                AssetLabelBinding::new(GUARD, label, vehicle.clone()),
                &known,
                &economy,
            )
            .expect("bind vehicle label");
        guard.assets.push(label.into());
    }

    let mut justice = Justice::new(LegalProfile::default()).expect("valid justice");
    justice
        .register_authority(AuthorityGrant {
            organization: GUARD,
            competencies: vec![Competency::ExecuteOrder],
            jurisdictions: vec!["district".into()],
        })
        .expect("guard authority");

    let mut world = World::new_with_assets(
        Tick::ZERO,
        people,
        economy,
        Institutions::new([guard, supplier]).expect("valid institutions"),
        justice,
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
        assets,
    )
    .expect("valid world");
    world
        .configure_operations(OperationalConfig {
            templates: vec![OperationTemplate {
                id: 1,
                name: "patrol".into(),
                competency: Competency::ExecuteOrder,
                jurisdiction: "district".into(),
                per_operation: vec![(FUEL, q(10_000))],
                personnel: 2,
                vehicles: 1,
                facilities: 0,
                duration: 2,
                required_capabilities: vec![],
            }],
            asset_roles: vehicles
                .iter()
                .map(|asset| (asset.clone(), AssetRole::Vehicle, 1))
                .collect(),
            schedule_slots: vec![],
        })
        .expect("patrol configuration");
    Fixture { world, vehicles }
}

/// The single declared bottleneck for the shared origin->depot corridor.
fn pool_registration() -> CapacityPoolInput {
    CapacityPoolInput {
        input_id: "corridor".into(),
        observed_at: Tick::ZERO,
        source: "host".into(),
        proof: "declared corridor bottleneck".into(),
        pool: CapacityPoolId(1),
        capacity: q(4_000),
        unit_profile: "load".into(),
    }
}

fn at(world: &mut World, tick: u64) {
    world.set_tick(Tick::new(tick)).expect("monotonic clock");
}

fn step(world: &mut World, id: &str, tick: u64, command: LogisticsCommand) -> LogisticsReceipt {
    at(world, tick);
    world
        .apply_logistics(logistics(id, tick, command))
        .expect("accepted logistics command")
}

fn balance(world: &World, account: AccountId, resource: ResourceId) -> Balance {
    world
        .economy()
        .try_balance(account, resource)
        .expect("known account and resource")
}

/// All four Economy buckets for one resource, across every account.
fn buckets(world: &World, resource: ResourceId) -> i64 {
    world
        .economy()
        .accounts
        .values()
        .filter_map(|account| account.balances.get(&resource))
        .map(|b| {
            b.available.scaled()
                + b.reserved.scaled()
                + b.in_transit.scaled()
                + b.inaccessible.scaled()
        })
        .sum()
}

fn ledger_quantity(world: &World, resource: ResourceId, movement: LedgerMovement) -> i64 {
    world
        .economy()
        .ledger
        .iter()
        .filter(|entry| entry.resource == resource && entry.movement == movement)
        .map(|entry| entry.quantity.scaled())
        .sum()
}

/// `sources - sinks == available + reserved + in_transit + inaccessible`.
fn assert_conserved(world: &World, resource: ResourceId) {
    let sources = ledger_quantity(world, resource, LedgerMovement::Source);
    let sinks = ledger_quantity(world, resource, LedgerMovement::Sink);
    assert_eq!(
        sources - sinks,
        buckets(world, resource),
        "resource {resource:?} must conserve every Source and Sink row"
    );
}

fn patrol(world: &World) -> OperationAssessment {
    world
        .assess_operation(&OperationAssessmentRequest {
            template: 1,
            organization: GUARD,
            accounts: vec![DEPOT],
        })
        .expect("guard patrol assessment")
}

fn roundtrip(world: &World) {
    let json = serde_json::to_value(world).expect("serializable World");
    let decoded: World = serde_json::from_value(json).expect("genuine snapshot loads");
    assert_eq!(&decoded, world);
}

fn reject_logistics(world: &mut World, input: LogisticsInput) -> WorldError {
    let before = world.clone();
    let error = world.apply_logistics(input).expect_err("must reject");
    assert_eq!(*world, before, "a rejected command changes nothing");
    error
}

fn reject_contract(world: &mut World, input: ContractInput) -> WorldError {
    let before = world.clone();
    let error = world.apply_contract(input).expect_err("must reject");
    assert_eq!(*world, before, "a rejected command changes nothing");
    error
}

#[test]
fn blocked_shipment_earns_no_stock_or_capacity_until_real_diverted_arrival() {
    let Fixture {
        mut world,
        vehicles,
    } = fixture();
    let fuel_before = buckets(&world, FUEL);
    assert_eq!(fuel_before, 140_000, "120.000 supply + 20.000 depot");
    assert_eq!(buckets(&world, CREDITS), 133_000);

    // Registration declares a bottleneck; it moves no stock and writes no ledger.
    let ledger_rows = world.economy().ledger.len();
    let registered = world
        .register_capacity_pool(pool_registration())
        .expect("declare corridor capacity");
    assert_eq!(registered.input.pool, CapacityPoolId(1));
    assert_eq!(world.economy().ledger.len(), ledger_rows);
    assert_eq!(
        (buckets(&world, FUEL), buckets(&world, CREDITS)),
        (fuel_before, 133_000)
    );
    assert_eq!(world.capacity_receipts().len(), 1);

    let initial = patrol(&world);
    assert_eq!(
        initial.potential, 2,
        "20.000 depot fuel / 10.000 per patrol"
    );
    assert!(initial.limits.iter().any(|(bottleneck, limit)| {
        *bottleneck == fde_core::world::Bottleneck::Resource(FUEL) && *limit == 2
    }));

    // Explicit shared capacity: geometry alone never shares a bottleneck, so a
    // claim that overbooks the declared pool is refused atomically.
    let mut overbooked = dispatch("greedy", 0, DEPOT, 5_000, free());
    if let LogisticsCommand::Dispatch { evidence, .. } = &mut overbooked.command {
        evidence.claims = vec![claim(1, 5_000)];
    }
    assert_eq!(
        reject_logistics(&mut world, overbooked),
        WorldError::Economy(EconomyError::InvalidRouteCapacity)
    );
    assert_eq!(
        patrol(&world).potential,
        2,
        "a rejected claim changes no capacity"
    );
    assert_eq!(balance(&world, SUPPLY, FUEL).available, q(120_000));

    // Positive control: a different ordered route vector needs no claim because
    // core does not infer sharing from the shared origin location.
    let mut control = dispatch("control", 0, FORWARD_DEPOT, 5_000, free());
    if let LogisticsCommand::Dispatch { evidence, .. } = &mut control.command {
        evidence.route = forward();
    }
    let control_receipt = world
        .apply_logistics(control)
        .expect("geometry does not share capacity");
    assert!(!control_receipt.ledger_ids.is_empty());
    // Real cancellation returns the control cargo to the origin; nothing is
    // manufactured and no capacity is inferred from the cancel.
    world
        .apply_logistics(logistics(
            "control-cancel",
            0,
            LogisticsCommand::Cancel {
                by: owner(SUPPLIER),
                shipment: control_receipt.shipment,
                cause: "control route stood down".into(),
            },
        ))
        .expect("cancel the control shipment");
    assert_eq!(balance(&world, SUPPLY, FUEL).available, q(120_000));

    // The real shipment: dispatched with an explicit 3-of-4 claim.
    let mut shipment_input = dispatch("main", 0, DEPOT, 30_000, tariff(SUPPLY, 2_000));
    if let LogisticsCommand::Dispatch { evidence, .. } = &mut shipment_input.command {
        evidence.claims = vec![claim(1, 3_000)];
    }
    let dispatched = world
        .apply_logistics(shipment_input)
        .expect("dispatch under the shared claim");
    let shipment = dispatched.shipment;
    assert_eq!(balance(&world, SUPPLY, FUEL).in_transit, q(30_000));
    assert_eq!(balance(&world, DEPOT, FUEL).available, q(20_000));
    assert_eq!(
        patrol(&world).potential,
        2,
        "cargo in transit is not depot stock"
    );
    assert_eq!(
        balance(&world, TOLL, CREDITS).available,
        q(2_000),
        "toll is a real transfer"
    );
    assert_eq!(balance(&world, SUPPLY, FUEL).available, q(90_000));

    // Blocked at tick 1: status changes, no bucket, stock or capacity changes.
    let blocked = step(
        &mut world,
        "block-1",
        1,
        LogisticsCommand::Block {
            shipment,
            cause: "washout on the corridor".into(),
        },
    );
    assert_eq!(blocked.shipment_events.len(), 1);
    assert_eq!(
        world.economy().shipments[&shipment].status,
        ShipmentStatus::Blocked
    );
    assert_eq!(balance(&world, SUPPLY, FUEL).in_transit, q(30_000));
    assert_eq!(balance(&world, DEPOT, FUEL).available, q(20_000));
    assert_eq!(patrol(&world).potential, 2);
    assert!(world.due_shipments().is_empty());
    roundtrip(&world);

    // A blocked shipment cannot arrive: the claim is refused without effects.
    assert_eq!(
        reject_logistics(
            &mut world,
            logistics("early", 1, LogisticsCommand::Arrive { shipment })
        ),
        WorldError::Economy(EconomyError::InvalidState)
    );

    // Explicit route refresh (delay) at tick 2: the arrival is re-based.
    let delayed = step(
        &mut world,
        "refresh",
        2,
        LogisticsCommand::Delay {
            shipment,
            new_arrival: Tick::new(8),
            cause: "rerouted around the washout".into(),
        },
    );
    assert!(delayed.ledger_ids.is_empty(), "a refresh moves no value");
    assert_eq!(
        world.economy().shipments[&shipment].arrival_at,
        Tick::new(8)
    );
    assert_eq!(
        world.economy().shipments[&shipment].status,
        ShipmentStatus::InTransit
    );

    // Blocked again for real; the refreshed arrival is still in the future.
    step(
        &mut world,
        "block-2",
        3,
        LogisticsCommand::Block {
            shipment,
            cause: "second landslide".into(),
        },
    );
    assert!(world.due_shipments().is_empty());

    // Divert with a refreshed route, a new tariff and an explicit new claim.
    let mut divert_input = logistics(
        "divert",
        5,
        LogisticsCommand::Divert {
            by: owner(SUPPLIER),
            shipment,
            to: DEPOT,
            evidence: pattern(RouteSummary {
                duration: 5,
                ..direct()
            }),
            tariff: tariff(SUPPLY, 2_000),
        },
    );
    if let LogisticsCommand::Divert { evidence, .. } = &mut divert_input.command {
        evidence.claims = vec![claim(1, 3_000)];
    }
    at(&mut world, 5);
    let diverted = world
        .apply_logistics(divert_input)
        .expect("explicit diversion");
    assert_eq!(diverted.shipment_events.len(), 1);
    let div = &world.economy().shipments[&shipment];
    assert_eq!(div.status, ShipmentStatus::Diverted);
    assert_eq!(
        div.arrival_at,
        Tick::new(10),
        "blocked time is not travel: five ticks from the diversion, not four from dispatch"
    );
    assert_eq!(div.to, DEPOT);
    assert_eq!(div.capacity_claims, vec![claim(1, 3_000)]);
    assert_eq!(
        div.tariffs.len(),
        2,
        "the original and the diversion tariff"
    );
    assert_eq!(balance(&world, SUPPLY, CREDITS).available, q(16_000));
    assert_eq!(balance(&world, TOLL, CREDITS).available, q(4_000));
    assert_eq!(balance(&world, DEPOT, FUEL).available, q(20_000));
    assert_eq!(balance(&world, SUPPLY, FUEL).in_transit, q(30_000));
    assert_eq!(patrol(&world).potential, 2);
    roundtrip(&world);

    // A diverted shipment is not yet in transit: arrival needs the resume step.
    assert_eq!(
        reject_logistics(
            &mut world,
            logistics("arrive-diverted", 5, LogisticsCommand::Arrive { shipment })
        ),
        WorldError::Economy(EconomyError::InvalidState)
    );

    step(
        &mut world,
        "resume",
        6,
        LogisticsCommand::ResumeDiverted {
            shipment,
            cause: "convoy cleared the corridor".into(),
        },
    );
    assert_eq!(
        world.economy().shipments[&shipment].status,
        ShipmentStatus::InTransit
    );
    assert!(
        world
            .logistics_receipts()
            .last()
            .unwrap()
            .ledger_ids
            .is_empty()
    );

    // Before the re-based arrival tick nothing is due and nothing is credited.
    at(&mut world, 9);
    assert!(world.due_shipments().is_empty());
    assert_eq!(balance(&world, DEPOT, FUEL).available, q(20_000));
    assert_eq!(patrol(&world).potential, 2);
    assert_eq!(
        reject_logistics(
            &mut world,
            logistics("arrive-early", 9, LogisticsCommand::Arrive { shipment })
        ),
        WorldError::Economy(EconomyError::InvalidState)
    );

    // Real arrival: supply and measured capacity are restored at the depot.
    let arrived = step(
        &mut world,
        "arrive",
        10,
        LogisticsCommand::Arrive { shipment },
    );
    assert_eq!(arrived.shipment_events.len(), 1);
    assert_eq!(
        world.economy().shipments[&shipment].status,
        ShipmentStatus::Delivered
    );
    assert_eq!(balance(&world, DEPOT, FUEL).available, q(50_000));
    assert_eq!(balance(&world, SUPPLY, FUEL).in_transit, Quantity::ZERO);
    let restored = patrol(&world);
    assert_eq!(
        restored.potential, 3,
        "50.000 fuel, six guards, three vehicles"
    );
    assert!(
        restored
            .binding
            .contains(&fde_core::world::Bottleneck::Personnel)
    );
    assert!(
        restored
            .binding
            .contains(&fde_core::world::Bottleneck::Vehicles)
    );
    assert!(
        !restored
            .binding
            .contains(&fde_core::world::Bottleneck::Resource(FUEL)),
        "fuel is no longer the binding bottleneck"
    );
    roundtrip(&world);

    // Capacity is not execution: the three patrols now really consume fuel.
    let patrol_run = world
        .execute_operation(OperationRequest {
            input_id: 1,
            template: 1,
            organization: GUARD,
            accounts: vec![DEPOT],
            personnel: CREW.to_vec(),
            assets: vehicles.clone(),
            count: 3,
            tick: Tick::new(10),
        })
        .expect("three patrols are affordable");
    assert_eq!(
        patrol_run
            .costs
            .iter()
            .filter(|(_, resource, _)| *resource == FUEL)
            .map(|(_, _, amount)| amount.scaled())
            .sum::<i64>(),
        30_000
    );
    assert_eq!(balance(&world, DEPOT, FUEL).available, q(20_000));
    let sink = world
        .economy()
        .ledger
        .iter()
        .find(|entry| {
            entry.operation == "consume"
                && entry.cause == format!("operation:{}", patrol_run.sequence)
        })
        .expect("patrol consumption row");
    assert_eq!(
        (sink.movement, sink.from),
        (LedgerMovement::Sink, Some(DEPOT))
    );
    assert_eq!(sink.quantity, q(30_000));

    assert_eq!(
        buckets(&world, FUEL),
        110_000,
        "140.000 seeded minus 30.000 burnt"
    );
    assert_eq!(buckets(&world, CREDITS), 133_000, "tariffs only transfer");
    assert_conserved(&world, FUEL);
    assert_conserved(&world, CREDITS);
    assert!(
        world
            .economy()
            .ledger
            .iter()
            .all(|entry| entry.quantity > Quantity::ZERO),
        "no zero-quantity filler rows"
    );
    world.validate().expect("final world is valid");
    roundtrip(&world);
}

#[test]
fn lost_shipment_is_a_real_sink_and_a_later_dispatch_recovers_supply() {
    let Fixture { mut world, .. } = fixture();
    let people_before = world.people().clone();
    let supplier_before = {
        let org = &world.institutions().organizations[&SUPPLIER];
        (
            org.legitimacy,
            org.cohesion,
            org.resilience,
            org.relations.clone(),
            org.members.clone(),
            org.dissolved,
        )
    };

    // An unrelated local wage line that the loss must not terminate.
    let wage = world
        .apply_contract(wage_contract(
            "unrelated wage",
            PAYROLL,
            HAULER_ACCOUNT,
            AccountOwner::Person(HAULER),
            2_000,
        ))
        .expect("create the unrelated wage line")
        .contract
        .expect("wage contract id");
    let wage_hold = world.economy().contracts[&wage].payment_reservation;
    assert!(wage_hold.is_some());

    let created = world
        .apply_contract(remote_contract())
        .expect("create remote supply");
    let created_receipt = created.clone();
    let created = created.contract.expect("remote contract id");
    assert_eq!(
        balance(&world, SUPPLY, FUEL),
        Balance {
            available: q(90_000),
            reserved: q(30_000),
            ..Balance::default()
        }
    );
    assert_eq!(balance(&world, ESCROW, CREDITS).available, q(90_000));

    at(&mut world, 10);
    assert_eq!(world.due_contract_periods(), vec![created]);
    let dispatched = world
        .apply_contract(contract(
            "period one",
            10,
            ContractCommand::DispatchPeriod {
                contract: created,
                evidence: pattern(direct()),
            },
        ))
        .expect("dispatch period one");
    let shipment = dispatched.shipment.expect("a real shipment");
    assert_eq!(balance(&world, SUPPLY, FUEL).in_transit, q(30_000));
    assert_eq!(balance(&world, DEPOT, FUEL).available, q(20_000));

    at(&mut world, 11);
    world
        .apply_contract(contract(
            "block period one",
            11,
            ContractCommand::Block {
                shipment,
                cause: "coastal storm".into(),
            },
        ))
        .expect("block the contract shipment");
    assert_eq!(
        world.economy().shipments[&shipment].status,
        ShipmentStatus::Blocked
    );

    at(&mut world, 12);
    let lost = world
        .apply_contract(contract(
            "lose period one",
            12,
            ContractCommand::Lose {
                shipment,
                cause: "coastal storm sank the convoy".into(),
            },
        ))
        .expect("record the loss");
    assert_eq!(lost.shipment, Some(shipment));

    // The cargo leaves through the established `loss` Sink row, not a bucket.
    let loss_row = world
        .economy()
        .ledger
        .iter()
        .find(|entry| entry.operation == "loss")
        .expect("loss ledger row");
    assert_eq!(loss_row.movement, LedgerMovement::Sink);
    assert_eq!(loss_row.from, Some(SUPPLY));
    assert_eq!(loss_row.to, None);
    assert_eq!(loss_row.quantity, q(30_000));
    assert_eq!(loss_row.cause, "coastal storm sank the convoy");
    assert_eq!(
        world.economy().shipments[&shipment].status,
        ShipmentStatus::Lost
    );
    assert_eq!(balance(&world, SUPPLY, FUEL).in_transit, Quantity::ZERO);
    assert_eq!(
        balance(&world, SUPPLY, FUEL).inaccessible,
        Quantity::ZERO,
        "a lost shipment is a Sink, not an inaccessible-but-existing balance"
    );

    // The destination was never credited and its measured capacity never rose.
    assert_eq!(
        balance(&world, DEPOT, FUEL),
        Balance {
            available: q(20_000),
            ..Balance::default()
        }
    );
    assert_eq!(patrol(&world).potential, 2);
    at(&mut world, 13);
    assert_eq!(
        patrol(&world).potential,
        2,
        "waiting after a loss buys no patrol"
    );
    assert_eq!(balance(&world, DEPOT, FUEL).available, q(20_000));

    // Recorded failure versus unknown trust, and the direction stays asymmetric.
    let trust = world
        .economy()
        .delivery_trust
        .iter()
        .find(|row| row.provider == SUPPLY && row.customer == DEPOT)
        .expect("a failure is recorded provider->customer");
    assert_eq!((trust.successful, trust.failed, trust.score), (0, 1, 0));
    assert_eq!(
        world.economy().delivery_trust(DEPOT, SUPPLY),
        None,
        "the reverse direction is unknown, not a zero score"
    );
    assert!(
        world
            .economy()
            .risk_exposures
            .iter()
            .any(|exposure| exposure.shipment == shipment && exposure.realized_loss),
        "the declared route risk is realized by the loss"
    );

    // Existing contract policy keeps the earned period and the arrears.
    let state = &world.economy().contracts[&created];
    assert!(state.active && !state.suspended && !state.failed);
    assert_eq!(
        (state.last_paid_period, state.arrears, state.next_period),
        (None, 1, 2)
    );
    assert_eq!(state.quantity_per_period, q(30_000), "terms retained");
    assert!(state.pending_shipment.is_none());
    assert_eq!(
        balance(&world, ESCROW, CREDITS).available,
        q(100_000),
        "the undispatched escrow is released by the failure policy"
    );
    let kinds: Vec<_> = world
        .economy()
        .contract_events
        .iter()
        .filter(|event| event.contract == created)
        .map(|event| event.kind)
        .collect();
    assert_eq!(
        kinds,
        vec![ContractEventKind::Created, ContractEventKind::Arrears],
        "history is appended, never rewritten"
    );
    assert!(
        world.economy().contracts[&wage].active,
        "no unrelated contract ended"
    );
    assert_eq!(
        world.economy().contracts[&wage].payment_reservation,
        wage_hold,
        "the unrelated line keeps its real hold"
    );

    // An exogenous loss infers no guilt, desertion, hostility or membership.
    assert_eq!(world.people(), &people_before);
    assert!(world.justice().cases.is_empty(), "no case is invented");
    assert_eq!(
        (
            world.institutions().organizations[&SUPPLIER].legitimacy,
            world.institutions().organizations[&SUPPLIER].cohesion,
            world.institutions().organizations[&SUPPLIER].resilience,
            world.institutions().organizations[&SUPPLIER]
                .relations
                .clone(),
            world.institutions().organizations[&SUPPLIER]
                .members
                .clone(),
            world.institutions().organizations[&SUPPLIER].dissolved,
        ),
        supplier_before,
        "the supplier is not penalized for weather"
    );

    // Rejections are atomic; positive controls below prove the fixture is legal.
    assert_eq!(
        reject_contract(
            &mut world,
            contract(
                "lose again",
                13,
                ContractCommand::Lose {
                    shipment,
                    cause: "double loss".into(),
                }
            )
        ),
        WorldError::Economy(EconomyError::InvalidState)
    );
    assert_eq!(
        reject_contract(
            &mut world,
            contract(
                "arrive a lost shipment",
                13,
                ContractCommand::Arrive { shipment }
            )
        ),
        WorldError::Economy(EconomyError::InvalidState)
    );
    assert_eq!(
        world.apply_contract(remote_contract()),
        Ok(created_receipt),
        "an identical input id replays the original receipt instead of opening a second contract"
    );
    assert_eq!(
        world.economy().contracts.len(),
        2,
        "one remote, one unrelated local"
    );
    roundtrip(&world);

    // A later real dispatch and a real arrival recover local supply.
    at(&mut world, 20);
    assert_eq!(world.due_contract_periods(), vec![created]);
    let second = world
        .apply_contract(contract(
            "period two",
            20,
            ContractCommand::DispatchPeriod {
                contract: created,
                evidence: pattern(direct()),
            },
        ))
        .expect("dispatch the owed periods");
    let recovered = second.shipment.expect("recovery shipment");
    assert_eq!(
        balance(&world, SUPPLY, FUEL).in_transit,
        q(60_000),
        "two uncovered periods are owed and dispatched once"
    );
    assert_eq!(balance(&world, ESCROW, CREDITS).reserved, q(20_000));

    at(&mut world, 24);
    assert_eq!(world.due_contract_arrivals(), vec![recovered]);
    world
        .apply_contract(contract(
            "period two arrival",
            24,
            ContractCommand::Arrive {
                shipment: recovered,
            },
        ))
        .expect("the recovery cargo arrives");
    assert_eq!(balance(&world, DEPOT, FUEL).available, q(80_000));
    assert_eq!(balance(&world, SUPPLY, FUEL).in_transit, Quantity::ZERO);
    assert_eq!(
        balance(&world, SUPPLY, CREDITS).available,
        q(40_000),
        "the delivered periods are really paid to the provider"
    );
    let state = &world.economy().contracts[&created];
    assert_eq!(
        (state.last_paid_period, state.arrears, state.next_period),
        (Some(2), 0, 3),
        "real delivery settles the arrears under the existing policy"
    );
    assert!(state.active && !state.failed);
    let score = world
        .economy()
        .delivery_trust
        .iter()
        .find(|row| row.provider == SUPPLY && row.customer == DEPOT)
        .expect("the pair has history");
    assert_eq!((score.successful, score.failed, score.score), (1, 1, 500));
    assert_eq!(patrol(&world).potential, 3);
    assert_eq!(
        buckets(&world, FUEL),
        110_000,
        "140.000 seeded minus the 30.000 lost"
    );
    assert_eq!(buckets(&world, CREDITS), 133_000);
    assert_conserved(&world, FUEL);
    assert_conserved(&world, CREDITS);
    world.validate().expect("final world is valid");
    roundtrip(&world);
}

#[test]
fn wages_settle_through_disruption_and_unfunded_obligations_stay_auditable() {
    let Fixture { mut world, .. } = fixture();
    let supplier_org = world.institutions().organizations[&SUPPLIER].clone();

    // One durable wage line and one line funded for exactly one period.
    let durable = world
        .apply_contract(wage_contract(
            "durable wage",
            PAYROLL,
            HAULER_ACCOUNT,
            AccountOwner::Person(HAULER),
            3_000,
        ))
        .expect("create the durable wage line")
        .contract
        .expect("durable contract id");
    let thin = world
        .apply_contract(wage_contract(
            "thin wage",
            PAYROLL_THIN,
            HAND_ACCOUNT,
            AccountOwner::Person(HAND),
            3_000,
        ))
        .expect("create the thin wage line")
        .contract
        .expect("thin contract id");
    assert_eq!(
        balance(&world, PAYROLL, CREDITS),
        Balance {
            available: q(7_000),
            reserved: q(3_000),
            ..Balance::default()
        }
    );
    assert_eq!(
        balance(&world, PAYROLL_THIN, CREDITS),
        Balance {
            available: Quantity::ZERO,
            reserved: q(3_000),
            ..Balance::default()
        }
    );

    // A real shipment is disrupted while the obligations continue to accrue.
    // Its toll is paid from general supplier funds, never from payroll.
    let dispatched = world
        .apply_logistics(dispatch(
            "toll haul",
            0,
            DEPOT,
            5_000,
            tariff(SUPPLY, 6_000),
        ))
        .expect("dispatch with a real toll");
    let shipment = dispatched.shipment;
    assert_eq!(
        balance(&world, SUPPLY, CREDITS).available,
        q(14_000),
        "the toll is a real transfer out of supplier funds"
    );
    assert_eq!(
        balance(&world, PAYROLL, CREDITS),
        Balance {
            available: q(7_000),
            reserved: q(3_000),
            ..Balance::default()
        },
        "logistics never touches the reserved payroll"
    );
    at(&mut world, 1);
    world
        .apply_logistics(logistics(
            "block the toll haul",
            1,
            LogisticsCommand::Block {
                shipment,
                cause: "bridge out".into(),
            },
        ))
        .expect("block the supply shipment");

    // Two wage periods settle successfully while the cargo stays blocked.
    at(&mut world, 10);
    let paid = world
        .apply_contract(contract(
            "durable period one",
            10,
            ContractCommand::SettleLocalPeriod { contract: durable },
        ))
        .expect("the first wage period settles");
    let paid_rows: Vec<_> = paid
        .ledger_ids
        .iter()
        .map(|id| {
            world
                .economy()
                .ledger
                .iter()
                .find(|entry| entry.id == *id)
                .expect("receipt row exists")
        })
        .collect();
    assert_eq!(paid_rows.len(), 2, "one real transfer and the next hold");
    assert_eq!(paid_rows[0].operation, "reserved_transfer");
    assert_eq!(paid_rows[0].cause, "contract_wage_payment");
    assert_eq!(
        (paid_rows[0].from, paid_rows[0].to, paid_rows[0].quantity),
        (Some(PAYROLL), Some(HAULER_ACCOUNT), q(3_000))
    );
    assert_eq!(paid_rows[1].operation, "reserve");
    assert_eq!(balance(&world, HAULER_ACCOUNT, CREDITS).available, q(3_000));
    assert_eq!(
        balance(&world, PAYROLL, CREDITS),
        Balance {
            available: q(4_000),
            reserved: q(3_000),
            ..Balance::default()
        }
    );
    assert_eq!(
        world.economy().shipments[&shipment].status,
        ShipmentStatus::Blocked,
        "the wage settled while the cargo was still blocked"
    );

    // The thin line pays its funded period and then fails funding explicitly.
    let failed = world
        .apply_contract(contract(
            "thin period one",
            10,
            ContractCommand::SettleLocalPeriod { contract: thin },
        ))
        .expect("the funded period settles");
    assert_eq!(failed.contract_event_count, 2, "settled, then unfunded");
    assert_eq!(
        failed
            .ledger_ids
            .iter()
            .filter(|id| {
                world
                    .economy()
                    .ledger
                    .iter()
                    .any(|entry| entry.id == **id && entry.operation == "reserved_transfer")
            })
            .count(),
        1
    );
    assert_eq!(balance(&world, HAND_ACCOUNT, CREDITS).available, q(3_000));
    assert_eq!(balance(&world, PAYROLL_THIN, CREDITS), Balance::default());
    let thin_state = &world.economy().contracts[&thin];
    assert!(!thin_state.active && thin_state.failed && !thin_state.suspended);
    assert_eq!(
        thin_state.failure_cause.as_deref(),
        Some("next_period_unfunded")
    );
    assert_eq!(
        thin_state.last_paid_period,
        Some(1),
        "earned value is retained"
    );
    let thin_events: Vec<_> = world
        .economy()
        .contract_events
        .iter()
        .filter(|event| event.contract == thin)
        .map(|event| event.kind)
        .collect();
    assert_eq!(
        thin_events,
        vec![
            ContractEventKind::Created,
            ContractEventKind::Settled,
            ContractEventKind::Failed
        ]
    );
    assert!(
        world.economy().contracts[&durable].active,
        "one unfunded line does not end the other"
    );

    at(&mut world, 20);
    let second = world
        .apply_contract(contract(
            "durable period two",
            20,
            ContractCommand::SettleLocalPeriod { contract: durable },
        ))
        .expect("the second wage period settles");
    assert_eq!(second.contract_event_count, 1);
    assert_eq!(balance(&world, HAULER_ACCOUNT, CREDITS).available, q(6_000));
    assert_eq!(
        balance(&world, PAYROLL, CREDITS),
        Balance {
            available: q(1_000),
            reserved: q(3_000),
            ..Balance::default()
        }
    );
    // Intermediate snapshot: both lines have settled, the thin line has already
    // failed. This stage must roundtrip exactly, not only the final one.
    roundtrip(&world);

    // The catch-up is all-or-nothing. Three periods are due at tick 50, the line
    // still holds its funded 3.000 and has 1.000 spare, but covering the three
    // due periods needs 6.000 more than that hold. Nothing is partially paid:
    // the uncovered periods become recorded arrears with no ledger movement.
    at(&mut world, 50);
    let spare = balance(&world, PAYROLL, CREDITS).available;
    let shortfall_needed = q(6_000);
    assert!(
        spare < shortfall_needed,
        "the all-or-nothing catch-up is genuinely short: {spare:?} < {shortfall_needed:?}"
    );
    let ledger_rows = world.economy().ledger.len();
    let arrears = world
        .apply_contract(contract(
            "durable uncovered periods",
            50,
            ContractCommand::SettleLocalPeriod { contract: durable },
        ))
        .expect("an unfunded period is a recorded outcome");
    assert!(arrears.ledger_ids.is_empty(), "arrears move no value");
    assert_eq!(arrears.contract_event_count, 1);
    assert_eq!(world.economy().ledger.len(), ledger_rows);
    let last = world.economy().contract_events.last().unwrap();
    assert_eq!(
        (last.kind, last.cause.as_str()),
        (ContractEventKind::Arrears, "insufficient_resources")
    );
    let durable_state = &world.economy().contracts[&durable];
    assert_eq!(
        (
            durable_state.last_paid_period,
            durable_state.arrears,
            durable_state.next_period
        ),
        (Some(2), 3, 6)
    );
    assert!(durable_state.active && !durable_state.failed);
    assert!(
        durable_state.payment_reservation.is_some(),
        "the standing hold is kept while the arrears are recorded"
    );
    // Intermediate snapshot at the recorded-arrears stage.
    roundtrip(&world);
    assert_eq!(
        balance(&world, PAYROLL, CREDITS),
        Balance {
            available: q(1_000),
            reserved: q(3_000),
            ..Balance::default()
        }
    );
    assert_eq!(
        balance(&world, HAULER_ACCOUNT, CREDITS).available,
        q(6_000),
        "an unpaid period pays nothing"
    );

    // Neither independent acquired membership, employment, desertion, hostility
    // or a legal case from an economic shortfall.
    for (person, account, earned) in [(HAULER, HAULER_ACCOUNT, 6_000), (HAND, HAND_ACCOUNT, 3_000)]
    {
        let record = &world.people()[&person];
        assert_eq!(record.relations, fde_core::people::Relations::default());
        assert_eq!(record.life, LifeState::Alive);
        assert_eq!(record.legal_status, LegalStatus::Free);
        assert!(record.desertion_history.is_empty());
        assert!(record.activity.is_none());
        assert!(
            !world.institutions().organizations[&SUPPLIER]
                .members
                .iter()
                .any(|member| member.person == person),
            "a wage is not a membership"
        );
        assert_eq!(
            balance(&world, account, CREDITS).available,
            q(earned),
            "exactly the settled periods were paid"
        );
    }
    assert!(world.justice().cases.is_empty());
    assert_eq!(
        world.institutions().organizations[&SUPPLIER].relations,
        supplier_org.relations,
        "an unpaid wage does not by itself write hostility"
    );

    // ---- Real later funding recovery through authorized production ----
    //
    // The durable line is short only because the employer's account is short.
    // Rather than inventing credits, the supplier genuinely *produces* them: an
    // FDE-authority recipe with no inputs and the payroll account as its output
    // writes one real `production` Source row, auditable afterwards.
    //
    // This is one canonical value-creation path among several the World already
    // supports (opening `initialization` grants are the fixture's own Source
    // path, and production is the audited runtime path); it is not the *only*
    // way core can create value, and no exclusivity is claimed here.
    let payroll_credits_before = balance(&world, PAYROLL, CREDITS).available;
    let production_receipts_before = world.production_receipts().len();
    let recipe = match world
        .apply_production(production_input(
            "register payroll revenue",
            50,
            ProductionCommand::RegisterRecipe {
                source: "payroll_revenue".into(),
                output: CREDITS,
                output_capacity: q(20_000),
                labor_capacity: q(20_000),
                inputs: vec![],
                authority: ProductionAuthority::Fde,
            },
        ))
        .expect("register the revenue recipe")
        .outcome
    {
        ProductionOutcome::Registered(id) => id,
        other => panic!("expected registration, got {other:?}"),
    };
    let produced = world
        .apply_production(production_input(
            "produce payroll revenue",
            50,
            ProductionCommand::Produce {
                by: owner(SUPPLIER),
                plan: fde_core::economy::ProductionPlan {
                    account: PAYROLL,
                    recipe,
                    quantity: q(12_000),
                    labor: q(12_000),
                    access_granted: true,
                    maintenance_current: true,
                },
                evidence: ProductionEvidence {
                    access: ProductionAvailability::Granted,
                    maintenance: ProductionAvailability::Granted,
                    expires_at: Tick::new(100),
                },
            },
        ))
        .expect("authorized production completes");
    assert_eq!(produced.outcome, ProductionOutcome::Completed);
    assert_eq!(
        balance(&world, PAYROLL, CREDITS).available,
        payroll_credits_before.checked_add(q(12_000)).unwrap(),
        "the produced credits are real available funds, not a promise"
    );
    let source_row = world
        .economy()
        .ledger
        .iter()
        .find(|entry| {
            entry.operation == "production"
                && entry.cause == "payroll_revenue"
                && entry.to == Some(PAYROLL)
        })
        .expect("production writes a real Source row");
    assert_eq!(source_row.movement, LedgerMovement::Source);
    assert_eq!(source_row.quantity, q(12_000));
    assert_eq!(
        world.production_receipts().len(),
        production_receipts_before + 2
    );
    assert_conserved(&world, CREDITS);

    // With the arrears now genuinely affordable, the next period settles and the
    // recorded debt is cleared exactly as existing policy specifies.
    at(&mut world, 60);
    let recovered = world
        .apply_contract(contract(
            "durable funded catch-up",
            60,
            ContractCommand::SettleLocalPeriod { contract: durable },
        ))
        .expect("the funded catch-up settles");
    assert!(
        !recovered.ledger_ids.is_empty(),
        "settlement moves real money"
    );
    let durable_state = &world.economy().contracts[&durable];
    assert_eq!(durable_state.arrears, 0, "the recorded debt is cleared");
    assert_eq!(durable_state.last_paid_period, Some(6));
    assert!(durable_state.active && !durable_state.failed);
    // Exact post-recovery accounting, not a loose bound. Six periods have been
    // paid by now (2 before the shortfall, 4 in the catch-up at tick 60), so the
    // worker holds exactly 6 x 3.000 = 18.000; the payroll keeps its freshly
    // reserved next-period hold of 3.000 and the remainder of the produced
    // revenue as 1.000 available; the period cursor has advanced to 7.
    assert_eq!(
        durable_state.last_paid_period,
        Some(6),
        "periods 1..=6 are the six settled periods"
    );
    assert_eq!(durable_state.next_period, 7);
    assert_eq!(
        balance(&world, HAULER_ACCOUNT, CREDITS).available,
        q(18_000),
        "six settled periods of 3.000, counted exactly"
    );
    assert_eq!(
        balance(&world, PAYROLL, CREDITS),
        Balance {
            available: q(1_000),
            reserved: q(3_000),
            ..Balance::default()
        },
        "the next-period hold is re-reserved and 1.000 produced revenue remains"
    );
    roundtrip(&world);

    // Atomic rejections after recovery: same-period repeat, already failed line,
    // unknown contract. Each must leave the World byte-equal.
    assert_eq!(
        reject_contract(
            &mut world,
            contract(
                "durable repeat",
                60,
                ContractCommand::SettleLocalPeriod { contract: durable }
            )
        ),
        WorldError::Economy(EconomyError::InvalidState),
        "the arrears receipt already consumed this period"
    );
    assert_eq!(
        reject_contract(
            &mut world,
            contract(
                "thin again",
                60,
                ContractCommand::SettleLocalPeriod { contract: thin }
            )
        ),
        WorldError::Economy(EconomyError::InvalidState)
    );
    assert_eq!(
        reject_contract(
            &mut world,
            contract(
                "unknown contract",
                60,
                ContractCommand::SettleLocalPeriod {
                    contract: ContractId(99)
                }
            )
        ),
        WorldError::InvalidReference
    );

    // Real cleanup of the disrupted shipment restores the origin stock.
    at(&mut world, 60);
    let cancelled = world
        .apply_logistics(logistics(
            "abandon the toll haul",
            60,
            LogisticsCommand::Cancel {
                by: owner(SUPPLIER),
                shipment,
                cause: "cargo held too long".into(),
            },
        ))
        .expect("cancel the stranded shipment");
    assert_eq!(cancelled.shipment_events.len(), 1);
    assert_eq!(balance(&world, SUPPLY, FUEL).available, q(120_000));
    assert_eq!(balance(&world, SUPPLY, FUEL).in_transit, Quantity::ZERO);
    assert_eq!(balance(&world, DEPOT, FUEL).available, q(20_000));

    assert_eq!(
        buckets(&world, FUEL),
        140_000,
        "no fuel was created or destroyed"
    );
    assert_eq!(buckets(&world, CREDITS), 145_000);
    assert_eq!(
        ledger_quantity(&world, CREDITS, LedgerMovement::Source),
        145_000,
        "133.000 seeded plus 12.000 genuinely produced payroll revenue"
    );
    assert_eq!(
        ledger_quantity(&world, CREDITS, LedgerMovement::Sink),
        0,
        "no wage is satisfied by destroying money"
    );
    assert_conserved(&world, FUEL);
    assert_conserved(&world, CREDITS);
    roundtrip(&world);
    world.validate().expect("final world is valid");
}

/// Reseal the logistics phase marker at `at` from the receipt the journal now
/// holds, so a forged receipt stays consistent with its own phase witness.
///
/// `phase_marker` in `world/logistics.rs` serializes exactly the tuple
/// `(sequence, tick, ownership_sequence, ledger_before, rules_revision)` after
/// the literal prefix, i.e. a five-element JSON array. This helper reproduces
/// that canonical encoding from the receipt as stored, never from an invented
/// shape.
fn reseal_logistics_marker(snapshot: &mut Value, at: usize) {
    const PREFIX: &str = "world_logistics_phase:";
    let marker = snapshot["institutions"]["history"][at]
        .as_str()
        .expect("logistics receipt marker")
        .to_owned();
    assert!(
        marker.starts_with(PREFIX),
        "index {at} is a logistics phase marker: {marker}"
    );
    let receipt = snapshot["logistics"]["receipts"]
        .as_array()
        .expect("logistics receipts")
        .iter()
        .find(|receipt| receipt["phase_history_index"].as_u64() == Some(at as u64))
        .expect("a receipt owns this marker")
        .clone();
    let body = json!([
        receipt["sequence"],
        receipt["tick"],
        receipt["ownership_sequence"],
        receipt["ledger_before"],
        receipt["rules_revision"],
    ]);
    let text = serde_json::to_string(&body).expect("marker body");
    snapshot["institutions"]["history"][at] = json!(format!("{PREFIX}{text}"));
}

/// Reseal the *contract* phase marker at `at` from the receipt the contract
/// journal now holds. `contract_phase_marker` serializes a named struct, so the
/// canonical body is an object with those exact fields in declaration order.
fn reseal_contract_marker(snapshot: &mut Value, at: usize) {
    const PREFIX: &str = "world_contract_phase:";
    let marker = snapshot["institutions"]["history"][at]
        .as_str()
        .expect("contract receipt marker")
        .to_owned();
    assert!(
        marker.starts_with(PREFIX),
        "index {at} is a contract phase marker: {marker}"
    );
    let receipt = snapshot["contract_journal"]["receipts"]
        .as_array()
        .expect("contract receipts")
        .iter()
        .find(|receipt| receipt["phase_history_index"].as_u64() == Some(at as u64))
        .expect("a receipt owns this marker")
        .clone();
    // Built by hand in *declaration* order: `serde_json::json!` sorts object
    // keys, while the production witness serializes the struct directly, so an
    // object literal would not reproduce the canonical bytes.
    let field = |name: &str| serde_json::to_string(&receipt[name]).expect("field json");
    let text = format!(
        "{{\"sequence\":{},\"tick\":{},\"ownership_sequence\":{},\"ledger_before\":{},\"rules_revision\":{},\"contract\":{},\"shipment\":{},\"ledger_ids\":{},\"shipment_events\":{},\"contract_event_start\":{},\"contract_event_count\":{},\"reservation_ids\":{}}}",
        field("sequence"),
        field("tick"),
        field("ownership_sequence"),
        field("ledger_before"),
        field("rules_revision"),
        field("contract"),
        field("shipment"),
        field("ledger_ids"),
        field("shipment_events"),
        field("contract_event_start"),
        field("contract_event_count"),
        field("reservation_ids"),
    );
    snapshot["institutions"]["history"][at] = json!(format!("{PREFIX}{text}"));
}

/// JSON pointer paths at which two snapshots differ, in sorted order.
///
/// Used to prove a forgery is *minimal*: if only one leaf differs, no unrelated
/// structural field can explain a rejection.
fn collect_leaf_differences(left: &Value, right: &Value) -> Vec<String> {
    fn walk(left: &Value, right: &Value, path: &str, out: &mut Vec<String>) {
        match (left, right) {
            (Value::Object(a), Value::Object(b)) => {
                let keys: std::collections::BTreeSet<&String> = a.keys().chain(b.keys()).collect();
                for key in keys {
                    let child = format!("{path}/{}", key.replace('~', "~0").replace('/', "~1"));
                    match (a.get(key), b.get(key)) {
                        (Some(x), Some(y)) => walk(x, y, &child, out),
                        _ => out.push(child),
                    }
                }
            }
            (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
                for (index, (x, y)) in a.iter().zip(b.iter()).enumerate() {
                    walk(x, y, &format!("{path}/{index}"), out);
                }
            }
            (x, y) if x != y => out.push(path.to_owned()),
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(left, right, "", &mut out);
    out
}

/// Compares the marker this file would write against the honest one, proving the
/// canonical encoding above is the real one and not an invented format.
fn honest_marker_roundtrips(world: &World) {
    let honest = serde_json::to_value(world).expect("snapshot");
    for receipt in world.logistics_receipts() {
        let at = receipt.phase_history_index;
        let mut copy = honest.clone();
        reseal_logistics_marker(&mut copy, at);
        assert_eq!(
            copy["institutions"]["history"][at], honest["institutions"]["history"][at],
            "the logistics reseal helper reproduces the canonical marker encoding"
        );
    }
    for receipt in world.contract_receipts() {
        let at = receipt.phase_history_index;
        let mut copy = honest.clone();
        reseal_contract_marker(&mut copy, at);
        assert_eq!(
            copy["institutions"]["history"][at], honest["institutions"]["history"][at],
            "the contract reseal helper reproduces the canonical marker encoding"
        );
    }
}

#[test]
fn forged_receipts_and_witnesses_are_rejected_with_stated_causality_scope() {
    // Scope contract for this test, stated up front because it is easy to
    // overclaim: four attack variants are asserted here, and only two of them
    // isolate a single guard.
    //
    //   1a. rewritten loss `cause`        -> semantic consistency only, via TWO
    //       derived cause checks: the ledger-row `Spec::matches` cause comparison
    //       (a) and the stored `ShipmentEvent::cause` comparison (b). Window,
    //       tick, sequence and marker all stay honest, so this is not a
    //       single-guard isolation.
    //   1b. borrowed foreign loss row     -> COMBINED structural + semantic.
    //       Independent non-semantic guards reject it: the tick mismatch
    //       (`logistics.rs:905`) and the broken contiguous window
    //       (`logistics.rs:907-912`). It is kept as an attack assertion, not as
    //       evidence that a movement semantic alone fired.
    //   2.  shipment retargeted in Economy -> World replay only (Economy accepts).
    //   3.  duplicate pool registration    -> `capacity_replay.rs:45` only,
    //       proven by a contrast journal that differs only in the declared pool.
    //
    // Gap, deliberately not filled: a *coherent* borrowed window (a real row of
    // the right shape at the right tick, contiguous with the receipt's own
    // boundary) cannot be built without fabricating ledger history, which this
    // characterization task does not do. A test that constructed one would be
    // asserting against invented history rather than against a genuine save.
    let Fixture { mut world, .. } = fixture();
    // A real declaration at the opening tick, so the capacity forgery below runs
    // against a genuinely receipted pool.
    world
        .register_capacity_pool(pool_registration())
        .expect("declare the corridor pool");
    let created = world
        .apply_contract(remote_contract())
        .expect("create remote supply")
        .contract
        .expect("remote contract id");

    at(&mut world, 10);
    let dispatched = world
        .apply_contract(contract(
            "period one",
            10,
            ContractCommand::DispatchPeriod {
                contract: created,
                evidence: pattern(direct()),
            },
        ))
        .expect("dispatch period one");
    assert!(dispatched.shipment.is_some(), "a real shipment");

    // A *second, unrelated* plain shipment really perishes two ticks later, so
    // the honest snapshot below genuinely contains a real `loss` Sink row that
    // the forgery can borrow. Nothing about it is invented.
    at(&mut world, 11);
    let doomed = world
        .apply_logistics(dispatch_unclaimed("doomed cargo", 11))
        .expect("dispatch the doomed cargo");
    at(&mut world, 12);
    let lost = world
        .apply_logistics(logistics(
            "doomed loss",
            12,
            LogisticsCommand::Lose {
                shipment: doomed.shipment,
                cause: "unrelated wreck".into(),
            },
        ))
        .expect("the unrelated cargo really is lost");
    let loss_row = lost.ledger_ids[0];
    assert!(
        world
            .economy()
            .ledger
            .iter()
            .any(|entry| entry.id == loss_row
                && entry.operation == "loss"
                && entry.movement == LedgerMovement::Sink),
        "the borrowed row is a genuine loss Sink row of this snapshot"
    );

    // A genuine control snapshot loads first, so every rejection below is
    // attributable to a forgery and not to the fixture.
    let honest = serde_json::to_value(&world).expect("snapshot");
    assert_eq!(
        serde_json::from_value::<World>(honest.clone()).expect("control loads"),
        world
    );
    assert!(
        serde_json::from_value::<Economy>(honest["economy"].clone()).is_ok(),
        "control: the embedded Economy is valid before any forgery"
    );
    honest_marker_roundtrips(&world);

    // ---- Forgery 1a: semantic-consistency isolation, no structural violation ----
    //
    // A receipt can only be refused by semantic re-derivation if its claimed
    // ledger window, tick, sequence and phase witness are all genuinely
    // consistent. `logistics.rs:907-912` independently requires the claimed ids
    // to equal the contiguous range `(ledger_before, last_claimed]`, and `:905`
    // requires `spec.matches(entry, r.tick)`. So instead of borrowing a foreign
    // row (which breaks both), this forgery rewrites *only* the recorded `cause`
    // of a real loss event.
    //
    // Scope note — this variant isolates *semantic consistency as a whole*, not a
    // single guard. Two independent derived checks consult the cause:
    //
    //   (a) the ledger-row check: `Spec::matches` compares `entry.cause` against
    //       the cause the receipt's command implies, so the `loss` row no longer
    //       matches its receipt; and
    //   (b) the shipment-event check: the replayed outcome's cause must equal the
    //       stored `ShipmentEvent::cause`.
    //
    // Both are cause-derived, and both are consistent with "the forged cause is
    // not the recorded cause" rather than with any single-field or single-guard
    // claim. The assertions below therefore prove *semantic* rejection, and
    // cannot attribute the refusal to one of (a)/(b) rather than the other.
    //
    // `cause` is deliberately absent from `phase_marker` (which witnesses only
    // sequence/tick/ownership/ledger_before/rules_revision) and from
    // `LogisticsReceipt::shipment_events`, which stores event ids rather than
    // contents. Nothing *structural* therefore disagrees: the snapshot still
    // decodes and Economy still loads, and the minimal-difference assertion below
    // pins that down to the single `cause` leaf. What remains is semantic
    // re-derivation of cause consistency, which both derived checks in (a)/(b)
    // above participate in.
    let lost_index = world
        .logistics_receipts()
        .iter()
        .position(|receipt| {
            receipt.shipment == doomed.shipment
                && receipt.input.command
                    == LogisticsCommand::Lose {
                        shipment: doomed.shipment,
                        cause: "unrelated wreck".into(),
                    }
        })
        .expect("the doomed loss receipt is in the journal");
    let loss_receipt = world.logistics_receipts()[lost_index].clone();
    assert_eq!(
        loss_receipt.ledger_ids,
        vec![loss_row],
        "the honest loss receipt claims exactly its own real Sink row"
    );
    assert_eq!(
        loss_receipt.tick,
        world
            .economy()
            .ledger
            .iter()
            .find(|entry| entry.id == loss_row)
            .expect("loss row")
            .tick,
        "the honest receipt tick equals its ledger row tick"
    );

    let mut forged = honest.clone();
    let rewritten = "rewritten cause";
    forged["logistics"]["receipts"][lost_index]["input"]["command"]["cause"] = json!(rewritten);
    // The marker genuinely does not cover `cause`; resealing is a no-op there,
    // which we assert rather than assume.
    let before_reseal = forged["institutions"]["history"][loss_receipt.phase_history_index].clone();
    reseal_logistics_marker(&mut forged, loss_receipt.phase_history_index);
    assert_eq!(
        forged["institutions"]["history"][loss_receipt.phase_history_index], before_reseal,
        "cause is outside the phase witness, so resealing changes nothing"
    );
    assert_ne!(forged, honest, "forgery 1a changed the snapshot");
    assert!(
        serde_json::from_value::<Economy>(forged["economy"].clone()).is_ok(),
        "forgery 1a keeps the embedded Economy valid"
    );
    // Structural witnesses still agree, so a refusal cannot be blamed on them.
    assert_eq!(
        forged["logistics"]["receipts"][lost_index]["ledger_ids"],
        honest["logistics"]["receipts"][lost_index]["ledger_ids"],
        "forgery 1a leaves the claimed ledger window untouched"
    );
    assert_eq!(
        forged["logistics"]["receipts"][lost_index]["shipment_events"],
        honest["logistics"]["receipts"][lost_index]["shipment_events"],
        "forgery 1a leaves the witnessed event ids untouched"
    );
    // Prove the forged snapshot differs from the honest one in exactly one
    // place — that `cause` leaf — so no structural field can be the culprit.
    let differences = collect_leaf_differences(&honest, &forged);
    assert_eq!(
        differences,
        vec![format!(
            "/logistics/receipts/{lost_index}/input/command/cause"
        )],
        "forgery 1a must change only the loss cause leaf"
    );
    let error = serde_json::from_value::<World>(forged).expect_err("rewritten loss cause");
    assert!(
        error.to_string().contains("InvalidReceipt"),
        "a rewritten loss cause must be caught by semantic re-derivation: {error}"
    );

    // ---- Forgery 1b: combined structural + semantic borrowed row ----
    //
    // This is the attack the coordinator asked to keep, but its scope is
    // *combined*, not narrow-semantic: handing the plain dispatch receipt the
    // real foreign loss row violates at least three independent guards, and the
    // test only asserts that replay refuses it. It does NOT prove that the
    // movement semantic alone is what rejected it.
    //
    //  1. `logistics.rs:905` — `spec.matches(entry, r.tick)`: the loss row's tick
    //     is 12 while the dispatch receipt's tick is 11, so the tick disagrees.
    //  2. `logistics.rs:907-912` — the claimed id skips the receipt's own real
    //     dispatch row inside `(ledger_before, last_claimed]`, so the contiguous
    //     window equality fails.
    //  3. the movement/operation differ (`dispatch` vs `loss`) regardless.
    //
    // Reproducing a *coherent* window here would require inventing ledger history
    // (a genuine dispatch row at the loss tick, continuous within the window),
    // which this characterization task must not fabricate. The gap is therefore
    // reported rather than papered over.
    let doomed_dispatch = world
        .logistics_receipts()
        .iter()
        .find(|receipt| receipt.shipment == doomed.shipment)
        .expect("the doomed cargo has a dispatch receipt")
        .clone();
    assert_eq!(
        doomed_dispatch.ledger_ids.len(),
        1,
        "a plain dispatch writes exactly one ledger row"
    );
    let own_dispatch_row = doomed_dispatch.ledger_ids[0];
    assert_ne!(
        own_dispatch_row, loss_row,
        "the borrowed row is a different real row"
    );
    // Make the structural disagreement explicit instead of implied.
    assert!(
        loss_row.0 > doomed_dispatch.ledger_before,
        "the foreign row does fall after the receipt's ledger_before"
    );
    assert_ne!(
        loss_row, own_dispatch_row,
        "…but it is not the receipt's own row, so the contiguous window is broken"
    );
    let dispatch_row_tick = world
        .economy()
        .ledger
        .iter()
        .find(|entry| entry.id == own_dispatch_row)
        .expect("own dispatch row")
        .tick;
    let loss_row_tick = world
        .economy()
        .ledger
        .iter()
        .find(|entry| entry.id == loss_row)
        .expect("loss row")
        .tick;
    assert_ne!(
        dispatch_row_tick, loss_row_tick,
        "…and the borrowed row's tick disagrees with the receipt tick"
    );

    let doomed_index = doomed_dispatch.phase_history_index;
    let mut forged = honest.clone();
    let index = honest["logistics"]["receipts"]
        .as_array()
        .expect("logistics receipts")
        .iter()
        .position(|receipt| receipt["phase_history_index"].as_u64() == Some(doomed_index as u64))
        .expect("the doomed dispatch receipt is in the journal");
    forged["logistics"]["receipts"][index]["ledger_ids"] = json!([loss_row.0]);
    reseal_logistics_marker(&mut forged, doomed_index);
    assert_ne!(forged, honest, "forgery 1b changed the snapshot");
    assert_eq!(
        forged["logistics"]["receipts"][index]["ledger_ids"]
            .as_array()
            .map(Vec::len),
        Some(1),
        "row *count* is preserved, but the window contents are not"
    );
    assert!(
        serde_json::from_value::<Economy>(forged["economy"].clone()).is_ok(),
        "forgery 1b keeps the embedded Economy valid"
    );
    let error = serde_json::from_value::<World>(forged).expect_err("borrowed loss row");
    assert!(
        error.to_string().contains("InvalidReceipt"),
        "a borrowed foreign row is refused by replay (structural and semantic guards): {error}"
    );

    // Forgery 2: retarget an *unbound* shipment to an account on another site,
    // leaving its dispatch receipt untouched. Economy accepts it on its own, so
    // only the World's receipt replay can notice the route no longer reaches it.
    at(&mut world, 13);
    let plain = world
        .apply_logistics(dispatch_unclaimed("plain cargo", 13))
        .expect("plain shipment for the retarget forgery");
    let plain_shipment = plain.shipment;
    let honest_plain = serde_json::to_value(&world).expect("snapshot with plain cargo");
    assert_eq!(
        serde_json::from_value::<World>(honest_plain.clone()).expect("plain control loads"),
        world
    );
    let mut forged = honest_plain.clone();
    forged["economy"]["shipments"][plain_shipment.0.to_string()]["to"] = json!(FORWARD_DEPOT.0);
    assert_ne!(forged, honest_plain, "forgery 2 changed the snapshot");
    assert!(
        serde_json::from_value::<Economy>(forged["economy"].clone()).is_ok(),
        "control: Economy alone accepts the retarget, so the refusal must be replay"
    );
    let error = serde_json::from_value::<World>(forged).expect_err("retargeted shipment");
    assert!(
        error.to_string().contains("InvalidReceipt"),
        "the refusal must come from receipt replay: {error}"
    );

    // ---- Forgery 3: duplicate pool registration ----
    //
    // The earlier version appended a copy of receipt 0 keeping `sequence: 1` and
    // the old phase index. `capacity_replay.rs:23` (`sequence == Some(index + 1)`)
    // and `:41` (phase index strictly increasing) reject that before the
    // duplicate-pool guard is consulted, so it proved nothing about duplicates.
    //
    // Corrected method: use the *real API* to build a fourth registration, so
    // sequence, phase index, tick, ownership, ledger boundary and the canonical
    // `world_capacity_phase:` marker are all genuine. That real journal (pools
    // 1,2,3,4) is the positive control. The forgery then takes the identical
    // receipt and retargets only `input.pool` to the already registered pool 1,
    // resealing the marker so every structural witness still agrees. The final
    // pool map is still exactly explained by the receipts, so closure cannot be
    // the reason; only `capacity_replay.rs:45`
    // (`!self.pools.contains_key(&input.pool)`) can fire.
    let mut three = world.clone();
    assert_eq!(
        three.capacity_receipts().len(),
        1,
        "the fixture already receipted pool 1"
    );
    for (id, pool, capacity) in [
        ("second corridor", 2u64, 2_000i64),
        ("third corridor", 3, 3_000),
    ] {
        three
            .register_capacity_pool(CapacityPoolInput {
                input_id: id.into(),
                observed_at: three.tick(),
                source: "host".into(),
                proof: format!("declared {id} bottleneck"),
                pool: CapacityPoolId(pool),
                capacity: q(capacity),
                unit_profile: "load".into(),
            })
            .expect("declare a distinct real pool");
    }
    assert_eq!(three.capacity_receipts().len(), 3);
    let three_pools = serde_json::to_value(&three).expect("snapshot with three pools");
    assert_eq!(
        serde_json::from_value::<World>(three_pools.clone()).expect("three-pool control loads"),
        three,
        "positive control: three distinct real registrations form a loadable journal"
    );

    // A real fourth registration through the audited surface: the canonical
    // template for both the forgery and the isolation control.
    let mut four = three.clone();
    four.register_capacity_pool(CapacityPoolInput {
        input_id: "fourth corridor".into(),
        observed_at: four.tick(),
        source: "host".into(),
        proof: "declared fourth bottleneck".into(),
        pool: CapacityPoolId(4),
        capacity: q(4_000),
        unit_profile: "load".into(),
    })
    .expect("declare a fourth distinct real pool");
    assert_eq!(four.capacity_receipts().len(), 4);
    assert_eq!(
        serde_json::from_value::<World>(serde_json::to_value(&four).expect("snapshot"))
            .expect("four-pool control loads"),
        four,
        "positive control: four distinct real registrations form a loadable journal"
    );

    let real_receipt: CapacityReceipt = four.capacity_receipts()[3].clone();
    assert_eq!(real_receipt.sequence, 4);
    assert_eq!(real_receipt.input.pool, CapacityPoolId(4));
    let at_index = real_receipt.phase_history_index;
    assert_eq!(
        four.institutions().history[at_index],
        format!(
            "world_capacity_phase:{}",
            serde_json::to_string(&real_receipt).expect("canonical body")
        ),
        "the real fourth marker is exactly the canonical encoding of its receipt"
    );
    // The real fourth receipt appends to the three-pool snapshot, so its phase
    // index is exactly the next history slot and its ledger boundary is unmoved.
    assert_eq!(at_index, three.institutions().history.len());
    assert_eq!(
        real_receipt.ledger_before,
        three
            .economy()
            .ledger
            .iter()
            .map(|e| e.id.0)
            .max()
            .unwrap_or(0),
        "registration records the existing ledger tail and writes no row"
    );
    assert_eq!(
        real_receipt.ledger_before,
        four.economy()
            .ledger
            .iter()
            .map(|e| e.id.0)
            .max()
            .unwrap_or(0),
        "…and the tail is unchanged by registering"
    );

    // Forge: append the identical receipt, retargeted to the registered pool 1.
    let mut reused = real_receipt.clone();
    reused.input.pool = CapacityPoolId(1);
    reused.input.input_id = "fourth registration reusing pool one".into();
    let mut forged = three_pools.clone();
    forged["capacity_journal"]["receipts"]
        .as_array_mut()
        .expect("capacity receipts")
        .push(serde_json::to_value(&reused).expect("receipt encodes"));
    forged["institutions"]["history"]
        .as_array_mut()
        .expect("history")
        .push(json!(format!(
            "world_capacity_phase:{}",
            serde_json::to_string(&reused).expect("marker body")
        )));
    assert_ne!(forged, three_pools, "forgery 3 changed the snapshot");
    assert_eq!(
        forged["capacity_journal"]["receipts"]
            .as_array()
            .map(Vec::len),
        Some(4),
        "the forged journal has a well-formed fourth entry"
    );
    assert_eq!(
        forged["capacity_journal"]["receipts"][3]["sequence"],
        json!(4),
        "the forged sequence is the canonical next sequence"
    );
    assert_eq!(
        forged["capacity_journal"]["receipts"][3]["phase_history_index"],
        json!(at_index),
        "the forged phase index is the canonical next slot"
    );
    assert_eq!(
        forged["economy"]["capacity_pools"]
            .as_object()
            .map(|pools| pools.len()),
        Some(3),
        "the forged pool map is still exactly the pools its receipts name"
    );
    assert!(
        serde_json::from_value::<Economy>(forged["economy"].clone()).is_ok(),
        "forgery 3 keeps the embedded Economy valid (pools are not stock)"
    );
    let error = serde_json::from_value::<World>(forged.clone()).expect_err("duplicate pool");
    assert!(
        error.to_string().contains("InvalidReceipt"),
        "the refusal must come from phase replay: {error}"
    );

    // Isolation proof by contrast. The forged journal above closes over its own
    // pool map ({1,2,3} named by receipts {1,2,3,1}), so map closure cannot be
    // what rejected it. The genuine four-pool journal is the mirror image: the
    // *same* receipt shape and the *same* everything else, differing only in that
    // it declares the fresh pool 4 (and therefore has pool 4 in the map). It
    // loads. So the receipt shape, sequence, phase slot, tick, ownership, ledger
    // boundary and marker encoding are all acceptable, and reusing an existing
    // pool id is the sole distinguishing reason for the refusal.
    let four_pools = serde_json::to_value(&four).expect("snapshot with four pools");
    let reloaded = serde_json::from_value::<World>(four_pools.clone())
        .unwrap_or_else(|error| panic!("the genuine fourth registration must load: {error}"));
    assert_eq!(reloaded, four);
    assert_eq!(reloaded.capacity_receipts().len(), 4);
    assert!(
        reloaded
            .economy()
            .capacity_pools
            .contains_key(&CapacityPoolId(4)),
        "the genuine journal registers the fourth pool"
    );
    // The only differences between the rejected and accepted fourth receipts are
    // the declared pool id and the input id; every structural field is equal.
    for field in [
        "sequence",
        "tick",
        "ownership_sequence",
        "ledger_before",
        "rules_revision",
        "phase_history_index",
    ] {
        assert_eq!(
            forged["capacity_journal"]["receipts"][3][field],
            four_pools["capacity_journal"]["receipts"][3][field],
            "{field} is identical, so it cannot be the distinguishing guard"
        );
    }
    assert_eq!(
        forged["capacity_journal"]["receipts"][3]["input"]["pool"],
        json!(1)
    );
    assert_eq!(
        four_pools["capacity_journal"]["receipts"][3]["input"]["pool"],
        json!(4)
    );
    // Both journals close over their own maps; only the reused id differs.
    for (snapshot, pools) in [(&forged, 3usize), (&four_pools, 4usize)] {
        let named: std::collections::BTreeSet<u64> = snapshot["capacity_journal"]["receipts"]
            .as_array()
            .expect("receipts")
            .iter()
            .map(|receipt| receipt["input"]["pool"].as_u64().expect("pool id"))
            .collect();
        let mapped: std::collections::BTreeSet<u64> = snapshot["economy"]["capacity_pools"]
            .as_object()
            .expect("pools")
            .keys()
            .map(|key| key.parse().expect("pool key"))
            .collect();
        assert_eq!(named, mapped, "each journal closes over its own pool map");
        assert_eq!(mapped.len(), pools);
    }

    // Positive control: a coherent, harmless extra opening grant of *unused*
    // supplier credits still loads, so the three rejections above are not the
    // fixture being unloadable in general.
    let mut harmless = honest.clone();
    let extra = q(5_000);
    let supply_credits = balance(&world, SUPPLY, CREDITS).available;
    forged_balance(
        &mut harmless,
        SUPPLY,
        CREDITS,
        supply_credits.checked_add(extra).unwrap(),
    );
    forged_source_row(
        &mut harmless,
        CREDITS,
        extra,
        SUPPLY,
        "extra opening grant",
        honest["tick"].as_u64().expect("snapshot tick"),
    );
    forged_org_total(&mut harmless, SUPPLIER, CREDITS, extra);
    assert!(
        serde_json::from_value::<World>(harmless.clone()).is_ok(),
        "a coherent extra grant still loads: {:?}",
        serde_json::from_value::<World>(harmless).unwrap_err()
    );
}

/// Set one account/resource `available` bucket in a JSON snapshot.
fn forged_balance(
    snapshot: &mut Value,
    account: AccountId,
    resource: ResourceId,
    amount: Quantity,
) {
    snapshot["economy"]["accounts"][account.0.to_string()]["balances"][resource.0.to_string()]["available"] =
        json!(amount.scaled());
}

/// Append a real-shaped `initialization` Source row so a forged balance conserves.
fn forged_source_row(
    snapshot: &mut Value,
    resource: ResourceId,
    amount: Quantity,
    account: AccountId,
    cause: &str,
    tick: u64,
) {
    let next = snapshot["economy"]["ledger"]
        .as_array()
        .expect("ledger")
        .iter()
        .map(|entry| entry["id"].as_u64().expect("ledger id"))
        .max()
        .expect("nonempty ledger")
        + 1;
    snapshot["economy"]["ledger"]
        .as_array_mut()
        .expect("ledger")
        .push(json!({
            "id": next,
            "tick": tick,
            "resource": resource.0,
            "quantity": amount.scaled(),
            "from": Value::Null,
            "to": account.0,
            "cause": cause,
            "operation": "initialization",
            "movement": "source",
        }));
    snapshot["economy"]["next_ledger"] = json!(next + 1);
}

/// Add `extra` to an organization's derived resource total cache.
fn forged_org_total(
    snapshot: &mut Value,
    organization: OrganizationId,
    resource: ResourceId,
    extra: Quantity,
) {
    let resources =
        snapshot["institutions"]["organizations"][organization.0.to_string()]["resources"]
            .as_array_mut()
            .expect("organization resources");
    if let Some(entry) = resources
        .iter_mut()
        .find(|entry| entry[0] == json!(resource.0))
    {
        let current = entry[1].as_i64().expect("scaled quantity");
        entry[1] = json!(current + extra.scaled());
    } else {
        resources.push(json!([resource.0, extra.scaled()]));
        resources.sort_by_key(|entry| entry[0].as_u64());
    }
}

/// Only accounts at one site can pay each other. A remote contract's money
/// is the customer's payment account at the provider's site, so the money
/// a side owes for falling short is owed to or from that account and can be
/// paid there.
#[test]
fn a_remote_contract_owes_its_penalty_where_its_money_is_and_it_can_be_paid() {
    use fde_core::economy::{LateTerms, Penalties, PenaltyDue};
    use fde_core::world::{ObligationCommand, ObligationInput, ObligationStatus};
    let Fixture { mut world, .. } = fixture();
    let mut input = remote_contract();
    let ContractCommand::CreateRemote { late, .. } = &mut input.command else {
        unreachable!()
    };
    *late = Some(LateTerms {
        due_after_ticks: 0,
        rate_ppm: 0,
        interest_period_ticks: 0,
        grace_ticks: 0,
        late_fee: Quantity::ZERO,
        compound: false,
        missed_limit: 0,
        penalties: Some(Penalties {
            shortage: Quantity::ZERO,
            deferral: Quantity::ZERO,
            lost_shipment: q(4_000),
            failure: Quantity::ZERO,
            due: PenaltyDue::AtFault,
        }),
    });
    let created = world
        .apply_contract(input)
        .expect("create remote supply")
        .contract
        .expect("remote contract id");
    at(&mut world, 10);
    let shipment = world
        .apply_contract(contract(
            "period one",
            10,
            ContractCommand::DispatchPeriod {
                contract: created,
                evidence: pattern(direct()),
            },
        ))
        .expect("dispatch period one")
        .shipment
        .expect("a real shipment");
    at(&mut world, 11);
    world
        .apply_contract(contract(
            "lose period one",
            11,
            ContractCommand::Lose {
                shipment,
                cause: "storm".into(),
            },
        ))
        .expect("record the loss");
    let [debt] = world.obligations() else {
        panic!("{:?}", world.obligations());
    };
    assert_eq!(debt.terms.cause, "contract_penalty");
    assert_eq!(
        (debt.terms.debtor, debt.terms.creditor, debt.terms.principal),
        (SUPPLY, ESCROW, q(4_000))
    );
    let (id, supplier, escrow) = (
        debt.id,
        balance(&world, SUPPLY, CREDITS).available,
        balance(&world, ESCROW, CREDITS).available,
    );
    world
        .apply_obligation(ObligationInput {
            input_id: "pay the penalty".into(),
            observed_at: Tick::new(11),
            source: "host".into(),
            proof: "seen".into(),
            command: ObligationCommand::Pay {
                by: owner(SUPPLIER),
                obligation: id,
                amount: q(4_000),
            },
        })
        .expect("the penalty is paid at the provider's site");
    assert_eq!(world.obligations()[0].status, ObligationStatus::Settled);
    assert_eq!(
        balance(&world, SUPPLY, CREDITS).available,
        supplier.checked_sub(q(4_000)).unwrap()
    );
    assert_eq!(
        balance(&world, ESCROW, CREDITS).available,
        escrow.checked_add(q(4_000)).unwrap()
    );
    world.validate().expect("final world is valid");
    roundtrip(&world);
}

/// Goods a provider still owes when a remote contract ends cannot be paid
/// from where they are: the customer is at the far site. The provider ships
/// them to an account of its own there and delivers the debt from that
/// account.
#[test]
fn goods_owed_on_a_remote_contract_are_delivered_from_the_providers_account_at_the_far_site() {
    use fde_core::world::{ObligationCommand, ObligationInput, ObligationStatus};
    let Fixture { mut world, .. } = fixture();
    let created = world
        .apply_contract(remote_contract())
        .expect("create remote supply")
        .contract
        .expect("remote contract id");
    at(&mut world, 10);
    let shipment = world
        .apply_contract(contract(
            "period one",
            10,
            ContractCommand::DispatchPeriod {
                contract: created,
                evidence: pattern(direct()),
            },
        ))
        .expect("dispatch period one")
        .shipment
        .expect("a real shipment");
    at(&mut world, 11);
    world
        .apply_contract(contract(
            "lose period one",
            11,
            ContractCommand::Lose {
                shipment,
                cause: "storm".into(),
            },
        ))
        .expect("record the loss");
    world
        .apply_contract(contract(
            "give up",
            11,
            ContractCommand::Fail {
                by: owner(SUPPLIER),
                contract: created,
                cause: "storm".into(),
            },
        ))
        .expect("the contract ends");
    let [debt] = world.obligations() else {
        panic!("{:?}", world.obligations());
    };
    assert_eq!(debt.terms.cause, "contract_arrears");
    assert_eq!(
        (
            debt.terms.debtor,
            debt.terms.creditor,
            debt.terms.resource,
            debt.terms.principal
        ),
        (SUPPLY, DEPOT, FUEL, q(30_000))
    );
    let id = debt.id;
    let pay = |by, command: fn(AccountOwner, ObligationId, Quantity) -> ObligationCommand, n| {
        ObligationInput {
            input_id: format!("settle {n}"),
            observed_at: Tick::new(16),
            source: "host".into(),
            proof: "seen".into(),
            command: command(by, id, q(30_000)),
        }
    };
    use fde_core::world::ObligationId;
    // The goods travel to the provider's own account at the far site.
    let sent = world
        .apply_logistics(dispatch("make good", 11, PAYROLL, 30_000, free()))
        .expect("ship what is owed")
        .shipment;
    at(&mut world, 16);
    // Not from where the provider is, and not before they arrive.
    assert!(
        world
            .clone()
            .apply_obligation(pay(
                owner(SUPPLIER),
                |by, obligation, amount| ObligationCommand::Pay {
                    by,
                    obligation,
                    amount
                },
                1
            ))
            .is_err()
    );
    let deliver = |by, obligation, amount| ObligationCommand::Deliver {
        by,
        from: PAYROLL,
        obligation,
        amount,
    };
    // Before the goods arrive there is nothing to deliver: the debt stands.
    let mut early = world.clone();
    let _ = early.apply_obligation(pay(owner(SUPPLIER), deliver, 2));
    assert_eq!(early.obligations()[0].status, ObligationStatus::Open);
    assert_eq!(
        early.obligations()[0].principal_outstanding,
        q(30_000),
        "nothing has arrived"
    );
    step(
        &mut world,
        "landed",
        16,
        LogisticsCommand::Arrive { shipment: sent },
    );
    // Only the debtor delivers, and only from an account of its own.
    assert!(
        world
            .clone()
            .apply_obligation(pay(owner(GUARD), deliver, 3))
            .is_err()
    );
    assert!(
        world
            .clone()
            .apply_obligation(pay(
                owner(SUPPLIER),
                |by, obligation, amount| ObligationCommand::Deliver {
                    by,
                    from: HAULER_ACCOUNT,
                    obligation,
                    amount
                },
                4
            ))
            .is_err()
    );
    let depot = balance(&world, DEPOT, FUEL).available;
    world
        .apply_obligation(pay(owner(SUPPLIER), deliver, 5))
        .expect("the goods are delivered");
    assert_eq!(world.obligations()[0].status, ObligationStatus::Settled);
    assert_eq!(
        balance(&world, DEPOT, FUEL).available,
        depot.checked_add(q(30_000)).unwrap()
    );
    assert_eq!(balance(&world, PAYROLL, FUEL).available, Quantity::ZERO);
    world.validate().expect("final world is valid");
    roundtrip(&world);
}
