//! simul-tick T2: two worlds of scarcity where a refused person can go
//! elsewhere. Two shops sell the same good; two employers offer the same
//! work. Each runs under `sequential`, `shuffled` and `simul` unchanged, so
//! the three modes can be compared on one world (node T3).
use fde_runtime::{
    CausalEvent, Pipeline, ReasonCode, Runtime, SCARCITY_POPULATION, Scenario,
    employer_places_per_tick, shop_stock_per_tick, two_employers, two_shops,
};
use serde_json::Value;
use std::collections::BTreeSet;

const TICKS: u32 = 24;
const SEED: u64 = 42;
const MODES: [Pipeline; 3] = [Pipeline::Sequential, Pipeline::Shuffled, Pipeline::Simul];
const CREDITS: u64 = 1;
const FOOD: u64 = 2;

type Make = fn(u64, usize) -> Result<Scenario, fde_runtime::RuntimeError>;

struct World {
    name: &'static str,
    make: Make,
    /// The resource whose balance in the two accounts is what is scarce.
    scarce: u64,
    /// What each of the two receives at the start of every tick, in units.
    per_tick: fn(usize) -> [u64; 2],
}

const WORLDS: [World; 2] = [
    World {
        name: "shops",
        make: two_shops,
        scarce: FOOD,
        per_tick: shop_stock_per_tick,
    },
    World {
        name: "employers",
        make: two_employers,
        scarce: CREDITS,
        per_tick: employer_places_per_tick,
    },
];

fn in_mode(world: &World, population: usize, mode: Pipeline) -> Scenario {
    let mut scenario = (world.make)(SEED, population).unwrap();
    scenario.config.pipeline = mode;
    scenario
}

fn is_action(event: &CausalEvent) -> bool {
    event.kind == "action_started"
        || (event.kind == "action_settled" && event.reason_code == ReasonCode::Applied)
}

/// Who started which of the two alternatives (action 1 or 2) in a tick.
fn started(runtime: &Runtime, tick: u64) -> Vec<(u64, u64)> {
    runtime
        .events()
        .iter()
        .filter(|event| event.tick.get() == tick && is_action(event))
        .filter_map(|event| {
            let action = event.inputs["outcome"]["intent_id"]["action_id"].as_u64()?;
            (action == 1 || action == 2).then(|| (event.actor.unwrap().0, action))
        })
        .collect()
}

fn available(runtime: &Runtime, scenario: &Scenario, shop: usize, resource: u64) -> i64 {
    runtime
        .world()
        .economy()
        .account(scenario.accounts[shop])
        .unwrap()
        .balances
        .get(&fde_types::ResourceId(resource))
        .map_or(0, |balance| balance.available.scaled())
}

/// One world at one size, in every mode: it builds, runs 24 ticks, repeats
/// exactly and resumes from a save in the middle of the run exactly. Whole
/// saves are compared at 30 and 100 people.
///
/// At 300 people a debug build needs minutes for one `simul` run (an
/// arbitration event of a person who lost lists everybody who took the thing,
/// so the events of a tick grow with the square of the people), so there each
/// mode runs once and only `simul` is resumed from a save and compared by the
/// hash of its state; the repeat and the resume of the other modes are shown
/// at the smaller sizes.
fn builds_runs_repeats_and_resumes(world: &World, population: usize) {
    let large = population >= 300;
    for mode in MODES {
        let name = format!("{} {population} {mode:?}", world.name);
        let scenario = in_mode(world, population, mode);
        assert_eq!(scenario.world.people().len(), population, "{name}");
        let mut runtime = Runtime::new(scenario.clone()).unwrap();
        runtime.step_n(TICKS).unwrap();
        assert!(
            (1..=u64::from(TICKS)).any(|tick| !started(&runtime, tick).is_empty()),
            "{name}: somebody uses the shops or the employers"
        );
        if large && mode != Pipeline::Simul {
            continue;
        }
        if !large {
            let mut again = Runtime::new(scenario.clone()).unwrap();
            again.step_n(TICKS).unwrap();
            assert_eq!(runtime.state_hash().unwrap(), again.state_hash().unwrap());
            assert_eq!(runtime.save_json().unwrap(), again.save_json().unwrap());
        }
        // Resume from a save in the middle of the run.
        let mut half = Runtime::new(scenario).unwrap();
        half.step_n(TICKS / 2).unwrap();
        let mut resumed = Runtime::load_json(&half.save_json().unwrap()).unwrap();
        resumed.step_n(TICKS - TICKS / 2).unwrap();
        assert_eq!(runtime.state_hash().unwrap(), resumed.state_hash().unwrap());
        if !large {
            assert_eq!(runtime.save_json().unwrap(), resumed.save_json().unwrap());
        }
    }
}

#[test]
fn the_shops_build_run_repeat_and_resume_at_30() {
    builds_runs_repeats_and_resumes(&WORLDS[0], SCARCITY_POPULATION);
}

