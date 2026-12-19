# Superseded worker report: data-position-reconstruct

Status: not merged. The coordinator stopped this task on 2026-11-07 and replaced
the replay-based reconstruction with a compact anchor history (see
`docs/plans/2026-11-07-gap-round.md`, section 6.3). The branch
`Danilo/data-position-reconstruct` (tip `f918c8e`) kept the code for reference; on
2026-11-23 it was replaced by the local tag `archive/data-position-reconstruct` at the
same commit.

Why:

- The first version replayed from tick 0 under the server owner lock: about
  0.1 s per tick in debug, so minutes near the 4096-tick bound.
- The checkpoint follow-up measured a daily-life save at 3,948,595 bytes at tick
  240. Saves grow with history, so 128 checkpoints exceed 500 MB, and rebuilds
  still took about 4.6 s each in debug (the oracle suite ran in 294 s).

The original report follows.

---

# Worker report: `data-position-reconstruct`

Branch `Danilo/data-position-reconstruct`, not pushed. Authoritative plan:
`docs/plans/2026-11-07-gap-round.md` §6.3, with background from “Local
positions (D5b)” in `docs/g07-live-protocol.md`.

## What changed

`GET /api/v1/lab/regions/{id}/positions?tick=T` no longer answers an explicit
`people: null` for every tick outside the 64-tick ring. A committed tick older
than the ring is reconstructed in a scratch runtime from the live runtime's own
`Runtime::scenario()`, `Runtime::epoch()` and `Runtime::input_log()`; the page is
derived with the same `LocalPositionTick::from_world`, the same T−1 `previous`
sample and a fresh (but pure-identical) `LocalMapCache`. The live runtime, its
canonical state and its rings are only read. The response now names `source`
(`retained` | `reconstructed`) and, for a refusal, `reason`. The UI names a
reconstructed tick instead of reusing the not-retained sentence.

Changed files:

- `crates/fde-server/src/runtime_backend.rs`
- `crates/fde-server/src/local_api.rs`
- `crates/fde-server/tests/position_reconstruct.rs` (new)
- `docs/g07-live-protocol.md` (“Local positions (D5b)” only)
- `lab/replay/src/model/localPositions.ts` and `localPositions.test.ts`
- `lab/replay/src/components/PersonInspector.test.ts`
- `lab/replay/src/components/LabTileMap.vue` (positions notice only)
- `WORKER_REPORT.md`

`fde-runtime` needed no new accessor: the epoch origin is
`scenario.world.tick()`, so `Tick::checked_add` expresses T−1 and T without
naming `Tick` in the host.

## Test-first evidence

### RED (before the implementation)

`cargo test -p fde-server --test position_reconstruct` (old server code, new
tests), 42.76 s:

```text
running 7 tests
test tick_zero_before_the_first_commit_is_refused_with_a_reason ... FAILED
test a_tick_inside_the_ring_names_the_retained_source ... FAILED
test a_future_tick_is_refused_with_a_reason ... FAILED
test a_replayed_runtime_reproduces_a_limited_live_runtime_state_hash ... ok
test every_retained_tick_reconstructs_byte_identically ... FAILED
test a_tick_that_rolled_out_of_the_ring_is_reconstructed ... FAILED
test reconstruction_reads_change_no_canonical_state ... FAILED
...
thread 'a_tick_that_rolled_out_of_the_ring_is_reconstructed' panicked at
  position_reconstruct.rs:176:5:
assertion `left == right` failed
  left: Null
 right: "reconstructed"

thread 'every_retained_tick_reconstructs_byte_identically' panicked at
  position_reconstruct.rs:206:9:
assertion `left == right` failed: tick 7
  left: Null
 right: "retained"

thread 'reconstruction_reads_change_no_canonical_state' panicked at
  position_reconstruct.rs:288:9:
round 64 answers the derived page

test result: FAILED. 1 passed; 6 failed
```

The UI model RED (`vitest run` with the `HEAD` model and a temporary focused
test, removed afterwards):

```text
FAIL  src/model/localPositions.red.test.ts > RED: reconstruction source >
  records the reconstructed source
AssertionError: expected undefined to be 'reconstructed'
```

The compile-level RED for the added export/fields was:
`error[E0609]: no field 'reason' on type 'LocalPositionsExport'`.

### GREEN (after the implementation)

`cargo test -p fde-server --lib --test position_reconstruct`:

```text
running 20 tests
...
test runtime_backend::tests::a_tick_beyond_the_replay_window_is_refused_without_replaying ... ok
test runtime_backend::tests::a_failing_replay_is_refused_and_never_cached ... ok
test runtime_backend::tests::an_imported_map_clears_the_last_reconstructed_tick ... ok
test runtime_backend::tests::reset_clears_the_last_reconstructed_tick ... ok
test result: ok. 20 passed; 0 failed

running 7 tests
test tick_zero_before_the_first_commit_is_refused_with_a_reason ... ok
test a_future_tick_is_refused_with_a_reason ... ok
test a_tick_inside_the_ring_names_the_retained_source ... ok
test a_replayed_runtime_reproduces_a_limited_live_runtime_state_hash ... ok
test a_tick_that_rolled_out_of_the_ring_is_reconstructed ... ok
test reconstruction_reads_change_no_canonical_state ... ok
test every_retained_tick_reconstructs_byte_identically ... ok

test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out;
  finished in 324.06s
```

The first GREEN pass (two full replays per tick) took 536.80 s; the
single-replay-to-T−1-plus-one-step form is the committed one. The oracle test
dominates that file’s runtime.

