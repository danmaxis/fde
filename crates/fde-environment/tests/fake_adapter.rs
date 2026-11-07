//! End-to-end G17 pipeline through the executable fake adapter.
//!
//! PT-02 and PT-03 cover the synthetic laboratory map and the tile-free semantic
//! graph. The remaining tests prove the whole script is byte-identical across runs
//! and that a partial application enumerates exactly which parts applied.
use fde_environment::fake_adapter::{
    DEFAULT_PRODUCTION_EFFECT, DEFAULT_SUPPORTED_EFFECT, DEFAULT_UNSUPPORTED_EFFECT, FakeAdapterV1,
};
use fde_environment::laboratory::LabWorld;
use fde_environment::semantic_graph::SemanticGraph;
use fde_host::adapter::pipeline::{
    AdapterPipelineV1, CanonicalInputsV1, EffectResolutionV1, PipelinePolicyV1,
};
use fde_host::adapter::protocol::{
    ADAPTER_PROTOCOL_SCHEMA_VERSION, EffectCauseV1, EffectIntentV1, EffectPartV1, UnappliedPartV1,
};
use fde_host::{Capability, SaveIdentity};
use fde_types::{Quantity, Tick};
use std::collections::BTreeMap;

const MANIFEST: &str = r#"{
  "schema_version": 1,
  "source": "test:semantic",
  "map_mode": "semantic_graph",
  "locations": [
    {"id": "market", "kind": "facility", "name": "Market", "position": null},
    {"id": "guard_post", "kind": "facility", "name": "Guard post", "position": null}
  ],
  "edges": [
    {"id": "road", "from": "market", "to": "guard_post", "cost": 2, "unit": "km", "bidirectional": true}
  ],
  "capabilities": {"read_native_terrain": "unsupported"}
}"#;

fn save() -> SaveIdentity {
    SaveIdentity {
        save_id: "save-03".into(),
        epoch: "epoch-01".into(),
    }
}

/// A neutral effect intent. Virtual by default: N-2 makes `native: true` without a
/// `native_stock` a protocol error, and the laboratory and semantic-graph scenarios
/// publish no stocks at all, so their effects are virtual/institutional there
/// (doc 14 §6). The native-stock credit test opts in explicitly.
fn intent(
    effect_id: &str,
    effect: &str,
    target: &str,
    parts: &[(&str, &str, i64)],
) -> EffectIntentV1 {
    EffectIntentV1 {
        schema_version: ADAPTER_PROTOCOL_SCHEMA_VERSION,
        effect_id: effect_id.into(),
        idempotency_key: format!("{effect_id}:key"),
        effect: effect.into(),
        target: target.into(),
        native: false,
        requires_manual_balance: false,
        expected_native_version: "snapshot-1".into(),
        cause: None,
        requirement: None,
        native_stock: None,
        parts: parts
            .iter()
            .map(|(part_id, unit, amount)| {
                (
                    (*part_id).into(),
                    EffectPartV1 {
                        part_id: (*part_id).into(),
                        unit: (*unit).into(),
                        amount: *amount,
                    },
                )
            })
            .collect(),
    }
}

struct ScenarioResult {
    canonical: CanonicalInputsV1,
    canonical_json: String,
    journal_json: String,
    observations: Vec<String>,
    resolutions: Vec<EffectResolutionV1>,
}

fn run_laboratory_script(with_inspection: bool) -> ScenarioResult {
    let mut pipeline =
        AdapterPipelineV1::new(save(), PipelinePolicyV1::reference(), Tick::ZERO).unwrap();
    let world = LabWorld::generate(7, 12).unwrap();
    let snapshot = world.snapshot(Tick::ZERO, 32).unwrap();
    pipeline.accept_environment(snapshot).unwrap();
    if with_inspection {
        let _ = pipeline.canonical_inputs_json().unwrap();
    }

    let mut adapter = FakeAdapterV1::new("laboratory-fake", save(), Tick::ZERO);
    pipeline.register_adapter(adapter.declaration()).unwrap();
    adapter.advance_to(Tick::new(1));
    adapter.script_state(
        "game",
        "npc:guard-1",
        "assigned_patrols",
        4,
        Tick::new(1),
        Some(Tick::new(20)),
    );
    adapter.script_state(
        "game",
        "store:fuel",
        "available",
        12,
        Tick::new(1),
        Some(Tick::new(20)),
    );
    // Scripted out of guest-source order on purpose; the adapter must redeliver
    // them in stable (source, sequence) order.
    adapter.script_state(
        "mod",
        "store:fuel",
        "available",
        99,
        Tick::new(1),
        Some(Tick::new(20)),
    );
    pipeline.advance_to(Tick::new(1)).unwrap();
    let batch = adapter.drain_observations();
    let observations: Vec<String> = batch
        .iter()
        .map(|observation| format!("{}:{}", observation.source, observation.source_sequence))
        .collect();
    pipeline.accept_observations(&batch).unwrap();
    if with_inspection {
        let _ = pipeline.canonical_inputs_json().unwrap();
        let _ = pipeline.journal().to_json().unwrap();
    }
    pipeline.advance_to(Tick::new(2)).unwrap();
    adapter.advance_to(Tick::new(2));
    adapter.seed_counter("patrol_slots", 10);

    let mut request = intent(
        "fx-patrol-1",
        DEFAULT_SUPPORTED_EFFECT,
        "native_group:guard",
        &[("patrol_slots", "slots", -3)],
    );
    request.cause = Some(EffectCauseV1 {
        source_id: "game".into(),
        observed_at: Tick::new(1),
        reason: "fuel bottleneck reduces available patrol slots".into(),
        quantity: Some(Quantity::from_scaled(12).unwrap()),
    });
    let first = pipeline
        .submit_effect(&mut adapter, request.clone())
        .unwrap();
    // The same request redelivered must not apply twice.
    let second = pipeline.submit_effect(&mut adapter, request).unwrap();
    assert_eq!(first, second);
    assert_eq!(adapter.applications("fx-patrol-1"), 1);

    ScenarioResult {
        canonical: pipeline.canonical_inputs(),
        canonical_json: pipeline.canonical_inputs_json().unwrap(),
        journal_json: pipeline.journal().to_json().unwrap(),
        observations,
        resolutions: vec![first],
    }
}