#[test]
fn the_shops_build_run_repeat_and_resume_at_100() {
    builds_runs_repeats_and_resumes(&WORLDS[0], 100);
}

#[test]
fn the_shops_build_run_repeat_and_resume_at_300() {
    builds_runs_repeats_and_resumes(&WORLDS[0], 300);
}

#[test]
fn the_employers_build_run_repeat_and_resume_at_30() {
    builds_runs_repeats_and_resumes(&WORLDS[1], SCARCITY_POPULATION);
}

#[test]
fn the_employers_build_run_repeat_and_resume_at_100() {
    builds_runs_repeats_and_resumes(&WORLDS[1], 100);
}

#[test]
fn the_employers_build_run_repeat_and_resume_at_300() {
    builds_runs_repeats_and_resumes(&WORLDS[1], 300);
}

/// What arbitration told, in every tick: the outcomes of the proposals.
fn arbitrations(runtime: &Runtime) -> Vec<(u64, &Value)> {
    runtime
        .events()
        .iter()
        .filter(|event| event.kind == "arbitration")
        .map(|event| (event.tick.get(), &event.inputs["outcome"]))
        .collect()
}

fn names_a_reason(skipped: &Value) -> bool {
    let skipped = skipped.as_array().unwrap();
    !skipped.is_empty()
        && skipped
            .iter()
            .all(|entry| entry[1].as_object().is_some_and(|reason| reason.len() == 1))
}

#[test]
fn under_simul_the_first_choice_is_lost_and_a_later_one_admitted_or_everything_is_lost() {
    for world in &WORLDS {
        let mut runtime =
            Runtime::new(in_mode(world, SCARCITY_POPULATION, Pipeline::Simul)).unwrap();
        runtime.step_n(TICKS).unwrap();
        let outcomes = arbitrations(&runtime);
        let fell_back = outcomes.iter().any(|(_, outcome)| {
            let admitted = &outcome["admitted"];
            admitted["alternative"].as_u64().is_some_and(|n| n >= 1)
                && admitted["skipped"][0][0] == 0
                && names_a_reason(&admitted["skipped"])
        });
        assert!(fell_back, "{}: nobody fell back to the second", world.name);
        let lost_all = outcomes.iter().any(|(_, outcome)| {
            outcome["not_admitted"]["skipped"]
                .as_array()
                .is_some_and(|skipped| skipped.len() >= 2)
                && names_a_reason(&outcome["not_admitted"]["skipped"])
        });
        assert!(lost_all, "{}: nobody lost every alternative", world.name);
    }
}

#[test]
fn nobody_takes_more_than_there_is_in_any_tick_in_any_mode() {
    for world in &WORLDS {
        for mode in MODES {
            let scenario = in_mode(world, SCARCITY_POPULATION, mode);
            let mut runtime = Runtime::new(scenario.clone()).unwrap();
            for tick in 1..=u64::from(TICKS) {
                let before: Vec<i64> = (0..2)
                    .map(|shop| available(&runtime, &scenario, shop, world.scarce))
                    .collect();
                runtime.step().unwrap();
                let taken = started(&runtime, tick);
                for (shop, held) in before.into_iter().enumerate() {
                    let action = shop as u64 + 1;
                    let count = taken.iter().filter(|(_, a)| *a == action).count() as i64;
                    let after = available(&runtime, &scenario, shop, world.scarce);
                    // One unit is one thousand in the scaled quantities.
                    let per_tick = (world.per_tick)(SCARCITY_POPULATION)[shop] as i64;
                    assert!(
                        count <= per_tick,
                        "{} {mode:?} tick {tick}: shop {shop} served {count} of {per_tick}",
                        world.name
                    );
                    assert!(after >= 0);
                    assert_eq!(
                        after,
                        held + per_tick * 1_000 - count * 1_000,
                        "{} {mode:?} tick {tick} shop {shop}",
                        world.name
                    );
                }
                let people: BTreeSet<u64> = taken.iter().map(|(actor, _)| *actor).collect();
                assert_eq!(people.len(), taken.len(), "one action a person a tick");
            }
        }
    }
}

#[test]
fn sequential_and_simul_admit_different_people_in_some_tick() {
    for world in &WORLDS {
        let run = |mode| {
            let mut runtime = Runtime::new(in_mode(world, SCARCITY_POPULATION, mode)).unwrap();
            runtime.step_n(TICKS).unwrap();
            runtime
        };
        let (sequential, simul) = (run(Pipeline::Sequential), run(Pipeline::Simul));
        let differs = (1..=u64::from(TICKS)).any(|tick| {
            let set = |runtime: &Runtime| -> BTreeSet<(u64, u64)> {
                started(runtime, tick).into_iter().collect()
            };
            set(&sequential) != set(&simul)
        });
        assert!(differs, "{}: the modes admit the same people", world.name);
    }
}
