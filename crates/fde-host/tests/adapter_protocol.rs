//! PT protocol tests: environment absence/partiality, capability/save bindings,
//! precedence reuse, protected characters and protocol version skew.
mod support;

use fde_environment_api::{
    Availability, Capability as EnvironmentCapability, EnvironmentSnapshot, Fallback,
    SubsystemRequirement, SubsystemStatus, ValidationError, preflight, provenance,
};
use fde_host::adapter::pipeline::{
    AdapterPipelineV1, EffectGateV1, EffectResolutionV1, PipelineError, PipelinePolicyV1,
};
use fde_host::adapter::protocol::{
    AdapterFaultV1, EffectCauseV1, EffectScopeV1, RequirementGateV1, RequirementRefV1,
};
use fde_host::adapter::registry::RegistrationError;
use fde_host::adapter::validation_log::ValidationErrorCodeV1;
use fde_host::{Capability, Observation, ObservationKey, ObservationKind};
use fde_types::{Quantity, Tick};
use std::collections::{BTreeMap, BTreeSet};
use support::*;

fn fresh_pipeline() -> AdapterPipelineV1 {
    AdapterPipelineV1::new(save(), PipelinePolicyV1::reference(), Tick::new(4)).unwrap()
}

#[test]
fn pipeline_requires_no_environment_provider_and_mints_nothing() {
    let pipeline = fresh_pipeline();
    let inputs = pipeline.canonical_inputs();
    assert!(inputs.facts.is_empty());
    assert_eq!(inputs.environment, EnvironmentSnapshot::default());
    assert_eq!(inputs.native_sources, BTreeMap::new());
    let report = preflight(
        &[SubsystemRequirement::new(
            "mapping",
            vec![EnvironmentCapability::Locations],
            Fallback::Disable,
        )],
        &inputs.environment,
    );
    assert!(matches!(report[0].status, SubsystemStatus::Disabled { .. }));

    // An effect cannot be planned or applied without a declared adapter.
    let mut adapter = TestAdapter::new(
        identity("lab", &save()),
        &[("adjust_budget", Capability::Supported)],
    );
    let mut pipeline = pipeline;
    assert_eq!(
        pipeline.submit_effect(
            &mut adapter,
            intent("fx-1", "adjust_budget", "store", &[("fuel", "l", -1)])
        ),
        Err(PipelineError::Registration(
            RegistrationError::UnknownAdapter("lab".into())
        ))
    );
    assert!(pipeline.journal().is_empty());
    assert_eq!(adapter.apply_calls(), 0);
    assert_eq!(pipeline.canonical_inputs().facts, Vec::new());
}

