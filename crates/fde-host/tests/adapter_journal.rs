//! Effect journal, crash recovery, retries and adversarial reconciliation tests.
mod support;

use fde_environment_api::{Availability, EnvironmentSnapshot, provenance};
use fde_host::adapter::authority::{NativeAuthorityError, NativeSourceStateV1};
use fde_host::adapter::journal::{EffectJournalV1, JournalError, JournalStateV1};
use fde_host::adapter::pipeline::{
    AdapterPipelineV1, EffectResolutionV1, PipelineError, PipelinePolicyV1,
};
use fde_host::adapter::protocol::{
    AdapterEndpointV1, AdapterFaultV1, EffectCauseV1, MAX_EFFECT_AMOUNT_SCALED, NativeStockRefV1,
    RequirementRefV1,
};
use fde_host::{Capability, Observation, ObservationKind};
use fde_types::{OrganizationId, Quantity, ResourceId, Tick};
use std::collections::BTreeMap;
use support::*;

fn fresh_pipeline() -> AdapterPipelineV1 {
    AdapterPipelineV1::new(save(), PipelinePolicyV1::reference(), Tick::new(4)).unwrap()
}

fn registered(adapter: &mut TestAdapter) -> AdapterPipelineV1 {
    let mut pipeline = fresh_pipeline();
    pipeline.register_adapter(adapter.declaration()).unwrap();
    pipeline
}

fn observation(
    id: &str,
    source: &str,
    sequence: u64,
    subject: &str,
    property: &str,
    value: i32,
) -> Observation {
    Observation {
        schema_version: 1,
        message_id: id.into(),
        source: source.into(),
        source_sequence: sequence,
        save: save(),
        tick: 3,
        subject: subject.into(),
        property: property.into(),
        kind: ObservationKind::State,
        value: serde_json::Value::from(value),
        provenance: format!("adapter:{source}"),
        expires_at_tick: Some(9),
    }
}

#[test]
fn pt_06_duplicate_death_observations_and_effects_are_idempotent() {
    let mut adapter = TestAdapter::new(
        identity("lab", &save()),
        &[("open_succession", Capability::Supported)],
    )
    .with_counter("vacancies", 0);
    let mut pipeline = registered(&mut adapter);
    let death = observation("g1", "game", 1, "npc:captain", "alive", 0);
    let first = pipeline
        .accept_observations(std::slice::from_ref(&death))
        .unwrap();
    let second = pipeline.accept_observations(&[death]).unwrap();
    assert_eq!(first.len(), 1);
    assert!(
        second.is_empty(),
        "the same message id never becomes a second fact"
    );
    assert_eq!(
        pipeline
            .canonical_inputs()
            .facts
            .iter()
            .filter(|fact| fact.observation.property == "alive")
            .count(),
        1
    );

    let request = intent(
        "fx-succession",
        "open_succession",
        "institution:guard",
        &[("vacancies", "slots", 1)],
    );
    let first = pipeline
        .submit_effect(&mut adapter, request.clone())
        .unwrap();
    let second = pipeline.submit_effect(&mut adapter, request).unwrap();
    assert_eq!(first, second);
    assert_eq!(adapter.applications("fx-succession"), 1);
    assert_eq!(adapter.counter("vacancies"), 1);
    assert_eq!(pipeline.journal().len(), 1);
}

#[test]
fn pt_07_effect_cause_and_requirement_survive_the_journal() {
    let mut adapter = TestAdapter::new(
        identity("lab", &save()),
        &[("adjust_budget", Capability::Supported)],
    )
    .with_counter("fuel", 10_000);
    let mut pipeline = registered(&mut adapter);
    pipeline
        .accept_observations(&[observation("g1", "game", 1, "store:fuel", "available", 500)])
        .unwrap();
    let mut request = intent(
        "fx-patrol",
        "adjust_budget",
        "native_group:guard",
        &[("fuel", "litres", -2_000)],
    );
    request.cause = Some(EffectCauseV1 {
        source_id: "game".into(),
        observed_at: Tick::new(3),
        reason: "fuel bottleneck reduces patrol slots".into(),
        quantity: Some(Quantity::from_scaled(500).unwrap()),
    });
    request.requirement = Some(RequirementRefV1 {
        subject: "store:fuel".into(),
        property: "available".into(),
    });
    pipeline.submit_effect(&mut adapter, request).unwrap();

    let exported = pipeline.journal().to_json().unwrap();
    let restored = EffectJournalV1::from_json(&exported, save(), Tick::new(4)).unwrap();
    let entry = restored.entry("fx-patrol").unwrap();
    let cause = entry.intent.cause.as_ref().unwrap();
    assert_eq!(cause.source_id, "game");
    assert_eq!(cause.observed_at, Tick::new(3));
    assert_eq!(cause.quantity, Some(Quantity::from_scaled(500).unwrap()));
    assert_eq!(
        entry.intent.requirement.as_ref().unwrap().subject,
        "store:fuel"
    );
    assert_eq!(
        entry.baseline.get("fuel"),
        Some(&10_000),
        "the host records the pre-state used for verification"
    );
}

#[test]
fn redelivered_effect_with_a_different_payload_conflicts_atomically() {
    let mut adapter = TestAdapter::new(
        identity("lab", &save()),
        &[("adjust_budget", Capability::Supported)],
    )
    .with_counter("fuel", 100);
    let mut pipeline = registered(&mut adapter);
    pipeline
        .submit_effect(
            &mut adapter,
            intent("fx-1", "adjust_budget", "store", &[("fuel", "l", -10)]),
        )
        .unwrap();
    let before = pipeline.to_json().unwrap();
    assert_eq!(
        pipeline.submit_effect(
            &mut adapter,
            intent("fx-1", "adjust_budget", "store", &[("fuel", "l", -999)])
        ),
        Err(PipelineError::Journal(JournalError::EffectIdConflict {
            effect_id: "fx-1".into()
        }))
    );
    assert_eq!(pipeline.to_json().unwrap(), before);
    assert_eq!(adapter.applications("fx-1"), 1);
    assert_eq!(adapter.counter("fuel"), 90);
}

#[test]
fn transient_fault_defers_then_resumes_once_without_double_application() {
    let mut adapter = TestAdapter::new(
        identity("lab", &save()),
        &[("adjust_budget", Capability::Supported)],
    )
    .with_counter("fuel", 100);
    let mut pipeline = registered(&mut adapter);
    adapter.fail_next_apply(AdapterFaultV1::Unavailable("native bridge offline".into()));
    let request = intent("fx-1", "adjust_budget", "store", &[("fuel", "l", -10)]);
    let resolution = pipeline.submit_effect(&mut adapter, request).unwrap();
    let retry_at = match resolution {
        EffectResolutionV1::Deferred { retry_at, .. } => retry_at,
        other => panic!("expected a deferral, got {other:?}"),
    };
    assert_eq!(adapter.counter("fuel"), 100);
    assert_eq!(
        pipeline.journal().entry("fx-1").unwrap().attempts,
        1,
        "a failed dispatch is an attempt, not a silent retry"
    );

    let report = pipeline
        .resume(&mut adapter)
        .expect("a not-yet-due deferral is not resumed ahead of time");
    assert!(report.resolutions.is_empty());

    pipeline.advance_to(retry_at).unwrap();
    let report = pipeline.resume(&mut adapter).unwrap();
    assert_eq!(report.applied_effects, 1);
    assert_eq!(report.confirmations, 1);
    assert_eq!(adapter.applications("fx-1"), 1);
    assert_eq!(adapter.counter("fuel"), 90);
    assert_eq!(pipeline.journal().entry("fx-1").unwrap().attempts, 2);
    assert!(matches!(
        pipeline.journal().entry("fx-1").unwrap().state,
        JournalStateV1::Confirmed { .. }
    ));
}

