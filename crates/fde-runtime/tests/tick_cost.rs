//! Deterministic runtime tick-cost regressions.
//!
//! The 240-tick scenario is a wall-clock acceptance test; these tests make the
//! repeated work observable without timing: how many whole canonical states are
//! copied, how many whole-World JSON views are built, how many escaped events
//! are re-rendered, and how many core transactions pending progress drives.
//! Counters are thread-local and never enter canonical state, saves or hashes.

use fde_runtime::{Runtime, Scenario};

fn runtime() -> Runtime {
    Runtime::new(Scenario::laboratory(42).unwrap()).unwrap()
}

#[test]
fn steady_state_tick_cost_is_bounded_per_tick() {
    let mut runtime = runtime();
    // Warm up so decisions, pending activities and escape history exist.
    runtime.step_n(6).unwrap();

    fde_core::cost::reset();
    fde_runtime::cost::reset();
    let mut new_events = 0u64;
    let ticks = 4u64;
    for _ in 0..ticks {
        new_events += u64::try_from(runtime.step().unwrap().events.len()).unwrap();
    }

    let runtime_cost = fde_runtime::cost::snapshot();
    assert_eq!(
        runtime_cost.canonical_clones, ticks,
        "one canonical copy per tick, reused across ticks"
    );
    assert!(
        runtime_cost.world_views_built <= ticks,
        "one whole-World view per tick serves both the delta and the hash, got {}",
        runtime_cost.world_views_built
    );
    assert_eq!(
        runtime_cost.event_views_built, new_events,
        "only newly retained events are rendered, never re-rendered history"
    );
    assert_eq!(
        runtime_cost.history_events_copied, 0,
        "a tick publishes its new events without copying the retained history"
    );
    assert!(
        runtime_cost.progress_transactions <= ticks,
        "pending progress shares one core transaction per tick, got {}",
        runtime_cost.progress_transactions
    );

    let core_cost = fde_core::cost::snapshot();
    assert!(
        core_cost.validations <= ticks * 5,
        "per tick: clock, needs, admissions, progress and closure only, got {}",
        core_cost.validations
    );
    assert!(
        core_cost.world_clones <= ticks * 3,
        "per tick: one candidate per transactional phase, got {}",
        core_cost.world_clones
    );
}

#[test]
fn escaped_history_does_not_grow_hash_work_per_tick() {
    let mut runtime = runtime();
    runtime.step_n(6).unwrap();
    fde_runtime::cost::reset();
    runtime.step().unwrap();
    let early = fde_runtime::cost::snapshot();

    runtime.step_n(12).unwrap();
    let event_count = runtime.events().len();
    assert!(event_count > 0);
    fde_runtime::cost::reset();
    runtime.step().unwrap();
    let late = fde_runtime::cost::snapshot();

    // History grew by a whole tick of events, but a tick renders only its own.
    assert_eq!(early.event_views_built, late.event_views_built);
    assert_eq!(early.world_views_built, late.world_views_built);
    assert_eq!(early.canonical_clones, late.canonical_clones);
}