#[test]
fn pt_04_partial_environment_states_are_gated_distinctly() {
    let known_zero = Availability::Known {
        value: Quantity::ZERO,
        provenance: provenance(1, 9),
    };
    assert_eq!(
        fde_host::adapter::protocol::availability_gate(&known_zero.clone().at(Tick::new(9))),
        RequirementGateV1::Proceed {
            value: Quantity::ZERO
        },
        "a known zero is a real value, not an absence"
    );
    assert!(matches!(
        fde_host::adapter::protocol::availability_gate(&known_zero.at(Tick::new(10))),
        RequirementGateV1::Defer { .. }
    ));
    assert!(matches!(
        fde_host::adapter::protocol::availability_gate(&Availability::<Quantity>::Unknown),
        RequirementGateV1::Defer { .. }
    ));
    assert!(matches!(
        fde_host::adapter::protocol::availability_gate(
            &Availability::<Quantity>::TemporarilyUnavailable
        ),
        RequirementGateV1::Defer { .. }
    ));
    assert!(matches!(
        fde_host::adapter::protocol::availability_gate(&Availability::<Quantity>::Unsupported),
        RequirementGateV1::Reject { .. }
    ));

    // The canonical input keeps every state distinct instead of collapsing to zero.
    let snapshot = EnvironmentSnapshot {
        stock_observations: Some(BTreeMap::from([
            (
                fde_types::OrganizationId(1),
                BTreeMap::from([
                    (
                        fde_types::ResourceId(1),
                        Availability::Known {
                            value: Quantity::from_scaled(3_000).unwrap(),
                            provenance: provenance(0, 9),
                        },
                    ),
                    (fde_types::ResourceId(2), Availability::Unknown),
                    (fde_types::ResourceId(3), Availability::Unsupported),
                    (
                        fde_types::ResourceId(4),
                        Availability::TemporarilyUnavailable,
                    ),
                    (
                        fde_types::ResourceId(5),
                        Availability::Known {
                            value: Quantity::ZERO,
                            provenance: provenance(0, 9),
                        },
                    ),
                ]),
            ),
            (
                fde_types::OrganizationId(2),
                BTreeMap::from([(
                    fde_types::ResourceId(1),
                    Availability::Known {
                        value: Quantity::ZERO,
                        provenance: provenance(0, 1),
                    },
                )]),
            ),
        ])),
        ..EnvironmentSnapshot::default()
    };
    let mut pipeline = fresh_pipeline();
    pipeline.advance_to(Tick::new(5)).unwrap();
    pipeline.accept_environment(snapshot).unwrap();
    let stocks = &pipeline
        .canonical_inputs()
        .environment
        .stock_observations
        .clone()
        .unwrap();
    let organization = &stocks[&fde_types::OrganizationId(1)];
    assert!(matches!(
        organization[&fde_types::ResourceId(1)],
        Availability::Known { value, .. } if value == Quantity::from_scaled(3_000).unwrap()
    ));
    assert!(matches!(
        organization[&fde_types::ResourceId(2)],
        Availability::Unknown
    ));
    assert!(matches!(
        organization[&fde_types::ResourceId(3)],
        Availability::Unsupported
    ));
    assert!(matches!(
        organization[&fde_types::ResourceId(4)],
        Availability::TemporarilyUnavailable
    ));
    assert!(matches!(
        organization[&fde_types::ResourceId(5)],
        Availability::Known { value, .. } if value == Quantity::ZERO
    ));
    assert!(
        matches!(
            stocks[&fde_types::OrganizationId(2)][&fde_types::ResourceId(1)],
            Availability::Stale { last, .. } if last == Quantity::ZERO
        ),
        "expired known values become stale, never unknown and never zero"
    );

    // The same five availability states must gate a real effect submission, not
    // only a helper. `Unsupported` rejects and `TemporarilyUnavailable` defers on
    // the production path.
    let mut pipeline = fresh_pipeline();
    let mut adapter = TestAdapter::new(
        identity("lab", &save()),
        &[("adjust_budget", Capability::Supported)],
    )
    .with_counter("fuel", 10);
    pipeline.register_adapter(adapter.declaration()).unwrap();
    let required = |effect_id: &str| {
        let mut request = intent(
            effect_id,
            "adjust_budget",
            "native_group:guard",
            &[("fuel", "l", -1)],
        );
        request.requirement = Some(RequirementRefV1 {
            subject: "store:fuel".into(),
            property: "available".into(),
        });
        request
    };

    pipeline
        .set_requirement_availability(
            "store:fuel",
            "available",
            Availability::<Quantity>::Unsupported,
        )
        .unwrap();
    assert!(
        matches!(
            pipeline
                .submit_effect(&mut adapter, required("fx-unsupported"))
                .unwrap(),
            EffectResolutionV1::Rejected { .. }
        ),
        "an unsupported requirement rejects through submit_effect"
    );

    pipeline
        .set_requirement_availability(
            "store:fuel",
            "available",
            Availability::<Quantity>::TemporarilyUnavailable,
        )
        .unwrap();
    assert!(
        matches!(
            pipeline
                .submit_effect(&mut adapter, required("fx-unavailable"))
                .unwrap(),
            EffectResolutionV1::Deferred { .. }
        ),
        "a temporarily unavailable requirement defers through submit_effect"
    );

    pipeline
        .set_requirement_availability("store:fuel", "available", Availability::Unknown)
        .unwrap();
    assert!(matches!(
        pipeline
            .submit_effect(&mut adapter, required("fx-unknown"))
            .unwrap(),
        EffectResolutionV1::Deferred { .. }
    ));

    pipeline
        .set_requirement_availability(
            "store:fuel",
            "available",
            Availability::Stale {
                last: Quantity::ZERO,
                provenance: provenance(1, 2),
            },
        )
        .unwrap();
    assert!(matches!(
        pipeline
            .submit_effect(&mut adapter, required("fx-stale"))
            .unwrap(),
        EffectResolutionV1::Deferred { .. }
    ));

    pipeline
        .set_requirement_availability(
            "store:fuel",
            "available",
            Availability::Known {
                value: Quantity::ZERO,
                provenance: provenance(0, 9),
            },
        )
        .unwrap();
    assert!(
        matches!(
            pipeline
                .submit_effect(&mut adapter, required("fx-known-zero"))
                .unwrap(),
            EffectResolutionV1::Confirmed { .. }
        ),
        "a known zero is a real supported value"
    );
    assert_eq!(
        adapter.apply_calls(),
        1,
        "only the known-zero requirement ever reached the adapter"
    );
    assert_eq!(adapter.counter("fuel"), 9);
}

