use std::collections::BTreeMap;

use fde_core::{
    economy::Economy,
    institutions::{GovernancePolicy, Institutions, Organization},
    justice::{Justice, LegalProfile},
    people::{
        ActionKind, ActionTemplate, ActionTemplateConfig, Belief, BeliefScope, DecisionConfig,
        DecisionContext, FactValue, Individual, NeedRelief, ReputationCause, ReputationChange,
        WorldFact,
    },
    resources::Catalogue,
    world::{
        LifeChange, SocialCommand, SocialInput, SocialReceipt, StatusObservation, World, WorldError,
    },
};
use fde_types::{OrganizationId, PersonId, Tick};

const A: PersonId = PersonId(1);
const B: PersonId = PersonId(2);
const C: PersonId = PersonId(3);
const O: OrganizationId = OrganizationId(1);

fn fixture() -> World {
    let mut sender = Individual::new(A, "sender");
    sender.beliefs.insert(
        "road".into(),
        Belief::new(
            "road",
            FactValue::Risk(1),
            Some(C),
            65,
            Tick::ZERO,
            Some(Tick::new(3)),
            BeliefScope::Global,
        )
        .unwrap(),
    );
    World::new(
        Tick::ZERO,
        BTreeMap::from([
            (A, sender),
            (B, Individual::new(B, "receiver")),
            (C, Individual::new(C, "bystander")),
        ]),
        Economy::new(Catalogue::new(1)),
        Institutions::new([
            Organization::new(
                O,
                "audience",
                GovernancePolicy::Decentralized { local_limit: 1 },
            )
            .unwrap(),
            Organization::new(
                OrganizationId(2),
                "other audience",
                GovernancePolicy::Decentralized { local_limit: 1 },
            )
            .unwrap(),
        ])
        .unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
    )
    .unwrap()
}

fn input(id: &str, command: SocialCommand) -> SocialInput {
    SocialInput {
        input_id: id.into(),
        observed_at: Tick::ZERO,
        source: "host".into(),
        proof: "explicit delivery/evidence".into(),
        command,
    }
}

fn reputation(delta: i16) -> SocialCommand {
    SocialCommand::AdjustReputation {
        person: A,
        audience: O,
        delta,
        cause: ReputationCause::Evidence,
        source_person: C,
        confidence: 80,
    }
}

#[test]
fn explicit_message_preserves_claim_and_only_changes_receiver() {
    let mut w = fixture();
    let sender = w.people()[&A].clone();
    let bystander = w.people()[&C].clone();
    let command = input(
        "message",
        SocialCommand::TransferBelief {
            from: A,
            to: B,
            subject: "road".into(),
        },
    );
    let receipt = w.apply_social(command.clone()).unwrap();
    let b = &w.people()[&B].beliefs["road"];
    assert_eq!(
        (b.source, b.reliability, b.value.clone(), b.expires_at),
        (Some(A), 65, FactValue::Risk(1), Some(Tick::new(3)))
    );
    assert_eq!(w.people()[&A], sender);
    assert_eq!(w.people()[&C], bystander);
    w.set_tick(Tick::new(1)).unwrap();
    assert_eq!(w.apply_social(command).unwrap(), receipt);
    assert_eq!(w.social_receipts().len(), 1);
}

#[test]
fn direct_observation_is_reliable_scoped_and_expiring() {
    let mut w = fixture();
    let mut fact =
        WorldFact::new("road", FactValue::Risk(90), Tick::ZERO, Some(Tick::new(1))).unwrap();
    fact.scope = BeliefScope::Local(fde_types::LocationId(7));
    w.apply_social(input(
        "see",
        SocialCommand::ObserveFact {
            person: B,
            fact: fact.clone(),
        },
    ))
    .unwrap();
    let b = &w.people()[&B].beliefs["road"];
    assert_eq!(
        (b.source, b.reliability, b.scope.clone()),
        (None, 100, fact.scope.clone())
    );
    w.set_tick(Tick::new(2)).unwrap();
    assert_eq!(w.people()[&B].perceived_risk("road", Tick::new(2)), None);
    let before = w.clone();
    let mut expired = input("expired", SocialCommand::ObserveFact { person: B, fact });
    expired.observed_at = Tick::new(2);
    assert!(w.apply_social(expired).is_err());
    assert_eq!(w, before);
}

