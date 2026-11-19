//! Stage 2 travel slice 1: a conserved travel purse on FDE-logical journeys.
//! Departed stock never becomes available at the origin again; only a
//! confirmed arrival or a recorded relocation credits another account.
//! Cargo retained by custody is reclaimed only after a recorded release and a
//! recorded relocation that confirms where the released carrier is.
use std::collections::BTreeMap;

use fde_core::{
    economy::{AccountId, AccountOwner, Economy, StockLocation},
    institutions::{GovernancePolicy, Institutions, Organization},
    justice::{Justice, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig, DecisionWeights, Individual},
    resources::{Catalogue, ResourceDefinition},
    world::{
        CargoLine, CargoStatus, CurrentPosition, LifeChange, MovementAuthority,
        RelocationObservation, RouteAvailability, RouteObservation, StatusObservation,
        TravelCargoRequest, TravelOutcome, World, WorldError,
    },
};
use fde_types::{LocationId, OrganizationId, PersonId, Quantity, ResourceId, Tick};

const PERSON: PersonId = PersonId(1);
const OTHER: PersonId = PersonId(2);
const ORG: OrganizationId = OrganizationId(3);
const CREDITS: ResourceId = ResourceId(1);
const FOOD: ResourceId = ResourceId(2);
const A: LocationId = LocationId(1);
const B: LocationId = LocationId(2);
const C: LocationId = LocationId(3);

fn q(units: i64) -> Quantity {
    Quantity::from_scaled(units * 1_000).unwrap()
}

struct Fixture {
    world: World,
    purse: AccountId,
    destination: AccountId,
    elsewhere: AccountId,
    other_at_b: AccountId,
}

fn route(input_id: &str, status: RouteAvailability, at: u64) -> RouteObservation {
    RouteObservation {
        input_id: input_id.into(),
        route_id: "road-ab".into(),
        from: A,
        to: B,
        path: vec![A, B],
        duration: 2,
        costs: vec![],
        fees: vec![],
        status,
        schema_version: 1,
        observed_at: Tick::new(at),
        expires_at: Tick::new(20),
        source: "test".into(),
        proof: format!("test:{input_id}"),
    }
}

fn fixture() -> Fixture {
    let mut catalogue = Catalogue::new(1);
    for (id, name) in [(CREDITS, "credits"), (FOOD, "food")] {
        let mut resource = ResourceDefinition::stock(id, name, name, name);
        resource.transferable = true;
        catalogue.insert(resource).unwrap();
    }
    let mut economy = Economy::new(catalogue);
    let purse = economy
        .create_account(AccountOwner::Person(PERSON), Some(StockLocation(A.0)))
        .unwrap();
    let destination = economy
        .create_account(AccountOwner::Person(PERSON), Some(StockLocation(B.0)))
        .unwrap();
    let elsewhere = economy
        .create_account(AccountOwner::Person(PERSON), Some(StockLocation(C.0)))
        .unwrap();
    let other_at_b = economy
        .create_account(AccountOwner::Person(OTHER), Some(StockLocation(B.0)))
        .unwrap();
    economy
        .initialize(purse, CREDITS, q(200), "initial")
        .unwrap();
    economy.initialize(purse, FOOD, q(40), "initial").unwrap();
    let people = BTreeMap::from([
        (PERSON, Individual::new(PERSON, "Ada")),
        (OTHER, Individual::new(OTHER, "Bea")),
    ]);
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
            templates: vec![],
        },
        DecisionConfig {
            version: 1,
            weights: DecisionWeights::default(),
        },
    )
    .unwrap();
    let mut world = world
        .with_initial_positions(
            [PERSON, OTHER]
                .into_iter()
                .map(|subject| RelocationObservation {
                    input_id: format!("spawn:{}", subject.0),
                    subject,
                    observed_at: Tick::ZERO,
                    position: CurrentPosition::KnownAt(A),
                    source: "test".into(),
                    proof: "test:spawn".into(),
                })
                .collect(),
        )
        .unwrap();
    world
        .apply_route_observation(route("route:ab", RouteAvailability::Open, 0))
        .unwrap();
    Fixture {
        world,
        purse,
        destination,
        elsewhere,
        other_at_b,
    }
}

