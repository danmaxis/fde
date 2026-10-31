//! Effect journal, crash recovery, retries and adversarial reconciliation tests.
mod support;

use fde_environment_api::{Availability, EnvironmentSnapshot, provenance};
use fde_host::adapter::authority::{NativeAuthorityError, NativeSourceStateV1};
use fde_host::adapter::journal::{EffectJournalV1, JournalError, JournalStateV1};
use fde_host::adapter::pipeline::{
    AdapterPipelineV1, EffectResolutionV1, PipelineError, PipelinePolicyV1,
};
use fde_host::adapter::protocol::{
    AdapterEndpointV1, AdapterFaultV1, EffectCauseV1, NativeStockRefV1, RequirementRefV1,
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
    pipeline
        .submit_effect(
            &mut adapter,
            intent("fx-1", "adjust_budget", "store", &[("fuel", "l", -10)]),
        )
        .unwrap();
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

    let mut duplicate_sequence: serde_json::Value = serde_json::from_str(&exported).unwrap();
    duplicate_sequence["entries"]["fx-1"]["sequence"] = serde_json::Value::from(0);
    assert!(matches!(
        EffectJournalV1::from_json(&duplicate_sequence.to_string(), save(), Tick::new(4)),
        Err(JournalError::Invalid(_))
    ));

    let mut bad_schema: serde_json::Value = serde_json::from_str(&exported).unwrap();
    bad_schema["schema_version"] = serde_json::Value::from(2);
    assert_eq!(
        EffectJournalV1::from_json(&bad_schema.to_string(), save(), Tick::new(4)),
        Err(JournalError::UnsupportedSchema(2))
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
