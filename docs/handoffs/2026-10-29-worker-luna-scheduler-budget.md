# WORKER_REPORT — G07 F5 scheduler budget extension

Uncommitted worker diff based on integration `3324b5b`; no commits or pushes.

## Changed files

- `crates/fde-runtime/src/budget.rs`
- `crates/fde-runtime/tests/budget_preflight.rs`
- `WORKER_REPORT.md`

## Formula and decisions

- Bumped `BUDGET_ESTIMATOR_VERSION` from 1 to 2 because the phase list and event/work bounds changed.
- Added distinct `operation_scheduler` and `institution_scheduler` bounds. Each scans at most its cursor's `max_pending` items. Their due phase is combined as `operation_institution_due`, because operation and institution pending commands share the global accepted-command retention limit.
- The combined due burst is `min(2 * max_pending, max_commands)`. Each due item contributes one event and one work visit; this accounts for accumulation in both cursors and their maximum same-tick burst without counting one command twice. Multiplication and final phase totals use checked `u64` arithmetic.
- Cursor scan work remains bounded per cursor by `max_pending`; when `max_commands < 2 * max_pending`, this is conservative because the two scans cannot jointly contain more than the globally retained accepted commands. No default retention value or canonical state/hash input changed.
- Existing needs, activities, journeys, justice, scheduled work, and validation/hash bounds remain in place.

## Verification

Regression first, against estimator v1, command:

```text
CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/home/ai-debian/projects/fde/target cargo test -p fde-runtime --test budget_preflight -j1
```

Observed RED: `10 passed; 2 failed`. `estimator_is_deterministic_versioned_and_reports_every_phase` failed with `left: 1, right: 2`; `operation_and_institution_cursor_scans_and_due_bursts_are_bounded` failed because the new scheduler phases were absent.

GREEN, command:

```text
CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/home/ai-debian/projects/fde/target cargo test -p fde-runtime --test budget_preflight -j1
```

Observed: `12 passed; 0 failed; 0 ignored`.

The requested `-j2` test command was attempted before the coordinator asked for serialized builds; rustc compiling `fde-core` exited with `SIGKILL` before the tests ran. Per coordinator direction, subsequent Cargo checks used `-j1` and the shared target.

Additional checks:

- `CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/home/ai-debian/projects/fde/target cargo clippy -p fde-runtime --all-targets -j1 -- -D warnings`: queued behind the coordinator's serial workspace verification, then canceled at coordinator direction to leave that build untouched. Scoped Clippy remains pending for coordinator acceptance.
- `rustfmt --edition 2024 --check crates/fde-runtime/src/budget.rs crates/fde-runtime/tests/budget_preflight.rs`: passed.
- `git diff --check`: passed.
- `CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/home/ai-debian/projects/fde/target cargo test -p fde-runtime --test admission_batch -j1`: `4 passed; 0 failed`, including `admission_batch_preserves_the_measured_pre_refactor_twelve_tick_hash`.

Tests cover phase names/version and sum accounting; due bounds at `max_pending=7` with `max_commands` below and above the combined cursor capacity; zero caps; checked overflow for `max_pending` and `max_commands`; exact and one-below retention; unchanged serialized defaults; and the canonical standard golden.

## Known gaps

- Cursor scan work intentionally uses each cursor's independent `max_pending` bound. It can be a conservative overestimate when the global `max_commands` cap is smaller than the sum of both cursor capacities; due events and due work do use the shared global cap.
- F1 scheduler code is in a separate pending integration and was inspected read-only. This diff does not alter or validate those scheduler implementations.