#[test]
fn crash_between_application_and_confirmation_does_not_apply_twice() {
    let mut adapter = TestAdapter::new(
        identity("lab", &save()),
        &[("adjust_budget", Capability::Supported)],
    )
    .with_counter("fuel", 100);
    let mut pipeline = registered(&mut adapter);
    let request = intent("fx-1", "adjust_budget", "store", &[("fuel", "l", -10)]);
    pipeline.plan_and_request(&mut adapter, request).unwrap();
    pipeline.dispatch(&mut adapter, "fx-1").unwrap();
    assert_eq!(adapter.counter("fuel"), 90);
    assert!(matches!(
        pipeline.journal().entry("fx-1").unwrap().state,
        JournalStateV1::Applied { .. }
    ));

    let exported = pipeline.to_json().unwrap();
    drop(pipeline);
    let mut resumed = AdapterPipelineV1::from_json(&exported, Tick::new(4)).unwrap();
    let report = resumed.resume(&mut adapter).unwrap();
    assert_eq!(
        report.applied_effects, 0,
        "an applied effect is never dispatched again"
    );
    assert_eq!(report.confirmations, 1);
    assert_eq!(adapter.applications("fx-1"), 1);
    assert_eq!(adapter.counter("fuel"), 90);
    assert!(matches!(
        resumed.journal().entry("fx-1").unwrap().state,
        JournalStateV1::Confirmed { .. }
    ));
}

#[test]
fn crash_before_the_applied_record_is_absorbed_by_adapter_idempotency() {
    let mut adapter = TestAdapter::new(
        identity("lab", &save()),
        &[("adjust_budget", Capability::Supported)],
    )
    .with_counter("fuel", 100);
    let mut pipeline = registered(&mut adapter);
    let request = intent("fx-1", "adjust_budget", "store", &[("fuel", "l", -10)]);
    pipeline
        .plan_and_request(&mut adapter, request.clone())
        .unwrap();
    let plan = adapter.plan(&request).unwrap();
    let first_receipt = adapter.apply(&plan).unwrap();
    assert_eq!(adapter.counter("fuel"), 90);
    // The process dies before persisting the receipt: the journal still says Requested.
    let exported = pipeline.to_json().unwrap();
    drop(pipeline);

    let mut resumed = AdapterPipelineV1::from_json(&exported, Tick::new(4)).unwrap();
    assert!(matches!(
        resumed.journal().entry("fx-1").unwrap().state,
        JournalStateV1::Requested { .. }
    ));
    let report = resumed.resume(&mut adapter).unwrap();
    assert_eq!(report.applied_effects, 1);
    assert_eq!(
        adapter.applications("fx-1"),
        1,
        "the adapter itself refuses to apply the same effect id twice"
    );
    assert_eq!(adapter.counter("fuel"), 90);
    let entry = resumed.journal().entry("fx-1").unwrap();
    if let JournalStateV1::Confirmed { receipt, .. } = &entry.state {
        assert_eq!(receipt.receipt_sequence, first_receipt.receipt_sequence);
    } else {
        panic!("expected confirmation, got {:?}", entry.state);
    }
}

#[test]
fn multi_adapter_resume_recovers_each_effect_through_its_own_adapter() {
    let mut pipeline = fresh_pipeline();
    let mut lab = TestAdapter::new(
        identity("lab", &save()),
        &[("adjust_budget", Capability::Supported)],
    )
    .with_counter("fuel", 100);
    let mut workshop = TestAdapter::new(
        identity("workshop", &save()),
        &[("adjust_budget", Capability::Supported)],
    )
    .with_counter("fuel", 100);
    pipeline.register_adapter(lab.declaration()).unwrap();
    pipeline.register_adapter(workshop.declaration()).unwrap();
    pipeline
        .plan_and_request(
            &mut lab,
            intent(
                "fx-lab",
                "adjust_budget",
                "store:lab",
                &[("fuel", "l", -10)],
            ),
        )
        .unwrap();
    pipeline
        .plan_and_request(
            &mut workshop,
            intent(
                "fx-workshop",
                "adjust_budget",
                "store:workshop",
                &[("fuel", "l", -20)],
            ),
        )
        .unwrap();

    let exported = pipeline.to_json().unwrap();
    drop(pipeline);
    let mut resumed = AdapterPipelineV1::from_json(&exported, Tick::new(4)).unwrap();

    // Resuming the journal through one adapter must not abort on the other
    // adapter's pending effect.
    let lab_report = resumed
        .resume(&mut lab)
        .expect("a foreign pending effect must not abort this adapter's resume");
    assert_eq!(lab_report.resolutions.len(), 1);
    assert_eq!(lab_report.confirmations, 1);
    assert_eq!(lab.counter("fuel"), 90);
    assert_eq!(workshop.counter("fuel"), 100);
    assert!(matches!(
        resumed.journal().entry("fx-workshop").unwrap().state,
        JournalStateV1::Requested { .. }
    ));

    // The multi-adapter entry point routes each remaining effect to its owner.
    let mut adapters: [&mut dyn AdapterEndpointV1; 2] = [&mut lab, &mut workshop];
    let report = resumed.resume_all(&mut adapters).unwrap();
    assert_eq!(report.confirmations, 1);
    assert_eq!(workshop.counter("fuel"), 80);
    assert!(matches!(
        resumed.journal().entry("fx-workshop").unwrap().state,
        JournalStateV1::Confirmed { .. }
    ));
}

#[test]
fn divergent_or_forged_confirmation_is_recorded_without_reapplying() {
    let mut adapter = TestAdapter::new(
        identity("lab", &save()),
        &[("adjust_budget", Capability::Supported)],
    )
    .with_counter("fuel", 100);
    let mut pipeline = registered(&mut adapter);
    adapter.override_next_verification(BTreeMap::from([("fuel".into(), 85)]));
    let resolution = pipeline
        .submit_effect(
            &mut adapter,
            intent("fx-1", "adjust_budget", "store", &[("fuel", "l", -10)]),
        )
        .unwrap();
    assert!(matches!(
        resolution,
        EffectResolutionV1::Divergent { ref divergent } if divergent.contains_key("fuel")
    ));
    assert_eq!(
        adapter.counter("fuel"),
        90,
        "the native state really changed"
    );
    assert!(matches!(
        pipeline.journal().entry("fx-1").unwrap().state,
        JournalStateV1::Divergent { .. }
    ));
    let report = pipeline.resume(&mut adapter).unwrap();
    assert!(report.resolutions.is_empty());
    assert_eq!(
        adapter.applications("fx-1"),
        1,
        "a divergent confirmation never triggers a second native application"
    );
}

#[test]
fn journal_export_reload_is_byte_identical_and_replay_is_a_no_op() {
    let mut adapter = TestAdapter::new(
        identity("lab", &save()),
        &[("adjust_budget", Capability::Supported)],
    )
    .with_counter("fuel", 100);
    let mut pipeline = registered(&mut adapter);
    for (index, amount) in [-10_i64, -20, 5].into_iter().enumerate() {
        let request = intent(
            &format!("fx-{index}"),
            "adjust_budget",
            "store",
            &[("fuel", "l", amount)],
        );
        pipeline.submit_effect(&mut adapter, request).unwrap();
    }
    let first = pipeline.to_json().unwrap();
    let mut restored = AdapterPipelineV1::from_json(&first, Tick::new(4)).unwrap();
    assert_eq!(restored.to_json().unwrap(), first);
    assert_eq!(restored.journal().len(), 3);

    // A journal exported on its own reloads, revalidates and re-exports identically.
    let journal_json = pipeline.journal().to_json().unwrap();
    let journal = EffectJournalV1::from_json(&journal_json, save(), Tick::new(4)).unwrap();
    assert_eq!(journal.to_json().unwrap(), journal_json);
    assert_eq!(journal.len(), 3);
    for index in 0..3 {
        let effect_id = format!("fx-{index}");
        assert_eq!(
            journal.result(&effect_id),
            pipeline.journal().result(&effect_id),
            "reloaded outcomes match the exported journal"
        );
    }

    let report = restored.resume(&mut adapter).unwrap();
    assert!(
        report.resolutions.is_empty(),
        "a settled journal has no pending work"
    );
    assert_eq!(adapter.apply_calls(), 3);
    assert_eq!(adapter.counter("fuel"), 75);
}

