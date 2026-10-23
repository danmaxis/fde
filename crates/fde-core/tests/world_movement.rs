use std::collections::BTreeMap;

use fde_core::{
    economy::{AccountId, AccountOwner, Economy, StockLocation},
    institutions::{GovernancePolicy, Institutions, Organization},
    justice::{Justice, LegalProfile},
    people::{
        ActionCapability, ActionCost, ActionKind, ActionTemplate, ActionTemplateConfig,
        DecisionConfig, Individual, Need, NeedRelief, NeedValue,
    },
    resources::{Catalogue, ResourceDefinition},
    world::{
        ActionBinding, ActorBinding, CurrentPosition, LifeChange, MovementAuthority, Provision,
        RelocationObservation, RouteAvailability, RouteObservation, TravelCost, TravelFee,
        TravelOutcome, World,
    },
};
use fde_types::{LocationId, OrganizationId, PersonId, Quantity, ResourceId, Tick};

const PERSON: PersonId = PersonId(1);
const ORG: OrganizationId = OrganizationId(2);
const CREDITS: ResourceId = ResourceId(1);
const FOOD: ResourceId = ResourceId(2);
const A: LocationId = LocationId(1);
const B: LocationId = LocationId(2);

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}

struct Fixture {
    world: World,
    wallet_a: AccountId,
    wallet_b: AccountId,
    shop_a: AccountId,
    shop_b: AccountId,
}

fn fixture() -> Fixture {
    let mut catalogue = Catalogue::new(1);
    for (id, name) in [(CREDITS, "credits"), (FOOD, "food")] {
        let mut resource = ResourceDefinition::stock(id, name, name, name);
        resource.transferable = true;
        catalogue.insert(resource).unwrap();
    }
    let mut economy = Economy::new(catalogue);
    let wallet_a = economy
        .create_account(AccountOwner::Person(PERSON), Some(StockLocation(A.0)))
        .unwrap();
    let wallet_b = economy
        .create_account(AccountOwner::Person(PERSON), Some(StockLocation(B.0)))
        .unwrap();
    let shop_a = economy
        .create_account(AccountOwner::Organization(ORG), Some(StockLocation(A.0)))
        .unwrap();
    let shop_b = economy
        .create_account(AccountOwner::Organization(ORG), Some(StockLocation(B.0)))
        .unwrap();
    for (account, resource, amount) in [
        (wallet_a, CREDITS, 10_000),
        (wallet_a, FOOD, 2_000),
        (wallet_b, CREDITS, 4_000),
        (wallet_b, FOOD, 500),
        (shop_a, CREDITS, 20_000),
        (shop_a, FOOD, 5_000),
        (shop_b, CREDITS, 20_000),
        (shop_b, FOOD, 5_000),
    ] {
        economy
            .initialize(account, resource, q(amount), "scenario")
            .unwrap();
    }
    let mut person = Individual::new(PERSON, "Ada");
    person.relations.residence = Some(B);
    person
        .needs
        .insert(Need::Satiety, NeedValue::new(30).unwrap());
    let make_purchase = |action_id| ActionTemplate {
        action_id,
        kind: ActionKind::PurchaseFood,
        relief: NeedRelief::one(Need::Satiety, 15),
        costs: vec![ActionCost {
            resource: CREDITS,
            amount: q(1_000),
        }],
        payouts: vec![],
        duration: 1,
        economic_value: 0,
        affinity: 0,
        perceived_risk: 0,
        principle_penalty: 0,
        requires_freedom: true,
        required_capabilities: vec![ActionCapability::Supplier],
        required_skill: None,
        belief_subject: None,
    };
    let world = World::new(
        Tick::ZERO,
        BTreeMap::from([(PERSON, person)]),
        economy,
        Institutions::new([Organization::new(
            ORG,
            "Market",
            GovernancePolicy::Decentralized { local_limit: 10 },
        )
        .unwrap()])
        .unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![make_purchase(100), make_purchase(200)],
        },
        DecisionConfig::default(),
    )
    .unwrap();
    let mut world = world;
    world
        .bind_actor(ActorBinding {
            person: PERSON,
            account: wallet_a,
            capabilities: vec![ActionCapability::Supplier],
            skills: BTreeMap::new(),
            location: Some(A),
        })
        .unwrap();
    for (action_id, shop) in [(100, shop_a), (200, shop_b)] {
        world
            .bind_action(ActionBinding {
                actor: PERSON,
                action_id,
                cost_destinations: vec![Some(shop)],
                provisions: vec![Provision {
                    from: shop,
                    resource: FOOD,
                    amount: q(500),
                }],
                payout_accounts: vec![],
            })
            .unwrap();
    }
    world
        .apply_relocation(RelocationObservation {
            input_id: "spawn".into(),
            subject: PERSON,
            observed_at: Tick::ZERO,
            position: CurrentPosition::KnownAt(A),
            source: "scenario".into(),
            proof: "initial-placement".into(),
        })
        .unwrap();
    Fixture {
        world,
        wallet_a,
        wallet_b,
        shop_a,
        shop_b,
    }
}

