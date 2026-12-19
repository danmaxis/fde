# Worker report — Task O2: ledger reconciliation without full scans

## Outcome

Implemented and committed on branch `Danilo/perf-o2-ledger-reconcile`:

- Commit: `da7a5a6 perf(fde-core): reconcile ledger totals with per-account ranges`
- `crates/fde-core/src/economy.rs`
- `crates/fde-core/tests/ledger_reconcile.rs` (new)

`WORKER_REPORT.md` is intentionally uncommitted, as requested.
`WORKER_BRIEF.md` was already untracked and was not committed.

## What changed

`Economy::validate` used to run
`account_totals.keys().filter_map(...)` for every account, scanning all K
total keys A times. It now takes the contiguous range for the current
account:

```rust
let totals = account_totals
    .range((*account, ResourceId(u64::MIN))..=(*account, ResourceId(u64::MAX)));
```

`ResourceId` is `id_type!(ResourceId)` over `u64`, so those are its real
minimum and maximum. `AccountId` is also `u64`. The range is therefore the
complete resource-key span for one account, no more and no less.

The loop still chains balance keys first and total keys second, in the same
order as before, so duplicate checks, missing-side-as-zero, the `i128` sums,
and the `InvalidLedger` result are unchanged. Only the enumeration of
`account_totals` changed.

A `#[cfg(test)]` thread-local counter records how many total keys the pass
visits. It is compiled out of non-test builds and is thread-local so parallel
tests cannot perturb it. The work-count test lives beside the code because
integration tests compile the library without `cfg(test)` and cannot see the
counter.

## Test-first evidence

### Work count — failed before the change (exit 101)

Command:

```
cargo test -p fde-core --lib ledger_reconcile_work_tests -- --nocapture
```

Output:

```
running 1 test

thread 'economy::ledger_reconcile_work_tests::reconciliation_visits_each_account_total_key_once' (1831770) panicked at crates/fde-core/src/economy.rs:4845:9:
assertion `left == right` failed: reconciling 8 accounts over 32 total keys must visit each total key once, not once per account
  left: 256
 right: 32
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test economy::ledger_reconcile_work_tests::reconciliation_visits_each_account_total_key_once ... FAILED

failures:

failures:
    economy::ledger_reconcile_work_tests::reconciliation_visits_each_account_total_key_once

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 7 filtered out; finished in 0.03s

error: test failed, to rerun pass `-p fde-core --lib`
EXIT=101
```

`256 == 8 accounts * 32 total keys`, i.e. the old full scan per account.

### Work count — passes after the change (exit 0)

Same command:

```
running 1 test
test economy::ledger_reconcile_work_tests::reconciliation_visits_each_account_total_key_once ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 7 filtered out; finished in 0.00s
```

`EXIT=0`. The same 8 accounts / 32 total keys now visit exactly 32 keys.

### Equivalence tests — pass (exit 0)

Command:

```
cargo test -p fde-core --test ledger_reconcile
```

Output:

```
running 6 tests
test a_folded_opening_still_rejects_a_per_account_mismatch ... ok
test a_folded_opening_reconciles ... ok
test a_nonzero_total_without_a_balance_is_invalid_ledger ... ok
test totals_for_an_account_that_does_not_exist_are_rejected ... ok
test a_balance_without_a_ledger_total_is_zero_on_both_sides ... ok
test many_accounts_and_resources_reconcile ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
```

`EXIT=0`.

Coverage in that file:

- balance-only key with no ledger total, valid, including save/load;
- nonzero per-account total with the balance entry removed, `InvalidLedger`;
  another account is given the missing amount so the global ledger total
  still matches and only per-account reconciliation can reject;
- ledger total for an account that does not exist: rejected as
  `InvalidLedger` by the existing ledger holder check before the
  per-account pass (the per-account pass only visits existing accounts);
- 12 accounts x 5 ledger resources plus a balance-only zero resource and
  transfers, valid, including save/load;
- folded opening, valid, including save/load;
- folded opening with totals moved between accounts through `inaccessible`
  so global totals and opening available positions still agree and only the
  per-account totals differ, `InvalidLedger`.