fn request(fixture: &Fixture, lines: Vec<(ResourceId, Quantity)>) -> TravelCargoRequest {
    TravelCargoRequest {
        purse: fixture.purse,
        destination_account: fixture.destination,
        lines: lines
            .into_iter()
            .map(|(resource, quantity)| CargoLine { resource, quantity })
            .collect(),
    }
}

fn balance(world: &World, account: AccountId, resource: ResourceId) -> [Quantity; 4] {
    let b = world.economy().try_balance(account, resource).unwrap();
    [b.available, b.reserved, b.in_transit, b.inaccessible]
}

fn roundtrip(world: &World) {
    let json = serde_json::to_string(world).unwrap();
    let loaded: World = serde_json::from_str(&json).unwrap();
    assert_eq!(&loaded, world);
    assert_eq!(serde_json::to_string(&loaded).unwrap(), json);
}

/// Depart with 25 food at tick 0 and return the cargo id.
fn depart(fixture: &mut Fixture) -> u64 {
    let req = request(fixture, vec![(FOOD, q(25))]);
    let (outcome, cargo) = fixture
        .world
        .start_travel_with_cargo(PERSON, "road-ab", req)
        .unwrap();
    assert!(matches!(outcome, TravelOutcome::Started { .. }));
    cargo
}

fn status_of(world: &World, cargo: u64) -> CargoStatus {
    world.travel_cargo()[&cargo].status.clone()
}

fn zero() -> Quantity {
    Quantity::ZERO
}

#[test]
fn departure_moves_the_purse_into_transit_in_one_transaction() {
    let mut f = fixture();
    let cargo = depart(&mut f);
    assert_eq!(
        balance(&f.world, f.purse, FOOD),
        [q(15), zero(), q(25), zero()]
    );
    assert_eq!(balance(&f.world, f.destination, FOOD), [zero(); 4]);
    assert_eq!(status_of(&f.world, cargo), CargoStatus::InTransit);
    let record = &f.world.travel_cargo()[&cargo];
    assert_eq!(record.actor, PERSON);
    assert_eq!(record.origin, f.purse);
    assert_eq!(record.destination, f.destination);
    let departures: Vec<_> = f
        .world
        .economy()
        .ledger
        .iter()
        .filter(|entry| entry.operation == "cargo_depart")
        .collect();
    assert_eq!(departures.len(), 1);
    assert_eq!(departures[0].cause, format!("travel_cargo:{cargo}"));
    roundtrip(&f.world);
}

#[test]
fn arrival_credits_the_destination_exactly_once() {
    let mut f = fixture();
    let cargo = depart(&mut f);
    f.world.set_tick(Tick::new(1)).unwrap();
    assert!(matches!(
        f.world.progress_travel(PERSON).unwrap(),
        TravelOutcome::InTransit { .. }
    ));
    assert_eq!(status_of(&f.world, cargo), CargoStatus::InTransit);
    f.world.set_tick(Tick::new(2)).unwrap();
    assert!(matches!(
        f.world.progress_travel(PERSON).unwrap(),
        TravelOutcome::Arrived { location: B, .. }
    ));
    assert_eq!(
        balance(&f.world, f.purse, FOOD),
        [q(15), zero(), zero(), zero()]
    );
    assert_eq!(
        balance(&f.world, f.destination, FOOD),
        [q(25), zero(), zero(), zero()]
    );
    assert_eq!(status_of(&f.world, cargo), CargoStatus::Credited);
    let arrivals = f
        .world
        .economy()
        .ledger
        .iter()
        .filter(|entry| entry.operation == "cargo_arrival")
        .count();
    assert_eq!(arrivals, 1);
    // There is no active journey left, so nothing can credit it again.
    let before = f.world.clone();
    assert_eq!(
        f.world.progress_travel(PERSON),
        Err(WorldError::MissingJourney)
    );
    assert_eq!(f.world, before);
    roundtrip(&f.world);
}

