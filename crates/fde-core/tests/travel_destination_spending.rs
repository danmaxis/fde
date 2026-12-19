//! Stage 2 travel slice 3: an explicit, validated post-travel wallet rebind and
//! the positive round trip it enables (packet §3.5, test spec 6). The home
//! wallet never moves; spending at the destination uses an actor-owned wallet
//! that already sits there, and every resource stays conserved.
use std::collections::BTreeMap;

use fde_core::{
    economy::{AccountId, AccountOwner, Economy, StockLocation},
    institutions::{GovernancePolicy, Institutions, Organization},
    justice::{Justice, LegalProfile},
    people::{
        ActionKind, ActionTemplate, ActionTemplateConfig, DecisionConfig, DecisionWeights,
        Individual, Need, NeedRelief, NeedValue, PaymentFlow, RejectionReason,
    },
    resources::{Catalogue, ResourceDefinition},
    world::{
        ActionBinding, ActorBinding, CargoLine, CurrentPosition, MovementAuthority,
        RelocationObservation, RouteAvailability, RouteObservation, TravelCargoRequest,
        TravelOutcome, World, WorldError,
    },
};
use fde_types::{LocationId, OrganizationId, PersonId, Quantity, ResourceId, Tick};

const ADA: PersonId = PersonId(1);
const BEA: PersonId = PersonId(2);
const ORG: OrganizationId = OrganizationId(3);
const CREDITS: ResourceId = ResourceId(1);
const FOOD: ResourceId = ResourceId(2);
const HOME: LocationId = LocationId(1);
const TOWN: LocationId = LocationId(2);
const FAR: LocationId = LocationId(3);
const WORK_HOME: u64 = 21;
const WORK_TOWN: u64 = 22;

fn q(units: i64) -> Quantity {
    Quantity::from_scaled(units * 1_000).unwrap()
}

struct Fixture {
    world: World,
    home: AccountId,
    purse: AccountId,
    local: AccountId,
    far: AccountId,
    bea_town: AccountId,
}

fn work(action_id: u64) -> ActionTemplate {
    ActionTemplate {
        action_id,
        kind: ActionKind::Work,
        relief: NeedRelief::one(Need::Wellbeing, 5),
        costs: vec![],
        payouts: vec![PaymentFlow {
            payer: ORG,
            resource: CREDITS,
            amount: q(12),
        }],
        duration: 1,
        economic_value: 0,
        affinity: 0,
        perceived_risk: 0,
        principle_penalty: 0,
        requires_freedom: true,
        required_capabilities: vec![],
        required_skill: None,
        belief_subject: None,
    }
}

fn route(id: &str, from: LocationId, to: LocationId) -> RouteObservation {
    RouteObservation {
        input_id: format!("route:{id}"),
        route_id: id.into(),
        from,
        to,
        path: vec![from, to],
        duration: 2,
        costs: vec![],
        fees: vec![],
        status: RouteAvailability::Open,
        schema_version: 1,
        observed_at: Tick::ZERO,
        expires_at: Tick::new(50),
        source: "test".into(),
        proof: format!("test:{id}"),
    }
}

fn fixture() -> Fixture {
    fixture_with(1)
}