#[test]
fn pt_02_synthetic_laboratory_environment_is_optional_and_byte_deterministic() {
    let first = run_laboratory_script(false);
    let second = run_laboratory_script(true);
    assert_eq!(
        first.canonical_json, second.canonical_json,
        "inspecting state must not change it and runs must be byte-identical"
    );
    assert_eq!(first.journal_json, second.journal_json);
    assert_eq!(first.observations, second.observations);
    assert_eq!(first.resolutions, second.resolutions);
    assert_eq!(
        first.observations,
        vec![
            "game:1".to_string(),
            "game:2".to_string(),
            "mod:1".to_string()
        ],
        "observations arrive in guest-source order"
    );

    let locations = first
        .canonical
        .environment
        .locations
        .as_ref()
        .expect("the synthetic laboratory publishes locations");
    assert_eq!(locations.len(), 12);
    assert_eq!(first.canonical.environment.stock_observations, None);
    assert_eq!(first.canonical.tick, Tick::new(2));
    // N-2 makes `native: true` require a `native_stock`, and a patrol budget is not
    // an economy stock: the synthetic laboratory publishes no stock authority at
    // all, so this effect stays the institutional abstract consequence doc 14 §6
    // describes (`native: false`, `EffectScopeV1::Virtual`). The native-scope path
    // is pinned by `native_stock_credit_uses_the_confirmed_effect_once` and by the
    // host crate's authority tests.
    assert_eq!(
        first.resolutions,
        vec![EffectResolutionV1::Confirmed {
            scope: fde_host::adapter::protocol::EffectScopeV1::Virtual,
            outcome: fde_host::adapter::protocol::EffectOutcomeV1::Applied {
                effect_id: "fx-patrol-1".into(),
                applied: BTreeMap::from([("patrol_slots".into(), -3)]),
            },
        }]
    );
    let fact = first
        .canonical
        .facts
        .iter()
        .find(|fact| fact.observation.subject == "store:fuel")
        .expect("the store observation was resolved");
    assert_eq!(
        fact.observation.source, "game",
        "world-specific precedence selects the authoritative source"
    );
}

#[test]
fn pt_03_semantic_graph_pipeline_needs_no_tiles_and_no_stock_authority() {
    let graph = SemanticGraph::from_manifest(MANIFEST, None, Tick::ZERO).unwrap();
    let snapshot = graph.environment_snapshot(Tick::ZERO).unwrap();
    let mut pipeline =
        AdapterPipelineV1::new(save(), PipelinePolicyV1::reference(), Tick::ZERO).unwrap();
    pipeline.accept_environment(snapshot).unwrap();
    let environment = &pipeline.canonical_inputs().environment;
    assert_eq!(
        graph.locations().len(),
        2,
        "two abstract locations, no tiles"
    );
    assert_eq!(environment.travel_costs.as_ref().unwrap().len(), 2);
    assert!(
        environment.locations.is_none(),
        "the graph publishes routes, not per-person positions"
    );
    assert!(
        environment.stock_observations.is_none(),
        "a semantic graph must not invent stocks"
    );
    let route = graph.route_by_external_id("market", "guard_post", Tick::ZERO);
    assert!(matches!(
        route,
        fde_environment_api::Availability::Known { value, .. } if value.total_cost == 2
    ));

    let mut adapter = FakeAdapterV1::new("semantic-fake", save(), Tick::ZERO);
    adapter.declare_capability(
        DEFAULT_SUPPORTED_EFFECT,
        Capability::Limited {
            reason: "patrol budget is a synthetic institutional quantity".into(),
        },
    );
    pipeline.register_adapter(adapter.declaration()).unwrap();
    adapter.seed_counter("patrol_slots", 6);
    let resolution = pipeline
        .submit_effect(
            &mut adapter,
            intent(
                "fx-patrol-graph",
                DEFAULT_SUPPORTED_EFFECT,
                "native_group:guard",
                &[("patrol_slots", "slots", -2)],
            ),
        )
        .unwrap();
    assert!(matches!(resolution, EffectResolutionV1::Confirmed { .. }));
    assert_eq!(adapter.counter("patrol_slots"), 4);
    assert!(pipeline.journal().entry("fx-patrol-graph").is_some());
}