#[test]
fn a_blocked_route_pauses_without_touching_cargo() {
    let mut f = fixture();
    let cargo = depart(&mut f);
    f.world.set_tick(Tick::new(1)).unwrap();
    f.world
        .apply_route_observation(route("route:ab:blocked", RouteAvailability::Blocked, 1))
        .unwrap();
    let ledger_len = f.world.economy().ledger.len();
    assert!(matches!(
        f.world.progress_travel(PERSON).unwrap(),
        TravelOutcome::Paused { remaining: 2, .. }
    ));
    assert_eq!(status_of(&f.world, cargo), CargoStatus::InTransit);
    assert_eq!(
        balance(&f.world, f.purse, FOOD),
        [q(15), zero(), q(25), zero()]
    );
    assert_eq!(f.world.economy().ledger.len(), ledger_len);
}

#[test]
fn detention_and_death_retain_departed_cargo_without_refund() {
    for change in [LifeChange::Detained, LifeChange::Dead] {
        let mut f = fixture();
        let cargo = depart(&mut f);
        f.world.set_tick(Tick::new(1)).unwrap();
        f.world
            .apply_status(StatusObservation {
                input_id: "s1".into(),
                subject: PERSON,
                observed_at: Tick::new(1),
                change,
                source: "host".into(),
                proof: "p".into(),
            })
            .unwrap();
        assert_eq!(status_of(&f.world, cargo), CargoStatus::Inaccessible);
        assert_eq!(
            balance(&f.world, f.purse, FOOD),
            [q(15), zero(), zero(), q(25)],
            "{change:?}: origin available must not rise"
        );
        assert_eq!(balance(&f.world, f.destination, FOOD), [zero(); 4]);
        let journey = f.world.journeys().values().next().unwrap();
        assert_eq!(journey.interruption_input.as_deref(), Some("s1"));
        roundtrip(&f.world);
    }
}

#[test]
fn relocation_strands_cargo_and_recovery_needs_recorded_evidence() {
    let mut f = fixture();
    let cargo = depart(&mut f);
    f.world.set_tick(Tick::new(1)).unwrap();
    f.world
        .apply_relocation(RelocationObservation {
            input_id: "lost".into(),
            subject: PERSON,
            observed_at: Tick::new(1),
            position: CurrentPosition::Unknown,
            source: "host".into(),
            proof: "p".into(),
        })
        .unwrap();
    assert_eq!(status_of(&f.world, cargo), CargoStatus::Stranded);
    assert_eq!(
        balance(&f.world, f.purse, FOOD),
        [q(15), zero(), q(25), zero()]
    );
    roundtrip(&f.world);

    let before = f.world.clone();
    assert_eq!(
        f.world
            .recover_travel_cargo(cargo, "never-recorded", f.destination),
        Err(WorldError::InvalidReference)
    );
    assert_eq!(
        f.world.recover_travel_cargo(cargo, "lost", f.destination),
        Err(WorldError::InvalidReference),
        "a relocation to Unknown confirms no site"
    );
    assert_eq!(f.world, before);

    f.world.set_tick(Tick::new(3)).unwrap();
    f.world
        .apply_relocation(RelocationObservation {
            input_id: "found".into(),
            subject: PERSON,
            observed_at: Tick::new(3),
            position: CurrentPosition::KnownAt(B),
            source: "host".into(),
            proof: "p".into(),
        })
        .unwrap();
    let before = f.world.clone();
    for wrong in [f.elsewhere, f.other_at_b, f.purse] {
        assert_eq!(
            f.world.recover_travel_cargo(cargo, "found", wrong),
            Err(WorldError::InvalidMovement),
            "account {wrong:?} is not the actor's account at the confirmed site"
        );
    }
    assert_eq!(f.world, before);
    f.world
        .recover_travel_cargo(cargo, "found", f.destination)
        .unwrap();
    assert_eq!(
        status_of(&f.world, cargo),
        CargoStatus::Recovered {
            account: f.destination,
            evidence: "found".into()
        }
    );
    assert_eq!(
        balance(&f.world, f.purse, FOOD),
        [q(15), zero(), zero(), zero()]
    );
    assert_eq!(
        balance(&f.world, f.destination, FOOD),
        [q(25), zero(), zero(), zero()]
    );
    // Recovery is terminal.
    assert_eq!(
        f.world.recover_travel_cargo(cargo, "found", f.destination),
        Err(WorldError::InvalidMovement)
    );
    roundtrip(&f.world);
}

