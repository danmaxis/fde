//! Oracle for the streaming per-tick state hash (independent G07 closure review F1).
//!
//! `StepResult::state_hash` is produced by the incremental cached-event path,
//! while `Runtime::state_hash()` renders the full canonical state. They must
//! agree after every step, including after a failed atomic batch (which drops
//! the noncanonical caches) and after a save/load rebuild.

use fde_runtime::{Runtime, Scenario};

#[test]
fn streaming_step_hash_matches_full_render_hash_every_tick() {
    let mut runtime = Runtime::new(Scenario::laboratory(42).unwrap()).unwrap();
    for tick in 0..24 {
        let result = runtime.step().unwrap();
        assert_eq!(
            result.state_hash,
            runtime.state_hash().unwrap(),
            "streaming hash diverged from full-render hash at tick {tick}"
        );
    }
}

#[test]
fn streaming_hash_survives_failed_atomic_batch() {
    let mut scenario = Scenario::laboratory(42).unwrap();
    scenario.config.max_ticks = 4;
    let mut runtime = Runtime::new(scenario).unwrap();
    runtime.step_n(2).unwrap();
    let save_before = runtime.save_json().unwrap();
    // The batch hits the tick ceiling and must roll back atomically, clearing
    // the noncanonical caches with it.
    assert_eq!(
        runtime.step_n_atomic(3),
        Err(fde_runtime::RuntimeError::LimitExceeded)
    );
    assert_eq!(runtime.save_json().unwrap(), save_before);
    // Post-rollback steps rebuild the caches; both hash paths must agree.
    for tick in 0..2 {
        let result = runtime.step().unwrap();
        assert_eq!(
            result.state_hash,
            runtime.state_hash().unwrap(),
            "post-rollback divergence at tick {tick}"
        );
    }
}

#[test]
fn streaming_hash_survives_save_and_load() {
    let mut runtime = Runtime::new(Scenario::laboratory(42).unwrap()).unwrap();
    runtime.step_n(12).unwrap();
    let save = runtime.save_json().unwrap();
    // The loaded runtime rebuilds its caches from scratch; a continuation from
    // the same save must produce the identical digest chain.
    let mut loaded = Runtime::load_json(&save).unwrap();
    for tick in 0..4 {
        let continued = runtime.step().unwrap().state_hash;
        let rebuilt = loaded.step().unwrap();
        assert_eq!(
            continued, rebuilt.state_hash,
            "continuation diverged from rebuilt-cache chain at tick {tick}"
        );
        assert_eq!(rebuilt.state_hash, loaded.state_hash().unwrap());
    }
}