fn route(input_id: &str, status: RouteAvailability, at: u64, expiry: u64) -> RouteObservation {
    RouteObservation {
        input_id: input_id.into(),
        route_id: "road-ab".into(),
        from: A,
        to: B,
        path: vec![A, B],
        duration: 2,
        costs: vec![TravelCost {
            resource: CREDITS,
            amount: q(300),
        }],
        fees: vec![TravelFee {
            payer_resource: CREDITS,
            amount: q(200),
            recipient: AccountId(3),
        }],
        status,
        schema_version: 1,
        observed_at: Tick::new(at),
        expires_at: Tick::new(expiry),
        source: "host-route-cache".into(),
        proof: format!("route-proof:{input_id}"),
    }
}

fn relocation(input_id: &str, position: CurrentPosition, at: u64) -> RelocationObservation {
    RelocationObservation {
        input_id: input_id.into(),
        subject: PERSON,
        observed_at: Tick::new(at),
        position,
        source: "native-host".into(),
        proof: format!("relocation-proof:{input_id}"),
    }
}

#[test]
fn paid_two_node_trip_arrives_once_then_uses_destination_account_without_rewriting_old_receipt() {
    let mut f = fixture();
    f.world
        .apply_route_observation(route("open", RouteAvailability::Open, 0, 3))
        .unwrap();
    let wrong_origin = f.world.clone();
    assert!(f.world.start_action_at(PERSON, 200, f.wallet_b).is_err());
    assert_eq!(f.world, wrong_origin);
    f.world.start_action(PERSON, 100).unwrap();
    let old_receipt = f.world.receipts()[0].clone();
    let started = f.world.start_travel(PERSON, "road-ab").unwrap();
    assert_eq!(
        started,
        TravelOutcome::Started {
            journey_id: 1,
            eta: Tick::new(2)
        }
    );
    assert_eq!(
        f.world.current_position(PERSON),
        Some(CurrentPosition::InTransit { journey_id: 1 })
    );
    assert_eq!(
        f.world
            .economy()
            .try_available(f.wallet_a, CREDITS)
            .unwrap(),
        q(8_500)
    );
    assert_eq!(
        f.world.economy().try_available(f.wallet_b, FOOD).unwrap(),
        q(500)
    );
    assert_eq!(
        f.world.economy().account(f.wallet_a).unwrap().location,
        Some(StockLocation(A.0))
    );
    assert_eq!(
        f.world.economy().account(f.wallet_b).unwrap().location,
        Some(StockLocation(B.0))
    );
    let in_transit = f.world.clone();
    assert!(f.world.start_action_at(PERSON, 200, f.wallet_b).is_err());
    assert_eq!(f.world, in_transit);
    f.world.set_tick(Tick::new(2)).unwrap();
    assert!(matches!(
        f.world.progress_travel(PERSON).unwrap(),
        TravelOutcome::Arrived { .. }
    ));
    assert_eq!(
        f.world.current_position(PERSON),
        Some(CurrentPosition::KnownAt(B))
    );
    assert_eq!(
        f.world.progress_travel(PERSON),
        Err(fde_core::world::WorldError::MissingJourney)
    );
    assert_eq!(f.world.receipts()[0], old_receipt);
    assert!(f.world.start_action_at(PERSON, 200, f.wallet_a).is_err());
    f.world.start_action_at(PERSON, 200, f.wallet_b).unwrap();
    assert_eq!(
        f.world.economy().try_available(f.shop_b, CREDITS).unwrap(),
        q(21_000)
    );
    assert_eq!(
        f.world.economy().try_available(f.shop_a, CREDITS).unwrap(),
        q(21_200)
    );
    f.world.validate().unwrap();
}