#[test]
fn journal_ingress_rejects_forgery_duplicates_and_foreign_saves() {
    let mut adapter = TestAdapter::new(
        identity("lab", &save()),
        &[("adjust_budget", Capability::Supported)],
    )
    .with_counter("fuel", 100);
    let mut pipeline = registered(&mut adapter);
    for (effect_id, amount) in [("fx-1", -10_i64), ("fx-2", -5)] {
        pipeline
            .submit_effect(
                &mut adapter,
                intent(
                    effect_id,
                    "adjust_budget",
                    "store",
                    &[("fuel", "l", amount)],
                ),
            )
            .unwrap();
    }
    let exported = pipeline.journal().to_json().unwrap();

    assert_eq!(
        EffectJournalV1::from_json(&exported, other_save(), Tick::new(4)),
        Err(JournalError::WrongSave)
    );

    let mut forged_digest: serde_json::Value = serde_json::from_str(&exported).unwrap();
    forged_digest["entries"]["fx-1"]["intent_digest"] =
        serde_json::Value::from("fnv1a64:0000000000000000");
    assert!(matches!(
        EffectJournalV1::from_json(&forged_digest.to_string(), save(), Tick::new(4)),
        Err(JournalError::DigestMismatch { .. })
    ));

    let mut forged_outcome: serde_json::Value = serde_json::from_str(&exported).unwrap();
    forged_outcome["entries"]["fx-1"]["state"]["outcome"]["applied"]["fuel"] =
        serde_json::Value::from(-999);
    assert!(matches!(
        EffectJournalV1::from_json(&forged_outcome.to_string(), save(), Tick::new(4)),
        Err(JournalError::Invalid(_))
    ));

    // A real duplicate: the second entry repeats the first entry's sequence.
    let mut duplicate_sequence: serde_json::Value = serde_json::from_str(&exported).unwrap();
    duplicate_sequence["entries"]["fx-2"]["sequence"] = serde_json::Value::from(1);
    assert!(
        matches!(
            EffectJournalV1::from_json(&duplicate_sequence.to_string(), save(), Tick::new(4)),
            Err(JournalError::Invalid(message)) if message.contains("duplicate journal sequence")
        ),
        "two entries may not share one journal sequence"
    );

    // Schema 1 predates the owning adapter id, so a genuine v1 journal has entries
    // without one. Mutating only `schema_version` would prove nothing: the body
    // would still be v2-shaped and fail as malformed before the version is read.
    let mut old_schema: serde_json::Value = serde_json::from_str(&exported).unwrap();
    old_schema["schema_version"] = serde_json::Value::from(1);
    let entries = old_schema["entries"].as_object_mut().unwrap();
    assert_eq!(entries.len(), 2);
    for entry in entries.values_mut() {
        entry.as_object_mut().unwrap().remove("adapter_id");
    }
    assert_eq!(
        EffectJournalV1::from_json(&old_schema.to_string(), save(), Tick::new(4)),
        Err(JournalError::UnsupportedSchema(1)),
        "a genuine schema-1 journal is unsupported, not malformed"
    );
    let mut future_schema: serde_json::Value = serde_json::from_str(&exported).unwrap();
    future_schema["schema_version"] = serde_json::Value::from(4);
    assert_eq!(
        EffectJournalV1::from_json(&future_schema.to_string(), save(), Tick::new(4)),
        Err(JournalError::UnsupportedSchema(4))
    );
}

#[test]
fn journal_ingress_rederives_persisted_verification_and_receipts() {
    let mut adapter = TestAdapter::new(
        identity("lab", &save()),
        &[("adjust_budget", Capability::Supported)],
    )
    .with_counter("patrol_slots", 10);
    let mut pipeline = registered(&mut adapter);
    pipeline
        .submit_effect(
            &mut adapter,
            intent(
                "fx-confirmed",
                "adjust_budget",
                "store",
                &[("patrol_slots", "slots", -3)],
            ),
        )
        .unwrap();
    // The counter is now 7, so this request can only be deferred. The journal
    // keeps the optional receipt for the attempted application.
    let deferred = pipeline
        .submit_effect(
            &mut adapter,
            intent(
                "fx-deferred",
                "adjust_budget",
                "store",
                &[("patrol_slots", "slots", -50)],
            ),
        )
        .unwrap();
    assert!(matches!(deferred, EffectResolutionV1::Deferred { .. }));
    let exported = pipeline.journal().to_json().unwrap();
    assert!(
        EffectJournalV1::from_json(&exported, save(), Tick::new(4)).is_ok(),
        "the untampered journal still reloads"
    );

    // The host computed baseline 10 + delta -3 == 7. A forged 999 must not reload
    // as a valid confirmation.
    let mut forged_counters: serde_json::Value = serde_json::from_str(&exported).unwrap();
    forged_counters["entries"]["fx-confirmed"]["state"]["verification"]["counters"]["patrol_slots"]
        ["observed_scaled"] = serde_json::Value::from(999);
    assert!(
        matches!(
            EffectJournalV1::from_json(&forged_counters.to_string(), save(), Tick::new(4)),
            Err(JournalError::Invalid(message)) if message.contains("diverg")
        ),
        "a persisted confirmation whose counters do not re-derive from the baseline is refused"
    );

    // The optional receipt on a deferred entry is validated too, not ignored.
    let mut forged_receipt: serde_json::Value = serde_json::from_str(&exported).unwrap();
    forged_receipt["entries"]["fx-deferred"]["state"]["receipt"]["idempotency_key"] =
        serde_json::Value::from("foreign:key");
    assert!(
        EffectJournalV1::from_json(&forged_receipt.to_string(), save(), Tick::new(4)).is_err(),
        "a deferred receipt that does not belong to the intent is refused"
    );
}

#[test]
fn journal_ingress_rejects_a_sequence_gap() {
    let mut adapter = TestAdapter::new(
        identity("lab", &save()),
        &[("adjust_budget", Capability::Supported)],
    )
    .with_counter("fuel", 100);
    let mut pipeline = registered(&mut adapter);
    for (index, amount) in [-10_i64, -20].into_iter().enumerate() {
        let request = intent(
            &format!("fx-{index}"),
            "adjust_budget",
            "store",
            &[("fuel", "l", amount)],
        );
        pipeline.submit_effect(&mut adapter, request).unwrap();
    }
    let exported = pipeline.journal().to_json().unwrap();

    let mut gap: serde_json::Value = serde_json::from_str(&exported).unwrap();
    gap["entries"]["fx-1"]["sequence"] = serde_json::Value::from(3);
    gap["next_sequence"] = serde_json::Value::from(4);
    assert!(
        matches!(
            EffectJournalV1::from_json(&gap.to_string(), save(), Tick::new(4)),
            Err(JournalError::Invalid(message)) if message.contains("not contiguous")
        ),
        "a journal with sequences {{1,3}} must be refused, not silently accepted"
    );
}

#[test]
fn rejected_confirmation_never_leaves_an_unjournaled_native_credit() {
    let mut pipeline = fresh_pipeline();
    let organization = OrganizationId(1);
    let resource = ResourceId(7);
    pipeline
        .accept_environment(EnvironmentSnapshot {
            stock_observations: Some(BTreeMap::from([(
                organization,
                BTreeMap::from([(
                    resource,
                    Availability::Known {
                        value: Quantity::from_scaled(10_000).unwrap(),
                        provenance: provenance(0, 9),
                    },
                )]),
            )])),
            ..EnvironmentSnapshot::default()
        })
        .unwrap();
    let mut adapter = TestAdapter::new(
        identity("lab", &save()),
        &[("produce_native", Capability::Supported)],
    )
    .with_counter("produced", 0);
    pipeline.register_adapter(adapter.declaration()).unwrap();
    // The receipt is applied at tick 0, but verification claims a later tick than
    // the host tick. `record_confirmed` must reject that ordering.
    adapter.override_verification_tick(Tick::new(9));
    let mut request = intent(
        "fx-native",
        "produce_native",
        "org:1",
        &[("produced", "units", 2_000)],
    );
    request.native_stock = Some(NativeStockRefV1 {
        organization,
        resource,
    });
    assert!(matches!(
        pipeline.submit_effect(&mut adapter, request),
        Err(PipelineError::Journal(JournalError::Invalid(_)))
    ));
    assert_eq!(
        pipeline.authority().confirmed_delta(organization, resource),
        Some(0),
        "a rejected confirmation must not leave an unjournaled credit"
    );
    assert_eq!(
        pipeline.authority().total(organization, resource),
        Some(Quantity::from_scaled(10_000).unwrap())
    );
    assert_eq!(
        pipeline.journal().entry("fx-native").unwrap().state.label(),
        "applied",
        "the journal stays applied and unconfirmed"
    );
}

