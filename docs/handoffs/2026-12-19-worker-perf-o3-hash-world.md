# WORKER_REPORT: O3 hash the World without a second tree

Commit `cc2e167` `perf(fde-runtime): write the World view into the hash without a second tree` (not pushed). This report is uncommitted.

## Changed files
- `crates/fde-runtime/src/lib.rs`
  - New macro `field_value!` in `hash()`. It takes `&Value` and calls `serde_json::to_writer` on it directly. `field!("world", world)` became `field_value!("world", world)`.
  - Test-only (`#[cfg(test)]`) counter module `world_trees`, incremented once in `Runtime::state_hash()` next to its `to_value(&self.canonical.world)`.
  - Unit test `hash_view_tests::state_hash_builds_the_world_tree_once`.
- `crates/fde-runtime/tests/hash_view_bytes.rs` (new)

## Findings
- `world` is the only `Value` field passed to `field!`. Every other field is a typed struct, map, or scalar. I left them on `to_value`, because that sorts map keys and I did not prove byte equality for them.
- The events loop `to_value(event)` is also a typed value. I left it alone.
- No workspace crate enables `preserve_order` (grep of all `Cargo.toml` files found nothing). So `to_value(&Value)` is an identity deep copy, and writing the `Value` directly gives the same bytes.
- `hash()` is also called from the step path, with `after_world`. It gets the same benefit there.

## Test first
1. `hash_view_bytes.rs`: digests at tick 0 and after 6 ticks for `plain` (`laboratory(42)`), `travel` (`TravelPolicy::default()`) and `factions` (`DailyLifeFactions`). The digests are literals. **I recorded them by running the test once on the unchanged code** (a temporary version that printed them). The test also checks that the streamed `step_n` hash for tick 6 equals them. It passes before and after the change, and the digests are untouched.
2. Work count. I could add the counter inside fde-runtime, so fde-core is untouched. It is a unit test in `lib.rs`, because the counter is `cfg(test)`. It was run on the unchanged code, where the macro still converted the World a second time. The counter was incremented for `world` in the macro, and that increment was removed with the change:
```
---- hash_view_tests::state_hash_builds_the_world_tree_once stdout ----
assertion `left == right` failed: World trees built by state_hash()
  left: 2
 right: 1
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 26 filtered out
```
After the change:
```
test result: ok. 1 passed; 0 failed; ... 26 filtered out
```
Limit of this test: the counter is incremented by hand, not by instrumenting `serde_json`. It shows that the macro no longer builds a second World tree, not that nothing allocates inside the writer.

## Verification (all in this worktree)
- Requested subset: `cargo test -p fde-runtime --test state_hash_oracle --test hash_view_bytes --test stories --test travel_policy --test tick_cost` -> exit 0.
  - hash_view_bytes: 1 passed
  - state_hash_oracle: 3 passed (unchanged)
  - stories: 18 passed, 5 ignored (996 s in debug)
  - tick_cost: 2 passed
  - travel_policy: 8 passed
- Lib unit test: `ok. 1 passed`.
- Full `cargo test -p fde-runtime`: EXIT=0. 57 `test result: ok` lines (lib, integration tests, doc tests), 582 passed, 0 failed, 20 ignored.
- `cargo fmt --all --check`: exit 0.
- `cargo clippy -p fde-runtime --all-targets -- -D warnings`: exit 0.
- Not run: `scripts/verify.sh` (the coordinator runs it), viewer or Python tests, release-build timing.

## Decisions and gaps
- The saving is not measured, only inferred: it removes one deep copy of the World tree per `state_hash()` call and per step. I did not benchmark it.
- Existing recordings and pinned outputs are unchanged. `lab_replay_export` and `check-v1-freeze` were not run here, but no hashed byte changed, so they should be unaffected.