#[test]
fn route_availability_and_direction_are_explicit_and_never_invent_a_path() {
    let mut world = fixture().world;
    assert!(world.start_travel(PERSON, "road-ab").is_err());
    for (i, status) in [
        RouteAvailability::Unknown,
        RouteAvailability::Unsupported,
        RouteAvailability::TemporarilyUnavailable,
        RouteAvailability::Blocked,
        RouteAvailability::Stale,
    ]
    .into_iter()
    .enumerate()
    {
        let observation = route(&format!("state-{i}"), status, 0, 4);
        world.apply_route_observation(observation).unwrap();
        assert!(world.start_travel(PERSON, "road-ab").is_err());
        assert_eq!(
            world.current_position(PERSON),
            Some(CurrentPosition::KnownAt(A))
        );
    }
    let mut reversed = route("reverse", RouteAvailability::Open, 0, 4);
    reversed.from = B;
    reversed.to = A;
    reversed.path = vec![B, A];
    reversed.fees.clear();
    world.apply_route_observation(reversed).unwrap();
    assert!(world.start_travel(PERSON, "road-ab").is_err());
    assert!(world.journeys().is_empty());
}

#[test]
fn expiry_and_future_route_observations_are_rejected_without_world_changes() {
    let mut world = fixture().world;
    let mut future = route("future", RouteAvailability::Open, 1, 4);
    let before = world.clone();
    assert!(world.apply_route_observation(future.clone()).is_err());
    assert_eq!(world, before);
    future.input_id = "schema".into();
    future.schema_version = 99;
    assert!(world.apply_route_observation(future).is_err());
    world
        .apply_route_observation(route("expires-now", RouteAvailability::Open, 0, 0))
        .unwrap();
    assert!(world.start_travel(PERSON, "road-ab").is_ok()); // TTL is inclusive.
    world.set_tick(Tick::new(1)).unwrap();
    assert!(matches!(
        world.progress_travel(PERSON).unwrap(),
        TravelOutcome::Paused { .. }
    ));
}

#[test]
fn blocked_gap_does_not_advance_travel_after_route_refresh() {
    let mut world = fixture().world;
    world
        .apply_route_observation(route("open-0", RouteAvailability::Open, 0, 5))
        .unwrap();
    world.start_travel(PERSON, "road-ab").unwrap();
    world.set_tick(Tick::new(1)).unwrap();
    world
        .apply_route_observation(route("blocked-1", RouteAvailability::Blocked, 1, 5))
        .unwrap();
    assert!(matches!(
        world.progress_travel(PERSON).unwrap(),
        TravelOutcome::Paused { remaining: 2, .. }
    ));
    world.set_tick(Tick::new(4)).unwrap();
    world
        .apply_route_observation(route("open-4", RouteAvailability::Open, 4, 8))
        .unwrap();
    assert!(matches!(
        world.progress_travel(PERSON).unwrap(),
        TravelOutcome::Resumed { remaining: 2, .. }
    ));
    world.set_tick(Tick::new(5)).unwrap();
    assert!(matches!(
        world.progress_travel(PERSON).unwrap(),
        TravelOutcome::InTransit { remaining: 1, .. }
    ));
    assert_eq!(
        world.current_position(PERSON),
        Some(CurrentPosition::InTransit { journey_id: 1 })
    );
}