`lab/replay`: `npm test` → `Test Files 62 passed (62)`, `Tests 803 passed
(803)`; `npm run typecheck` → `EXIT=0`; `npm run build` → `vite v8.3.5 … built
in 1.75s`, `EXIT=0` (only the pre-existing chunk-size warning).

## Decisions

1. **Tick 0 is a distinct refusal (`not_committed_tick`)**, not a reconstructed
   tick. The ring samples committed ticks only and its first sample is tick 1;
   there is no retained tick-0 page to reproduce, and the existing
   `a_tick_outside_the_ring_answers_null_people_and_the_retained_range`
   assertion must keep passing unchanged. Reconstruction therefore covers
   committed ticks `1..=current`.
2. **A refused request answers `source: null` and adds `reason`** (follow-up
   finding 3 superseded the original `source: "retained"`). `people`,
   `occupancy`, `unknown` and `in_transit_unknown` stay `null` together. The
   reasons are `future_tick`, `not_committed_tick`, `replay_window_exceeded`
   and `replay_failed`.
3. **`MAX_RECONSTRUCT_TICKS = 4096` bounds the target’s distance from the epoch
   origin**, not the wall-clock time. The scratch replay reaches T−1 and takes
   the one step to T; the refusal happens before any replay, so a refused
   request never leaves a partial page or a cache entry.
4. **The T−1 sample is derived with no previous tick.** Only its assigned tile
   is read for T’s A* path, and that tile is independent of T−1’s own path; a
   tick-1 sample has no previous sample, exactly like the ring’s first committed
   sample. One pass to T−1 plus one `step()` is exactly what a replay to T
   performs before stopping (an input accepted at T cannot change the world
   before T+1), so the page is identical with half the replay work. The
   all-64-tick oracle test verifies this equality. The follow-up replaced
   `Runtime::replay` with `advance_scratch_runtime`, which compares absolute
   world ticks and never adds a scenario origin to the target (finding 2).
5. **The last reconstructed tick is cached** as `(epoch, LocalPositionTick)` in
   a `Mutex`, and the cache is cleared in `clear_derived_state` (reset) and in
   `with_lab_world` (import/authored map), the same places that clear the metric
   and position rings and the local-map cache.
6. **No `fde-runtime` edit.** `Runtime::scenario()`, `Runtime::epoch()`,
   `Runtime::input_log()` and `Runtime::replay` were sufficient. The follow-up
   then removed the origin arithmetic: `advance_scratch_runtime` compares
   absolute ticks and only uses the scenario's initial tick as the start.
   Finding 1 needs one new `fde-runtime` entry point and is requested in the
   follow-up section below; it is not edited here.
7. **The reconstructed/not-retained sentences live in the model**
   (`localPositionsNotice`, `localPositionText`) and the components render them.
   `LabTileMap.vue` now delegates its settled-page notice to
   `localPositionsNotice`; `PersonInspector.vue` already renders the string
   authored by the model, so it needed no template change.
8. **The response stays additive**: `source` and `reason` are new members, and
   the UI parser treats both as optional, so an older server still parses.

## Verification

- `cargo test --workspace` — `WORKSPACE_EXIT=0`; 150 test-suite result lines,
  **1470 tests passed, 0 failed**. The new integration suite is included:
  `tests/position_reconstruct.rs`: 7 passed, 0 failed, `finished in 263.06s`.
- `cargo clippy --workspace --all-targets -- -D warnings` — `CLIPPY_EXIT=0`,
  `Finished dev profile … in 7.83s`.
- `cargo fmt --all --check` — `FMT_EXIT=0`.
- `lab/replay`: `npm test` → `Test Files 62 passed (62)`, `Tests 803 passed
  (803)`; `npm run typecheck` → `EXIT=0`; `npm run build` → `vite v8.3.5 …
  built in 1.75s`, `EXIT=0` (only the pre-existing chunk-size warning).
- Smokes: no smoke script was touched, so none was run.

Environment note: the shared build filesystem (`/dev/vdb1`, holding
`CARGO_TARGET_DIR=/home/ai-debian/projects/fde/target/gap2-workers`) reached
100% full and parallel linking failed with `ENOSPC`/`ld signal 7`. I removed
cargo’s own incremental-compilation cache (build-only, 8.3 GB; no source,
snapshot or ring data) and ran the final workspace suite with
`CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1`. `CARGO_TARGET_DIR` was not changed and
nothing was built under `/tmp`.

## Known gaps

- The node/SSR `LabTileMap` harness never reaches a settled positions page
  (watchers and `onMounted` do not run during SSR, and `ensurePositions` is
  gated on the mounted flag), so the component-level loaded-notice test is not
  reachable; the two notice sentences are covered by the
  `localPositionsNotice` model tests and the inspector rendering test. This is
  the same limitation the existing loaded local-terrain notices have.
- The last reconstructed tick is cached, but a consecutive next tick does not
  reuse the cached T−1 as its `previous`; it replays to T−1 again. Reusing it
  is a possible follow-up that would make a walk over consecutive ticks cheaper.
- The oracle test reconstructs all 64 retained ticks after they roll out; it is
  correct but is the slowest test in the file (minutes while other workers are
  building; each reconstruction is a full replay from the epoch origin in a
  debug build).
- Reconstructing a 4096-tick target replays 4095 ticks and then steps once; the
  ceiling is a capability bound, not a latency target.
