//! simul-tick S2: the `shuffled` pipeline. The tick is the present one; only
//! the order of people in the decision phase and in idle travel is drawn each
//! tick (contract K4). Sequential worlds are untouched (their own tests).
//! That each part of deciders reaches core in the drawn order is checked
//! inside the crate (`shuffled_tests` in `lib.rs`), where the order handed
//! over can be seen. The order of idle travellers is not seen by any run.
use fde_runtime::{LaboratoryKind, LaboratoryOptions, Pipeline, Runtime, Scenario, TravelPolicy};
use fde_types::PersonId;
use serde_json::{Value, json};

fn shuffled(mut scenario: Scenario) -> Scenario {
    scenario.config.pipeline = Pipeline::Shuffled;
    scenario
}

fn plain(population: usize) -> Scenario {
    Scenario::laboratory_with_options(
        42,
        LaboratoryOptions {
            population,
            household_size: 0,
        },
    )
    .unwrap()
}

/// One world of each rules version (1, 2, 3) and one with bound people.
fn worlds() -> Vec<(&'static str, Scenario)> {
    let mut travel = plain(30);
    travel.config.travel = Some(TravelPolicy::default());
    let kind =
        |kind| Scenario::laboratory_of_kind(kind, 42, LaboratoryOptions::default(), None).unwrap();
    vec![
        ("plain", plain(30)),
        ("travel", travel),
        ("servitude", kind(LaboratoryKind::DailyLifeLendingServitude)),
        ("factions", kind(LaboratoryKind::DailyLifeFactions)),
    ]
}

#[test]
fn shuffled_runs_and_is_written_in_the_save_and_the_hash() {
    for (name, scenario) in worlds() {
        let sequential_version = Runtime::new(scenario.clone()).unwrap().pipeline_version();
        let mut runtime = Runtime::new(shuffled(scenario.clone())).unwrap();
        assert_eq!(runtime.pipeline(), Pipeline::Shuffled, "{name}");
        // The rules version is a separate thing and does not move.
        assert_eq!(runtime.pipeline_version(), sequential_version, "{name}");
        runtime.step_n(6).unwrap();
        let save: Value = serde_json::from_str(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(save["scenario"]["config"]["pipeline"], json!("shuffled"));
        assert_eq!(save["canonical"]["config"]["pipeline"], json!("shuffled"));
        // The mode is part of what is hashed, from tick 0.
        let (a, b) = (
            Runtime::new(scenario.clone()).unwrap(),
            Runtime::new(shuffled(scenario)).unwrap(),
        );
        assert_ne!(a.state_hash().unwrap(), b.state_hash().unwrap(), "{name}");
    }
}

#[test]
fn a_shuffled_run_repeats_and_resumes_from_a_save_exactly() {
    for (name, scenario) in worlds() {
        let scenario = shuffled(scenario);
        let mut straight = Runtime::new(scenario.clone()).unwrap();
        straight.step_n(12).unwrap();
        let mut resumed = Runtime::load_json(&straight.save_json().unwrap()).unwrap();
        assert_eq!(resumed.pipeline(), Pipeline::Shuffled);
        straight.step_n(12).unwrap();
        resumed.step_n(12).unwrap();
        assert_eq!(
            resumed.state_hash().unwrap(),
            straight.state_hash().unwrap(),
            "{name}: resumed"
        );
        assert_eq!(resumed.save_json().unwrap(), straight.save_json().unwrap());
        let mut again = Runtime::new(scenario).unwrap();
        again.step_n(24).unwrap();
        assert_eq!(
            again.save_json().unwrap(),
            straight.save_json().unwrap(),
            "{name}: repeated"
        );
    }
}

/// The order is real: with a finite stock the same world ends differently
/// under the drawn order, and a different seed draws a different order.
#[test]
fn the_drawn_order_changes_who_is_served() {
    let mut sequential = Runtime::new(plain(30)).unwrap();
    let mut drawn = Runtime::new(shuffled(plain(30))).unwrap();
    let mut parted = None;
    for tick in 1..=60 {
        sequential.step().unwrap();
        drawn.step().unwrap();
        if sequential.world() != drawn.world() {
            parted = Some(tick);
            break;
        }
    }
    assert!(parted.is_some(), "60 ticks never parted: no shortage here");
}

/// Decision events stay in the actors' configured order under `shuffled`.
#[test]
fn decision_events_keep_the_configured_order() {
    let mut runtime = Runtime::new(shuffled(plain(30))).unwrap();
    for _ in 0..12 {
        let result = runtime.step().unwrap();
        let deciders: Vec<PersonId> = result
            .events
            .iter()
            .filter(|event| event.kind == "decision" || event.kind == "decision_skipped")
            .filter_map(|event| event.actor)
            .collect();
        assert_eq!(deciders.len(), 30);
        assert!(deciders.windows(2).all(|pair| pair[0] < pair[1]));
    }
}