fn fixture_with(home_work_duration: u32) -> Fixture {
    let mut catalogue = Catalogue::new(1);
    for (id, name) in [(CREDITS, "credits"), (FOOD, "food")] {
        let mut resource = ResourceDefinition::stock(id, name, name, name);
        resource.transferable = true;
        catalogue.insert(resource).unwrap();
    }
    let mut economy = Economy::new(catalogue);
    let at = |site: LocationId| Some(StockLocation(site.0));
    let home = economy
        .create_account(AccountOwner::Person(ADA), at(HOME))
        .unwrap();
    let purse = economy
        .create_account(AccountOwner::Person(ADA), at(HOME))
        .unwrap();
    let local = economy
        .create_account(AccountOwner::Person(ADA), at(TOWN))
        .unwrap();
    let far = economy
        .create_account(AccountOwner::Person(ADA), at(FAR))
        .unwrap();
    let bea_town = economy
        .create_account(AccountOwner::Person(BEA), at(TOWN))
        .unwrap();
    let payroll_home = economy
        .create_account(AccountOwner::Organization(ORG), at(HOME))
        .unwrap();
    let payroll_town = economy
        .create_account(AccountOwner::Organization(ORG), at(TOWN))
        .unwrap();
    for (account, resource, units) in [
        (home, CREDITS, 300),
        (purse, CREDITS, 200),
        (purse, FOOD, 40),
        (payroll_home, CREDITS, 1_000),
        (payroll_town, CREDITS, 1_000),
    ] {
        economy
            .initialize(account, resource, q(units), "initial")
            .unwrap();
    }
    let mut ada = Individual::new(ADA, "Ada");
    ada.needs
        .insert(Need::Wellbeing, NeedValue::new(20).unwrap());
    let people = BTreeMap::from([(ADA, ada), (BEA, Individual::new(BEA, "Bea"))]);
    let world = World::new(
        Tick::ZERO,
        people,
        economy,
        Institutions::new([Organization::new(
            ORG,
            "Cooperative",
            GovernancePolicy::Decentralized { local_limit: 10 },
        )
        .unwrap()])
        .unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![
                ActionTemplate {
                    duration: home_work_duration,
                    ..work(WORK_HOME)
                },
                work(WORK_TOWN),
            ],
        },
        DecisionConfig {
            version: 1,
            weights: DecisionWeights::default(),
        },
    )
    .unwrap();
    let mut world = world
        .with_initial_positions(
            [ADA, BEA]
                .into_iter()
                .map(|subject| RelocationObservation {
                    input_id: format!("spawn:{}", subject.0),
                    subject,
                    observed_at: Tick::ZERO,
                    position: CurrentPosition::KnownAt(if subject == ADA { HOME } else { TOWN }),
                    source: "test".into(),
                    proof: "test:spawn".into(),
                })
                .collect(),
        )
        .unwrap();
    for (person, account) in [(ADA, home), (BEA, bea_town)] {
        world
            .bind_actor(ActorBinding {
                person,
                account,
                capabilities: vec![],
                skills: BTreeMap::new(),
                location: None,
            })
            .unwrap();
    }
    for (action_id, payer) in [(WORK_HOME, payroll_home), (WORK_TOWN, payroll_town)] {
        world
            .bind_action(ActionBinding {
                actor: ADA,
                action_id,
                cost_destinations: vec![],
                provisions: vec![],
                payout_accounts: vec![payer],
            })
            .unwrap();
    }
    for (id, from, to) in [("road-ht", HOME, TOWN), ("road-th", TOWN, HOME)] {
        world.apply_route_observation(route(id, from, to)).unwrap();
    }
    Fixture {
        world,
        home,
        purse,
        local,
        far,
        bea_town,
    }
}

/// Per-resource totals over every account's four buckets.
fn totals(world: &World) -> BTreeMap<ResourceId, i64> {
    let mut totals = BTreeMap::new();
    for account in world.economy().accounts.values() {
        for (resource, balance) in &account.balances {
            let sum = [
                balance.available,
                balance.reserved,
                balance.in_transit,
                balance.inaccessible,
            ]
            .iter()
            .map(|quantity| quantity.scaled())
            .sum::<i64>();
            *totals.entry(*resource).or_default() += sum;
        }
    }
    totals
}

fn available(world: &World, account: AccountId, resource: ResourceId) -> Quantity {
    world.economy().account(account).unwrap().balances[&resource].available
}

fn bound_account(world: &World, actor: PersonId) -> AccountId {
    world.rules_history().last().unwrap().actors[&actor].account
}