#[test]
fn invalid_requests_change_nothing() {
    let f = fixture();
    let cases: Vec<(&str, TravelCargoRequest, WorldError)> = vec![
        ("empty", request(&f, vec![]), WorldError::InvalidMovement),
        (
            "zero quantity",
            request(&f, vec![(FOOD, zero())]),
            WorldError::InvalidMovement,
        ),
        (
            "unsorted",
            request(&f, vec![(FOOD, q(1)), (CREDITS, q(1))]),
            WorldError::InvalidMovement,
        ),
        (
            "duplicate",
            request(&f, vec![(FOOD, q(1)), (FOOD, q(1))]),
            WorldError::InvalidMovement,
        ),
        (
            "destination at wrong site",
            TravelCargoRequest {
                destination_account: f.elsewhere,
                ..request(&f, vec![(FOOD, q(1))])
            },
            WorldError::InvalidMovement,
        ),
        (
            "destination owned by someone else",
            TravelCargoRequest {
                destination_account: f.other_at_b,
                ..request(&f, vec![(FOOD, q(1))])
            },
            WorldError::InvalidMovement,
        ),
        (
            "purse is the destination",
            TravelCargoRequest {
                destination_account: f.purse,
                ..request(&f, vec![(FOOD, q(1))])
            },
            WorldError::InvalidMovement,
        ),
    ];
    for (name, req, error) in cases {
        let mut world = f.world.clone();
        assert_eq!(
            world.start_travel_with_cargo(PERSON, "road-ab", req),
            Err(error),
            "{name}"
        );
        assert_eq!(world, f.world, "{name}: rejected request mutated the World");
    }
    let mut world = f.world.clone();
    assert!(matches!(
        world.start_travel_with_cargo(PERSON, "road-ab", request(&f, vec![(FOOD, q(41))])),
        Err(WorldError::Economy(_))
    ));
    assert_eq!(
        world, f.world,
        "insufficient stock must not mutate the World"
    );
}

#[test]
fn native_observed_actors_get_no_purse() {
    let mut f = fixture();
    f.world
        .set_movement_authority(PERSON, MovementAuthority::NativeObserved)
        .unwrap();
    let before = f.world.clone();
    let req = request(&f, vec![(FOOD, q(25))]);
    assert_eq!(
        f.world.start_travel_with_cargo(PERSON, "road-ab", req),
        Err(WorldError::InvalidMovement)
    );
    assert_eq!(f.world, before);
}

#[test]
fn departed_stock_cannot_be_moved_across_sites_by_public_economy_calls() {
    let mut f = fixture();
    depart(&mut f);
    let mut economy = f.world.economy().clone();
    assert!(
        economy
            .transfer(f.purse, f.destination, FOOD, q(10), Tick::ZERO)
            .is_err()
    );
}

#[test]
fn tampered_cargo_state_is_refused_at_load() {
    let mut f = fixture();
    let cargo = depart(&mut f);
    let json = serde_json::to_value(&f.world).unwrap();

    // Claim delivery without an arrival: balances no longer explain the record.
    let mut credited = json.clone();
    credited["economy"]["travel_cargo"][cargo.to_string()]["status"] =
        serde_json::json!({"kind": "credited"});
    assert!(serde_json::from_value::<World>(credited).is_err());

    // Erase the record: the in_transit bucket is no longer explained.
    let mut erased = json.clone();
    erased["economy"]["travel_cargo"] = serde_json::json!({});
    assert!(serde_json::from_value::<World>(erased).is_err());

    // Point the record at another person.
    let mut other = json.clone();
    other["economy"]["travel_cargo"][cargo.to_string()]["actor"] = serde_json::json!(OTHER.0);
    assert!(serde_json::from_value::<World>(other).is_err());

    assert!(serde_json::from_value::<World>(json).is_ok());
}