#[test]
fn reputation_and_independent_trust_fear_do_not_change_legal_state() {
    let mut w = fixture();
    let legal = w.people()[&A].legal_status;
    w.apply_social(input("rep", reputation(-30))).unwrap();
    w.apply_social(input(
        "standing",
        SocialCommand::AdjustSocialStanding {
            person: A,
            audience: O,
            trust_delta: 20,
            fear_delta: 40,
            source_person: C,
            confidence: 75,
            cause: ReputationCause::Allegation,
        },
    ))
    .unwrap();
    let p = &w.people()[&A];
    assert_eq!((p.reputation(O), p.trust(O), p.fear(O)), (-30, 20, 40));
    assert_eq!(p.reputation(OrganizationId(2)), 0);
    assert_eq!(p.legal_status, legal);
    assert_eq!(p.reputation_history[0].source, C);
    assert_eq!(p.reputation_history[0].confidence, 80);
    w.apply_social(input(
        "other audience",
        SocialCommand::AdjustReputation {
            person: A,
            audience: OrganizationId(2),
            delta: 25,
            cause: ReputationCause::Support,
            source_person: B,
            confidence: 60,
        },
    ))
    .unwrap();
    assert_eq!(
        (
            w.people()[&A].reputation(O),
            w.people()[&A].reputation(OrganizationId(2))
        ),
        (-30, 25)
    );
}

#[test]
fn conflicting_retry_and_invalid_inputs_are_atomic() {
    let mut w = fixture();
    w.apply_social(input("rep", reputation(10))).unwrap();
    let before = w.clone();
    assert_eq!(
        w.apply_social(input("rep", reputation(20))),
        Err(WorldError::ConflictingInput)
    );
    for bad in [
        SocialCommand::TransferBelief {
            from: A,
            to: B,
            subject: "unknown".into(),
        },
        SocialCommand::AdjustReputation {
            person: A,
            audience: OrganizationId(99),
            delta: 10,
            cause: ReputationCause::Evidence,
            source_person: C,
            confidence: 80,
        },
        SocialCommand::AdjustReputation {
            person: A,
            audience: O,
            delta: 10,
            cause: ReputationCause::Evidence,
            source_person: PersonId(99),
            confidence: 80,
        },
        SocialCommand::AdjustReputation {
            person: A,
            audience: O,
            delta: 1,
            cause: ReputationCause::Evidence,
            source_person: C,
            confidence: 101,
        },
        SocialCommand::ObserveFact {
            person: B,
            fact: WorldFact::new("future", FactValue::Risk(10), Tick::new(1), None).unwrap(),
        },
    ] {
        assert!(w.apply_social(input("bad", bad)).is_err());
        assert_eq!(w, before);
    }
}

#[test]
fn journal_closes_final_fields_and_rejects_orphans_and_resealed_results() {
    let mut w = fixture();
    w.apply_social(input("rep", reputation(10))).unwrap();
    let encoded = serde_json::to_value(&w).unwrap();
    assert_eq!(serde_json::from_value::<World>(encoded.clone()).unwrap(), w);
    let mut unreceipted = w.people()[&A].clone();
    unreceipted
        .adjust_reputation(ReputationChange::new(
            O,
            5,
            ReputationCause::Support,
            C,
            100,
            Tick::ZERO,
        ))
        .unwrap();
    let mut tampered = encoded.clone();
    tampered["people"]["1"] = serde_json::to_value(unreceipted).unwrap();
    assert!(
        serde_json::from_value::<World>(tampered).is_err(),
        "post-bootstrap reputation mutation without a receipt was accepted"
    );
    let mut deleted = encoded.clone();
    deleted["social_journal"]["receipts"] = serde_json::json!([]);
    assert!(serde_json::from_value::<World>(deleted).is_err());
    let mut changed = encoded.clone();
    changed["people"]["1"]["beliefs"] = serde_json::json!({});
    assert!(serde_json::from_value::<World>(changed).is_err());
    let mut missing = encoded.clone();
    missing.as_object_mut().unwrap().remove("social_journal");
    assert!(serde_json::from_value::<World>(missing).is_err());
    let mut null = encoded.clone();
    null["social_journal"] = serde_json::Value::Null;
    assert!(serde_json::from_value::<World>(null).is_err());
    let mut forged = encoded;
    forged["social_journal"]["receipts"][0]["result"]["reputation_by_audience"]["1"]["score"] =
        serde_json::json!(80);
    let receipt: SocialReceipt =
        serde_json::from_value(forged["social_journal"]["receipts"][0].clone()).unwrap();
    let phase = receipt.phase_history_index;
    forged["institutions"]["history"][phase] = serde_json::json!(format!(
        "world_social_phase:{}",
        serde_json::to_string(&receipt).unwrap()
    ));
    assert!(serde_json::from_value::<World>(forged).is_err());
}