#[test]
fn pt_08_unsupported_capability_rejects_without_applying() {
    let mut pipeline = fresh_pipeline();
    let mut adapter = TestAdapter::new(
        identity("lab", &save()),
        &[("create_native_faction", Capability::Unsupported)],
    );
    pipeline.register_adapter(adapter.declaration()).unwrap();
    let before = pipeline.canonical_inputs_json().unwrap();
    let resolution = pipeline
        .submit_effect(
            &mut adapter,
            intent(
                "fx-faction",
                "create_native_faction",
                "faction:guards",
                &[("affiliates", "people", 4)],
            ),
        )
        .unwrap();
    assert!(matches!(resolution, EffectResolutionV1::Rejected { .. }));
    assert_eq!(
        adapter.apply_calls(),
        0,
        "unsupported means never dispatched"
    );
    assert_eq!(
        pipeline
            .journal()
            .entry("fx-faction")
            .unwrap()
            .state
            .label(),
        "rejected"
    );
    assert_eq!(pipeline.canonical_inputs_json().unwrap(), before);
}

#[test]
fn pt_09_foreign_save_inputs_fail_without_mutating_state() {
    let mut pipeline = fresh_pipeline();
    let foreign = declaration(
        identity("lab", &other_save()),
        &[("adjust_budget", Capability::Supported)],
    );
    assert_eq!(
        pipeline.register_adapter(foreign),
        Err(PipelineError::Registration(RegistrationError::SaveMismatch))
    );
    let registry_before = pipeline.registry_json().unwrap();
    assert_eq!(pipeline.registry_json().unwrap(), registry_before);

    let observation = Observation {
        schema_version: 1,
        message_id: "lab:msg:1".into(),
        source: "lab".into(),
        source_sequence: 1,
        save: other_save(),
        tick: 4,
        subject: "npc:guard".into(),
        property: "alive".into(),
        kind: ObservationKind::State,
        value: serde_json::Value::Bool(true),
        provenance: "adapter:lab".into(),
        expires_at_tick: None,
    };
    let canonical_before = pipeline.canonical_inputs_json().unwrap();
    assert_eq!(
        pipeline.accept_observations(&[observation]),
        Err(PipelineError::Resolve(fde_host::ResolveError::WrongSave))
    );
    assert_eq!(pipeline.canonical_inputs_json().unwrap(), canonical_before);
    assert!(pipeline.journal().is_empty());

    // A whole pipeline snapshot exported under save A cannot be restored under B.
    let exported = pipeline.to_json().unwrap();
    let mut foreign_state: serde_json::Value = serde_json::from_str(&exported).unwrap();
    foreign_state["save"]["epoch"] = serde_json::Value::from("epoch-00");
    assert!(AdapterPipelineV1::from_json(&foreign_state.to_string(), Tick::new(4)).is_err());
    let mut foreign_journal: serde_json::Value = serde_json::from_str(&exported).unwrap();
    foreign_journal["journal"]["save"]["epoch"] = serde_json::Value::from("epoch-00");
    assert!(AdapterPipelineV1::from_json(&foreign_journal.to_string(), Tick::new(4)).is_err());

    // A genuine schema-1 pipeline embeds a schema-1 journal whose entries have no
    // owning adapter id. Mutating only the version would leave a v2-shaped body
    // that fails as malformed before the version could be checked.
    let mut shaped = fresh_pipeline();
    let mut shaped_adapter = TestAdapter::new(
        identity("lab", &save()),
        &[("adjust_budget", Capability::Supported)],
    );
    shaped
        .register_adapter(shaped_adapter.declaration())
        .unwrap();
    shaped
        .submit_effect(
            &mut shaped_adapter,
            intent("fx-v1", "adjust_budget", "store", &[("fuel", "l", -1)]),
        )
        .unwrap();
    let mut old_pipeline: serde_json::Value =
        serde_json::from_str(&shaped.to_json().unwrap()).unwrap();
    old_pipeline["schema_version"] = serde_json::Value::from(1);
    old_pipeline["journal"]["schema_version"] = serde_json::Value::from(1);
    for entry in old_pipeline["journal"]["entries"]
        .as_object_mut()
        .unwrap()
        .values_mut()
    {
        entry.as_object_mut().unwrap().remove("adapter_id");
    }
    assert_eq!(
        AdapterPipelineV1::from_json(&old_pipeline.to_string(), Tick::new(4)),
        Err(PipelineError::UnsupportedSchema(1)),
        "a genuine schema-1 pipeline is unsupported, not malformed"
    );
    assert!(AdapterPipelineV1::from_json(&exported, Tick::new(4)).is_ok());
}

