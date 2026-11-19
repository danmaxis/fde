//! Stage 2 travel slice 4: the runtime's destination decision is an ordered,
//! proven input. Core validates invariants only (life, custody, idleness,
//! current recorded route knowledge, an open route and a funded purse) and
//! starts the journey in the same transaction. It never scores or chooses.
use std::collections::BTreeMap;

use fde_core::{
    economy::{AccountId, AccountOwner, Economy, StockLocation},
    institutions::{GovernancePolicy, Institutions, Organization},
    justice::{Justice, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig, DecisionWeights, Individual},
    resources::{Catalogue, ResourceDefinition},
    world::{
        CargoLine, CargoStatus, CurrentPosition, DestinationDecision, DestinationReason,
        LifeChange, MovementAuthority, OpportunityKind, OpportunityRecord, RecordedAvailability,
        RelocationObservation, RouteAvailability, RouteObservation, StatusObservation,
        TravelCargoRequest, TravelCost, TravelOutcome, World, WorldError,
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
const ROUTE: &str = "road-ab";

fn q(units: i64) -> Quantity {
    Quantity::from_scaled(units * 1_000).unwrap()
}

struct Fixture {
    world: World,
    purse: AccountId,
    poor: AccountId,
    destination: AccountId,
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
    let poor = economy
        .create_account(AccountOwner::Person(PERSON), Some(StockLocation(A.0)))
        .unwrap();
    let destination = economy
        .create_account(AccountOwner::Person(PERSON), Some(StockLocation(B.0)))
        .unwrap();
    economy
        .initialize(purse, CREDITS, q(200), "initial")
        .unwrap();
    economy.initialize(purse, FOOD, q(40), "initial").unwrap();
    let people = BTreeMap::from([
        (PERSON, Individual::new(PERSON, "Ada")),
        (OTHER, Individual::new(OTHER, "Bea")),
    ]);
    let mut world = World::new(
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
    .unwrap()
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
        .apply_route_observation(RouteObservation {
            input_id: "route:ab".into(),
            route_id: ROUTE.into(),
            from: A,
            to: B,
            path: vec![A, B],
            duration: 2,
            costs: vec![TravelCost {
                resource: CREDITS,
                amount: q(5),
            }],
            fees: vec![],
            status: RouteAvailability::Open,
            schema_version: 1,
            observed_at: Tick::ZERO,
            expires_at: Tick::new(50),
            source: "test".into(),
            proof: "test:route".into(),
        })
        .unwrap();
    Fixture {
        world,
        purse,
        poor,
        destination,
    }
}

fn knowledge(
    input_id: &str,
    observer: PersonId,
    availability: RecordedAvailability,
    at: u64,
    expires_at: u64,
) -> OpportunityRecord {
    OpportunityRecord {
        schema_version: 1,
        input_id: input_id.into(),
        observer,
        site: B,
        kind: OpportunityKind::Route,
        subject: ROUTE.into(),
        availability,
        observed_at: Tick::new(at),
        expires_at: Tick::new(expires_at),
        source: "host".into(),
        proof: format!("host:{input_id}"),
    }
}

fn open() -> RecordedAvailability {
    RecordedAvailability::Known { capacity: 1 }
}

/// A fixture whose actor knows the route through tick 5.
fn known() -> Fixture {
    let mut f = fixture();
    f.world
        .apply_opportunity_record(knowledge("k1", PERSON, open(), 0, 5))
        .unwrap();
    f
}

fn decision(f: &Fixture, input_id: &str, at: u64) -> DestinationDecision {
    DestinationDecision {
        schema_version: 1,
        input_id: input_id.into(),
        actor: PERSON,
        site: B,
        route_id: ROUTE.into(),
        purse: f.purse,
        cargo: None,
        chosen_at: Tick::new(at),
        reason: DestinationReason::Urgency,
        source: "runtime".into(),
        proof: format!("runtime:{input_id}"),
    }
}

fn roundtrip(world: &World) {
    let json = serde_json::to_string(world).unwrap();
    let loaded: World = serde_json::from_str(&json).unwrap();
    assert_eq!(&loaded, world);
    assert_eq!(serde_json::to_string(&loaded).unwrap(), json);
}

fn refused(world: &mut World, decision: DestinationDecision, error: WorldError, why: &str) {
    let before = world.clone();
    assert_eq!(
        world.apply_destination_decision(decision),
        Err(error),
        "{why}"
    );
    assert_eq!(*world, before, "{why}: a refused decision changes nothing");
}

#[test]
fn an_accepted_decision_departs_in_the_same_transaction() {
    let mut f = known();
    f.world.set_tick(Tick::new(3)).unwrap();
    let receipt = f
        .world
        .apply_destination_decision(decision(&f, "d1", 3))
        .unwrap();
    let TravelOutcome::Started { journey_id, eta } = receipt.outcome else {
        panic!("expected a started journey, got {:?}", receipt.outcome);
    };
    assert_eq!(eta, Tick::new(5));
    assert_eq!(receipt.route_record, "k1");
    assert_eq!(receipt.cargo_id, None);
    assert_eq!(receipt.decision, decision(&f, "d1", 3));
    let journey = &f.world.journeys()[&journey_id];
    assert_eq!((journey.actor, journey.to), (PERSON, B));
    assert_eq!(journey.started_at, Tick::new(3));
    assert_eq!(
        f.world.current_position(PERSON),
        Some(CurrentPosition::InTransit { journey_id })
    );
    let travel = f.world.travel_receipts().last().unwrap();
    assert_eq!(travel.account, f.purse, "the decision's purse pays the leg");
    assert_eq!(
        f.world
            .economy()
            .try_balance(f.purse, CREDITS)
            .unwrap()
            .available,
        q(195)
    );
    assert_eq!(f.world.destination_decisions(), &[receipt]);
    roundtrip(&f.world);
}

#[test]
fn a_decision_can_carry_a_purse() {
    let mut f = known();
    let mut d = decision(&f, "d1", 0);
    d.cargo = Some(TravelCargoRequest {
        purse: f.purse,
        destination_account: f.destination,
        lines: vec![CargoLine {
            resource: FOOD,
            quantity: q(25),
        }],
    });
    let receipt = f.world.apply_destination_decision(d.clone()).unwrap();
    let cargo = receipt.cargo_id.expect("cargo departs with the journey");
    assert_eq!(
        f.world.travel_cargo()[&cargo].status,
        CargoStatus::InTransit
    );
    let food = f.world.economy().try_balance(f.purse, FOOD).unwrap();
    assert_eq!((food.available, food.in_transit), (q(15), q(25)));
    roundtrip(&f.world);

    let mut f = known();
    let mut mismatched = d;
    mismatched.cargo.as_mut().unwrap().purse = f.poor;
    refused(
        &mut f.world,
        mismatched,
        WorldError::InvalidMovement,
        "the carried purse must be the purse that pays the leg",
    );
}

#[test]
fn route_knowledge_must_be_current_positive_and_the_actors_own() {
    let mut f = fixture();
    let d = decision(&f, "d1", 0);
    refused(
        &mut f.world,
        d,
        WorldError::InvalidRoute,
        "no record at all",
    );

    f.world
        .apply_opportunity_record(knowledge("theirs", OTHER, open(), 0, 9))
        .unwrap();
    let d = decision(&f, "d1", 0);
    refused(
        &mut f.world,
        d,
        WorldError::InvalidRoute,
        "another observer's record never answers for the actor",
    );

    for (input_id, availability) in [
        ("zero", RecordedAvailability::Known { capacity: 0 }),
        ("unknown", RecordedAvailability::Unknown),
        ("unsupported", RecordedAvailability::Unsupported),
        ("down", RecordedAvailability::TemporarilyUnavailable),
    ] {
        let mut f = fixture();
        f.world
            .apply_opportunity_record(knowledge(input_id, PERSON, availability, 0, 9))
            .unwrap();
        for reason in [DestinationReason::Urgency, DestinationReason::Emergency] {
            let mut d = decision(&f, "d1", 0);
            d.reason = reason;
            refused(
                &mut f.world,
                d,
                WorldError::InvalidRoute,
                &format!("{input_id} under {reason:?}"),
            );
        }
    }

    // Stale: current through tick 5 inclusive, refused at tick 6, even in an
    // emergency, which bypasses only the runtime's cooldown.
    let mut f = known();
    f.world.set_tick(Tick::new(6)).unwrap();
    let mut d = decision(&f, "d1", 6);
    d.reason = DestinationReason::Emergency;
    refused(&mut f.world, d, WorldError::InvalidRoute, "stale record");

    // Superseded: a later record for the same route wins.
    let mut f = known();
    f.world.set_tick(Tick::new(1)).unwrap();
    f.world
        .apply_opportunity_record(knowledge(
            "k2",
            PERSON,
            RecordedAvailability::TemporarilyUnavailable,
            1,
            9,
        ))
        .unwrap();
    let d = decision(&f, "d1", 1);
    refused(
        &mut f.world,
        d,
        WorldError::InvalidRoute,
        "the latest record supersedes the open one",
    );
}

#[test]
fn custody_death_and_engagement_refuse_without_change() {
    for change in [LifeChange::Detained, LifeChange::Dead] {
        let mut f = known();
        f.world
            .apply_status(StatusObservation {
                input_id: "s1".into(),
                subject: PERSON,
                observed_at: Tick::ZERO,
                change,
                source: "host".into(),
                proof: "p".into(),
            })
            .unwrap();
        let d = decision(&f, "d1", 0);
        refused(&mut f.world, d, WorldError::Busy, &format!("{change:?}"));
    }

    let mut f = known();
    f.world.start_travel_at(PERSON, ROUTE, f.purse).unwrap();
    let d = decision(&f, "d1", 0);
    refused(&mut f.world, d, WorldError::Busy, "an active journey");
}

#[test]
fn the_route_and_purse_must_serve_the_decided_site() {
    let mut f = known();
    let mut d = decision(&f, "d1", 0);
    d.site = LocationId(9);
    refused(
        &mut f.world,
        d,
        WorldError::InvalidRoute,
        "the route does not lead to the decided site",
    );

    // Knowledge alone never redirects a route: the actor's record claims the
    // route serves site 9, but the observed route ends at B.
    let mut misled = knowledge("k9", PERSON, open(), 0, 9);
    misled.site = LocationId(9);
    f.world.apply_opportunity_record(misled).unwrap();
    let mut d = decision(&f, "d1", 0);
    d.site = LocationId(9);
    refused(
        &mut f.world,
        d,
        WorldError::InvalidRoute,
        "the observed route does not reach the recorded site",
    );

    let mut d = decision(&f, "d1", 0);
    d.route_id = "nowhere".into();
    refused(&mut f.world, d, WorldError::InvalidRoute, "unknown route");

    let mut d = decision(&f, "d1", 0);
    d.purse = f.destination;
    refused(
        &mut f.world,
        d,
        WorldError::InvalidMovement,
        "a purse away from the origin",
    );

    let d = DestinationDecision {
        purse: f.poor,
        ..decision(&f, "d1", 0)
    };
    let before = f.world.clone();
    assert!(
        matches!(
            f.world.apply_destination_decision(d),
            Err(WorldError::Economy(_))
        ),
        "an unfunded purse cannot pay the leg"
    );
    assert_eq!(f.world, before);
}

#[test]
fn malformed_decisions_are_refused() {
    let f = known();
    let mut cases = Vec::new();
    let mut d = decision(&f, "d1", 0);
    d.schema_version = 2;
    cases.push((d, "unknown schema"));
    let mut d = decision(&f, "d1", 0);
    d.chosen_at = Tick::new(1);
    cases.push((d, "not chosen at the current tick"));
    let mut d = decision(&f, " ", 0);
    d.input_id = " ".into();
    cases.push((d, "blank input id"));
    let mut d = decision(&f, "d1", 0);
    d.source = String::new();
    cases.push((d, "blank source"));
    let mut d = decision(&f, "d1", 0);
    d.proof = String::new();
    cases.push((d, "blank proof"));
    let mut d = decision(&f, "d1", 0);
    d.actor = PersonId(99);
    cases.push((d, "unknown actor"));
    for (d, why) in cases {
        let mut f = known();
        refused(&mut f.world, d, WorldError::InvalidObservation, why);
    }
}

#[test]
fn decisions_are_idempotent_by_input_id() {
    let mut f = known();
    let first = f
        .world
        .apply_destination_decision(decision(&f, "d1", 0))
        .unwrap();
    let after = f.world.clone();
    assert_eq!(
        f.world.apply_destination_decision(decision(&f, "d1", 0)),
        Ok(first),
        "an identical resend returns the stored receipt"
    );
    assert_eq!(f.world, after, "and changes nothing");
    let mut conflicting = decision(&f, "d1", 0);
    conflicting.reason = DestinationReason::Emergency;
    refused(
        &mut f.world,
        conflicting,
        WorldError::ConflictingInput,
        "same input id, different payload",
    );
}

#[test]
fn a_native_observed_actor_gets_a_pending_request_and_no_purse() {
    let mut f = known();
    f.world
        .set_movement_authority(PERSON, MovementAuthority::NativeObserved)
        .unwrap();
    let receipt = f
        .world
        .apply_destination_decision(decision(&f, "d1", 0))
        .unwrap();
    assert_eq!(
        receipt.outcome,
        TravelOutcome::PendingNativeConfirmation {
            route_id: ROUTE.into()
        }
    );
    assert!(f.world.journeys().is_empty());
    roundtrip(&f.world);
}

#[test]
fn tampered_decisions_are_refused_at_load() {
    let mut f = known();
    f.world
        .apply_destination_decision(decision(&f, "d1", 0))
        .unwrap();
    let json = serde_json::to_value(&f.world).unwrap();
    let tamper = |edit: &dyn Fn(&mut serde_json::Value)| {
        let mut value = json.clone();
        edit(&mut value["destination_decisions"][0]);
        serde_json::from_value::<World>(value).is_err()
    };
    assert!(tamper(&|d| d["decision"]["site"] = 9.into()), "site");
    assert!(
        tamper(&|d| d["route_record"] = "missing".into()),
        "unrecorded knowledge"
    );
    assert!(
        tamper(&|d| d["knowledge_before"] = 0.into()),
        "a watermark that hides the relied-on record"
    );
    assert!(
        tamper(&|d| d["knowledge_before"] = 2.into()),
        "a watermark beyond the recorded knowledge"
    );
    assert!(
        tamper(&|d| d["outcome"]["journey_id"] = 77.into()),
        "unknown journey"
    );
    assert!(
        tamper(&|d| d["decision"]["chosen_at"] = 6.into()),
        "chosen after the world's clock / outside the record"
    );
    let mut value = json.clone();
    let first = value["destination_decisions"][0].clone();
    value["destination_decisions"]
        .as_array_mut()
        .unwrap()
        .push(first);
    assert!(
        serde_json::from_value::<World>(value).is_err(),
        "duplicate input id"
    );
    let mut value = json;
    value["destination_decisions"] = serde_json::Value::Null;
    assert!(
        serde_json::from_value::<World>(value).is_err(),
        "explicit null is refused"
    );
}

#[test]
fn worlds_without_decisions_serialize_without_the_field() {
    let f = known();
    let json = serde_json::to_value(&f.world).unwrap();
    assert!(json.get("destination_decisions").is_none());
}

#[test]
fn later_knowledge_does_not_rewrite_an_accepted_decision() {
    let mut f = known();
    let receipt = f
        .world
        .apply_destination_decision(decision(&f, "d1", 0))
        .unwrap();
    assert_eq!(receipt.knowledge_before, 1);
    // The same tick, after the decision: the route closes for the actor.
    f.world
        .apply_opportunity_record(knowledge(
            "k2",
            PERSON,
            RecordedAvailability::TemporarilyUnavailable,
            0,
            9,
        ))
        .unwrap();
    assert_eq!(f.world.destination_decisions(), &[receipt]);
    roundtrip(&f.world);
}