#[test]
fn missing_baseline_part_is_invalid_not_a_known_zero() {
    let mut adapter = TestAdapter::new(
        identity("lab", &save()),
        &[("adjust_budget", Capability::Supported)],
    )
    .with_counter("patrol_slots", 10);
    adapter.omit_observation("patrol_slots");
    let mut pipeline = registered(&mut adapter);
    assert_eq!(
        pipeline.submit_effect(
            &mut adapter,
            intent(
                "fx-missing-baseline",
                "adjust_budget",
                "store",
                &[("patrol_slots", "slots", -3)],
            ),
        ),
        Err(PipelineError::Invalid(
            "baseline is missing a planned part".into()
        )),
        "a missing baseline counter is unknown, never a known zero"
    );
    assert_eq!(
        pipeline
            .journal()
            .entry("fx-missing-baseline")
            .unwrap()
            .state
            .label(),
        "applied",
        "the effect remains applied and unconfirmed"
    );
}

#[test]
fn integer_overflow_attempts_are_rejected_without_mutation() {
    let mut adapter = TestAdapter::new(
        identity("lab", &save()),
        &[("adjust_budget", Capability::Supported)],
    )
    .with_counter("fuel", i64::MAX - 5);
    let mut pipeline = registered(&mut adapter);
    let before = pipeline.to_json().unwrap();
    assert!(matches!(
        pipeline.submit_effect(
            &mut adapter,
            intent(
                "fx-huge",
                "adjust_budget",
                "store",
                &[("fuel", "l", i64::MAX)]
            ),
        ),
        Err(PipelineError::Protocol(AdapterFaultV1::AmountOutOfRange(_)))
    ));
    assert_eq!(pipeline.to_json().unwrap(), before);
    assert_eq!(adapter.counter("fuel"), i64::MAX - 5);

    let resolution = pipeline
        .submit_effect(
            &mut adapter,
            intent(
                "fx-overflow",
                "adjust_budget",
                "store",
                &[("fuel", "l", 10)],
            ),
        )
        .unwrap();
    assert!(matches!(resolution, EffectResolutionV1::Rejected { .. }));
    assert_eq!(adapter.counter("fuel"), i64::MAX - 5);
    assert_eq!(
        pipeline
            .journal()
            .entry("fx-overflow")
            .unwrap()
            .state
            .label(),
        "rejected"
    );
}

#[test]
fn pt_05_native_production_is_never_counted_twice() {
    let mut pipeline = fresh_pipeline();
    let organization = OrganizationId(1);
    let resource = ResourceId(7);
    let snapshot = EnvironmentSnapshot {
        stock_observations: Some(BTreeMap::from([(
            organization,
            BTreeMap::from([(
                resource,
                Availability::Known {
                    value: Quantity::from_scaled(10_000).unwrap(),
                    provenance: provenance(0, 9),
                },
            )]),
        )])),
        ..EnvironmentSnapshot::default()
    };
    pipeline.accept_environment(snapshot).unwrap();
    assert_eq!(
        pipeline.authority().total(organization, resource),
        Some(Quantity::from_scaled(10_000).unwrap())
    );
    assert_eq!(
        pipeline.credit_fde_production(
            organization,
            resource,
            Quantity::from_scaled(10_000).unwrap()
        ),
        Err(NativeAuthorityError::NativeSourceAuthority),
        "the game already reported this stock; FDE must not add it again"
    );
    assert_eq!(
        pipeline.authority().total(organization, resource),
        Some(Quantity::from_scaled(10_000).unwrap())
    );
    assert_eq!(
        pipeline.authority().state(organization, resource),
        NativeSourceStateV1::Known {
            quantity: Quantity::from_scaled(10_000).unwrap()
        }
    );

    // A confirmed native effect is credited exactly once, even when re-delivered.
    let mut adapter = TestAdapter::new(
        identity("lab", &save()),
        &[("produce_native", Capability::Supported)],
    )
    .with_counter("produced", 0);
    pipeline.register_adapter(adapter.declaration()).unwrap();
    let mut request = intent(
        "fx-native",
        "produce_native",
        "org:1",
        &[("produced", "units", 2_000)],
    );
    request.native_stock = Some(NativeStockRefV1 {
        organization,
        resource,
    });
    pipeline
        .submit_effect(&mut adapter, request.clone())
        .unwrap();
    assert_eq!(
        pipeline.authority().total(organization, resource),
        Some(Quantity::from_scaled(12_000).unwrap())
    );
    pipeline.submit_effect(&mut adapter, request).unwrap();
    assert_eq!(
        pipeline.authority().total(organization, resource),
        Some(Quantity::from_scaled(12_000).unwrap()),
        "redelivery must not credit the native delta twice"
    );
    assert_eq!(adapter.applications("fx-native"), 1);

    // The missing-baseline orders belong to the same invariant: until the host has
    // observed the stock there is nothing to reconcile against, and a merely
    // expired observation still carries its last authoritative quantity.
    let mut unobserved =
        AdapterPipelineV1::new(save(), PipelinePolicyV1::reference(), Tick::new(10)).unwrap();
    let mut second_adapter = TestAdapter::new(
        identity("lab-2", &save()),
        &[("produce_native", Capability::Supported)],
    )
    .with_counter("produced", 0);
    unobserved
        .register_adapter(second_adapter.declaration())
        .unwrap();
    assert!(
        matches!(
            unobserved.submit_effect(
                &mut second_adapter,
                native_request(organization, resource, "fx-unobserved", 2_000),
            ),
            Err(PipelineError::Authority(
                NativeAuthorityError::NativeBaselineUnknown
            ))
        ),
        "a never-observed native stock cannot be applied and credited later"
    );
    assert_eq!(second_adapter.apply_calls(), 0);
    assert_eq!(
        unobserved.authority().total(organization, resource),
        None,
        "an unobserved native stock has no total to inflate"
    );

    let mut expired =
        AdapterPipelineV1::new(save(), PipelinePolicyV1::reference(), Tick::new(10)).unwrap();
    expired
        .accept_environment(native_snapshot(organization, resource, 10_000, 0, 10))
        .unwrap();
    expired
        .register_adapter(second_adapter.declaration())
        .unwrap();
    expired.advance_to(Tick::new(12)).unwrap();
    expired
        .submit_effect(
            &mut second_adapter,
            native_request(organization, resource, "fx-expired", 2_000),
        )
        .unwrap();
    expired
        .accept_environment(native_snapshot(organization, resource, 12_000, 12, 100))
        .unwrap();
    assert_eq!(
        expired.authority().total(organization, resource),
        Some(Quantity::from_scaled(12_000).unwrap()),
        "an expired baseline reconciles exactly like a fresh one"
    );
}