/// Read-only inspection of canonical inputs is inert. This is NOT PT-10: PT-10
/// asks about opening maps and using zoom/filters in the UI, which lives outside
/// this gate and remains an explicitly unresolved evidence gap.
#[test]
fn read_only_pipeline_inspection_is_inert() {
    let mut pipeline = fresh_pipeline();
    let adapter = TestAdapter::new(
        identity("lab", &save()),
        &[("adjust_budget", Capability::Supported)],
    );
    pipeline.register_adapter(adapter.declaration()).unwrap();
    let first = pipeline.canonical_inputs_json().unwrap();
    let journal_before = pipeline.journal().to_json().unwrap();
    for _ in 0..3 {
        assert_eq!(pipeline.canonical_inputs_json().unwrap(), first);
    }
    assert_eq!(pipeline.journal().to_json().unwrap(), journal_before);
    assert_eq!(adapter.apply_calls(), 0);
}

#[test]
fn pt_11_domain_specific_resources_are_not_implicitly_converted() {
    let mut pipeline = fresh_pipeline();
    let mut lab = TestAdapter::new(
        identity("lab", &save()),
        &[("supply_synthetic_river", Capability::Supported)],
    )
    .with_counter("synthetic_river", 5_000);
    let mut modded = TestAdapter::new(
        identity("workshop", &save()),
        &[
            ("supply_synthetic_river", Capability::Unsupported),
            ("supply_workshop_rating", Capability::Supported),
        ],
    )
    .with_counter("workshop_water_rating", 7_000);
    pipeline.register_adapter(lab.declaration()).unwrap();
    pipeline.register_adapter(modded.declaration()).unwrap();

    let outcome = pipeline
        .submit_effect(
            &mut lab,
            intent(
                "fx-lab-river",
                "supply_synthetic_river",
                "world:lab",
                &[("synthetic_river", "litres", 1_000)],
            ),
        )
        .unwrap();
    assert!(matches!(outcome, EffectResolutionV1::Confirmed { .. }));
    assert_eq!(lab.counter("synthetic_river"), 6_000);
    assert_eq!(modded.counter("workshop_water_rating"), 7_000);

    let rejected = pipeline
        .submit_effect(
            &mut modded,
            intent(
                "fx-workshop-river",
                "supply_synthetic_river",
                "world:modded",
                &[("workshop_water_rating", "rating", 1_000)],
            ),
        )
        .unwrap();
    assert!(matches!(rejected, EffectResolutionV1::Rejected { .. }));
    assert_eq!(
        modded.counter("workshop_water_rating"),
        7_000,
        "a domain-specific resource is never mapped onto another adapter's resource"
    );
    let resources: Vec<_> = {
        let inputs = pipeline.canonical_inputs();
        inputs.native_sources.keys().cloned().collect()
    };
    assert!(
        resources.is_empty(),
        "unreported native sources stay absent, not zero"
    );
}

#[test]
fn pt_12_unknown_protocol_versions_are_validated_errors_not_panics() {
    let mut pipeline = fresh_pipeline();
    let journal_before = pipeline.journal().to_json().unwrap();

    let mut future_protocol = identity("lab", &save());
    future_protocol.protocol_version = 2;
    assert_eq!(
        future_protocol.validate(),
        Err(AdapterFaultV1::UnsupportedProtocolVersion(2))
    );
    assert_eq!(
        pipeline.register_adapter(declaration(
            future_protocol,
            &[("adjust_budget", Capability::Supported)]
        )),
        Err(PipelineError::Registration(RegistrationError::Protocol(
            AdapterFaultV1::UnsupportedProtocolVersion(2)
        )))
    );

    let mut future_api = identity("lab", &save());
    future_api.api_version = 9;
    assert_eq!(
        pipeline.register_adapter(declaration(
            future_api,
            &[("adjust_budget", Capability::Supported)]
        )),
        Err(PipelineError::Registration(RegistrationError::Protocol(
            AdapterFaultV1::UnsupportedApiVersion(9)
        )))
    );

    let mut future_schema = identity("lab", &save());
    future_schema.schema_version = 7;
    assert_eq!(
        pipeline.register_adapter(declaration(
            future_schema,
            &[("adjust_budget", Capability::Supported)]
        )),
        Err(PipelineError::Registration(RegistrationError::Protocol(
            AdapterFaultV1::UnsupportedSchema(7)
        )))
    );
    assert_eq!(pipeline.journal().to_json().unwrap(), journal_before);
    assert!(
        pipeline
            .registry_json()
            .unwrap()
            .contains("\"registrations\":{}")
    );

    // PT-12 requires a validated error *and* a log. Every rejected declaration
    // leaves one ordered, typed record, and none of them touched canonical state.
    let log = pipeline.validation_log();
    assert_eq!(log.len(), 3);
    assert_eq!(
        log.records()
            .iter()
            .map(|record| record.code)
            .collect::<Vec<_>>(),
        vec![
            ValidationErrorCodeV1::UnsupportedProtocolVersion,
            ValidationErrorCodeV1::UnsupportedApiVersion,
            ValidationErrorCodeV1::UnsupportedSchema,
        ]
    );
    assert_eq!(
        log.records()
            .iter()
            .map(|record| record.sequence)
            .collect::<Vec<_>>(),
        vec![1, 2, 3]
    );
    assert!(
        log.records()
            .iter()
            .all(|record| record.subject.as_deref() == Some("lab"))
    );
    assert!(log.records()[0].detail.contains('2'));
}

