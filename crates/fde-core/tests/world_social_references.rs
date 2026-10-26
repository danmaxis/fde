use std::collections::BTreeMap;

use fde_core::{
    economy::Economy,
    institutions::{GovernancePolicy, Institutions, Organization},
    justice::{Justice, LegalProfile},
    people::{
        ActionTemplateConfig, DecisionConfig, Individual, ReputationCause, ReputationChange,
        SocialChange,
    },
    resources::Catalogue,
    world::{World, WorldError},
};
use fde_types::{OrganizationId, PersonId, Tick};

const LIVE_ORG: OrganizationId = OrganizationId(1);
const DISSOLVED_ORG: OrganizationId = OrganizationId(2);
const GHOST_ORG: OrganizationId = OrganizationId(77);
const HOLDER: PersonId = PersonId(1);
const SOURCE: PersonId = PersonId(2);
const NOW: u64 = 5;

#[derive(Clone, Copy, Default)]
struct Spec<'a> {
    reputation: &'a [OrganizationId],
    social: &'a [OrganizationId],
    dissolved_org: bool,
    dead_holder: bool,
}

fn holder(spec: Spec) -> Individual {
    let mut person = Individual::new(HOLDER, "holder");
    for audience in spec.reputation {
        person
            .adjust_reputation(ReputationChange::new(
                *audience,
                30,
                ReputationCause::Evidence,
                SOURCE,
                80,
                Tick::new(NOW - 1),
            ))
            .unwrap();
    }
    for audience in spec.social {
        person
            .adjust_social_standing(SocialChange {
                audience: *audience,
                trust_delta: 20,
                fear_delta: -10,
                source: SOURCE,
                confidence: 70,
                cause: ReputationCause::Support,
                tick: Tick::new(NOW - 1),
            })
            .unwrap();
    }
    if spec.dead_holder {
        person.die(Tick::new(NOW)).unwrap();
    }
    person
}

fn compose(spec: Spec) -> Result<World, WorldError> {
    let mut orgs = vec![
        Organization::new(
            LIVE_ORG,
            "live org",
            GovernancePolicy::Decentralized { local_limit: 1 },
        )
        .unwrap(),
    ];
    if spec.dissolved_org {
        let mut gone = Organization::new(
            DISSOLVED_ORG,
            "dissolved org",
            GovernancePolicy::Decentralized { local_limit: 1 },
        )
        .unwrap();
        gone.dissolved = true;
        orgs.push(gone);
    }
    World::new(
        Tick::new(NOW),
        BTreeMap::from([
            (HOLDER, holder(spec)),
            (SOURCE, Individual::new(SOURCE, "source")),
        ]),
        Economy::new(Catalogue::new(1)),
        Institutions::new(orgs).unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
    )
}

#[test]
fn reputation_audience_must_be_an_existing_organization() {
    assert_eq!(
        compose(Spec {
            reputation: &[GHOST_ORG],
            ..Spec::default()
        }),
        Err(WorldError::MissingOrganization(GHOST_ORG))
    );
}

#[test]
fn social_audience_must_be_an_existing_organization() {
    assert_eq!(
        compose(Spec {
            social: &[GHOST_ORG],
            ..Spec::default()
        }),
        Err(WorldError::MissingOrganization(GHOST_ORG))
    );
}

#[test]
fn existing_audiences_are_accepted_with_provenance_and_history_preserved() {
    let world = compose(Spec {
        reputation: &[LIVE_ORG],
        social: &[LIVE_ORG],
        ..Spec::default()
    })
    .unwrap();
    let person = &world.people()[&HOLDER];
    let reputation = &person.reputation_by_audience[&LIVE_ORG];
    assert_eq!(reputation.score, 30);
    assert_eq!(reputation.source, SOURCE);
    assert_eq!(reputation.confidence, 80);
    assert_eq!(reputation.cause, ReputationCause::Evidence);
    assert_eq!(reputation.tick, Tick::new(NOW - 1));
    assert_eq!(person.reputation_history.len(), 1);
    assert_eq!(person.reputation_history[0].audience, LIVE_ORG);
    assert_eq!(person.reputation_history[0].before, 0);
    assert_eq!(person.reputation_history[0].after, 30);
    let social = &person.social_by_audience[&LIVE_ORG];
    assert_eq!((social.trust, social.fear), (20, -10));
    assert_eq!(social.source, SOURCE);
    assert_eq!(social.confidence, 70);
    assert_eq!(social.cause, ReputationCause::Support);
    assert_eq!(social.tick, Tick::new(NOW - 1));
}

#[test]
fn forged_audience_keys_are_rejected_at_json_ingress() {
    let reference = compose(Spec {
        reputation: &[LIVE_ORG],
        social: &[LIVE_ORG],
        ..Spec::default()
    })
    .unwrap();
    let encoded = serde_json::to_value(&reference).unwrap();
    let holder_key = HOLDER.0.to_string();
    let live_key = LIVE_ORG.0.to_string();
    let ghost_key = GHOST_ORG.0.to_string();
    for store in ["reputation_by_audience", "social_by_audience"] {
        let mut forged = encoded.clone();
        let map = forged["people"][&holder_key][store]
            .as_object_mut()
            .unwrap();
        let entry = map.remove(&live_key).unwrap();
        map.insert(ghost_key.clone(), entry);
        assert!(
            serde_json::from_value::<World>(forged).is_err(),
            "{store} accepted a nonexistent audience"
        );
    }
    assert_eq!(serde_json::from_value::<World>(encoded).unwrap(), reference);

    // Standalone people have no organization roster to validate against.
    let standalone = holder(Spec {
        reputation: &[GHOST_ORG],
        social: &[GHOST_ORG],
        ..Spec::default()
    });
    let wire = serde_json::to_value(&standalone).unwrap();
    assert_eq!(
        serde_json::from_value::<Individual>(wire).unwrap(),
        standalone
    );
}