#[test]
fn worlds_without_cargo_serialize_without_the_field() {
    let f = fixture();
    let json = serde_json::to_value(&f.world).unwrap();
    assert!(json["economy"].get("travel_cargo").is_none());
}

fn status(input_id: &str, at: u64, change: LifeChange) -> StatusObservation {
    StatusObservation {
        input_id: input_id.into(),
        subject: PERSON,
        observed_at: Tick::new(at),
        change,
        source: "host".into(),
        proof: format!("host:{input_id}"),
    }
}

fn relocation(input_id: &str, at: u64, site: LocationId) -> RelocationObservation {
    RelocationObservation {
        input_id: input_id.into(),
        subject: PERSON,
        observed_at: Tick::new(at),
        position: CurrentPosition::KnownAt(site),
        source: "host".into(),
        proof: format!("host:{input_id}"),
    }
}

/// Depart, then detain the carrier at tick 1.
fn detained() -> (Fixture, u64) {
    let mut f = fixture();
    let cargo = depart(&mut f);
    f.world.set_tick(Tick::new(1)).unwrap();
    f.world
        .apply_status(status("held", 1, LifeChange::Detained))
        .unwrap();
    assert_eq!(status_of(&f.world, cargo), CargoStatus::Inaccessible);
    (f, cargo)
}

#[test]
fn released_carrier_reclaims_retained_cargo_at_the_confirmed_site() {
    let (mut f, cargo) = detained();
    f.world.set_tick(Tick::new(4)).unwrap();
    f.world
        .apply_status(status("free", 4, LifeChange::Released))
        .unwrap();
    f.world.apply_relocation(relocation("seen", 4, B)).unwrap();
    f.world
        .reclaim_travel_cargo(cargo, "free", "seen", f.destination)
        .unwrap();
    assert_eq!(
        status_of(&f.world, cargo),
        CargoStatus::Reclaimed {
            account: f.destination,
            release: "free".into(),
            relocation: "seen".into(),
        }
    );
    assert_eq!(
        balance(&f.world, f.purse, FOOD),
        [q(15), zero(), zero(), zero()],
        "the origin regains nothing"
    );
    assert_eq!(
        balance(&f.world, f.destination, FOOD),
        [q(25), zero(), zero(), zero()]
    );
    let reclaims: Vec<_> = f
        .world
        .economy()
        .ledger
        .iter()
        .filter(|entry| entry.operation == "cargo_reclaim")
        .collect();
    assert_eq!(reclaims.len(), 1);
    assert_eq!(reclaims[0].cause, format!("travel_cargo:{cargo}"));
    // Reclaiming is terminal.
    let before = f.world.clone();
    assert_eq!(
        f.world
            .reclaim_travel_cargo(cargo, "free", "seen", f.destination),
        Err(WorldError::InvalidMovement)
    );
    assert_eq!(f.world, before);
    roundtrip(&f.world);
}

#[test]
fn a_carrier_released_at_the_origin_reclaims_into_the_purse() {
    let (mut f, cargo) = detained();
    f.world.set_tick(Tick::new(2)).unwrap();
    f.world
        .apply_status(status("free", 2, LifeChange::Released))
        .unwrap();
    f.world.apply_relocation(relocation("home", 2, A)).unwrap();
    f.world
        .reclaim_travel_cargo(cargo, "free", "home", f.purse)
        .unwrap();
    assert_eq!(
        balance(&f.world, f.purse, FOOD),
        [q(40), zero(), zero(), zero()],
        "release plus confirmed position at the origin returns the purse"
    );
    assert_eq!(
        f.world
            .economy()
            .ledger
            .iter()
            .filter(|entry| entry.operation == "cargo_reclaim_local")
            .count(),
        1
    );
    roundtrip(&f.world);
}