## Required verification

Environment used for every command:

```sh
export CARGO_TARGET_DIR="$PWD/target"
export TMPDIR=/tmp/opencode
mkdir -p "$TMPDIR"
```

### `cargo fmt --all --check`

`FMT_EXIT=0` (no output).

### `cargo clippy -p fde-core --all-targets -- -D warnings`

```
    Checking fde-core v0.1.0 (<worktree>/crates/fde-core)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 8.82s
CLIPPY_EXIT=0
```

### `cargo test -p fde-core`

`FULL_EXIT=0`. The run produced 105 `test result:` lines; every one starts
with `test result: ok`, and this filter produced no output:

```sh
grep '^test result:' /tmp/opencode/o2-full.log | grep -v '^test result: ok'
```

Exact first and last lines:

```text
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.16s
...
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

The complete 105 lines follow:

```text
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.16s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.20s
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.21s
test result: ok. 34 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 23 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
test result: ok. 36 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.14s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.16s
test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.15s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.19s
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.13s
test result: ok. 21 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s
test result: ok. 38 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.13s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.09s
test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.06s
test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.06s
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s
test result: ok. 14 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.13s
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.16s
test result: ok. 25 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.15s
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.23s
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.99s
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.27s
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.31s
test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.25s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.18s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s
test result: ok. 45 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.12s
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.12s
test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.09s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s
test result: ok. 14 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.16s
test result: ok. 17 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.11s
test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.11s
test result: ok. 14 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.13s
test result: ok. 37 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.18s
test result: ok. 34 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.13s
test result: ok. 14 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s
test result: ok. 14 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.23s
test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.09s
test result: ok. 35 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.17s
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.12s
test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
test result: ok. 23 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.12s
test result: ok. 5 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.37s
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.06s
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.12s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.06s
test result: ok. 28 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.06s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.11s
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s
test result: ok. 23 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s
test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.09s
test result: ok. 21 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.14s
test result: ok. 20 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.21s
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s
test result: ok. 19 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.11s
test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.43s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

(The full log was written to `/tmp/opencode/o2-full.log`; the new-test logs
are `/tmp/opencode/o2-work.log` and `/tmp/opencode/o2-equiv.log`.)

## Decisions

- Used `ResourceId(u64::MIN)..=ResourceId(u64::MAX)` after checking both ID
  types are plain `u64` wrappers. No assumption about a narrower resource
  domain.
- Kept the balance-key chain and the per-account totals in the same order as
  the old full-map filter. No merging/reordering, so the sequence of checks
  and the first error are unchanged.
- Kept the `i128` arithmetic exactly as it was.
- Made the counter thread-local and `cfg(test)` only: deterministic, and zero
  cost in production builds.
- Placed the work-count unit test in `economy.rs`, because the counter is
  `cfg(test)` and integration tests compile the library without it. The
  public-behaviour equivalence cases are in the requested new integration
  test file.
- For "totals for an account that does not exist", the reachable behaviour is
  rejection by the earlier ledger holder check with `InvalidLedger`; the test
  pins that rather than a synthetic state the validator cannot reach.
- For the folded-opening negative case, mutated `inaccessible` (not
  `available` or `reserved`) so the global totals, the opening's available
  positions, and the reservation/cargo invariants all still hold. Only the
  per-account reconciliation rejects, which makes the test specific to the
  code under change.

## What I did not check / known gaps

- Did not run `scripts/verify.sh`; the brief says the coordinator runs it
  after merging.
- Did not run viewer (`lab/replay`), Python script tests, other crates, or
  the pinned v1 output check; scope was `fde-core`.
- No end-to-end timing or memory measurement. The evidence is the
  deterministic key-visit count and the existing test suite; the
  investigation's savings were inferred, and this change does not measure a
  speedup.
- No differential fuzz of arbitrary corrupted states. The equivalence cases
  enumerated in the brief are covered, and the key order/error order argument
  is direct from the range replacing a filter over the same ordered map.
