//! simul-tick T1: the `simul` pipeline for the decisions of people, in worlds
//! with no regime, planner, prices or travel (those come with their families).
//! Everybody proposes on the frame of the tick, core arbitrates in one pass,
//! and one writer starts what was admitted (contract K1 and K3).
use fde_runtime::{
    CausalEvent, LaboratoryKind, LaboratoryOptions, Pipeline, Runtime, RuntimeError, Scenario,
    TravelPolicy,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn simul(mut scenario: Scenario) -> Scenario {
    scenario.config.pipeline = Pipeline::Simul;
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

const TICKS: u32 = 12;

fn run(scenario: Scenario, ticks: u32) -> Runtime {
    let mut runtime = Runtime::new(scenario).unwrap();
    runtime.step_n(ticks).unwrap();
    runtime
}

#[test]
fn simul_runs_where_only_people_decide_and_is_refused_by_name_elsewhere() {
    let mut runtime = Runtime::new(simul(plain(30))).unwrap();
    assert_eq!(runtime.pipeline(), Pipeline::Simul);
    runtime.step_n(6).unwrap();
    let save: Value = serde_json::from_str(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(save["scenario"]["config"]["pipeline"], json!("simul"));
    assert_eq!(save["canonical"]["config"]["pipeline"], json!("simul"));

    let mut travel = plain(30);
    travel.config.travel = Some(TravelPolicy::default());
    let kind =
        |kind| Scenario::laboratory_of_kind(kind, 42, LaboratoryOptions::default(), None).unwrap();
    for (name, scenario) in [
        ("travel", travel),
        ("servitude", kind(LaboratoryKind::DailyLifeLendingServitude)),
        ("factions", kind(LaboratoryKind::DailyLifeFactions)),
    ] {
        assert_eq!(
            Runtime::new(simul(scenario)).err(),
            Some(RuntimeError::UnsupportedPipeline(Pipeline::Simul)),
            "{name}"
        );
    }
}

#[test]
fn a_simul_run_repeats_and_resumes_from_a_save_exactly() {
    let scenario = simul(plain(30));
    let mut straight = run(scenario.clone(), TICKS);
    let mut resumed = Runtime::load_json(&straight.save_json().unwrap()).unwrap();
    assert_eq!(resumed.pipeline(), Pipeline::Simul);
    straight.step_n(TICKS).unwrap();
    resumed.step_n(TICKS).unwrap();
    assert_eq!(
        resumed.state_hash().unwrap(),
        straight.state_hash().unwrap()
    );
    assert_eq!(resumed.save_json().unwrap(), straight.save_json().unwrap());
    let again = run(scenario, 2 * TICKS);
    assert_eq!(again.state_hash().unwrap(), straight.state_hash().unwrap());
}

/// The events of one tick, by kind, in the order they were emitted.
fn of_tick(runtime: &Runtime, tick: u64) -> Vec<&CausalEvent> {
    runtime
        .events()
        .iter()
        .filter(|event| event.tick.get() == tick)
        .collect()
}

fn is_action(event: &CausalEvent) -> bool {
    event.kind == "action_started"
        || (event.kind == "action_settled" && event.reason_code == fde_runtime::ReasonCode::Applied)
}

#[test]
fn proposals_come_first_then_arbitration_then_what_was_admitted_then_needs() {
    let runtime = run(simul(plain(30)), TICKS);
    let mut started = 0;
    for tick in 1..=u64::from(TICKS) {
        let events = of_tick(&runtime, tick);
        let last = |kind: &str| events.iter().rposition(|event| event.kind == kind);
        let first =
            |test: &dyn Fn(&CausalEvent) -> bool| events.iter().position(|event| test(event));
        let proposals = last("proposal").expect("somebody proposes each tick");
        let arbitration = first(&|event| event.kind == "arbitration").unwrap();
        assert!(proposals < arbitration, "tick {tick}");
        let arbitrated = last("arbitration").unwrap();
        if let Some(action) = first(&is_action) {
            assert!(arbitrated < action, "tick {tick}");
        }
        let needs = first(&|event| event.kind == "needs_advanced").unwrap();
        assert!(
            arbitrated < needs,
            "tick {tick}: needs advance after the commit"
        );
        if let Some(action) = events.iter().rposition(|event| is_action(event)) {
            assert!(action < needs, "tick {tick}");
        }
        // The sequential record of a decision is not written under simul.
        assert!(events.iter().all(|event| event.kind != "decision"));

        // One arbitration for each proposal, caused by it; an action is
        // caused by both, and is the alternative arbitration admitted.
        let by_actor = |kind: &str| -> BTreeMap<_, _> {
            events
                .iter()
                .filter(|event| event.kind == kind)
                .map(|event| (event.actor.unwrap(), *event))
                .collect()
        };
        let (proposed, arbitrated) = (by_actor("proposal"), by_actor("arbitration"));
        assert_eq!(
            proposed.keys().collect::<Vec<_>>(),
            arbitrated.keys().collect::<Vec<_>>()
        );
        for (actor, arbitration) in &arbitrated {
            assert_eq!(arbitration.caused_by, vec![proposed[actor].id]);
        }
        for action in events.iter().filter(|event| is_action(event)) {
            started += 1;
            let actor = action.actor.unwrap();
            let (proposal, arbitration) = (proposed[&actor], arbitrated[&actor]);
            assert_eq!(action.caused_by, vec![proposal.id, arbitration.id]);
            let admitted = arbitration.inputs["outcome"]["admitted"]["alternative"]
                .as_u64()
                .expect("an action was started for an admitted proposal")
                as usize;
            assert_eq!(
                proposal.inputs["alternatives"][admitted]["intent"]["intent_id"],
                action.inputs["outcome"]["intent_id"],
                "tick {tick}, {actor:?}"
            );
        }
        // Nobody not admitted started anything.
        for (actor, arbitration) in &arbitrated {
            if arbitration.inputs["outcome"].get("admitted").is_none() {
                assert!(
                    events
                        .iter()
                        .all(|event| !(is_action(event) && event.actor == Some(*actor))),
                    "tick {tick}, {actor:?}"
                );
            }
        }
    }
    assert!(started > 0, "the run starts actions");
}

#[test]
fn a_proposal_is_what_the_person_would_propose_alone_on_the_frame() {
    // Each proposal of the first tick equals what core proposes for that
    // person on the state before anybody acted: nobody read another's
    // action of the same tick. The frame of the first tick is the start
    // with the clock moved (no commands, nothing due before the decisions).
    let scenario = simul(plain(30));
    let before = Runtime::new(scenario.clone()).unwrap();
    let mut frame = before.world().clone();
    frame.set_tick(fde_types::Tick::new(1)).unwrap();
    let runtime = run(scenario, 1);
    let events = of_tick(&runtime, 1);
    let mut seen = 0;
    for event in events.iter().filter(|event| event.kind == "proposal") {
        let alone = frame.propose_bound_actions(event.actor.unwrap()).unwrap();
        let intents: Vec<Value> = alone
            .alternatives
            .iter()
            .map(|alternative| serde_json::to_value(&alternative.intent).unwrap())
            .collect();
        let told: Vec<Value> = event.inputs["alternatives"]
            .as_array()
            .unwrap()
            .iter()
            .map(|alternative| alternative["intent"].clone())
            .collect();
        assert_eq!(told, intents, "{:?}", event.actor);
        seen += 1;
    }
    assert_eq!(seen, 30);
}

#[test]
fn sequential_and_simul_start_from_different_hashes_and_sequential_is_untouched() {
    let (a, b) = (
        Runtime::new(plain(30)).unwrap(),
        Runtime::new(simul(plain(30))).unwrap(),
    );
    assert_ne!(a.state_hash().unwrap(), b.state_hash().unwrap());
    // A sequential run writes none of the new events.
    let sequential = run(plain(30), 6);
    assert!(
        sequential
            .events()
            .iter()
            .all(|event| event.kind != "proposal" && event.kind != "arbitration")
    );
}

#[test]
fn the_bound_of_a_tick_holds_the_events_of_proposal_and_arbitration() {
    let bound = |scenario: Scenario| {
        Runtime::new(scenario)
            .unwrap()
            .tick_budget()
            .unwrap()
            .phases
            .iter()
            .find(|phase| phase.phase == "decisions_and_admissions")
            .unwrap()
            .events
    };
    // Sequential: a decision and an admission each. Simul: a proposal, an
    // arbitration and an admission each.
    assert_eq!(bound(plain(30)), 60);
    assert_eq!(bound(simul(plain(30))), 90);
    let runtime = run(simul(plain(30)), TICKS);
    for tick in 1..=u64::from(TICKS) {
        let events = of_tick(&runtime, tick)
            .into_iter()
            .filter(|event| {
                ["proposal", "arbitration", "decision_skipped"].contains(&event.kind.as_str())
                    || is_action(event)
            })
            .count();
        assert!(events <= 90, "tick {tick}: {events}");
    }
}

#[test]
fn a_hash_of_the_world_is_told_after_each_phase_when_asked() {
    let scenario = simul(plain(30));
    let mut quiet = Runtime::new(scenario.clone()).unwrap();
    let mut asked = Runtime::new(scenario.clone()).unwrap();
    asked.set_phase_hashes(true);
    for _ in 0..4 {
        quiet.step().unwrap();
        asked.step().unwrap();
        assert!(quiet.phase_hashes().is_empty());
        let phases: Vec<&str> = asked
            .phase_hashes()
            .iter()
            .map(|(phase, _)| *phase)
            .collect();
        assert_eq!(phases, ["frame", "commit", "needs", "progress"]);
        // Asking changes nothing of the run.
        assert_eq!(asked.state_hash().unwrap(), quiet.state_hash().unwrap());
    }
    // The same run tells the same hashes; they are of the last tick only.
    let mut again = Runtime::new(scenario).unwrap();
    again.set_phase_hashes(true);
    again.step_n(4).unwrap();
    assert_eq!(again.phase_hashes(), asked.phase_hashes());
    // Somebody acts and needs move in a tick of this world.
    let hashes = asked.phase_hashes();
    assert_ne!(hashes[0].1, hashes[1].1, "the commit writes");
    assert_ne!(hashes[1].1, hashes[2].1, "needs advance");
    // A sequential run has no such phases.
    let mut sequential = Runtime::new(plain(30)).unwrap();
    sequential.set_phase_hashes(true);
    sequential.step().unwrap();
    assert!(sequential.phase_hashes().is_empty());
}