fn travel(world: &mut World, route: &str, purse: AccountId, to: AccountId, units: i64) {
    world
        .start_travel_with_cargo(
            ADA,
            route,
            TravelCargoRequest {
                purse,
                destination_account: to,
                lines: vec![CargoLine {
                    resource: CREDITS,
                    quantity: q(units),
                }],
            },
        )
        .unwrap();
}

fn arrive(world: &mut World, at: u64) {
    world.set_tick(Tick::new(at)).unwrap();
    assert!(matches!(
        world.progress_travel(ADA).unwrap(),
        TravelOutcome::Arrived { .. }
    ));
}

/// The full round trip of test spec 6. Returns the final World.
fn round_trip() -> (World, Fixture) {
    let mut fixture = fixture();
    let opening = totals(&fixture.world);
    let world = &mut fixture.world;

    // A home settlement first, so the configuration is locked by a receipt:
    // the rebind must not depend on the bootstrap configuration window.
    world.start_action(ADA, WORK_HOME).unwrap();
    world.set_tick(Tick::new(1)).unwrap();
    travel(world, "road-ht", fixture.purse, fixture.local, 100);
    arrive(world, 3);
    assert_eq!(
        world.current_position(ADA),
        Some(CurrentPosition::KnownAt(TOWN))
    );

    // Without a rebind the home wallet keeps every bound action unavailable.
    let before = world.evaluate_bound_actions(ADA).unwrap();
    assert!(before.selected.is_none());
    assert!(
        before
            .rejected
            .iter()
            .all(|rejected| rejected.reason == RejectionReason::KnownUnavailable)
    );

    let revision = world.rules_history().last().unwrap().revision;
    let rebound = world.rebind_actor_account(ADA, fixture.local).unwrap();
    assert_eq!(rebound.account, fixture.local);
    let snapshot = world.rules_history().last().unwrap();
    assert_eq!(
        snapshot.revision,
        revision + 1,
        "a rebind is an audited revision"
    );
    assert_eq!(snapshot.captured_at, Tick::new(3));
    assert_eq!(
        world.rules_history()[world.rules_history().len() - 2].actors[&ADA].account,
        fixture.home,
        "history keeps the previous binding"
    );

    let results = world.admit_bound_actions(&[ADA]).unwrap();
    assert_eq!(
        results[0]
            .decision
            .selected
            .as_ref()
            .map(|intent| intent.action_id),
        Some(WORK_TOWN),
        "only the counterparty at the actor's site is available"
    );
    assert_eq!(available(world, fixture.local, CREDITS), q(112));

    world.set_tick(Tick::new(4)).unwrap();
    travel(world, "road-th", fixture.local, fixture.purse, 60);
    arrive(world, 6);
    assert_eq!(
        world.current_position(ADA),
        Some(CurrentPosition::KnownAt(HOME))
    );
    world.rebind_actor_account(ADA, fixture.home).unwrap();

    assert_eq!(totals(world), opening, "every resource is conserved");
    let world = fixture.world.clone();
    (world, fixture)
}

#[test]
fn rebind_enables_local_spending_and_the_round_trip_conserves_everything() {
    let (world, fixture) = round_trip();
    assert_eq!(
        world.economy().account(fixture.home).unwrap().location,
        Some(StockLocation(HOME.0)),
        "the home wallet never relocates"
    );
    assert_eq!(available(&world, fixture.home, CREDITS), q(312));
    assert_eq!(available(&world, fixture.local, CREDITS), q(52));
    assert_eq!(available(&world, fixture.purse, CREDITS), q(160));
    assert_eq!(bound_account(&world, ADA), fixture.home);

    // Every receipt names the wallet local to the actor when it settled.
    let receipts = world.receipts();
    assert_eq!(receipts.len(), 2);
    assert_eq!(
        receipts
            .iter()
            .map(|receipt| receipt.account)
            .collect::<Vec<_>>(),
        vec![fixture.home, fixture.local]
    );

    // Saves round-trip, and a replay of the same inputs is byte-identical.
    let json = serde_json::to_string(&world).unwrap();
    let loaded: World = serde_json::from_str(&json).unwrap();
    assert_eq!(loaded, world);
    let (replay, _) = round_trip();
    assert_eq!(serde_json::to_string(&replay).unwrap(), json);
}

