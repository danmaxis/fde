use std::collections::BTreeMap;

use fde_core::{
    economy::Economy,
    institutions::{
        AuthorizationRequest, GovernancePolicy, Institutions, LifecycleMode, Organization,
    },
    justice::{Justice, LegalProfile},
    people::{
        ActionTemplateConfig, DecisionConfig, Individual, LegalStatus, ReputationCause,
        ReputationChange,
    },
    resources::Catalogue,
    world::{
        InternalGroupFormationRequest, InternalGroupReceipt, LifeChange, StatusObservation, World,
    },
};
use fde_types::{OrganizationId, PersonId, Tick};

const PARENT: OrganizationId = OrganizationId(1);
const LEADER: PersonId = PersonId(1);
const MEMBER: PersonId = PersonId(2);
const VOTER: PersonId = PersonId(3);
const OTHER: PersonId = PersonId(4);

fn council_world(detained_before_creation: &[PersonId]) -> World {
    council_world_with_reputation(detained_before_creation, None)
}

fn council_world_with_reputation(
    detained_before_creation: &[PersonId],
    leader_reputation: Option<i16>,
) -> World {
    let mut parent = Organization::new(
        PARENT,
        "Council",
        GovernancePolicy::Council {
            quorum: 2,
            majority: 2,
        },
    )
    .unwrap();
    parent.set_lifecycle_mode(LifecycleMode::InternalOnly);
    for person in [LEADER, MEMBER, VOTER, OTHER] {
        parent.add_member(person, Tick::ZERO).unwrap();
    }

    let mut people = BTreeMap::new();
    for (id, name) in [
        (LEADER, "Leader"),
        (MEMBER, "Member"),
        (VOTER, "Voter"),
        (OTHER, "Other"),
    ] {
        let mut person = Individual::new(id, name);
        person.relations.membership = Some(PARENT);
        if detained_before_creation.contains(&id) {
            person.legal_status = LegalStatus::Detained { since: Tick::ZERO };
            person.last_event_tick = Some(Tick::ZERO);
        }
        if id == LEADER
            && let Some(delta) = leader_reputation
        {
            person
                .adjust_reputation(ReputationChange::new(
                    PARENT,
                    delta,
                    ReputationCause::Support,
                    VOTER,
                    100,
                    Tick::ZERO,
                ))
                .unwrap();
        }
        people.insert(id, person);
    }

    World::new(
        Tick::ZERO,
        people,
        Economy::new(Catalogue::new(1)),
        Institutions::new([parent]).unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
    )
    .unwrap()
}

fn request() -> InternalGroupFormationRequest {
    InternalGroupFormationRequest {
        parent: PARENT,
        id: 501,
        name: "Council coalition".into(),
        leader: LEADER,
        members: vec![LEADER, MEMBER],
        authorization: AuthorizationRequest {
            actor: LEADER,
            local_scope: true,
            amount: 0,
            tick: Tick::ZERO,
            votes: vec![(LEADER, true, 1), (VOTER, true, 1)],
        },
        tick: Tick::ZERO,
    }
}

fn created_world() -> World {
    let mut world = council_world(&[]);
    world.create_internal_group(request()).unwrap();
    world
}

fn status_input(subject: PersonId, change: LifeChange, tick: Tick) -> StatusObservation {
    StatusObservation {
        input_id: format!("availability-{}-{}", subject.0, tick.get()),
        subject,
        observed_at: tick,
        change,
        source: "canonical host observation".into(),
        proof: "confirmed observation fixture".into(),
    }
}

fn forged_availability(subject: PersonId, change: LifeChange) -> serde_json::Value {
    let world = created_world();
    let mut person = world.people()[&subject].clone();
    match change {
        LifeChange::Dead => {
            let _ = person.die(Tick::ZERO).unwrap();
        }
        LifeChange::Detained => {
            let _ = person.detain(Tick::ZERO).unwrap();
        }
        LifeChange::Released => unreachable!("fixture only forges death or detention"),
    }
    person.validate().unwrap();
    let mut snapshot = serde_json::to_value(world).unwrap();
    snapshot["people"][subject.0.to_string()] = serde_json::to_value(person).unwrap();
    snapshot
}

#[test]
fn receipt_rejects_member_death_without_a_preceding_status_observation() {
    let original = created_world();
    original.validate().unwrap();
    assert_eq!(
        serde_json::from_value::<World>(serde_json::to_value(&original).unwrap()).unwrap(),
        original
    );
    let forged = forged_availability(MEMBER, LifeChange::Dead);
    assert!(serde_json::from_value::<World>(forged).is_err());
}