#[test]
fn route_replacement_cannot_retarget_a_pending_journey() {
    let mut world = fixture().world;
    world
        .apply_route_observation(route("open", RouteAvailability::Open, 0, 5))
        .unwrap();
    world.start_travel(PERSON, "road-ab").unwrap();
    let mut retargeted = route("retargeted", RouteAvailability::Open, 0, 5);
    retargeted.to = LocationId(30);
    retargeted.path = vec![A, LocationId(30)];
    world.apply_route_observation(retargeted).unwrap();
    world.set_tick(Tick::new(2)).unwrap();
    assert!(matches!(
        world.progress_travel(PERSON).unwrap(),
        TravelOutcome::Paused { .. }
    ));
    assert_eq!(
        world.current_position(PERSON),
        Some(CurrentPosition::InTransit { journey_id: 1 })
    );
}

#[test]
fn travel_cost_overflow_and_completion_tick_overflow_are_atomic() {
    let mut f = fixture();
    let mut expensive = route("expensive", RouteAvailability::Open, 0, 4);
    expensive.costs[0].amount = q(99_000);
    f.world.apply_route_observation(expensive).unwrap();
    let before = f.world.clone();
    assert!(f.world.start_travel(PERSON, "road-ab").is_err());
    assert_eq!(f.world, before);
    f.world.set_tick(Tick::new(u64::MAX)).unwrap();
    let maxed = f.world.clone();
    let mut current = route("max", RouteAvailability::Open, u64::MAX, u64::MAX);
    current.input_id = "max-route".into();
    f.world.apply_route_observation(current).unwrap();
    let before_start = f.world.clone();
    assert!(f.world.start_travel(PERSON, "road-ab").is_err());
    assert_eq!(f.world, before_start);
    assert_ne!(maxed, before_start); // The route input itself was accepted independently.
}

#[test]
fn native_physical_travel_waits_for_confirmed_relocation_and_deduplicates_it() {
    let mut world = fixture().world;
    world
        .set_movement_authority(PERSON, MovementAuthority::NativeObserved)
        .unwrap();
    world
        .apply_route_observation(route("open", RouteAvailability::Open, 0, 4))
        .unwrap();
    assert!(matches!(
        world.start_travel(PERSON, "road-ab").unwrap(),
        TravelOutcome::PendingNativeConfirmation { .. }
    ));
    assert_eq!(
        world.current_position(PERSON),
        Some(CurrentPosition::KnownAt(A))
    );
    assert!(world.journeys().is_empty());
    let confirmation = relocation("fast-travel", CurrentPosition::KnownAt(B), 0);
    assert!(world.apply_relocation(confirmation.clone()).unwrap());
    assert_eq!(
        world.current_position(PERSON),
        Some(CurrentPosition::KnownAt(B))
    );
    assert!(!world.apply_relocation(confirmation).unwrap());
    assert_eq!(
        world
            .economy()
            .try_available(AccountId(1), CREDITS)
            .unwrap(),
        q(10_000)
    );
    world.validate().unwrap();
}

#[test]
fn custody_and_death_interrupt_transit_to_unknown_without_moving_stock_or_claiming_arrival() {
    let mut f = fixture();
    f.world
        .apply_route_observation(route("open", RouteAvailability::Open, 0, 5))
        .unwrap();
    f.world.start_travel(PERSON, "road-ab").unwrap();
    let status = f.world.apply_status(fde_core::world::StatusObservation {
        input_id: "custody".into(),
        subject: PERSON,
        observed_at: Tick::ZERO,
        change: LifeChange::Detained,
        source: "host".into(),
        proof: "confirmed".into(),
    });
    assert!(status.is_ok());
    assert_eq!(
        f.world.current_position(PERSON),
        Some(CurrentPosition::Unknown)
    );
    assert_eq!(
        f.world.economy().account(f.wallet_a).unwrap().location,
        Some(StockLocation(A.0))
    );
    assert_eq!(
        f.world.economy().account(f.wallet_b).unwrap().location,
        Some(StockLocation(B.0))
    );
    assert_eq!(f.world.people()[&PERSON].relations.residence, Some(B));
    assert_eq!(
        f.world.journeys()[&1].status,
        fde_core::world::JourneyStatus::Interrupted
    );
    assert!(f.world.progress_travel(PERSON).is_err());

    let mut dead = fixture();
    dead.world
        .apply_route_observation(route("death-open", RouteAvailability::Open, 0, 5))
        .unwrap();
    dead.world.start_travel(PERSON, "road-ab").unwrap();
    dead.world
        .apply_status(fde_core::world::StatusObservation {
            input_id: "death".into(),
            subject: PERSON,
            observed_at: Tick::ZERO,
            change: LifeChange::Dead,
            source: "host".into(),
            proof: "confirmed-death".into(),
        })
        .unwrap();
    assert_eq!(
        dead.world.current_position(PERSON),
        Some(CurrentPosition::Unknown)
    );
    assert_eq!(
        dead.world.journeys()[&1].status,
        fde_core::world::JourneyStatus::Interrupted
    );
    assert!(dead.world.progress_travel(PERSON).is_err());
    assert_eq!(
        dead.world
            .economy()
            .account(dead.wallet_a)
            .unwrap()
            .location,
        Some(StockLocation(A.0))
    );
}