#[test]
fn false_message_changes_a_feasible_decision_without_changing_observed_truth() {
    let mut w = fixture();
    let truth =
        WorldFact::new("road", FactValue::Risk(90), Tick::ZERO, Some(Tick::new(3))).unwrap();
    w.apply_social(input(
        "truth",
        SocialCommand::ObserveFact {
            person: C,
            fact: truth.clone(),
        },
    ))
    .unwrap();
    let travel = ActionTemplate {
        action_id: 1,
        kind: ActionKind::SeekSafety,
        relief: NeedRelief::ZERO,
        costs: vec![],
        payouts: vec![],
        duration: 1,
        economic_value: 20,
        affinity: 0,
        perceived_risk: 0,
        principle_penalty: 0,
        requires_freedom: true,
        required_capabilities: vec![],
        required_skill: None,
        belief_subject: Some("road".into()),
    };
    let safe = ActionTemplate {
        action_id: 2,
        kind: ActionKind::Rest,
        economic_value: 0,
        belief_subject: None,
        ..travel.clone()
    };
    let choices = vec![travel, safe];
    let choose = |p: &Individual| {
        p.decide_from_templates(
            Tick::ZERO,
            &choices,
            &DecisionContext::default(),
            &DecisionConfig::default(),
        )
        .unwrap()
        .selected
        .unwrap()
        .action_id
    };
    assert_eq!(choose(&w.people()[&B]), 2);
    assert_eq!(choose(&w.people()[&C]), 2);
    w.apply_social(input(
        "false report",
        SocialCommand::TransferBelief {
            from: A,
            to: B,
            subject: "road".into(),
        },
    ))
    .unwrap();
    assert_eq!(choose(&w.people()[&B]), 1);
    assert_eq!(choose(&w.people()[&C]), 2);
    assert_eq!(w.people()[&C].beliefs["road"].value, truth.value);
    assert_eq!(w.people()[&A].beliefs["road"].source, Some(C));
}

#[test]
fn later_custody_release_and_death_preserve_historical_social_delivery() {
    let mut w = fixture();
    w.apply_social(input("rep", reputation(-30))).unwrap();
    w.apply_social(input(
        "message",
        SocialCommand::TransferBelief {
            from: A,
            to: B,
            subject: "road".into(),
        },
    ))
    .unwrap();
    let projection = w.social_receipts().to_vec();
    for (n, change) in [LifeChange::Detained, LifeChange::Released, LifeChange::Dead]
        .into_iter()
        .enumerate()
    {
        w.set_tick(Tick::new(n as u64 + 1)).unwrap();
        w.apply_status(StatusObservation {
            input_id: format!("status{n}"),
            subject: A,
            observed_at: w.tick(),
            change,
            source: "host".into(),
            proof: "confirmed".into(),
        })
        .unwrap();
        assert_eq!(w.people()[&A].reputation(O), -30);
        assert_eq!(w.social_receipts(), projection);
        w = serde_json::from_value(serde_json::to_value(&w).unwrap()).unwrap();
    }
    assert_eq!(w.people()[&B].beliefs["road"].source, Some(A));
}

#[test]
fn repeated_save_load_continuation_equals_uninterrupted_sequence() {
    let seed = fixture();
    for version in 1..=11 {
        let mut legacy = serde_json::to_value(&seed).unwrap();
        legacy["schema_version"] = serde_json::json!(version);
        legacy.as_object_mut().unwrap().remove("social_journal");
        legacy["institutions"]["history"]
            .as_array_mut()
            .unwrap()
            .retain(|entry| {
                !entry
                    .as_str()
                    .is_some_and(|s| s.starts_with("world_social_bootstrap:"))
            });
        let upgraded: World = serde_json::from_value(legacy).unwrap();
        assert_eq!(upgraded.people(), seed.people());
        assert_eq!(
            serde_json::from_value::<World>(serde_json::to_value(&upgraded).unwrap()).unwrap(),
            upgraded
        );
    }
    let imported = World::new(
        seed.tick(),
        seed.people().clone(),
        seed.economy().clone(),
        seed.institutions().clone(),
        seed.justice().clone(),
        seed.action_config().clone(),
        seed.decision_config().clone(),
    )
    .unwrap();
    assert_eq!(imported.people(), seed.people());
    let mut a = seed.clone();
    let mut b = seed;
    for n in 0..12 {
        let cmd = input(
            &format!("rep-{n}"),
            reputation(if n % 2 == 0 { 5 } else { -3 }),
        );
        a.apply_social(cmd.clone()).unwrap();
        b = serde_json::from_value(serde_json::to_value(&b).unwrap()).unwrap();
        b.apply_social(cmd).unwrap();
    }
    assert_eq!(a, b);
    let mut reordered = serde_json::to_value(&a).unwrap();
    let mut receipts = a.social_receipts().to_vec();
    let phases = [
        receipts[0].phase_history_index,
        receipts[1].phase_history_index,
    ];
    receipts.swap(0, 1);
    for i in 0..2 {
        receipts[i].sequence = i as u64 + 1;
        receipts[i].phase_history_index = phases[i];
        reordered["social_journal"]["receipts"][i] = serde_json::to_value(&receipts[i]).unwrap();
        reordered["institutions"]["history"][phases[i]] = serde_json::json!(format!(
            "world_social_phase:{}",
            serde_json::to_string(&receipts[i]).unwrap()
        ));
    }
    assert!(
        serde_json::from_value::<World>(reordered).is_err(),
        "reordered commands accepted with old results"
    );
}