#[test]
fn capabilities_are_bound_to_save_and_epoch_and_redeclaration_is_explicit() {
    let mut pipeline = fresh_pipeline();
    let first = declaration(
        identity("lab", &save()),
        &[("adjust_budget", Capability::Supported)],
    );
    pipeline.register_adapter(first.clone()).unwrap();
    assert!(
        pipeline.register_adapter(first.clone()).is_ok(),
        "identical re-registration is idempotent"
    );
    assert_eq!(pipeline.registry().len(), 1);

    let mut changed = first.clone();
    changed.identity.content_version = 2;
    assert_eq!(
        pipeline.register_adapter(changed),
        Err(PipelineError::Registration(
            RegistrationError::ConflictingRedeclaration("lab".into())
        ))
    );

    let stale_epoch = declaration(
        identity("lab", &previous_epoch()),
        &[("adjust_budget", Capability::Supported)],
    );
    assert_eq!(
        pipeline.register_adapter(stale_epoch),
        Err(PipelineError::Registration(
            RegistrationError::EpochMismatch
        ))
    );
    assert_eq!(pipeline.registry().len(), 1);
}

#[test]
fn adapter_object_identity_must_match_its_registration() {
    let mut pipeline = fresh_pipeline();
    let registered = TestAdapter::new(
        identity("lab", &save()),
        &[("adjust_budget", Capability::Supported)],
    );
    pipeline.register_adapter(registered.declaration()).unwrap();
    let mut skewed = registered.clone();
    skewed.identity_mut().protocol_version = 2;
    assert_eq!(
        pipeline.submit_effect(
            &mut skewed,
            intent("fx-1", "adjust_budget", "store", &[("fuel", "l", -1)])
        ),
        Err(PipelineError::IdentityMismatch)
    );
    assert!(pipeline.journal().is_empty());
}

#[test]
fn host_precedence_and_tie_breaks_are_reused_for_canonical_inputs() {
    let strong = observation("g", "game", 1, "npc:captain", "health", 10);
    let weak = observation("m", "mod", 1, "npc:captain", "health", 1);

    let mut game_first_policy = PipelinePolicyV1::reference();
    game_first_policy.world.source_priority =
        BTreeMap::from([("game".into(), 0), ("mod".into(), 1)]);
    let mut game_first = AdapterPipelineV1::new(save(), game_first_policy, Tick::new(4)).unwrap();
    game_first
        .accept_observations(&[weak.clone(), strong.clone()])
        .unwrap();
    let game_inputs = game_first.canonical_inputs();
    assert_eq!(game_inputs.facts.len(), 1);
    assert_eq!(game_inputs.facts[0].observation.source, "game");
    assert_eq!(
        game_inputs.facts[0].observation.value,
        serde_json::json!(10)
    );

    // The same observations under the opposite world precedence must select the
    // other source: precedence is genuinely reused, not hard-coded.
    let mut mod_first_policy = PipelinePolicyV1::reference();
    mod_first_policy.world.source_priority =
        BTreeMap::from([("game".into(), 1), ("mod".into(), 0)]);
    let mut mod_first = AdapterPipelineV1::new(save(), mod_first_policy, Tick::new(4)).unwrap();
    mod_first
        .accept_observations(&[strong.clone(), weak.clone()])
        .unwrap();
    let mod_inputs = mod_first.canonical_inputs();
    assert_eq!(mod_inputs.facts.len(), 1);
    assert_eq!(mod_inputs.facts[0].observation.source, "mod");
    assert_eq!(mod_inputs.facts[0].observation.value, serde_json::json!(1));
    assert_ne!(
        mod_inputs.facts, game_inputs.facts,
        "a different source_priority must change the winning source"
    );

    // Ingestion order never changes the winner within a policy.
    let mut reordered =
        AdapterPipelineV1::new(save(), game_first_policy_for_test(), Tick::new(4)).unwrap();
    reordered.accept_observations(&[strong, weak]).unwrap();
    assert_eq!(reordered.canonical_inputs().facts, game_inputs.facts);
}