#[test]
fn reclaiming_needs_release_then_position_evidence() {
    // Still detained: no release recorded.
    let (mut f, cargo) = detained();
    f.world.set_tick(Tick::new(2)).unwrap();
    f.world.apply_relocation(relocation("seen", 2, B)).unwrap();
    let before = f.world.clone();
    for release in ["never", "held", "seen"] {
        assert_eq!(
            f.world
                .reclaim_travel_cargo(cargo, release, "seen", f.destination),
            Err(WorldError::InvalidReference),
            "{release} is not a recorded release of the carrier"
        );
    }
    assert_eq!(f.world, before);

    // Released, but no relocation confirms where.
    let (mut f, cargo) = detained();
    f.world.set_tick(Tick::new(2)).unwrap();
    f.world
        .apply_status(status("free", 2, LifeChange::Released))
        .unwrap();
    let before = f.world.clone();
    for evidence in ["never", "spawn:1", "free"] {
        assert_eq!(
            f.world
                .reclaim_travel_cargo(cargo, "free", evidence, f.destination),
            Err(WorldError::InvalidReference),
            "{evidence} does not confirm a site after the release"
        );
    }
    assert_eq!(f.world, before);

    // A release recorded before the detention does not count.
    let mut f = fixture();
    let cargo = depart(&mut f);
    f.world.set_tick(Tick::new(1)).unwrap();
    f.world
        .apply_status(status("early", 1, LifeChange::Released))
        .unwrap();
    f.world
        .apply_status(status("held", 1, LifeChange::Detained))
        .unwrap();
    f.world.set_tick(Tick::new(2)).unwrap();
    f.world.apply_relocation(relocation("seen", 2, B)).unwrap();
    let before = f.world.clone();
    assert_eq!(
        f.world
            .reclaim_travel_cargo(cargo, "early", "seen", f.destination),
        Err(WorldError::InvalidReference)
    );
    assert_eq!(f.world, before);
}

#[test]
fn reclaiming_needs_an_owned_account_at_the_confirmed_site() {
    let (mut f, cargo) = detained();
    f.world.set_tick(Tick::new(3)).unwrap();
    f.world
        .apply_status(status("free", 3, LifeChange::Released))
        .unwrap();
    f.world.apply_relocation(relocation("seen", 3, B)).unwrap();
    let before = f.world.clone();
    for wrong in [f.elsewhere, f.other_at_b, f.purse] {
        assert_eq!(
            f.world.reclaim_travel_cargo(cargo, "free", "seen", wrong),
            Err(WorldError::InvalidMovement),
            "account {wrong:?}"
        );
    }
    // Moved on since: the evidence no longer names where the carrier is.
    f.world.set_tick(Tick::new(4)).unwrap();
    f.world.apply_relocation(relocation("later", 4, C)).unwrap();
    assert_eq!(
        f.world
            .reclaim_travel_cargo(cargo, "free", "seen", f.destination),
        Err(WorldError::InvalidMovement)
    );
    // Re-detained: no reclaim while in custody, even with fresh evidence.
    f.world.set_tick(Tick::new(5)).unwrap();
    f.world.apply_relocation(relocation("back", 5, B)).unwrap();
    f.world
        .apply_status(status("again", 5, LifeChange::Detained))
        .unwrap();
    let before_again = f.world.clone();
    assert_eq!(
        f.world
            .reclaim_travel_cargo(cargo, "free", "back", f.destination),
        Err(WorldError::Busy)
    );
    assert_eq!(f.world, before_again);
    let _ = before;
}

#[test]
fn cargo_retained_by_death_is_not_reclaimed() {
    let mut f = fixture();
    let cargo = depart(&mut f);
    f.world.set_tick(Tick::new(1)).unwrap();
    f.world
        .apply_status(status("died", 1, LifeChange::Dead))
        .unwrap();
    let before = f.world.clone();
    assert_eq!(
        f.world
            .reclaim_travel_cargo(cargo, "died", "spawn:1", f.purse),
        Err(WorldError::InvalidMovement),
        "an estate rule, not a reclaim, must settle a dead carrier's cargo"
    );
    assert_eq!(f.world, before);
}