#[test]
fn historical_dissolved_audience_survives_for_living_and_dead_holders() {
    for dead_holder in [false, true] {
        let spec = Spec {
            reputation: &[DISSOLVED_ORG],
            social: &[DISSOLVED_ORG],
            dissolved_org: true,
            dead_holder,
        };
        let world = compose(spec).unwrap();
        let person = &world.people()[&HOLDER];
        assert_eq!(person.reputation(DISSOLVED_ORG), 30);
        assert_eq!(person.trust(DISSOLVED_ORG), 20);
        assert_eq!(person.reputation_history.len(), 1);
        let encoded = serde_json::to_value(&world).unwrap();
        assert_eq!(serde_json::from_value::<World>(encoded).unwrap(), world);
    }
}

#[test]
fn future_audience_events_remain_rejected_by_the_people_clock() {
    let mut person = Individual::new(HOLDER, "holder");
    person
        .adjust_reputation(ReputationChange::new(
            LIVE_ORG,
            10,
            ReputationCause::Allegation,
            SOURCE,
            50,
            Tick::new(NOW + 495),
        ))
        .unwrap();
    let world = World::new(
        Tick::new(NOW),
        BTreeMap::from([
            (HOLDER, person),
            (SOURCE, Individual::new(SOURCE, "source")),
        ]),
        Economy::new(Catalogue::new(1)),
        Institutions::new([Organization::new(
            LIVE_ORG,
            "live org",
            GovernancePolicy::Decentralized { local_limit: 1 },
        )
        .unwrap()])
        .unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
    );
    assert_eq!(world, Err(WorldError::InvalidPeople));
}

#[test]
fn historical_audience_references_are_checked_without_a_current_score() {
    let reference = compose(Spec {
        reputation: &[LIVE_ORG],
        ..Spec::default()
    })
    .unwrap();
    let mut forged = serde_json::to_value(&reference).unwrap();
    let person = &mut forged["people"][HOLDER.0.to_string()];
    person["reputation_by_audience"] = serde_json::json!({});
    person["reputation_history"][0]["audience"] = serde_json::json!(GHOST_ORG);
    serde_json::from_value::<Individual>(person.clone()).unwrap();
    assert!(serde_json::from_value::<World>(forged).is_err());
}

#[test]
fn social_and_reputation_sources_must_be_existing_people() {
    let world = compose(Spec {
        reputation: &[LIVE_ORG],
        social: &[LIVE_ORG],
        ..Spec::default()
    })
    .unwrap();
    let snapshot = serde_json::to_value(&world).unwrap();
    for store in ["social_by_audience", "reputation_by_audience"] {
        let mut forged = snapshot.clone();
        let person = &mut forged["people"][HOLDER.0.to_string()];
        person[store][LIVE_ORG.0.to_string()]["source"] = serde_json::json!(PersonId(99));
        // Standalone validation cannot resolve a World roster.
        serde_json::from_value::<Individual>(person.clone()).unwrap();
        assert!(
            serde_json::from_value::<World>(forged).is_err(),
            "{store} accepted a nonexistent source person"
        );
    }
}

#[test]
fn historical_reputation_source_is_checked_without_a_current_score() {
    let world = compose(Spec {
        reputation: &[LIVE_ORG],
        ..Spec::default()
    })
    .unwrap();
    let mut forged = serde_json::to_value(&world).unwrap();
    let person = &mut forged["people"][HOLDER.0.to_string()];
    person["reputation_by_audience"] = serde_json::json!({});
    person["reputation_history"][0]["source"] = serde_json::json!(PersonId(99));
    serde_json::from_value::<Individual>(person.clone()).unwrap();
    assert!(serde_json::from_value::<World>(forged).is_err());
}

#[test]
fn dead_source_identity_remains_valid_in_social_and_reputation_history() {
    let world = compose(Spec {
        reputation: &[LIVE_ORG],
        social: &[LIVE_ORG],
        ..Spec::default()
    })
    .unwrap();
    let mut snapshot = serde_json::to_value(&world).unwrap();
    let mut source = world.people()[&SOURCE].clone();
    source.die(Tick::new(NOW)).unwrap();
    snapshot["people"][SOURCE.0.to_string()] = serde_json::to_value(source).unwrap();
    let restored = serde_json::from_value::<World>(snapshot).unwrap();
    let holder = &restored.people()[&HOLDER];
    assert_eq!(holder.social_by_audience[&LIVE_ORG].source, SOURCE);
    assert_eq!(holder.reputation_by_audience[&LIVE_ORG].source, SOURCE);
    assert_eq!(holder.reputation_history[0].source, SOURCE);
    assert_eq!(
        serde_json::from_value::<World>(serde_json::to_value(&restored).unwrap()).unwrap(),
        restored
    );
}