#[test]
fn partial_application_enumerates_exactly_which_parts_applied() {
    let mut pipeline =
        AdapterPipelineV1::new(save(), PipelinePolicyV1::reference(), Tick::ZERO).unwrap();
    let mut adapter = FakeAdapterV1::new("lab-fake", save(), Tick::ZERO);
    pipeline.register_adapter(adapter.declaration()).unwrap();
    adapter.seed_counter("patrol_slots", 5);
    adapter.seed_counter("fuel", 2);
    let resolution = pipeline
        .submit_effect(
            &mut adapter,
            intent(
                "fx-partial",
                DEFAULT_SUPPORTED_EFFECT,
                "native_group:guard",
                &[("patrol_slots", "slots", -2), ("fuel", "litres", -5)],
            ),
        )
        .unwrap();
    let outcome = match &resolution {
        EffectResolutionV1::Confirmed { outcome, .. } => outcome.clone(),
        other => panic!("expected partial confirmation, got {other:?}"),
    };
    match outcome {
        fde_host::adapter::protocol::EffectOutcomeV1::Partial {
            applied,
            not_applied,
            ..
        } => {
            assert_eq!(applied, BTreeMap::from([("patrol_slots".into(), -2)]));
            assert!(matches!(
                not_applied.get("fuel"),
                Some(UnappliedPartV1::Deferred { .. })
            ));
        }
        other => panic!("expected a partial outcome, got {other:?}"),
    }
    assert_eq!(adapter.counter("patrol_slots"), 3);
    assert_eq!(
        adapter.counter("fuel"),
        2,
        "the deferred part never mutated"
    );
    assert_eq!(
        pipeline
            .journal()
            .entry("fx-partial")
            .unwrap()
            .state
            .label(),
        "confirmed"
    );
}

#[test]
fn unsupported_native_creation_never_reaches_the_adapter() {
    let mut pipeline =
        AdapterPipelineV1::new(save(), PipelinePolicyV1::reference(), Tick::ZERO).unwrap();
    let mut adapter = FakeAdapterV1::new("lab-fake", save(), Tick::ZERO);
    pipeline.register_adapter(adapter.declaration()).unwrap();
    let resolution = pipeline
        .submit_effect(
            &mut adapter,
            intent(
                "fx-faction",
                DEFAULT_UNSUPPORTED_EFFECT,
                "faction:guards",
                &[("affiliates", "people", 3)],
            ),
        )
        .unwrap();
    assert!(matches!(resolution, EffectResolutionV1::Rejected { .. }));
    assert_eq!(adapter.apply_calls(), 0);
    assert_eq!(adapter.counter("affiliates"), 0);
}

#[test]
fn native_stock_credit_uses_the_confirmed_effect_once() {
    let mut pipeline =
        AdapterPipelineV1::new(save(), PipelinePolicyV1::reference(), Tick::ZERO).unwrap();
    let organization = fde_types::OrganizationId(1);
    let resource = fde_types::ResourceId(7);
    let snapshot = fde_environment_api::EnvironmentSnapshot {
        stock_observations: Some(BTreeMap::from([(
            organization,
            BTreeMap::from([(
                resource,
                fde_environment_api::Availability::Known {
                    value: Quantity::from_scaled(10_000).unwrap(),
                    provenance: fde_environment_api::provenance(0, 30),
                },
            )]),
        )])),
        ..fde_environment_api::EnvironmentSnapshot::default()
    };
    pipeline.accept_environment(snapshot).unwrap();
    let mut adapter = FakeAdapterV1::new("lab-fake", save(), Tick::ZERO);
    pipeline.register_adapter(adapter.declaration()).unwrap();
    adapter.seed_counter("produced", 0);
    let mut request = intent(
        "fx-native",
        DEFAULT_PRODUCTION_EFFECT,
        "org:1",
        &[("produced", "units", 2_000)],
    );
    request.native = true;
    request.native_stock = Some(fde_host::adapter::protocol::NativeStockRefV1 {
        organization,
        resource,
    });
    pipeline
        .submit_effect(&mut adapter, request.clone())
        .unwrap();
    pipeline.submit_effect(&mut adapter, request).unwrap();
    assert_eq!(adapter.applications("fx-native"), 1);
    assert_eq!(
        pipeline.authority().total(organization, resource),
        Some(Quantity::from_scaled(12_000).unwrap())
    );
    assert!(
        pipeline
            .credit_fde_production(
                organization,
                resource,
                Quantity::from_scaled(1_000).unwrap()
            )
            .is_err(),
        "the game is authoritative for this stock"
    );
}