fn game_first_policy_for_test() -> PipelinePolicyV1 {
    let mut policy = PipelinePolicyV1::reference();
    policy.world.source_priority = BTreeMap::from([("game".into(), 0), ("mod".into(), 1)]);
    policy
}

#[test]
fn protected_native_targets_are_rejected_while_authoritative_death_survives() {
    let mut policy = PipelinePolicyV1::reference();
    policy.world.protected_subjects = BTreeSet::from(["npc:captain".into()]);
    policy.world.death_authority = BTreeMap::from([(
        ObservationKey {
            subject: "npc:captain".into(),
            property: "alive".into(),
        },
        BTreeSet::from(["game".into()]),
    )]);
    let mut pipeline = AdapterPipelineV1::new(save(), policy, Tick::new(4)).unwrap();
    let mut adapter = TestAdapter::new(
        identity("lab", &save()),
        &[("kill_native", Capability::Supported)],
    )
    .with_counter("alive", 1);
    pipeline.register_adapter(adapter.declaration()).unwrap();

    let native = pipeline
        .submit_effect(
            &mut adapter,
            native_action(
                "fx-kill",
                "kill_native",
                "npc:captain",
                &[("alive", "flag", -1)],
            ),
        )
        .unwrap();
    assert!(matches!(native, EffectResolutionV1::Rejected { .. }));
    assert_eq!(adapter.apply_calls(), 0);

    let mut virtual_only = intent(
        "fx-virtual",
        "kill_native",
        "npc:captain",
        &[("alive", "flag", -1)],
    );
    virtual_only.native = false;
    let resolution = pipeline.submit_effect(&mut adapter, virtual_only).unwrap();
    assert!(matches!(resolution, EffectResolutionV1::Confirmed { .. }));

    let death = death_observation("g", "game", 1, "npc:captain");
    pipeline.accept_observations(&[death]).unwrap();
    let inputs = pipeline.canonical_inputs();
    let fact = inputs
        .facts
        .iter()
        .find(|fact| fact.observation.property == "alive")
        .expect("authoritative death must survive a protected-character policy");
    assert_eq!(fact.observation.kind, ObservationKind::Death);
}

#[test]
fn explainable_effect_keeps_its_cause_and_requirement_source() {
    let mut pipeline = fresh_pipeline();
    let mut adapter = TestAdapter::new(
        identity("lab", &save()),
        &[("adjust_budget", Capability::Supported)],
    )
    .with_counter("fuel", 10_000);
    pipeline.register_adapter(adapter.declaration()).unwrap();
    pipeline
        .accept_observations(&[observation("g", "game", 1, "store:fuel", "available", 500)])
        .unwrap();

    let mut request = intent(
        "fx-patrol",
        "adjust_budget",
        "native_group:guard",
        &[("fuel", "l", -2_000)],
    );
    request.cause = Some(EffectCauseV1 {
        source_id: "game".into(),
        observed_at: Tick::new(4),
        reason: "fuel bottleneck limits patrol slots".into(),
        quantity: Some(Quantity::from_scaled(500).unwrap()),
    });
    request.requirement = Some(RequirementRefV1 {
        subject: "store:fuel".into(),
        property: "available".into(),
    });
    let resolution = pipeline.submit_effect(&mut adapter, request).unwrap();
    assert!(matches!(resolution, EffectResolutionV1::Confirmed { .. }));
    let entry = pipeline.journal().entry("fx-patrol").unwrap();
    let cause = entry.intent.cause.as_ref().unwrap();
    assert_eq!(cause.source_id, "game");
    assert_eq!(cause.quantity, Some(Quantity::from_scaled(500).unwrap()));
    assert_eq!(
        entry.intent.requirement.as_ref().unwrap().subject,
        "store:fuel"
    );

    // A stale requirement defers instead of using yesterday's value.
    let mut stale = intent(
        "fx-patrol-2",
        "adjust_budget",
        "native_group:guard",
        &[("fuel", "l", -1)],
    );
    stale.requirement = Some(RequirementRefV1 {
        subject: "store:fuel".into(),
        property: "available".into(),
    });
    pipeline.advance_to(Tick::new(20)).unwrap();
    let resolution = pipeline.submit_effect(&mut adapter, stale).unwrap();
    assert!(
        matches!(resolution, EffectResolutionV1::Deferred { .. }),
        "an expired requirement must not be treated as current"
    );
    assert_eq!(adapter.counter("fuel"), 8_000);
}