#[test]
fn confirmed_relocation_reconciles_trip_without_teleporting_any_inventory() {
    let mut f = fixture();
    f.world
        .apply_route_observation(route("open", RouteAvailability::Open, 0, 5))
        .unwrap();
    f.world.start_travel(PERSON, "road-ab").unwrap();
    let before_a = f
        .world
        .economy()
        .account(f.wallet_a)
        .unwrap()
        .balances
        .clone();
    let before_b = f
        .world
        .economy()
        .account(f.wallet_b)
        .unwrap()
        .balances
        .clone();
    let input = relocation("scripted-teleport", CurrentPosition::KnownAt(B), 0);
    assert!(f.world.apply_relocation(input.clone()).unwrap());
    assert!(!f.world.apply_relocation(input).unwrap());
    assert_eq!(
        f.world.current_position(PERSON),
        Some(CurrentPosition::KnownAt(B))
    );
    assert_eq!(
        f.world.journeys()[&1].status,
        fde_core::world::JourneyStatus::Interrupted
    );
    assert_eq!(
        f.world.economy().account(f.wallet_a).unwrap().balances,
        before_a
    );
    assert_eq!(
        f.world.economy().account(f.wallet_b).unwrap().balances,
        before_b
    );
    assert!(f.world.progress_travel(PERSON).is_err());
    f.world.validate().unwrap();
}

#[test]
fn journey_snapshot_roundtrips_and_rejects_forged_eta_or_receipt_link() {
    let mut world = fixture().world;
    world
        .apply_route_observation(route("open", RouteAvailability::Open, 0, 4))
        .unwrap();
    world.start_travel(PERSON, "road-ab").unwrap();
    let value = serde_json::to_value(&world).unwrap();
    assert_eq!(
        serde_json::from_value::<World>(value.clone()).unwrap(),
        world
    );
    let mut forged = value.clone();
    forged["movement"]["journeys"]["1"]["eta"] = serde_json::json!(999);
    assert!(serde_json::from_value::<World>(forged).is_err());
    let mut forged = value;
    forged["movement"]["receipts"][0]["ledger_ids"][0] = serde_json::json!(999_999);
    assert!(serde_json::from_value::<World>(forged).is_err());
    let mut forged = serde_json::to_value(&world).unwrap();
    forged["movement"]["next_journey"] = serde_json::json!(1);
    assert!(serde_json::from_value::<World>(forged).is_err());
    let mut forged = serde_json::to_value(&world).unwrap();
    forged["movement"]["journeys"]["1"]["route_id"] = serde_json::json!("missing-route");
    assert!(serde_json::from_value::<World>(forged).is_err());
    let mut forged = serde_json::to_value(&world).unwrap();
    forged["movement"]["receipts"][0]["route_input_id"] = serde_json::json!("other-input");
    assert!(serde_json::from_value::<World>(forged).is_err());
}