#[test]
fn confirmed_native_delta_is_absorbed_by_a_fresh_authoritative_observation() {
    let mut pipeline = fresh_pipeline();
    let organization = OrganizationId(1);
    let resource = ResourceId(7);
    let initial = EnvironmentSnapshot {
        stock_observations: Some(BTreeMap::from([(
            organization,
            BTreeMap::from([(
                resource,
                Availability::Known {
                    value: Quantity::from_scaled(10_000).unwrap(),
                    provenance: provenance(0, 9),
                },
            )]),
        )])),
        ..EnvironmentSnapshot::default()
    };
    pipeline.accept_environment(initial).unwrap();

    let mut adapter = TestAdapter::new(
        identity("lab", &save()),
        &[("produce_native", Capability::Supported)],
    )
    .with_counter("produced", 0);
    pipeline.register_adapter(adapter.declaration()).unwrap();
    let mut request = intent(
        "fx-native",
        "produce_native",
        "org:1",
        &[("produced", "units", 2_000)],
    );
    request.native_stock = Some(NativeStockRefV1 {
        organization,
        resource,
    });
    pipeline
        .submit_effect(&mut adapter, request.clone())
        .expect("the native production effect is confirmed");
    assert_eq!(
        pipeline.authority().total(organization, resource),
        Some(Quantity::from_scaled(12_000).unwrap()),
        "the game has not re-reported the stock yet, so the confirmed delta stands in"
    );
    assert_eq!(
        pipeline.authority().confirmed_delta(organization, resource),
        Some(2_000)
    );

    // The game now reports the post-effect stock itself. Its observation time is
    // at or after the confirmation tick, so the credit is already included.
    let refreshed = EnvironmentSnapshot {
        stock_observations: Some(BTreeMap::from([(
            organization,
            BTreeMap::from([(
                resource,
                Availability::Known {
                    value: Quantity::from_scaled(12_000).unwrap(),
                    provenance: provenance(4, 20),
                },
            )]),
        )])),
        ..EnvironmentSnapshot::default()
    };
    pipeline.accept_environment(refreshed).unwrap();
    assert_eq!(
        pipeline.authority().total(organization, resource),
        Some(Quantity::from_scaled(12_000).unwrap()),
        "a fresh authoritative observation absorbs the confirmed delta instead of adding to it"
    );
    assert_eq!(
        pipeline.authority().confirmed_delta(organization, resource),
        Some(0),
        "the confirmed delta was retired once the game reported the stock"
    );
}

fn native_snapshot(
    organization: OrganizationId,
    resource: ResourceId,
    scaled: i64,
    observed_at: u64,
    expires_at: u64,
) -> EnvironmentSnapshot {
    EnvironmentSnapshot {
        stock_observations: Some(BTreeMap::from([(
            organization,
            BTreeMap::from([(
                resource,
                Availability::Known {
                    value: Quantity::from_scaled(scaled).unwrap(),
                    provenance: provenance(observed_at, expires_at),
                },
            )]),
        )])),
        ..EnvironmentSnapshot::default()
    }
}

fn native_request(
    organization: OrganizationId,
    resource: ResourceId,
    effect_id: &str,
    delta: i64,
) -> fde_host::adapter::protocol::EffectIntentV1 {
    let mut request = intent(
        effect_id,
        "produce_native",
        "org:1",
        &[("produced", "units", delta)],
    );
    request.native_stock = Some(NativeStockRefV1 {
        organization,
        resource,
    });
    request
}

#[test]
fn post_effect_observation_before_confirmation_is_absorbed_not_double_counted() {
    // P2b: the game reports the post-effect stock before the host journals the
    // confirmation. The confirmed delta is already included in that report.
    let organization = OrganizationId(1);
    let resource = ResourceId(7);
    let mut pipeline =
        AdapterPipelineV1::new(save(), PipelinePolicyV1::reference(), Tick::new(10)).unwrap();
    pipeline
        .accept_environment(native_snapshot(organization, resource, 10_000, 0, 100))
        .unwrap();
    let mut adapter = TestAdapter::new(
        identity("lab", &save()),
        &[("produce_native", Capability::Supported)],
    )
    .with_counter("produced", 0);
    pipeline.register_adapter(adapter.declaration()).unwrap();

    pipeline
        .plan_and_request(
            &mut adapter,
            native_request(organization, resource, "fx-native", 2_000),
        )
        .unwrap();
    pipeline.dispatch(&mut adapter, "fx-native").unwrap();
    pipeline
        .accept_environment(native_snapshot(organization, resource, 12_000, 10, 100))
        .unwrap();

    let resolution = pipeline.confirm(&adapter, "fx-native").unwrap();
    assert!(matches!(resolution, EffectResolutionV1::Confirmed { .. }));
    assert_eq!(
        pipeline.authority().total(organization, resource),
        Some(Quantity::from_scaled(12_000).unwrap()),
        "the authoritative 12 000 already includes the confirmed +2 000"
    );
    assert_eq!(
        pipeline.authority().confirmed_delta(organization, resource),
        Some(0),
        "an already-absorbed effect is never credited a second time"
    );
}

#[test]
fn reaccepting_the_pre_effect_snapshot_does_not_retire_a_verified_credit() {
    // P2c: re-accepting the pre-effect snapshot (even at the confirmation tick)
    // must not retire a credit the game's stock never included.
    let organization = OrganizationId(1);
    let resource = ResourceId(7);
    let mut pipeline =
        AdapterPipelineV1::new(save(), PipelinePolicyV1::reference(), Tick::new(10)).unwrap();
    pipeline
        .accept_environment(native_snapshot(organization, resource, 10_000, 0, 100))
        .unwrap();
    let mut adapter = TestAdapter::new(
        identity("lab", &save()),
        &[("produce_native", Capability::Supported)],
    )
    .with_counter("produced", 0);
    pipeline.register_adapter(adapter.declaration()).unwrap();
    pipeline
        .submit_effect(
            &mut adapter,
            native_request(organization, resource, "fx-native", 2_000),
        )
        .unwrap();
    assert_eq!(
        pipeline.authority().total(organization, resource),
        Some(Quantity::from_scaled(12_000).unwrap())
    );

    pipeline
        .accept_environment(native_snapshot(organization, resource, 10_000, 10, 100))
        .unwrap();
    assert_eq!(
        pipeline.authority().total(organization, resource),
        Some(Quantity::from_scaled(12_000).unwrap()),
        "the game still reports the pre-effect stock, so the effect is not absorbed"
    );
    assert_eq!(
        pipeline.authority().confirmed_delta(organization, resource),
        Some(2_000),
        "an equal observation tick is not evidence of absorption"
    );
}

#[test]
fn crash_recovery_absorbs_a_post_effect_observation_before_resume_confirms() {
    // P2d: the same converse order through crash recovery.
    let organization = OrganizationId(1);
    let resource = ResourceId(7);
    let mut pipeline =
        AdapterPipelineV1::new(save(), PipelinePolicyV1::reference(), Tick::new(10)).unwrap();
    pipeline
        .accept_environment(native_snapshot(organization, resource, 10_000, 0, 100))
        .unwrap();
    let mut adapter = TestAdapter::new(
        identity("lab", &save()),
        &[("produce_native", Capability::Supported)],
    )
    .with_counter("produced", 0);
    pipeline.register_adapter(adapter.declaration()).unwrap();
    pipeline
        .plan_and_request(
            &mut adapter,
            native_request(organization, resource, "fx-native", 2_000),
        )
        .unwrap();
    pipeline.dispatch(&mut adapter, "fx-native").unwrap();
    pipeline
        .accept_environment(native_snapshot(organization, resource, 12_000, 10, 100))
        .unwrap();
    let exported = pipeline.to_json().unwrap();
    drop(pipeline);

    let mut resumed = AdapterPipelineV1::from_json(&exported, Tick::new(10)).unwrap();
    let report = resumed.resume(&mut adapter).unwrap();
    assert_eq!(report.confirmations, 1);
    assert_eq!(
        resumed.authority().total(organization, resource),
        Some(Quantity::from_scaled(12_000).unwrap()),
        "recovery must not credit a delta the restored authoritative stock already includes"
    );
    assert_eq!(
        resumed.authority().confirmed_delta(organization, resource),
        Some(0)
    );
}

