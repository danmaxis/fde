//! Noncanonical runtime cost counters for deterministic regression tests.
//!
//! The runtime pays for work the core never sees: cloning the canonical state
//! for rollback, building the whole-World JSON view used by the tick delta and
//! the state hash, and serializing account maps. These counters make those
//! costs observable per tick without wall-clock benchmarks. They are
//! thread-local and live outside `Canonical`, so they never enter saves,
//! hashes, events or input logs and never influence behavior.

use std::cell::Cell;

/// Work observed since the last [`reset`] on the current thread.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct RuntimeCostSnapshot {
    /// Whole canonical states copied at tick start for transactional rollback.
    pub canonical_clones: u64,
    /// Whole-World JSON views built (before/after delta and hash inputs).
    pub world_views_built: u64,
    /// Individual event JSON views built for the state hash.
    pub event_views_built: u64,
    /// Core transactions driven by pending-activity progress.
    pub progress_transactions: u64,
    /// Retained events copied into a contiguous read view of the whole history.
    pub history_events_copied: u64,
    /// The most tick results an atomic batch held at once. A peak, not a sum:
    /// [`RuntimeCostSnapshot::since`] keeps the later value.
    pub step_results_held_peak: u64,
}

impl RuntimeCostSnapshot {
    /// Work performed between `earlier` and `self`.
    pub fn since(self, earlier: Self) -> Self {
        Self {
            canonical_clones: self
                .canonical_clones
                .saturating_sub(earlier.canonical_clones),
            world_views_built: self
                .world_views_built
                .saturating_sub(earlier.world_views_built),
            event_views_built: self
                .event_views_built
                .saturating_sub(earlier.event_views_built),
            progress_transactions: self
                .progress_transactions
                .saturating_sub(earlier.progress_transactions),
            history_events_copied: self
                .history_events_copied
                .saturating_sub(earlier.history_events_copied),
            step_results_held_peak: self.step_results_held_peak,
        }
    }
}

thread_local! {
    static COUNTERS: Cell<RuntimeCostSnapshot> = const { Cell::new(RuntimeCostSnapshot {
        canonical_clones: 0,
        world_views_built: 0,
        event_views_built: 0,
        progress_transactions: 0,
        history_events_copied: 0,
        step_results_held_peak: 0,
    }) };
}

/// Current counters for this thread.
pub fn snapshot() -> RuntimeCostSnapshot {
    COUNTERS.with(Cell::get)
}

/// Zero the counters for this thread, typically before a measured window.
pub fn reset() {
    COUNTERS.with(|counters| counters.set(RuntimeCostSnapshot::default()));
}

fn update(change: impl FnOnce(&mut RuntimeCostSnapshot)) {
    COUNTERS.with(|counters| {
        let mut current = counters.get();
        change(&mut current);
        counters.set(current);
    });
}

pub(crate) fn record_canonical_clone() {
    update(|cost| cost.canonical_clones = cost.canonical_clones.saturating_add(1));
}

pub(crate) fn record_world_view() {
    update(|cost| cost.world_views_built = cost.world_views_built.saturating_add(1));
}

pub(crate) fn record_event_view() {
    update(|cost| cost.event_views_built = cost.event_views_built.saturating_add(1));
}

pub(crate) fn record_history_copy(events: usize) {
    update(|cost| {
        cost.history_events_copied = cost.history_events_copied.saturating_add(events as u64);
    });
}

pub(crate) fn record_progress_transaction() {
    update(|cost| cost.progress_transactions = cost.progress_transactions.saturating_add(1));
}

pub(crate) fn record_step_results_held(held: usize) {
    update(|cost| {
        cost.step_results_held_peak = cost.step_results_held_peak.max(held as u64);
    });
}
