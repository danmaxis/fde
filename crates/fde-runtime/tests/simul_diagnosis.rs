//! simul-tick T4: diagnosis of the `simul` pipeline (contract K1 and K3).
//! A tick's result does not depend on the order in which people are asked for
//! their proposals, and nothing is kept outside the saved state: save and
//! reload each tick equals a straight run, reversed and shuffled evaluation
//! equal the normal order, and the diagnosis setting is not part of the save.
use fde_runtime::{CausalEvent, EvaluationOrder, LaboratoryOptions, Pipeline, Runtime, Scenario};
use std::collections::BTreeMap;

const TICKS: u32 = 24;
const POPULATIONS: [usize; 2] = [30, 100];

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

fn with_pipeline(mut scenario: Scenario, pipeline: Pipeline) -> Scenario {
    scenario.config.pipeline = pipeline;
    scenario
}

fn simul(population: usize) -> Scenario {
    with_pipeline(plain(population), Pipeline::Simul)
}

/// What a run shows after one tick: its state hash, the events of the tick in
/// order, and the phase hashes of the last tick.
#[derive(Clone, Debug, Eq, PartialEq)]
struct TickRecord {
    hash: String,
    events: Vec<CausalEvent>,
    phases: Vec<(&'static str, String)>,
}

fn record_run(scenario: Scenario, order: EvaluationOrder) -> Vec<TickRecord> {
    let mut runtime = Runtime::new(scenario).unwrap();
    runtime.set_evaluation_order(order);
    runtime.set_phase_hashes(true);
    let mut records = Vec::new();
    for _ in 0..TICKS {
        let step = runtime.step().unwrap();
        records.push(TickRecord {
            hash: step.state_hash,
            events: step.events,
            phases: runtime.phase_hashes().to_vec(),
        });
    }
    records
}

fn assert_same(records: &[TickRecord], other: &[TickRecord], label: &str) {
    assert_eq!(records.len(), other.len(), "{label}");
    for (index, (left, right)) in records.iter().zip(other).enumerate() {
        let tick = index + 1;
        assert_eq!(left.hash, right.hash, "{label}: state hash at tick {tick}");
        assert_eq!(left.events, right.events, "{label}: events at tick {tick}");
        assert_eq!(
            left.phases, right.phases,
            "{label}: phase hashes at tick {tick}"
        );
    }
}

/// A run that saves, drops the runtime and loads it again after every tick.
fn record_with_reload_each_tick(scenario: Scenario) -> Vec<TickRecord> {
    let mut runtime = Runtime::new(scenario).unwrap();
    runtime.set_phase_hashes(true);
    let mut records = Vec::new();
    for _ in 0..TICKS {
        let step = runtime.step().unwrap();
        records.push(TickRecord {
            hash: step.state_hash,
            events: step.events,
            phases: runtime.phase_hashes().to_vec(),
        });
        let save = runtime.save_json().unwrap();
        drop(runtime);
        runtime = Runtime::load_json(&save).unwrap();
        runtime.set_phase_hashes(true);
    }
    records
}

#[test]
fn save_and_reload_each_tick_equals_the_run_left_alone() {
    for population in POPULATIONS {
        let scenario = simul(population);
        let straight = record_run(scenario.clone(), EvaluationOrder::Normal);
        let reloaded = record_with_reload_each_tick(scenario);
        assert_same(&straight, &reloaded, &format!("{population} people"));
    }
}

#[test]
fn reversed_and_shuffled_evaluation_equal_the_normal_order() {
    for population in POPULATIONS {
        let scenario = simul(population);
        let normal = record_run(scenario.clone(), EvaluationOrder::Normal);
        assert_eq!(
            normal[0]
                .phases
                .iter()
                .map(|(phase, _)| *phase)
                .collect::<Vec<_>>(),
            ["frame", "commit", "needs", "progress"],
            "{population} people: the phase hashes are measured"
        );
        let orders = [
            ("reversed", EvaluationOrder::Reversed),
            ("shuffled 1", EvaluationOrder::Shuffled(1)),
            ("shuffled 7", EvaluationOrder::Shuffled(7)),
            ("shuffled 20261219", EvaluationOrder::Shuffled(20261219)),
        ];
        for (name, order) in orders {
            let other = record_run(scenario.clone(), order);
            assert_same(
                &normal,
                &other,
                &format!("{population} people, {name} evaluation"),
            );
        }
    }
}

#[test]
fn the_diagnosis_setting_is_not_in_the_save() {
    for population in POPULATIONS {
        let scenario = simul(population);
        let mut off = Runtime::new(scenario.clone()).unwrap();
        let mut on = Runtime::new(scenario).unwrap();
        on.set_evaluation_order(EvaluationOrder::Shuffled(99));
        for _ in 0..TICKS {
            off.step().unwrap();
            on.step().unwrap();
        }
        let off_save = off.save_json().unwrap();
        let on_save = on.save_json().unwrap();
        assert_eq!(
            on_save, off_save,
            "{population} people: the save with the setting on differs"
        );
        // The other diagnosis order is equally absent from the save.
        let mut reversed = Runtime::new(simul(population)).unwrap();
        reversed.set_evaluation_order(EvaluationOrder::Reversed);
        for _ in 0..TICKS {
            reversed.step().unwrap();
        }
        assert_eq!(
            reversed.save_json().unwrap(),
            off_save,
            "{population} people: the save with reversed evaluation differs"
        );
    }
}

#[test]
fn under_sequential_and_shuffled_the_setting_changes_nothing() {
    for pipeline in [Pipeline::Sequential, Pipeline::Shuffled] {
        for population in POPULATIONS {
            let scenario = with_pipeline(plain(population), pipeline);
            let normal = record_run(scenario.clone(), EvaluationOrder::Normal);
            let mut orders = BTreeMap::new();
            orders.insert("reversed", EvaluationOrder::Reversed);
            orders.insert("shuffled 3", EvaluationOrder::Shuffled(3));
            orders.insert("shuffled 4242", EvaluationOrder::Shuffled(4242));
            for (name, order) in orders {
                let other = record_run(scenario.clone(), order);
                assert_same(
                    &normal,
                    &other,
                    &format!("{pipeline:?}, {population} people, {name} evaluation"),
                );
            }
        }
    }
}