#[test]
fn pipeline_ingress_rejects_a_native_credit_without_a_matching_confirmation() {
    let organization = OrganizationId(1);
    let resource = ResourceId(7);
    let mut pipeline = fresh_pipeline();
    pipeline
        .accept_environment(native_snapshot(organization, resource, 10_000, 0, 9))
        .unwrap();
    let mut adapter = TestAdapter::new(
        identity("lab", &save()),
        &[("produce_native", Capability::Supported)],
    )
    .with_counter("produced", 0);
    pipeline.register_adapter(adapter.declaration()).unwrap();
    pipeline
        .submit_effect(
            &mut adapter,
            native_request(organization, resource, "fx-native", 2_000),
        )
        .unwrap();
    let exported = pipeline.to_json().unwrap();
    assert!(
        AdapterPipelineV1::from_json(&exported, Tick::new(4)).is_ok(),
        "the untampered pipeline still reloads"
    );

    let mut forged_effect: serde_json::Value = serde_json::from_str(&exported).unwrap();
    forged_effect["authority"]["sources"]["1:7"]["confirmed"]["forged-effect"] =
        serde_json::json!({"delta": 100_000, "confirmed_at": 4});
    assert!(
        matches!(
            AdapterPipelineV1::from_json(&forged_effect.to_string(), Tick::new(4)),
            Err(PipelineError::NativeCreditMismatch { .. })
        ),
        "a persisted native credit with no matching journal confirmation is refused"
    );

    let mut forged_delta: serde_json::Value = serde_json::from_str(&exported).unwrap();
    forged_delta["authority"]["sources"]["1:7"]["confirmed"]["fx-native"]["delta"] =
        serde_json::Value::from(1_000);
    assert!(
        matches!(
            AdapterPipelineV1::from_json(&forged_delta.to_string(), Tick::new(4)),
            Err(PipelineError::NativeCreditMismatch { .. })
        ),
        "a persisted credit must carry the journaled summed delta"
    );

    let mut future_credit: serde_json::Value = serde_json::from_str(&exported).unwrap();
    future_credit["authority"]["sources"]["1:7"]["confirmed"]["fx-native"]["confirmed_at"] =
        serde_json::Value::from(9);
    assert!(
        matches!(
            AdapterPipelineV1::from_json(&future_credit.to_string(), Tick::new(4)),
            Err(PipelineError::NativeCreditMismatch { .. })
        ),
        "a persisted credit confirmed after the restored tick is refused"
    );
}

#[test]
fn an_expired_observation_is_a_usable_native_baseline() {
    // P2i: the observation merely expired before the effect request. `Stale.last`
    // is the quantity `observe` reports, so it must be the baseline too; otherwise
    // the confirmation compares against nothing and credits a delta the game's own
    // post-effect report already contains (permanently, 14 000 vs 12 000).
    let organization = OrganizationId(1);
    let resource = ResourceId(7);
    let mut pipeline =
        AdapterPipelineV1::new(save(), PipelinePolicyV1::reference(), Tick::new(10)).unwrap();
    pipeline
        .accept_environment(native_snapshot(organization, resource, 10_000, 0, 10))
        .unwrap();
    let mut adapter = TestAdapter::new(
        identity("lab", &save()),
        &[("produce_native", Capability::Supported)],
    )
    .with_counter("produced", 0);
    pipeline.register_adapter(adapter.declaration()).unwrap();
    pipeline.advance_to(Tick::new(12)).unwrap();
    assert_eq!(
        pipeline.authority().state(organization, resource),
        NativeSourceStateV1::Stale {
            last: Quantity::from_scaled(10_000).unwrap()
        },
        "the expired observation keeps its last authoritative quantity"
    );

    pipeline
        .plan_and_request(
            &mut adapter,
            native_request(organization, resource, "fx-native", 2_000),
        )
        .unwrap();
    pipeline.dispatch(&mut adapter, "fx-native").unwrap();
    pipeline
        .accept_environment(native_snapshot(organization, resource, 12_000, 12, 100))
        .unwrap();

    assert!(matches!(
        pipeline.confirm(&adapter, "fx-native").unwrap(),
        EffectResolutionV1::Confirmed { .. }
    ));
    assert_eq!(
        pipeline.authority().total(organization, resource),
        Some(Quantity::from_scaled(12_000).unwrap()),
        "the authoritative 12 000 already includes the confirmed +2 000"
    );
    assert!(
        pipeline.canonical_inputs().native_sources["1:7"]
            .confirmed
            .is_empty(),
        "an absorbed delta is not credited a second time"
    );
}

#[test]
fn confirming_while_the_source_is_stale_keeps_the_credit_until_a_report_absorbs_it() {
    // Same expired-observation order without a post-effect report before the
    // confirmation: the credit stands in for a not-yet-visible delta instead of
    // failing after the game was already mutated.
    let organization = OrganizationId(1);
    let resource = ResourceId(7);
    let mut pipeline =
        AdapterPipelineV1::new(save(), PipelinePolicyV1::reference(), Tick::new(10)).unwrap();
    pipeline
        .accept_environment(native_snapshot(organization, resource, 10_000, 0, 10))
        .unwrap();
    let mut adapter = TestAdapter::new(
        identity("lab", &save()),
        &[("produce_native", Capability::Supported)],
    )
    .with_counter("produced", 0);
    pipeline.register_adapter(adapter.declaration()).unwrap();
    pipeline.advance_to(Tick::new(12)).unwrap();
    pipeline
        .plan_and_request(
            &mut adapter,
            native_request(organization, resource, "fx-native", 2_000),
        )
        .unwrap();
    pipeline.dispatch(&mut adapter, "fx-native").unwrap();

    assert!(matches!(
        pipeline.confirm(&adapter, "fx-native").unwrap(),
        EffectResolutionV1::Confirmed { .. }
    ));
    assert_eq!(
        pipeline.authority().total(organization, resource),
        None,
        "a stale source has no displayable total; it is not zero"
    );
    assert!(
        !pipeline.canonical_inputs().native_sources["1:7"]
            .confirmed
            .is_empty(),
        "the confirmed delta stands in while the game has not re-reported"
    );

    pipeline
        .accept_environment(native_snapshot(organization, resource, 12_000, 12, 100))
        .unwrap();
    assert_eq!(
        pipeline.authority().total(organization, resource),
        Some(Quantity::from_scaled(12_000).unwrap()),
        "the first fresh report absorbs the standing credit instead of adding to it"
    );
    assert!(
        pipeline.canonical_inputs().native_sources["1:7"]
            .confirmed
            .is_empty()
    );
}

#[test]
fn a_native_effect_without_an_authoritative_baseline_is_refused_before_application() {
    // P2e: the host never observed the stock. Applying first and reconciling
    // afterwards is what made the double count permanent; the intent must be
    // refused before any application instead.
    let organization = OrganizationId(1);
    let resource = ResourceId(7);
    let mut pipeline =
        AdapterPipelineV1::new(save(), PipelinePolicyV1::reference(), Tick::new(10)).unwrap();
    let mut adapter = TestAdapter::new(
        identity("lab", &save()),
        &[("produce_native", Capability::Supported)],
    )
    .with_counter("produced", 0);
    pipeline.register_adapter(adapter.declaration()).unwrap();

    let planned = pipeline.plan_and_request(
        &mut adapter,
        native_request(organization, resource, "fx-native", 2_000),
    );
    assert!(
        matches!(
            planned,
            Err(PipelineError::Authority(
                NativeAuthorityError::NativeBaselineUnknown
            ))
        ),
        "an absent native baseline is a typed refusal, got {planned:?}"
    );
    assert!(pipeline.journal().entry("fx-native").is_none());
    assert_eq!(adapter.apply_calls(), 0);

    let submitted = pipeline.submit_effect(
        &mut adapter,
        native_request(organization, resource, "fx-submit", 2_000),
    );
    assert!(
        matches!(
            submitted,
            Err(PipelineError::Authority(
                NativeAuthorityError::NativeBaselineUnknown
            ))
        ),
        "submit_effect refuses the same intent, got {submitted:?}"
    );
    assert!(pipeline.journal().entry("fx-submit").is_none());
    assert_eq!(adapter.apply_calls(), 0);
    assert_eq!(adapter.counter("produced"), 0);
    assert_eq!(
        pipeline.authority().state(organization, resource),
        NativeSourceStateV1::Absent
    );
}