#[test]
fn rebind_refuses_invalid_selections_without_changing_anything() {
    let mut fixture = fixture();
    let world = &mut fixture.world;
    world.set_tick(Tick::new(1)).unwrap();
    travel(world, "road-ht", fixture.purse, fixture.local, 100);

    // While travelling no wallet can be selected, not even the destination's.
    let snapshot = world.clone();
    assert_eq!(
        world.rebind_actor_account(ADA, fixture.local),
        Err(WorldError::InvalidMovement)
    );
    assert_eq!(*world, snapshot);
    arrive(world, 3);

    let cases = [
        (
            "wallet at another site",
            ADA,
            fixture.purse,
            WorldError::InvalidMovement,
        ),
        (
            "wallet at an unreached site",
            ADA,
            fixture.far,
            WorldError::InvalidMovement,
        ),
        (
            "another person's wallet",
            ADA,
            fixture.bea_town,
            WorldError::InvalidBinding,
        ),
        (
            "unknown wallet",
            ADA,
            AccountId(999),
            WorldError::InvalidBinding,
        ),
        (
            "unbound actor",
            PersonId(99),
            fixture.local,
            WorldError::InvalidBinding,
        ),
    ];
    for (name, actor, account, error) in cases {
        let before = world.clone();
        assert_eq!(
            world.rebind_actor_account(actor, account),
            Err(error),
            "{name}"
        );
        assert_eq!(*world, before, "{name}: a refused rebind changed the World");
    }

    // A wallet bound to someone else is never theirs to share.
    world.rebind_actor_account(ADA, fixture.local).unwrap();
    let before = world.clone();
    assert_eq!(
        world.rebind_actor_account(BEA, fixture.local),
        Err(WorldError::InvalidBinding)
    );
    assert_eq!(*world, before);

    // Rebinding to the wallet already bound is a no-op, not a new revision.
    let revisions = world.rules_history().len();
    assert_eq!(
        world
            .rebind_actor_account(ADA, fixture.local)
            .unwrap()
            .account,
        fixture.local
    );
    assert_eq!(world.rules_history().len(), revisions);
}

#[test]
fn rebind_waits_for_a_pending_action() {
    let mut fixture = fixture_with(3);
    let world = &mut fixture.world;
    world.start_action(ADA, WORK_HOME).unwrap();
    let before = world.clone();
    assert_eq!(
        world.rebind_actor_account(ADA, fixture.purse),
        Err(WorldError::Busy),
        "a pending action keeps the wallet it reserved against"
    );
    assert_eq!(*world, before);
    for tick in 1..=2 {
        world.set_tick(Tick::new(tick)).unwrap();
        world.progress_action(ADA).unwrap();
    }
    assert_eq!(world.receipts().len(), 1);
    world.rebind_actor_account(ADA, fixture.purse).unwrap();
    assert_eq!(bound_account(world, ADA), fixture.purse);
}

#[test]
fn rebind_waits_for_a_native_departure_to_resolve() {
    let mut fixture = fixture();
    let world = &mut fixture.world;
    world
        .set_movement_authority(ADA, MovementAuthority::NativeObserved)
        .unwrap();
    assert!(matches!(
        world.start_travel(ADA, "road-ht").unwrap(),
        TravelOutcome::PendingNativeConfirmation { .. }
    ));
    assert_eq!(
        world.current_position(ADA),
        Some(CurrentPosition::KnownAt(HOME))
    );
    let before = world.clone();
    assert_eq!(
        world.rebind_actor_account(ADA, fixture.purse),
        Err(WorldError::InvalidMovement),
        "a requested native departure may already be under way"
    );
    assert_eq!(*world, before);
}
