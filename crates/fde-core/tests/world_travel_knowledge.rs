//! Stage 2 travel slice 2: recorded opportunity knowledge. Core never derives
//! a record from world state; absence, staleness, unsupported, temporarily
//! unavailable and known zero stay distinct, and one observer's knowledge
//! never leaks into another's.
use std::collections::BTreeMap;

use fde_core::{
    economy::Economy,
    institutions::{GovernancePolicy, Institutions, Organization},
    justice::{Justice, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig, DecisionWeights, Individual},
    resources::Catalogue,
    world::{
        OpportunityKind, OpportunityKnowledge, OpportunityRecord, RecordedAvailability, World,
        WorldError,
    },
};
use fde_types::{LocationId, OrganizationId, PersonId, Tick};

const ADA: PersonId = PersonId(1);
const BEA: PersonId = PersonId(2);
const ORG: OrganizationId = OrganizationId(3);
const TOWN: LocationId = LocationId(2);

fn world() -> World {
    let people = BTreeMap::from([
        (ADA, Individual::new(ADA, "Ada")),
        (BEA, Individual::new(BEA, "Bea")),
    ]);
    World::new(
        Tick::ZERO,
        people,
        Economy::new(Catalogue::new(1)),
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
}

fn record(
    input_id: &str,
    observer: PersonId,
    kind: OpportunityKind,
    subject: &str,
    availability: RecordedAvailability,
    at: u64,
    expires: u64,
) -> OpportunityRecord {
    OpportunityRecord {
        schema_version: 1,
        input_id: input_id.into(),
        observer,
        site: TOWN,
        kind,
        subject: subject.into(),
        availability,
        observed_at: Tick::new(at),
        expires_at: Tick::new(expires),
        source: "host".into(),
        proof: format!("proof:{input_id}"),
    }
}

fn roundtrip(world: &World) {
    let json = serde_json::to_string(world).unwrap();
    let loaded: World = serde_json::from_str(&json).unwrap();
    assert_eq!(&loaded, world);
    assert_eq!(serde_json::to_string(&loaded).unwrap(), json);
}

#[test]
fn absence_is_not_recorded_rather_than_known_zero() {
    let world = world();
    assert_eq!(
        world.opportunity_knowledge(ADA, TOWN, OpportunityKind::Service, "market-stall"),
        OpportunityKnowledge::NotRecorded
    );
    assert!(world.known_opportunities(ADA, TOWN).is_empty());
    let json = serde_json::to_value(&world).unwrap();
    assert!(
        json.get("knowledge").is_none(),
        "empty knowledge is omitted"
    );
}

#[test]
fn a_record_is_current_until_it_expires_then_stale() {
    let mut world = world();
    let job = record(
        "k1",
        ADA,
        OpportunityKind::Job,
        "mill",
        RecordedAvailability::Known { capacity: 2 },
        0,
        5,
    );
    assert_eq!(world.apply_opportunity_record(job.clone()), Ok(true));
    assert_eq!(
        world.opportunity_knowledge(ADA, TOWN, OpportunityKind::Job, "mill"),
        OpportunityKnowledge::Current(job.clone())
    );
    world.set_tick(Tick::new(5)).unwrap();
    assert_eq!(
        world.opportunity_knowledge(ADA, TOWN, OpportunityKind::Job, "mill"),
        OpportunityKnowledge::Current(job.clone()),
        "expires_at is inclusive"
    );
    world.set_tick(Tick::new(6)).unwrap();
    assert_eq!(
        world.opportunity_knowledge(ADA, TOWN, OpportunityKind::Job, "mill"),
        OpportunityKnowledge::Stale(job)
    );
    assert!(
        world.known_opportunities(ADA, TOWN).is_empty(),
        "stale records are not offered as current knowledge"
    );
    roundtrip(&world);
}

#[test]
fn availability_states_stay_distinct() {
    let mut world = world();
    let states = [
        ("a", "zero", RecordedAvailability::Known { capacity: 0 }),
        ("b", "open", RecordedAvailability::Known { capacity: 3 }),
        ("c", "unknown", RecordedAvailability::Unknown),
        ("d", "unsupported", RecordedAvailability::Unsupported),
        ("e", "closed", RecordedAvailability::TemporarilyUnavailable),
    ];
    for (input, subject, availability) in states.clone() {
        world
            .apply_opportunity_record(record(
                input,
                ADA,
                OpportunityKind::Service,
                subject,
                availability,
                0,
                9,
            ))
            .unwrap();
    }
    for (_, subject, availability) in states {
        let OpportunityKnowledge::Current(found) =
            world.opportunity_knowledge(ADA, TOWN, OpportunityKind::Service, subject)
        else {
            panic!("{subject} should be current");
        };
        assert_eq!(found.availability, availability);
    }
    roundtrip(&world);
}

#[test]
fn knowledge_belongs_to_its_observer() {
    let mut world = world();
    world
        .apply_opportunity_record(record(
            "bea-knows",
            BEA,
            OpportunityKind::Market,
            "fair",
            RecordedAvailability::Known { capacity: 1 },
            0,
            9,
        ))
        .unwrap();
    assert_eq!(
        world.opportunity_knowledge(ADA, TOWN, OpportunityKind::Market, "fair"),
        OpportunityKnowledge::NotRecorded
    );
    assert!(world.known_opportunities(ADA, TOWN).is_empty());
    assert_eq!(world.known_opportunities(BEA, TOWN).len(), 1);
}

#[test]
fn a_later_observation_supersedes_and_listing_is_ordered() {
    let mut world = world();
    world
        .apply_opportunity_record(record(
            "r1",
            ADA,
            OpportunityKind::Route,
            "road-ab",
            RecordedAvailability::Known { capacity: 1 },
            0,
            9,
        ))
        .unwrap();
    world
        .apply_opportunity_record(record(
            "s1",
            ADA,
            OpportunityKind::Service,
            "stall",
            RecordedAvailability::Known { capacity: 1 },
            0,
            9,
        ))
        .unwrap();
    world.set_tick(Tick::new(2)).unwrap();
    let closed = record(
        "r2",
        ADA,
        OpportunityKind::Route,
        "road-ab",
        RecordedAvailability::TemporarilyUnavailable,
        2,
        9,
    );
    world.apply_opportunity_record(closed.clone()).unwrap();
    assert_eq!(
        world.opportunity_knowledge(ADA, TOWN, OpportunityKind::Route, "road-ab"),
        OpportunityKnowledge::Current(closed)
    );
    let listed: Vec<_> = world
        .known_opportunities(ADA, TOWN)
        .into_iter()
        .map(|record| record.input_id.clone())
        .collect();
    assert_eq!(listed, vec!["s1".to_string(), "r2".to_string()]);
    roundtrip(&world);
}

#[test]
fn records_are_idempotent_and_conflicts_are_refused() {
    let mut world = world();
    let job = record(
        "k1",
        ADA,
        OpportunityKind::Job,
        "mill",
        RecordedAvailability::Unknown,
        0,
        5,
    );
    assert_eq!(world.apply_opportunity_record(job.clone()), Ok(true));
    let before = world.clone();
    assert_eq!(world.apply_opportunity_record(job.clone()), Ok(false));
    let changed = OpportunityRecord {
        expires_at: Tick::new(6),
        ..job
    };
    assert_eq!(
        world.apply_opportunity_record(changed),
        Err(WorldError::ConflictingInput)
    );
    assert_eq!(world, before);
}

#[test]
fn malformed_records_change_nothing() {
    let mut world = world();
    world.set_tick(Tick::new(3)).unwrap();
    let base = record(
        "k1",
        ADA,
        OpportunityKind::Job,
        "mill",
        RecordedAvailability::Unknown,
        3,
        5,
    );
    let cases = vec![
        (
            "past observation",
            OpportunityRecord {
                observed_at: Tick::new(2),
                ..base.clone()
            },
        ),
        (
            "future observation",
            OpportunityRecord {
                observed_at: Tick::new(4),
                ..base.clone()
            },
        ),
        (
            "expiry before observation",
            OpportunityRecord {
                expires_at: Tick::new(2),
                ..base.clone()
            },
        ),
        (
            "empty input id",
            OpportunityRecord {
                input_id: " ".into(),
                ..base.clone()
            },
        ),
        (
            "empty subject",
            OpportunityRecord {
                subject: "".into(),
                ..base.clone()
            },
        ),
        (
            "empty source",
            OpportunityRecord {
                source: "".into(),
                ..base.clone()
            },
        ),
        (
            "empty proof",
            OpportunityRecord {
                proof: "".into(),
                ..base.clone()
            },
        ),
        (
            "unknown observer",
            OpportunityRecord {
                observer: PersonId(99),
                ..base.clone()
            },
        ),
        (
            "wrong schema",
            OpportunityRecord {
                schema_version: 2,
                ..base.clone()
            },
        ),
    ];
    for (name, bad) in cases {
        let mut candidate = world.clone();
        assert_eq!(
            candidate.apply_opportunity_record(bad),
            Err(WorldError::InvalidObservation),
            "{name}"
        );
        assert_eq!(
            candidate, world,
            "{name}: rejected record mutated the World"
        );
    }
    let single_tick = OpportunityRecord {
        expires_at: Tick::new(3),
        ..base
    };
    assert_eq!(world.apply_opportunity_record(single_tick), Ok(true));
}

#[test]
fn tampered_knowledge_is_refused_at_load() {
    let mut world = world();
    world
        .apply_opportunity_record(record(
            "k1",
            ADA,
            OpportunityKind::Job,
            "mill",
            RecordedAvailability::Unknown,
            0,
            5,
        ))
        .unwrap();
    let json = serde_json::to_value(&world).unwrap();
    let mut future = json.clone();
    future["knowledge"]["records"][0]["observed_at"] = serde_json::json!(7);
    assert!(serde_json::from_value::<World>(future).is_err());
    let mut stranger = json.clone();
    stranger["knowledge"]["records"][0]["observer"] = serde_json::json!(99);
    assert!(serde_json::from_value::<World>(stranger).is_err());
    let mut null = json.clone();
    null["knowledge"] = serde_json::Value::Null;
    assert!(serde_json::from_value::<World>(null).is_err());
    assert!(serde_json::from_value::<World>(json).is_ok());
}