#[test]
fn effect_gate_separates_deferral_from_rejection() {
    let mut pipeline = fresh_pipeline();
    let unknown = declaration(
        identity("lab", &save()),
        &[("adjust_budget", Capability::Unknown)],
    );
    pipeline.register_adapter(unknown).unwrap();
    let mut adapter = TestAdapter::new(
        identity("lab", &save()),
        &[("adjust_budget", Capability::Unknown)],
    );
    let request = intent("fx-1", "adjust_budget", "store", &[("fuel", "l", -1)]);
    assert!(matches!(
        pipeline.gate_effect("lab", &request).unwrap(),
        EffectGateV1::Defer { .. }
    ));
    assert!(matches!(
        pipeline.submit_effect(&mut adapter, request).unwrap(),
        EffectResolutionV1::Deferred { .. }
    ));
    assert_eq!(
        adapter.apply_calls(),
        0,
        "an unknown capability is never dispatched"
    );

    let read_only = TestAdapter::new(
        identity("lab", &save()),
        &[("adjust_budget", Capability::ReadOnly)],
    );
    let pipeline = {
        let mut registered = fresh_pipeline();
        registered
            .register_adapter(read_only.declaration())
            .unwrap();
        registered
    };
    assert_eq!(
        pipeline.gate_effect(
            "lab",
            &intent("fx-2", "adjust_budget", "store", &[("fuel", "l", -1)])
        ),
        Ok(EffectGateV1::Reject {
            reason: "capability is read-only".into()
        })
    );
}

#[test]
fn virtual_effects_never_claim_a_native_mutation() {
    let mut pipeline = fresh_pipeline();
    let mut adapter = TestAdapter::new(
        identity("lab", &save()),
        &[("adjust_budget", Capability::Supported)],
    )
    .with_counter("fuel", 10);
    pipeline.register_adapter(adapter.declaration()).unwrap();
    let mut request = intent(
        "fx-virtual",
        "adjust_budget",
        "fde:patrol",
        &[("fuel", "l", -1)],
    );
    request.native = false;
    let resolution = pipeline.submit_effect(&mut adapter, request).unwrap();
    assert!(matches!(
        resolution,
        EffectResolutionV1::Confirmed {
            scope: EffectScopeV1::Virtual,
            ..
        }
    ));
}

#[test]
fn requirement_availability_is_validated_when_set_and_at_restore() {
    let mut pipeline =
        AdapterPipelineV1::new(save(), PipelinePolicyV1::reference(), Tick::new(10)).unwrap();
    let value = Quantity::from_scaled(5).unwrap();

    assert_eq!(
        pipeline.set_requirement_availability(
            "store:fuel",
            "available",
            Availability::Known {
                value,
                provenance: provenance(11, 20),
            },
        ),
        Err(PipelineError::Environment(
            ValidationError::FutureObservation
        )),
        "a requirement observation from the future is refused at set time"
    );
    assert_eq!(
        pipeline.set_requirement_availability(
            "store:fuel",
            "available",
            Availability::Known {
                value,
                provenance: provenance(9, 8),
            },
        ),
        Err(PipelineError::Environment(
            ValidationError::ExpiryBeforeObservation
        ))
    );
    let mut overconfident = provenance(0, 20);
    overconfident.confidence = 5000;
    assert_eq!(
        pipeline.set_requirement_availability(
            "store:fuel",
            "available",
            Availability::Known {
                value,
                provenance: overconfident,
            },
        ),
        Err(PipelineError::Environment(
            ValidationError::ConfidenceOutOfRange
        ))
    );
    assert!(
        pipeline
            .requirement_availability("store:fuel", "available")
            .is_none(),
        "a rejected availability is never stored"
    );

    pipeline
        .set_requirement_availability(
            "store:fuel",
            "available",
            Availability::Known {
                value,
                provenance: provenance(0, 20),
            },
        )
        .unwrap();
    let exported = pipeline.to_json().unwrap();
    assert!(AdapterPipelineV1::from_json(&exported, Tick::new(10)).is_ok());

    let key = serde_json::to_string(&("store:fuel", "available")).unwrap();
    let mut future: serde_json::Value = serde_json::from_str(&exported).unwrap();
    future["requirement_availability"][key.as_str()]["Known"]["provenance"]["observed_at"] =
        serde_json::Value::from(11);
    assert_eq!(
        AdapterPipelineV1::from_json(&future.to_string(), Tick::new(10)),
        Err(PipelineError::Environment(
            ValidationError::FutureObservation
        )),
        "restore runs the same provenance and future-observation checks"
    );

    let mut extra: serde_json::Value = serde_json::from_str(&exported).unwrap();
    extra["requirement_availability"][key.as_str()]["Known"]["unexpected"] =
        serde_json::Value::from(true);
    assert!(
        AdapterPipelineV1::from_json(&extra.to_string(), Tick::new(10)).is_err(),
        "an unknown field on a persisted availability is refused"
    );
}