#[test]
fn a_native_effect_on_an_unobservable_source_is_refused_instead_of_stalling() {
    // P2h: no `Known` quantity was ever captured, so the old confirm-time credit
    // failed only after the game had been mutated and left the journal `Applied`.
    let organization = OrganizationId(1);
    for (resource, availability) in [
        (ResourceId(2), Availability::Unknown),
        (ResourceId(3), Availability::Unsupported),
        (ResourceId(4), Availability::TemporarilyUnavailable),
    ] {
        let mut pipeline =
            AdapterPipelineV1::new(save(), PipelinePolicyV1::reference(), Tick::new(10)).unwrap();
        pipeline
            .accept_environment(EnvironmentSnapshot {
                stock_observations: Some(BTreeMap::from([(
                    organization,
                    BTreeMap::from([(resource, availability)]),
                )])),
                ..EnvironmentSnapshot::default()
            })
            .unwrap();
        let mut adapter = TestAdapter::new(
            identity("lab", &save()),
            &[("produce_native", Capability::Supported)],
        )
        .with_counter("produced", 0);
        pipeline.register_adapter(adapter.declaration()).unwrap();
        let effect_id = format!("fx-{}", resource.0);
        let result = pipeline.submit_effect(
            &mut adapter,
            native_request(organization, resource, &effect_id, 2_000),
        );
        assert!(
            matches!(
                result,
                Err(PipelineError::Authority(
                    NativeAuthorityError::NativeBaselineUnknown
                ))
            ),
            "resource {} must be refused before application, got {result:?}",
            resource.0
        );
        assert_eq!(adapter.apply_calls(), 0);
        assert!(pipeline.journal().entry(&effect_id).is_none());
        assert_eq!(adapter.counter("produced"), 0);
    }
}

#[test]
fn pipeline_ingress_rejects_a_journal_consistent_credit_for_an_absorbed_delta() {
    // P10: the document carries `Known 12 000` plus a credit whose journal entry
    // says baseline 10 000 + delta 2 000. The runtime can never produce that pair
    // (confirm would have absorbed it), so a journal match is not enough.
    let organization = OrganizationId(1);
    let resource = ResourceId(7);
    let mut pipeline =
        AdapterPipelineV1::new(save(), PipelinePolicyV1::reference(), Tick::new(4)).unwrap();
    pipeline
        .accept_environment(native_snapshot(organization, resource, 10_000, 0, 100))
        .unwrap();
    let mut adapter = TestAdapter::new(
        identity("lab", &save()),
        &[("produce_native", Capability::Supported)],
    )
    .with_counter("produced", 0);
    pipeline.register_adapter(adapter.declaration()).unwrap();
    pipeline
        .submit_effect(
            &mut adapter,
            native_request(organization, resource, "fx-native", 2_000),
        )
        .unwrap();
    assert_eq!(
        pipeline.authority().total(organization, resource),
        Some(Quantity::from_scaled(12_000).unwrap())
    );

    // The game reports the post-effect stock itself, so the runtime absorbs the
    // credit. The persisted document is therefore credit-free.
    pipeline
        .accept_environment(native_snapshot(organization, resource, 12_000, 4, 100))
        .unwrap();
    assert_eq!(
        pipeline.authority().total(organization, resource),
        Some(Quantity::from_scaled(12_000).unwrap())
    );
    assert!(
        pipeline.canonical_inputs().native_sources["1:7"]
            .confirmed
            .is_empty()
    );

    let exported = pipeline.to_json().unwrap();
    assert!(
        AdapterPipelineV1::from_json(&exported, Tick::new(4)).is_ok(),
        "the untampered pipeline still reloads"
    );
    let mut absorbed_credit: serde_json::Value = serde_json::from_str(&exported).unwrap();
    assert_eq!(
        absorbed_credit["journal"]["entries"]["fx-native"]["native_authority_baseline"],
        serde_json::Value::from(10_000),
        "the journal entry still records the pre-effect baseline"
    );
    let confirmed_at =
        absorbed_credit["journal"]["entries"]["fx-native"]["state"]["confirmed_at"].clone();
    absorbed_credit["authority"]["sources"]["1:7"]["confirmed"]["fx-native"] =
        serde_json::json!({ "delta": 2_000, "confirmed_at": confirmed_at });
    assert!(
        matches!(
            AdapterPipelineV1::from_json(&absorbed_credit.to_string(), Tick::new(4)),
            Err(PipelineError::NativeCreditMismatch { .. })
        ),
        "baseline 10 000 + delta 2 000 equals the persisted 12 000, a pair the \
         runtime would have absorbed"
    );
}

#[test]
fn pipeline_ingress_bounds_the_cumulative_native_credit_sum() {
    // PG1/PG2: two maximum-size credits on one source overflow the reported
    // total and used to panic `confirmed_delta()` in a debug build. The runtime
    // cannot produce that pair, so ingress refuses it before it can be read.
    let organization = OrganizationId(1);
    let resource = ResourceId(7);
    let mut pipeline =
        AdapterPipelineV1::new(save(), PipelinePolicyV1::reference(), Tick::new(4)).unwrap();
    pipeline
        .accept_environment(native_snapshot(organization, resource, 0, 0, 100))
        .unwrap();
    let mut adapter = TestAdapter::new(
        identity("lab", &save()),
        &[("produce_native", Capability::Supported)],
    )
    .with_counter("produced", 0);
    pipeline.register_adapter(adapter.declaration()).unwrap();
    pipeline
        .submit_effect(
            &mut adapter,
            native_request(organization, resource, "fx-one", MAX_EFFECT_AMOUNT_SCALED),
        )
        .unwrap();
    assert_eq!(
        pipeline.authority().total(organization, resource),
        Some(Quantity::from_scaled(MAX_EFFECT_AMOUNT_SCALED).unwrap())
    );
    let exported = pipeline.to_json().unwrap();
    assert!(
        AdapterPipelineV1::from_json(&exported, Tick::new(4)).is_ok(),
        "one maximum-size credit still reloads"
    );

    let mut overflowing: serde_json::Value = serde_json::from_str(&exported).unwrap();
    let confirmed_at = overflowing["journal"]["entries"]["fx-one"]["state"]["confirmed_at"].clone();
    let mut second = overflowing["journal"]["entries"]["fx-one"].clone();
    second["sequence"] = serde_json::Value::from(2);
    second["intent"]["effect_id"] = serde_json::Value::from("fx-two");
    second["state"]["receipt"]["effect_id"] = serde_json::Value::from("fx-two");
    second["state"]["verification"]["effect_id"] = serde_json::Value::from("fx-two");
    second["state"]["outcome"]["effect_id"] = serde_json::Value::from("fx-two");
    overflowing["journal"]["entries"]["fx-two"] = second;
    overflowing["journal"]["next_sequence"] = serde_json::Value::from(3);
    overflowing["authority"]["sources"]["1:7"]["confirmed"]["fx-two"] =
        serde_json::json!({ "delta": MAX_EFFECT_AMOUNT_SCALED, "confirmed_at": confirmed_at });
    assert!(
        matches!(
            AdapterPipelineV1::from_json(&overflowing.to_string(), Tick::new(4)),
            Err(PipelineError::Authority(NativeAuthorityError::Overflow))
        ),
        "two maximum-size credits on one source cannot be summed and must not reload"
    );
}

