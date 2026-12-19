//! Noncanonical operational cost counters for deterministic regression tests.
//!
//! The counters observe work that can regress without changing canonical
//! output: full-state validations, whole-`World` clones issued by transactions,
//! and entries examined by derived admission lookups. They live in thread-local
//! cells outside every canonical value, so nothing here is serialized, hashed,
//! replayed, or able to influence control flow. A test resets them, runs a
//! bounded window of ticks, and asserts the per-tick counts stay bounded; wall
//! clock measurements stay in the profiler instead.
//!
//! Counters are per thread, so parallel tests never observe each other's work.

use std::cell::Cell;

/// Work observed since the last [`reset`] on the current thread.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CostSnapshot {
    /// Full `World::validate` invocations (boundaries and closure).
    pub validations: u64,
    /// Whole-`World` clones issued by transactional mutation.
    pub world_clones: u64,
    /// Transactional mutation batches entered.
    pub transactions: u64,
    /// Binding rows examined by an actor/binding lookup.
    pub binding_rows_examined: u64,
    /// Template rows examined by an action/template lookup.
    pub template_rows_examined: u64,
    /// Settlement receipts visited by a non-validation lookup.
    pub receipt_rows_scanned: u64,
    /// Derived indexes rebuilt from validated state.
    pub index_rebuilds: u64,
    /// Ledger rows visited by a linear existence scan of a historical-owner
    /// lookup. Zero while the ledger is in id order.
    pub ledger_rows_scanned: u64,
    /// Ledger rows read to re-derive a historical available balance.
    pub availability_rows_scanned: u64,
    /// Accounts copied to give progressing actions their before evidence.
    pub progress_accounts_copied: u64,
}

impl CostSnapshot {
    /// Work performed between `earlier` and `self`.
    pub fn since(self, earlier: Self) -> Self {
        Self {
            validations: self.validations.saturating_sub(earlier.validations),
            world_clones: self.world_clones.saturating_sub(earlier.world_clones),
            transactions: self.transactions.saturating_sub(earlier.transactions),
            binding_rows_examined: self
                .binding_rows_examined
                .saturating_sub(earlier.binding_rows_examined),
            template_rows_examined: self
                .template_rows_examined
                .saturating_sub(earlier.template_rows_examined),
            receipt_rows_scanned: self
                .receipt_rows_scanned
                .saturating_sub(earlier.receipt_rows_scanned),
            index_rebuilds: self.index_rebuilds.saturating_sub(earlier.index_rebuilds),
            ledger_rows_scanned: self
                .ledger_rows_scanned
                .saturating_sub(earlier.ledger_rows_scanned),
            availability_rows_scanned: self
                .availability_rows_scanned
                .saturating_sub(earlier.availability_rows_scanned),
            progress_accounts_copied: self
                .progress_accounts_copied
                .saturating_sub(earlier.progress_accounts_copied),
        }
    }
}

thread_local! {
    static COUNTERS: Cell<CostSnapshot> = const { Cell::new(CostSnapshot {
        validations: 0,
        world_clones: 0,
        transactions: 0,
        binding_rows_examined: 0,
        template_rows_examined: 0,
        receipt_rows_scanned: 0,
        index_rebuilds: 0,
        ledger_rows_scanned: 0,
        availability_rows_scanned: 0,
        progress_accounts_copied: 0,
    }) };
}

/// Current counters for this thread.
pub fn snapshot() -> CostSnapshot {
    COUNTERS.with(Cell::get)
}

/// Zero the counters for this thread, typically before a measured window.
pub fn reset() {
    COUNTERS.with(|counters| counters.set(CostSnapshot::default()));
}

fn update(change: impl FnOnce(&mut CostSnapshot)) {
    COUNTERS.with(|counters| {
        let mut current = counters.get();
        change(&mut current);
        counters.set(current);
    });
}

pub(crate) fn record_validation() {
    update(|cost| cost.validations = cost.validations.saturating_add(1));
}

pub(crate) fn record_world_clone() {
    update(|cost| cost.world_clones = cost.world_clones.saturating_add(1));
}

pub(crate) fn record_transaction() {
    update(|cost| cost.transactions = cost.transactions.saturating_add(1));
}

pub(crate) fn record_binding_rows(examined: u64) {
    update(|cost| {
        cost.binding_rows_examined = cost.binding_rows_examined.saturating_add(examined);
    });
}

pub(crate) fn record_template_rows(examined: u64) {
    update(|cost| {
        cost.template_rows_examined = cost.template_rows_examined.saturating_add(examined);
    });
}

pub(crate) fn record_ledger_rows(scanned: u64) {
    update(|cost| {
        cost.ledger_rows_scanned = cost.ledger_rows_scanned.saturating_add(scanned);
    });
}

pub(crate) fn record_availability_rows(scanned: u64) {
    update(|cost| {
        cost.availability_rows_scanned = cost.availability_rows_scanned.saturating_add(scanned);
    });
}

pub(crate) fn record_receipt_rows(scanned: u64) {
    update(|cost| {
        cost.receipt_rows_scanned = cost.receipt_rows_scanned.saturating_add(scanned);
    });
}

pub(crate) fn record_index_rebuild() {
    update(|cost| cost.index_rebuilds = cost.index_rebuilds.saturating_add(1));
}

pub(crate) fn record_progress_accounts(copied: usize) {
    update(|cost| {
        cost.progress_accounts_copied = cost.progress_accounts_copied.saturating_add(copied as u64);
    });
}