#[test]
fn tampered_reclaims_are_refused_at_load() {
    let (mut f, cargo) = detained();
    f.world.set_tick(Tick::new(3)).unwrap();
    f.world
        .apply_status(status("free", 3, LifeChange::Released))
        .unwrap();
    f.world.apply_relocation(relocation("seen", 3, B)).unwrap();
    f.world
        .reclaim_travel_cargo(cargo, "free", "seen", f.destination)
        .unwrap();
    let json = serde_json::to_value(&f.world).unwrap();
    let path = |value: &mut serde_json::Value| {
        value["economy"]["travel_cargo"][cargo.to_string()]["status"].clone()
    };
    let mut probe = json.clone();
    assert_eq!(path(&mut probe)["kind"], "reclaimed");
    for (field, forged) in [
        ("release", serde_json::json!("held")),
        ("release", serde_json::json!("missing")),
        ("relocation", serde_json::json!("spawn:1")),
    ] {
        let mut value = json.clone();
        value["economy"]["travel_cargo"][cargo.to_string()]["status"][field] = forged.clone();
        assert!(
            serde_json::from_value::<World>(value).is_err(),
            "{field} = {forged}"
        );
    }
    assert!(serde_json::from_value::<World>(json).is_ok());
}

#[test]
fn an_earlier_custody_episode_does_not_release_this_cargo() {
    let mut f = fixture();
    // Detained and released before the trip: a real (changed) release.
    f.world
        .apply_status(status("old-held", 0, LifeChange::Detained))
        .unwrap();
    f.world
        .apply_status(status("old-free", 0, LifeChange::Released))
        .unwrap();
    let cargo = depart(&mut f);
    f.world.set_tick(Tick::new(1)).unwrap();
    f.world
        .apply_status(status("held", 1, LifeChange::Detained))
        .unwrap();
    f.world.set_tick(Tick::new(2)).unwrap();
    f.world.apply_relocation(relocation("seen", 2, B)).unwrap();
    let before = f.world.clone();
    assert_eq!(
        f.world
            .reclaim_travel_cargo(cargo, "old-free", "seen", f.destination),
        Err(WorldError::InvalidReference),
        "a release that precedes the retaining detention proves nothing"
    );
    assert_eq!(f.world, before);
}

#[test]
fn a_carrier_who_dies_after_release_cannot_reclaim() {
    let (mut f, cargo) = detained();
    f.world.set_tick(Tick::new(2)).unwrap();
    f.world
        .apply_status(status("free", 2, LifeChange::Released))
        .unwrap();
    f.world.apply_relocation(relocation("seen", 2, B)).unwrap();
    f.world.set_tick(Tick::new(3)).unwrap();
    f.world
        .apply_status(status("died", 3, LifeChange::Dead))
        .unwrap();
    let before = f.world.clone();
    for release in ["free", "died"] {
        assert!(
            f.world
                .reclaim_travel_cargo(cargo, release, "seen", f.destination)
                .is_err(),
            "release evidence {release}: a dead carrier reclaims nothing"
        );
    }
    assert_eq!(f.world, before);
}

#[test]
fn only_a_release_counts_as_release_evidence() {
    let (mut f, cargo) = detained();
    for (input_id, at, change) in [
        ("free", 2, LifeChange::Released),
        ("held-again", 3, LifeChange::Detained),
        ("free-again", 4, LifeChange::Released),
    ] {
        f.world.set_tick(Tick::new(at)).unwrap();
        f.world.apply_status(status(input_id, at, change)).unwrap();
    }
    f.world.apply_relocation(relocation("seen", 4, B)).unwrap();
    let before = f.world.clone();
    assert_eq!(
        f.world
            .reclaim_travel_cargo(cargo, "held-again", "seen", f.destination),
        Err(WorldError::InvalidReference),
        "a later detention is not a release"
    );
    assert_eq!(f.world, before);
    f.world
        .reclaim_travel_cargo(cargo, "free-again", "seen", f.destination)
        .unwrap();
    roundtrip(&f.world);
}