#[test]
fn receipt_rejects_council_voter_death_without_a_preceding_status_observation() {
    let original = created_world();
    original.validate().unwrap();
    assert_eq!(
        serde_json::from_value::<World>(serde_json::to_value(&original).unwrap()).unwrap(),
        original
    );
    let forged = forged_availability(VOTER, LifeChange::Dead);
    assert!(serde_json::from_value::<World>(forged).is_err());
}

#[test]
fn receipt_rejects_leader_detention_without_a_preceding_status_observation() {
    let original = created_world();
    original.validate().unwrap();
    assert_eq!(
        serde_json::from_value::<World>(serde_json::to_value(&original).unwrap()).unwrap(),
        original
    );
    let forged = forged_availability(LEADER, LifeChange::Detained);
    assert!(serde_json::from_value::<World>(forged).is_err());
}

#[test]
fn actual_post_creation_status_changes_preserve_the_historical_group_receipt() {
    let changes = [
        (MEMBER, LifeChange::Dead),
        (MEMBER, LifeChange::Detained),
        (VOTER, LifeChange::Dead),
        (LEADER, LifeChange::Dead),
        (LEADER, LifeChange::Detained),
        (VOTER, LifeChange::Detained),
    ];
    for tick in [Tick::ZERO, Tick::new(1)] {
        for (subject, change) in changes {
            let mut world = created_world();
            if tick > Tick::ZERO {
                world.set_tick(tick).unwrap();
            }
            world
                .apply_status(status_input(subject, change, tick))
                .unwrap();
            world.validate().unwrap();
            let restored: World =
                serde_json::from_value(serde_json::to_value(&world).unwrap()).unwrap();
            assert_eq!(restored, world, "{subject:?} {change:?} at {tick:?}");
        }
    }
}

#[test]
fn preexisting_nonleader_detention_is_allowed_but_leader_and_voter_detention_are_not() {
    let mut world = council_world(&[MEMBER]);
    let receipt = world.create_internal_group(request()).unwrap();
    assert_eq!(receipt.members, [LEADER, MEMBER]);

    for detained in [[LEADER].as_slice(), [VOTER].as_slice()] {
        let mut world = council_world(detained);
        let before = serde_json::to_value(&world).unwrap();
        assert!(world.create_internal_group(request()).is_err());
        assert_eq!(serde_json::to_value(&world).unwrap(), before);
    }
}

#[test]
fn same_tick_reputation_history_does_not_authorize_a_forged_earlier_support_value() {
    let mut world = council_world_with_reputation(&[], Some(-20));
    let leader = &world.people()[&LEADER];
    assert_eq!(leader.reputation_by_audience[&PARENT].score, -20);
    assert_eq!(leader.reputation_history.len(), 1);
    let event = &leader.reputation_history[0];
    assert_eq!((event.before, event.after), (0, -20));
    assert_eq!(
        (
            event.audience,
            event.source,
            event.confidence,
            event.cause,
            event.tick
        ),
        (PARENT, VOTER, 100, ReputationCause::Support, Tick::ZERO)
    );
    let snapshot = serde_json::to_value(&world).unwrap();
    let bootstrap = &snapshot["social_journal"]["bootstrap"][LEADER.0.to_string()];
    assert_eq!(
        bootstrap["reputation_by_audience"][PARENT.0.to_string()]["score"],
        -20
    );
    assert_eq!(
        bootstrap["reputation_history"],
        serde_json::to_value(&leader.reputation_history).unwrap()
    );
    assert_eq!(serde_json::from_value::<World>(snapshot).unwrap(), world);
    let receipt = world.create_internal_group(request()).unwrap();
    assert_eq!(receipt.support, 40);
    assert_eq!(
        serde_json::from_value::<World>(serde_json::to_value(&world).unwrap()).unwrap(),
        world
    );

    let mut forged = serde_json::to_value(&world).unwrap();
    for local in [true, false] {
        let history = if local {
            &mut forged["institutions"]["internal_groups"]["501"]["history"]
        } else {
            &mut forged["institutions"]["history"]
        };
        for entry in history.as_array_mut().unwrap() {
            let Some(payload) = entry
                .as_str()
                .unwrap()
                .strip_prefix("world_internal_group_created:")
            else {
                continue;
            };
            let mut receipt: InternalGroupReceipt = serde_json::from_str(payload).unwrap();
            receipt.support = 50;
            *entry = serde_json::json!(format!(
                "world_internal_group_created:{}",
                serde_json::to_string(&receipt).unwrap()
            ));
        }
    }
    assert!(serde_json::from_value::<World>(forged).is_err());
}