#[test]
fn completed_journey_is_history_not_a_permanent_position_constraint() {
    let mut f = fixture();
    f.world
        .apply_route_observation(route("outbound", RouteAvailability::Open, 0, 100))
        .unwrap();
    f.world.start_travel(PERSON, "road-ab").unwrap();
    f.world.set_tick(Tick::new(2)).unwrap();
    f.world.progress_travel(PERSON).unwrap();
    let mut relocated = f.world.clone();
    relocated.set_tick(Tick::new(3)).unwrap();
    relocated
        .apply_relocation(relocation("later-position", CurrentPosition::KnownAt(A), 3))
        .unwrap();
    relocated.validate().unwrap();
    f.world.set_tick(Tick::new(3)).unwrap();
    let mut returning = route("return", RouteAvailability::Open, 3, 100);
    returning.route_id = "road-ba".into();
    returning.from = B;
    returning.to = A;
    returning.path = vec![B, A];
    returning.fees[0].recipient = f.shop_b;
    f.world.apply_route_observation(returning).unwrap();
    f.world
        .start_travel_at(PERSON, "road-ba", f.wallet_b)
        .unwrap();
    f.world.set_tick(Tick::new(5)).unwrap();
    assert!(matches!(
        f.world.progress_travel(PERSON).unwrap(),
        TravelOutcome::Arrived { location: A, .. }
    ));
    assert_eq!(f.world.journeys().len(), 2);
    f.world.validate().unwrap();
}

#[test]
fn interrupted_journey_does_not_block_a_later_authoritative_position() {
    let mut world = fixture().world;
    world
        .apply_route_observation(route("open", RouteAvailability::Open, 0, 100))
        .unwrap();
    world.start_travel(PERSON, "road-ab").unwrap();
    world.set_tick(Tick::new(1)).unwrap();
    world
        .apply_relocation(relocation("reconcile", CurrentPosition::KnownAt(B), 1))
        .unwrap();
    world.set_tick(Tick::new(2)).unwrap();
    world
        .apply_relocation(relocation(
            "next-native-position",
            CurrentPosition::KnownAt(A),
            2,
        ))
        .unwrap();
    assert_eq!(
        world.current_position(PERSON),
        Some(CurrentPosition::KnownAt(A))
    );
    let json = serde_json::to_string(&world).unwrap();
    assert_eq!(serde_json::from_str::<World>(&json).unwrap(), world);
}

#[test]
fn route_refresh_cannot_credit_a_blocked_or_expired_gap_without_an_intermediate_progress_call() {
    for expired in [false, true] {
        let mut world = fixture().world;
        world
            .apply_route_observation(route(
                "open",
                RouteAvailability::Open,
                0,
                if expired { 1 } else { 100 },
            ))
            .unwrap();
        world.start_travel(PERSON, "road-ab").unwrap();
        if !expired {
            world.set_tick(Tick::new(1)).unwrap();
            world
                .apply_route_observation(route("blocked", RouteAvailability::Blocked, 1, 100))
                .unwrap();
        }
        world.set_tick(Tick::new(10)).unwrap();
        world
            .apply_route_observation(route("refreshed", RouteAvailability::Open, 10, 100))
            .unwrap();
        assert!(
            matches!(
                world.progress_travel(PERSON).unwrap(),
                TravelOutcome::Resumed { remaining: 2, .. }
            ),
            "unknown time cannot count as a completed trip"
        );
        assert!(matches!(
            world.current_position(PERSON),
            Some(CurrentPosition::InTransit { .. })
        ));
    }
}

#[test]
fn travel_receipts_are_bound_to_the_original_observed_route_and_costs() {
    let mut world = fixture().world;
    world
        .apply_route_observation(route("open", RouteAvailability::Open, 0, 100))
        .unwrap();
    world.start_travel(PERSON, "road-ab").unwrap();
    let encoded = serde_json::to_value(&world).unwrap();
    let mut forged = encoded.clone();
    forged["movement"]["receipts"][0]["route_input_id"] = serde_json::json!("missing-input");
    forged["movement"]["journeys"]["1"]["route_input_id"] = serde_json::json!("missing-input");
    assert!(serde_json::from_value::<World>(forged).is_err());
    let mut forged = encoded;
    for field in ["costs", "fees", "ledger_ids"] {
        forged["movement"]["receipts"][0][field] = serde_json::json!([]);
    }
    assert!(serde_json::from_value::<World>(forged).is_err());
}
