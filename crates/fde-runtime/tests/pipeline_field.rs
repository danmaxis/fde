//! simul-tick C0: the `pipeline` field of the configuration. Absent means
//! sequential, sequential is never written, and a mode that is not built yet
//! is refused by name rather than run as something else.
use fde_runtime::{
    LaboratoryKind, LaboratoryOptions, Pipeline, Runtime, RuntimeError, Scenario, TravelPolicy,
};
use serde_json::{Value, json};

/// One world under each version of the rules that exists (1, 2 and 3).
fn worlds() -> Vec<(u32, Scenario)> {
    let plain = Scenario::laboratory(42).unwrap();
    let mut travel = plain.clone();
    travel.config.travel = Some(TravelPolicy::default());
    let factions = Scenario::laboratory_of_kind(
        LaboratoryKind::DailyLifeFactions,
        42,
        LaboratoryOptions::default(),
        None,
    )
    .unwrap();
    vec![(1, plain), (2, travel), (3, factions)]
}

fn value<T: serde::Serialize>(of: &T) -> Value {
    serde_json::to_value(of).unwrap()
}

#[test]
fn absent_means_sequential_and_sequential_is_never_written() {
    for (version, scenario) in worlds() {
        assert_eq!(scenario.config.pipeline, Pipeline::Sequential);
        let written = value(&scenario);
        assert!(
            written["config"].get("pipeline").is_none(),
            "rules version {version} writes the field"
        );

        let mut runtime = Runtime::new(scenario.clone()).unwrap();
        assert_eq!(runtime.pipeline_version(), version);
        assert_eq!(runtime.pipeline(), Pipeline::Sequential);
        runtime.step_n(3).unwrap();
        let save: Value = serde_json::from_str(&runtime.save_json().unwrap()).unwrap();
        assert!(save["scenario"]["config"].get("pipeline").is_none());
        assert!(save["canonical"]["config"].get("pipeline").is_none());
        assert!(save["canonical"].get("pipeline").is_none());

        // Declaring it in words is the same world, byte for byte.
        let mut declared = written.clone();
        declared["config"]["pipeline"] = json!("sequential");
        let declared: Scenario = serde_json::from_value(declared).unwrap();
        assert_eq!(declared, scenario);
        let mut same = Runtime::new(declared).unwrap();
        same.step_n(3).unwrap();
        assert_eq!(same.save_json().unwrap(), runtime.save_json().unwrap());
        assert_eq!(same.state_hash().unwrap(), runtime.state_hash().unwrap());
    }
}

#[test]
fn a_mode_not_built_yet_is_refused_by_name() {
    for (version, scenario) in worlds() {
        // `shuffled` is built since S2 (`tests/shuffled_pipeline.rs`), and
        // `simul` since T1 for a world where only people decide
        // (`tests/simul_pipeline.rs`): the world of rules version 1 here.
        if version == 1 {
            continue;
        }
        let (word, pipeline) = ("simul", Pipeline::Simul);
        {
            let mut declared = value(&scenario);
            declared["config"]["pipeline"] = json!(word);
            let declared: Scenario = serde_json::from_value(declared).unwrap();
            assert_eq!(declared.config.pipeline, pipeline);
            assert_eq!(value(&declared)["config"]["pipeline"], json!(word));
            assert_eq!(
                Runtime::new(declared).err(),
                Some(RuntimeError::UnsupportedPipeline(pipeline))
            );
        }
    }
}

#[test]
fn an_unknown_mode_is_an_error_and_not_sequential() {
    let mut declared = value(&Scenario::laboratory(42).unwrap());
    for unknown in [
        json!("parallel"),
        json!("Sequential"),
        json!(""),
        json!(1),
        Value::Null,
    ] {
        declared["config"]["pipeline"] = unknown.clone();
        assert!(
            serde_json::from_value::<Scenario>(declared.clone()).is_err(),
            "{unknown} was accepted"
        );
    }
}

#[test]
fn a_save_cannot_switch_mode() {
    for (version, scenario) in worlds() {
        let mut runtime = Runtime::new(scenario).unwrap();
        runtime.step_n(2).unwrap();
        let save: Value = serde_json::from_str(&runtime.save_json().unwrap()).unwrap();
        assert!(Runtime::load_json(&save.to_string()).is_ok());

        // The scenario it is replayed from says another mode: one this world
        // cannot run, or one it can and was not run under.
        let mut edited = save.clone();
        edited["scenario"]["config"]["pipeline"] = json!("simul");
        assert_eq!(
            Runtime::load_json(&edited.to_string()).err(),
            Some(if version == 1 {
                RuntimeError::InvalidSnapshot
            } else {
                RuntimeError::UnsupportedPipeline(Pipeline::Simul)
            })
        );
        // A mode that is built, but not the one the state was run under.
        let mut edited = save.clone();
        edited["scenario"]["config"]["pipeline"] = json!("shuffled");
        assert_eq!(
            Runtime::load_json(&edited.to_string()).err(),
            Some(RuntimeError::InvalidSnapshot)
        );
        let mut edited = save.clone();
        edited["canonical"]["config"]["pipeline"] = json!("shuffled");
        assert_eq!(
            Runtime::load_json(&edited.to_string()).err(),
            Some(RuntimeError::InvalidSnapshot)
        );
        // Only the saved state says another mode.
        let mut edited = save.clone();
        edited["canonical"]["config"]["pipeline"] = json!("simul");
        assert_eq!(
            Runtime::load_json(&edited.to_string()).err(),
            Some(RuntimeError::InvalidSnapshot)
        );
    }
}