#[test]
fn a_failed_attempt_keeps_its_baseline_and_the_next_report_self_heals() {
    // N-08: the deferral baseline is the first attempt's, even when that attempt
    // failed without mutating the game. A later authoritative change can therefore
    // make the retry absorb a delta the game never received; the next authoritative
    // report heals the total. Refreshing on every attempt would double count when
    // the failed attempt did mutate.
    let organization = OrganizationId(1);
    let resource = ResourceId(7);
    let mut pipeline =
        AdapterPipelineV1::new(save(), PipelinePolicyV1::reference(), Tick::new(4)).unwrap();
    pipeline
        .accept_environment(native_snapshot(organization, resource, 10_000, 0, 100))
        .unwrap();
    let mut adapter = TestAdapter::new(
        identity("lab", &save()),
        &[("produce_native", Capability::Supported)],
    )
    .with_counter("produced", 0);
    pipeline.register_adapter(adapter.declaration()).unwrap();
    adapter.fail_next_apply(AdapterFaultV1::Unavailable("native bridge offline".into()));
    let resolution = pipeline
        .submit_effect(
            &mut adapter,
            native_request(organization, resource, "fx-native", 2_000),
        )
        .unwrap();
    let retry_at = match resolution {
        EffectResolutionV1::Deferred { retry_at, .. } => retry_at,
        other => panic!("expected a deferral, got {other:?}"),
    };
    assert_eq!(adapter.counter("produced"), 0, "nothing was applied");

    // The game reports an unrelated change before the retry applies.
    pipeline
        .accept_environment(native_snapshot(organization, resource, 12_000, 4, 100))
        .unwrap();
    pipeline.advance_to(retry_at).unwrap();
    let report = pipeline.resume(&mut adapter).unwrap();
    assert_eq!(report.confirmations, 1);
    assert_eq!(adapter.counter("produced"), 2_000);
    assert_eq!(
        pipeline.authority().total(organization, resource),
        Some(Quantity::from_scaled(12_000).unwrap()),
        "the retained 10 000 baseline plus +2 000 equals the 12 000 the game \
         already reported, so the delta is absorbed even though the game never got it"
    );
    assert!(
        pipeline.canonical_inputs().native_sources["1:7"]
            .confirmed
            .is_empty()
    );

    // The next authoritative report of the authentic stock self-heals the total.
    pipeline
        .accept_environment(native_snapshot(organization, resource, 14_000, 6, 100))
        .unwrap();
    assert_eq!(
        pipeline.authority().total(organization, resource),
        Some(Quantity::from_scaled(14_000).unwrap())
    );
}

#[test]
fn journal_ingress_checks_receipt_and_verification_schema_versions() {
    let mut adapter = TestAdapter::new(
        identity("lab", &save()),
        &[("adjust_budget", Capability::Supported)],
    )
    .with_counter("patrol_slots", 10);
    let mut pipeline = registered(&mut adapter);
    pipeline
        .submit_effect(
            &mut adapter,
            intent(
                "fx-confirmed",
                "adjust_budget",
                "store",
                &[("patrol_slots", "slots", -3)],
            ),
        )
        .unwrap();
    let exported = pipeline.journal().to_json().unwrap();
    assert!(EffectJournalV1::from_json(&exported, save(), Tick::new(4)).is_ok());

    let mut future_receipt: serde_json::Value = serde_json::from_str(&exported).unwrap();
    future_receipt["entries"]["fx-confirmed"]["state"]["receipt"]["schema_version"] =
        serde_json::Value::from(99);
    assert!(
        matches!(
            EffectJournalV1::from_json(&future_receipt.to_string(), save(), Tick::new(4)),
            Err(JournalError::Invalid(message)) if message.contains("receipt schema")
        ),
        "an unknown persisted receipt schema is refused"
    );

    let mut future_verification: serde_json::Value = serde_json::from_str(&exported).unwrap();
    future_verification["entries"]["fx-confirmed"]["state"]["verification"]["schema_version"] =
        serde_json::Value::from(99);
    assert!(
        matches!(
            EffectJournalV1::from_json(&future_verification.to_string(), save(), Tick::new(4)),
            Err(JournalError::Invalid(_))
        ),
        "an unknown persisted verification schema is refused"
    );
}

#[test]
fn a_deferred_native_effect_records_its_baseline_at_the_first_application() {
    // A deferred effect is applied later; the pre-effect authoritative quantity is
    // the one held at that first attempt, not the one held when it was requested.
    let organization = OrganizationId(1);
    let resource = ResourceId(7);
    let mut pipeline = fresh_pipeline();
    pipeline
        .accept_environment(native_snapshot(organization, resource, 10_000, 0, 9))
        .unwrap();
    let mut adapter = TestAdapter::new(
        identity("lab", &save()),
        &[("produce_native", Capability::Supported)],
    )
    .with_counter("produced", 0);
    pipeline.register_adapter(adapter.declaration()).unwrap();
    pipeline
        .set_requirement_availability("store:fuel", "available", Availability::<Quantity>::Unknown)
        .unwrap();
    let mut request = native_request(organization, resource, "fx-native", 2_000);
    request.requirement = Some(RequirementRefV1 {
        subject: "store:fuel".into(),
        property: "available".into(),
    });
    assert!(matches!(
        pipeline.submit_effect(&mut adapter, request).unwrap(),
        EffectResolutionV1::Deferred { .. }
    ));

    // While the effect is deferred it has not been applied, so the game reporting
    // 12 000 does not include this +2 000.
    pipeline
        .accept_environment(native_snapshot(organization, resource, 12_000, 4, 20))
        .unwrap();
    pipeline
        .set_requirement_availability(
            "store:fuel",
            "available",
            Availability::Known {
                value: Quantity::ZERO,
                provenance: provenance(4, 20),
            },
        )
        .unwrap();
    pipeline.advance_to(Tick::new(6)).unwrap();

    let report = pipeline.resume(&mut adapter).unwrap();
    assert_eq!(report.confirmations, 1);
    assert_eq!(
        pipeline.authority().total(organization, resource),
        Some(Quantity::from_scaled(14_000).unwrap()),
        "the applied +2 000 is not part of the 12 000 the game reported earlier"
    );
    assert_eq!(
        pipeline.authority().confirmed_delta(organization, resource),
        Some(2_000)
    );
}

#[test]
fn authority_states_are_distinct_and_unobservable_production_is_refused() {
    let mut pipeline = fresh_pipeline();
    let organization = OrganizationId(1);
    let known_zero = Quantity::ZERO;
    let snapshot = EnvironmentSnapshot {
        stock_observations: Some(BTreeMap::from([(
            organization,
            BTreeMap::from([
                (
                    ResourceId(1),
                    Availability::Known {
                        value: known_zero,
                        provenance: provenance(0, 9),
                    },
                ),
                (ResourceId(2), Availability::Unknown),
                (ResourceId(3), Availability::Unsupported),
                (ResourceId(4), Availability::TemporarilyUnavailable),
            ]),
        )])),
        ..EnvironmentSnapshot::default()
    };
    pipeline.accept_environment(snapshot).unwrap();
    assert_eq!(
        pipeline.authority().state(organization, ResourceId(1)),
        NativeSourceStateV1::Known {
            quantity: known_zero
        }
    );
    assert_eq!(
        pipeline.authority().state(organization, ResourceId(2)),
        NativeSourceStateV1::Unknown
    );
    assert_eq!(
        pipeline.authority().state(organization, ResourceId(3)),
        NativeSourceStateV1::Unsupported
    );
    assert_eq!(
        pipeline.authority().state(organization, ResourceId(4)),
        NativeSourceStateV1::TemporarilyUnavailable
    );
    for (resource, expected) in [
        (ResourceId(2), NativeAuthorityError::UnknownSource),
        (ResourceId(3), NativeAuthorityError::UnsupportedSource),
        (ResourceId(4), NativeAuthorityError::TemporarilyUnavailable),
    ] {
        assert_eq!(
            pipeline.credit_fde_production(
                organization,
                resource,
                Quantity::from_scaled(1_000).unwrap()
            ),
            Err(expected)
        );
    }
    assert_eq!(
        pipeline.authority().total(organization, ResourceId(2)),
        None,
        "unknown is not zero"
    );
    // A resource the world never claimed can carry FDE-only production.
    assert_eq!(
        pipeline.credit_fde_production(
            organization,
            ResourceId(9),
            Quantity::from_scaled(1_000).unwrap()
        ),
        Ok(Quantity::from_scaled(1_000).unwrap())
    );
    assert_eq!(
        pipeline.authority().synthetic(organization, ResourceId(9)),
        Some(Quantity::from_scaled(1_000).unwrap())
    );

    // Expiry turns a known native stock into stale state; it never becomes zero.
    pipeline.advance_to(Tick::new(10)).unwrap();
    assert_eq!(
        pipeline.authority().state(organization, ResourceId(1)),
        NativeSourceStateV1::Stale { last: known_zero }
    );
    assert_eq!(
        pipeline.authority().total(organization, ResourceId(1)),
        None
    );
}
