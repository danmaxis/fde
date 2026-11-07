//! D3: the read-only per-tick observer on the atomic step path.
//!
//! The observer is a non-canonical diagnostic hook: it receives the post-tick
//! `World` once per committed tick and must change nothing. A rolled-back atomic
//! batch hands the observer no samples at all, because every tick of that batch
//! was rolled back together.
use fde_runtime::{Runtime, RuntimeError, Scenario};

fn laboratory(seed: u64) -> Runtime {
    Runtime::new(Scenario::laboratory(seed).unwrap()).unwrap()
}

fn events_json(runtime: &Runtime) -> String {
    serde_json::to_string(runtime.events()).unwrap()
}

fn world_json(runtime: &Runtime) -> String {
    serde_json::to_string(runtime.world()).unwrap()
}

#[test]
fn the_observer_sees_every_committed_tick_and_changes_no_canonical_state() {
    let mut plain = laboratory(42011);
    let mut observed = laboratory(42011);
    let mut seen = Vec::new();

    plain.step_n_atomic(6).unwrap();
    observed
        .step_n_atomic_observed(6, &mut |world| {
            seen.push((world.tick().get(), world.people().len()));
        })
        .unwrap();

    assert_eq!(
        seen.iter().map(|(tick, _)| *tick).collect::<Vec<_>>(),
        vec![1, 2, 3, 4, 5, 6],
        "one ascending post-tick sample per committed tick"
    );
    assert!(seen.iter().all(|(_, people)| *people > 0));
    // State hash, events, input log and the World itself are byte-identical
    // with and without the observer.
    assert_eq!(plain.state_hash().unwrap(), observed.state_hash().unwrap());
    assert_eq!(events_json(&plain), events_json(&observed));
    assert_eq!(plain.input_log(), observed.input_log());
    assert_eq!(world_json(&plain), world_json(&observed));
    assert_eq!(plain.state_version(), observed.state_version());
}

#[test]
fn a_rolled_back_batch_discards_every_buffered_sample() {
    let mut scenario = Scenario::laboratory(42011).unwrap();
    scenario.config.max_ticks = 3;
    let mut runtime = Runtime::new(scenario).unwrap();
    let before = runtime.state_hash().unwrap();
    let mut seen = Vec::new();

    let error = runtime
        .step_n_atomic_observed(5, &mut |world| seen.push(world.tick().get()))
        .unwrap_err();

    assert_eq!(error, RuntimeError::LimitExceeded);
    assert!(
        seen.is_empty(),
        "a rolled-back batch must hand the observer no sample: {seen:?}"
    );
    assert_eq!(runtime.world().tick().get(), 0);
    assert_eq!(runtime.state_hash().unwrap(), before);
    assert!(runtime.events().is_empty());
    assert!(runtime.input_log().is_empty());

    // The runtime is usable after the rollback, and the observer still sees
    // exactly the ticks that commit.
    runtime
        .step_n_atomic_observed(2, &mut |world| seen.push(world.tick().get()))
        .unwrap();
    assert_eq!(seen, vec![1, 2]);
    assert_eq!(runtime.world().tick().get(), 2);
}

#[test]
fn pumping_one_tick_samples_it_only_when_the_runtime_advanced() {
    let mut runtime = laboratory(42011);
    let mut seen = Vec::new();

    let paused = runtime
        .pump_tick_observed(&mut |world| seen.push(world.tick().get()))
        .unwrap();
    assert!(paused.is_none());
    assert!(
        seen.is_empty(),
        "a paused pump advances nothing and samples nothing"
    );

    runtime.resume();
    let advanced = runtime
        .pump_tick_observed(&mut |world| seen.push(world.tick().get()))
        .unwrap();
    assert!(advanced.is_some());
    assert_eq!(seen, vec![1]);
}

#[test]
fn a_sampled_batch_returns_one_small_value_per_committed_tick_and_none_on_rollback() {
    let mut plain = laboratory(42011);
    let mut sampled = laboratory(42011);

    plain.step_n_atomic(4).unwrap();
    let (results, ticks) = sampled
        .step_n_atomic_sampled(4, |world| world.tick().get())
        .unwrap();

    assert_eq!(results.len(), 4);
    assert_eq!(ticks, vec![1, 2, 3, 4]);
    assert_eq!(plain.state_hash().unwrap(), sampled.state_hash().unwrap());
    assert_eq!(events_json(&plain), events_json(&sampled));

    let mut scenario = Scenario::laboratory(42011).unwrap();
    scenario.config.max_ticks = 3;
    let mut limited = Runtime::new(scenario).unwrap();
    let before = limited.state_hash().unwrap();
    let error = limited
        .step_n_atomic_sampled(5, |world| world.tick().get())
        .unwrap_err();
    assert_eq!(error, RuntimeError::LimitExceeded);
    assert_eq!(limited.state_hash().unwrap(), before);
}
