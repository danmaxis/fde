# Worker Report — Task O1

## Changed files

- `crates/fde-core/src/world/actions.rs`
  - Added private `binding_in_snapshot(&RulesSnapshot, PersonId, u64)` lookup using
    `binary_search_by_key` on `(binding.actor, binding.action_id)`, the strict
    ordering enforced in `crates/fde-core/src/world/rules.rs:330-334`.
  - Replaced the five snapshot binding linear searches at the old lines
    659-662 (`cash_wages_since`), 747-752 (`holds`), 797-801 (`movements`),
    855-857 (`deferred_wage`) and 1763-1771 (`interrupt_action_after_status`)
    with that helper. Missing keys still return `WorldError::InvalidBinding`
    (or `None` in `deferred_wage`, which then leads to the existing
    `InvalidReceipt` path).
  - Added a test-only thread-local probe counter (compiled out outside
    `cfg(test)`) and unit tests beside the code:
    - `snapshot_lookup_matches_the_linear_search` compares the helper against
      `.iter().find(...)` for present, first, middle, last and missing keys in
      an irregular multi-actor/multi-action snapshot.
    - `snapshot_lookup_probes_are_logarithmic` uses 1024 bindings and asserts
      every present/missing lookup takes at most `ceil(log2(1024)) + 2 = 12`
      probes.
- `crates/fde-core/tests/binding_lookup.rs` (new)
  - Public-behaviour test with 8 actors, 4 actions per actor (32 bindings),
    32 receipts across every binding plus one pending action, validation and
    JSON round-trip.
  - Forged snapshot with a receipt's binding removed from root and latest
    rules snapshot still fails deserialization/validation with
    `InvalidBinding`.

`crates/fde-core/src/world/rules.rs` was read for the enforced ordering key but
was not modified; the helper in `actions.rs` did not need to live in `rules.rs`.

## Test-first evidence

First I wrote/added the unit tests and integration test with the lookup helper
still implementing the old linear `.iter().find(...)` (centralizing the five
identical linear searches without changing behaviour). The work-count test
failed for the right reason:

```
test world::actions::binding_lookup_tests::snapshot_lookup_matches_the_linear_search ... ok
test world::actions::binding_lookup_tests::snapshot_lookup_probes_are_logarithmic ... FAILED

thread 'world::actions::binding_lookup_tests::snapshot_lookup_probes_are_logarithmic' panicked at crates/fde-core/src/world/actions.rs:2121:13:
lookup (128, 2) in 1024 bindings took 510 probes, bound 12

test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 7 filtered out; finished in 0.00s
EXIT:101
```

(After correcting two fixture issues in the new integration test—duration 1
settles immediately and same-tick restart is `Busy`—the two integration tests
passed against the linear helper:

```
running 2 tests
test missing_binding_key_still_fails_with_invalid_binding ... ok
test validation_with_receipts_across_many_bindings_is_unchanged ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.21s
EXIT:0
```
)

Then I replaced the helper body with `binary_search_by_key`. New tests:

```
$ cargo test -p fde-core --lib binding_lookup_tests
running 2 tests
test world::actions::binding_lookup_tests::snapshot_lookup_matches_the_linear_search ... ok
test world::actions::binding_lookup_tests::snapshot_lookup_probes_are_logarithmic ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 7 filtered out; finished in 0.01s
UNIT_EXIT:0

$ cargo test -p fde-core --test binding_lookup
running 2 tests
test missing_binding_key_still_fails_with_invalid_binding ... ok
test validation_with_receipts_across_many_bindings_is_unchanged ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.31s
INTEGRATION_EXIT:0
```

## Required verification

- `cargo test -p fde-core`: exit `0`; 105 `test result: ok` lines, 0
  `test result: FAILED` lines. Final lines included:

```
test result: ok. 19 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.39s
test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.28s
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.18s
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.40s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
EXIT:0
```

- `cargo fmt --all --check`: exit `0` (`FMT_EXIT:0`).
- `cargo clippy -p fde-core --all-targets -- -D warnings`: exit `0`
  (`Finished 'dev' profile ...`, `EXIT:0`).
- Commit: `44a2d2f perf(fde-core): binary-search historical action bindings`
  (not pushed). `WORKER_REPORT.md` left uncommitted.

## Decisions and sites left alone

- All five listed actions.rs sites search bindings by `(actor, action_id)`, so
  all five support the enforced strict order and were changed.
- `World::template` and `intent_matches_template` in `actions.rs` search
  templates by `action_id` alone. `rules.rs` validates unique template IDs but
  does not enforce a sorted template order, so those were left linear.
- `bind_action`'s duplicate check over live `self.bindings` was left as-is: it
  is a configuration mutation, not a historical snapshot receipt lookup, and
  was not among the listed sites.
- `rules.rs` also has lookup-adjacent linear scans (e.g. service-binding
  membership at lines 282-284); that file was left untouched beyond reading,
  per the assigned-files rule.

## Not checked / known gaps

- I did not run `scripts/verify.sh`, the runtime/viewer/Python suites, or the
  pinned v1 freeze check, per the brief (coordinator runs `scripts/verify.sh`
  after merging).
- The probe counter is `cfg(test)` only; no production cost counter or wall
  time measurement was added. Savings remain inferred rather than measured.
- `deferred_wage`'s missing-key path returns `None` after the helper's
  `InvalidBinding` is discarded, preserving the original `.find(...)?`
  behaviour; its direct public behaviour was not separately exercised with a
  missing binding beyond the shared helper equivalence test.