#[test]
fn validation_log_records_ingress_and_restore_rejections() {
    let mut pipeline = fresh_pipeline();
    let foreign = Observation {
        save: other_save(),
        ..observation("g1", "game", 1, "npc:captain", "health", 10)
    };
    assert!(pipeline.accept_observations(&[foreign]).is_err());

    let future_environment = EnvironmentSnapshot {
        stock_observations: Some(BTreeMap::from([(
            fde_types::OrganizationId(1),
            BTreeMap::from([(
                fde_types::ResourceId(1),
                Availability::Known {
                    value: Quantity::ZERO,
                    provenance: provenance(5, 9),
                },
            )]),
        )])),
        ..EnvironmentSnapshot::default()
    };
    assert!(pipeline.accept_environment(future_environment).is_err());
    assert!(
        pipeline
            .set_requirement_availability(
                "store:fuel",
                "available",
                Availability::Known {
                    value: Quantity::ZERO,
                    provenance: provenance(9, 8),
                },
            )
            .is_err()
    );
    assert_eq!(
        pipeline
            .validation_log()
            .records()
            .iter()
            .map(|record| (record.sequence, record.code))
            .collect::<Vec<_>>(),
        vec![
            (1, ValidationErrorCodeV1::InvalidObservation),
            (2, ValidationErrorCodeV1::InvalidEnvironment),
            (3, ValidationErrorCodeV1::InvalidAvailability),
        ],
        "live ingress rejections are recorded, ordered and typed"
    );

    let mut shifted: serde_json::Value =
        serde_json::from_str(&fresh_pipeline().to_json().unwrap()).unwrap();
    shifted["tick"] = serde_json::Value::from(5);
    let (result, log) = AdapterPipelineV1::from_json_with_log(&shifted.to_string(), Tick::new(4));
    assert!(result.is_err());
    assert_eq!(log.len(), 1);
    assert_eq!(
        log.records()[0].code,
        ValidationErrorCodeV1::InvalidPersistedState
    );
    assert_eq!(log.records()[0].sequence, 1);

    // A journal rejected during restore is recorded with the journal code, not
    // collapsed into a generic restore failure.
    let mut adapter = TestAdapter::new(
        identity("lab", &save()),
        &[("adjust_budget", Capability::Supported)],
    )
    .with_counter("fuel", 100);
    let mut source = fresh_pipeline();
    source.register_adapter(adapter.declaration()).unwrap();
    source
        .submit_effect(
            &mut adapter,
            intent("fx-1", "adjust_budget", "store", &[("fuel", "l", -1)]),
        )
        .unwrap();
    let mut document: serde_json::Value = serde_json::from_str(&source.to_json().unwrap()).unwrap();
    document["journal"]["entries"]["fx-1"]["intent_digest"] =
        serde_json::Value::from("fnv1a64:0000000000000000");
    let (result, log) = AdapterPipelineV1::from_json_with_log(&document.to_string(), Tick::new(4));
    assert!(result.is_err());
    assert_eq!(log.len(), 1);
    assert_eq!(
        log.records()[0].code,
        ValidationErrorCodeV1::InvalidJournalEntry
    );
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

fn death_observation(id: &str, source: &str, sequence: u64, subject: &str) -> Observation {
    Observation {
        schema_version: 1,
        message_id: id.into(),
        source: source.into(),
        source_sequence: sequence,
        save: save(),
        tick: 3,
        subject: subject.into(),
        property: "alive".into(),
        kind: ObservationKind::Death,
        value: serde_json::Value::Bool(false),
        provenance: format!("adapter:{source}"),
        expires_at_tick: None,
    }
}

#[test]
fn policy_roundtrips_and_unknown_fields_or_versions_are_refused() {
    let policy = PipelinePolicyV1::reference();
    let json = serde_json::to_string(&policy).unwrap();
    let restored: PipelinePolicyV1 = serde_json::from_str(&json).unwrap();
    assert_eq!(restored, policy);
    let mut unknown = serde_json::to_value(&policy).unwrap();
    unknown["unexpected"] = serde_json::Value::from(true);
    assert!(serde_json::from_value::<PipelinePolicyV1>(unknown).is_err());
    let mut future = policy.clone();
    future.schema_version = 9;
    assert_eq!(future.validate(), Err(PipelineError::UnsupportedSchema(9)));
    assert_eq!(
        PipelinePolicyV1 {
            defer_retry_ticks: 0,
            ..PipelinePolicyV1::reference()
        }
        .validate(),
        Err(PipelineError::InvalidPolicy(
            "defer_retry_ticks must be positive".into()
        ))
    );
}
