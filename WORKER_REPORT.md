# Worker report: `data-position-history`

Worktree `data-position-history`, not pushed. Authoritative plan:
`docs/plans/2026-11-07-gap-round.md` §6.3, section 6.3, with the background in
“Local positions (D5b)” of `docs/g07-live-protocol.md`.

## What changed

`GET /api/v1/lab/regions/{id}/positions?tick=T` still serves a tick in the
64-tick ring from the ring, exactly as before. A tick older than the ring is now
served from a second, compact ring of 4096 anchor samples. No read replays,
resumes, loads a save or steps a runtime: the page is a projection of two stored
samples (T and T−1) and the cached local map.

Changed files:

- `crates/fde-server/src/local_api.rs`: `MAX_LOCAL_ANCHOR_TICKS = 4096`,
  `AnchorPerson`/`AnchorSample`/`AnchorHistory`, the history-derived
  `RegionPositions`, and `source`/`reason` on `LocalPositionsExport` and the wire
  page.
- `crates/fde-server/src/runtime_backend.rs`: the history field, sampling in the
  step and pump paths, clearing with the ring (reset/import/`with_lab_world`),
  and the ring-or-history read.
- `crates/fde-server/tests/position_history.rs` (new): all new behavior.
- `docs/g07-live-protocol.md`: the “Local positions (D5b)” section only.
- `lab/replay/src/model/localPositions.ts`, `localPositions.test.ts`: optional
  `source`/`reason` parsing.
- `WORKER_REPORT.md`.

`crates/fde-server/tests/local_positions.rs` is untouched: its existing
inertness test and ring assertions pass unchanged.

## Design decisions

- **One compact sample per committed tick, derived from the full tick.** The
  step path pushes `history.push(&position)` from the `LocalPositionTick` the
  ring already receives; the pump path does the same inside the observer. The
  compact sample keeps `state`, `region`, final spread `x`/`y` and an interned
  anchor id. It stores no path and never re-reads the World.
- **People are a sorted `Vec<(u64, AnchorPerson)>`.** `LocalPositionTick` builds
  its `BTreeMap` from `world.people().keys()`, so iteration (and therefore push
  order) is already ascending person id. A predecessor lookup is a binary
  search, ordering matches the ring exactly, and the memory accounting is exact
  for the buffers we own.
- **Anchor names are interned once per history.** `Vec<Arc<str>>` plus a linear
  scan (the vocabulary is `home`, `rest`, `gathering`, `edge`, `spawn` and
  `place:<kind>`); a person stores `Option<u32>`. There is no `String` per
  person per tick.
- **Answerable range.** Every history tick but the oldest has T−1. The ring
  always answers its newest 64 ticks, so `retained.from` is the oldest sample
  while the history is at most 64 samples long, and `front + 1` once it is
  longer. A tick newer than the newest sample is `future_tick`; anything else
  that cannot be answered (including the oldest history sample) is
  `not_retained`.
- **History pages reuse the ring rule.** For a person `At` in the requested
  region at T whose T−1 sample is also `At` in that region, the path is
  `astar(local, tile_{T−1}, tile_T)`; otherwise it is empty. Tiles are final:
  spreading happened when the tick was sampled. Occupancy is recomputed from
  those final tiles only.
- **`source`/`reason` are `Option<&'static str>`.** No new public enum had to be
  re-exported through `lib.rs`, which was not an assigned file. Values are
  `"ring"`/`"history"` and `"not_retained"`/`"future_tick"`; serde emits `null`.
- **Two `#[doc(hidden)]` inherent hooks on `RuntimeBackend`.**
  `local_positions_from_history(region, tick)` forces the history derivation for
  the oracle, and `local_position_history_bytes()` reports the measured buffers.
  They are not on `LabBackend`, not routed, and not used by the live read. The
  brief allows a test-only hook; integration tests cannot see `pub(crate)`
  internals.

## Test-first evidence

### RED (before the implementation)

Rust, `cargo test -p fde-server --test position_history`:

```text
error[E0609]: no field `source` on type `LocalPositionsExport`
error[E0609]: no field `reason` on type `LocalPositionsExport`
error[E0599]: no method named `local_positions_from_history` found for struct `RuntimeBackend`
error[E0599]: no method named `local_position_history_bytes` found for struct `RuntimeBackend`
...
error: could not compile `fde-server` (test "position_history") due to 17 previous errors
```

UI, `npm test` in `lab/replay`:

```text
FAIL  src/model/localPositions.test.ts > local positions transport > parses the source and reason of ring, history and refused answers
AssertionError: expected undefined to be 'ring'
FAIL  src/model/localPositions.test.ts > local positions transport > refuses unknown or contradictory source and reason members
AssertionError: ... "source":"cache" ...: expected true to be false
Test Files  1 failed | 63 passed (64)
     Tests  2 failed | 808 passed (810)
```

### GREEN (final tree)

`cargo test -p fde-server --test position_history` (7 passed, 213.93 s in the
final workspace run; 210.12 s standalone):

- `every_ring_tick_is_byte_identical_when_served_from_history` — 80 daily-life
  ticks, every ring tick for every occupied region compared through the forced
  history hook. Output: `oracle compared 192 region-tick pages, 170 with paths`.
- `a_tick_older_than_the_ring_is_answered_from_history_with_walkable_paths` —
  tick 10 (ring holds 17–80): `source: "history"`, non-empty people, every path
  adjacent and ending on its marker, occupancy counts the listed people.
- `refusals_name_not_retained_or_future_tick` — oldest history tick and tick 0
  are `not_retained`; `last + 1` is `future_tick`; the same answers over HTTP
  have `source: null` and the right `reason`; a 3-tick run keeps
  `retained: {from: 1, to: 3}` and `source: "ring"`.
- `a_reset_clears_the_anchor_history` — after 80 ticks and a reset, the history
  read is refused, `retained` is `{null, null}`, tick 0 too.
- `an_authored_map_import_clears_the_anchor_history` — `with_lab_world` drops the
  history; old and current ticks are `not_retained`.
- `history_reads_interleaved_with_a_run_change_no_canonical_state` — two
  runtimes step in lockstep while one reads a history tick and a ring tick after
  every commit (66 pumps + 4 steps). Final tick, `state_version`, state hash,
  events and world are identical; a history read never advances the revision.
- `the_compact_history_stays_under_sixteen_mebibytes` — see memory below.

UI (`lab/replay`):

- `npm test`: `Test Files 64 passed (64)`, `Tests 810 passed (810)`.
- `npm run typecheck`: clean.
- `npm run build`: `✓ built in 1.35s` (169 modules).

Workspace:

- `cargo test --workspace`: 152 “test result: ok” suites, 1475 passed,
  0 failed, 4 ignored.
- `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `cargo fmt --all --check`: clean.

## Measured memory

Method: the test commits 160 daily-life ticks (30 people, all placed
throughout), reads `RuntimeBackend::local_position_history_bytes()`, divides the
measured retained buffers by 160 for a bytes-per-tick figure, and extrapolates to
`MAX_LOCAL_ANCHOR_TICKS = 4096`. The measured buffers are the history's own
sample slots, each sample's people vector capacity, and the interned anchor
table.

```text
daily-life anchor history: 277098 bytes for 160 ticks
(1731 bytes per tick, extrapolated 7090176 bytes for 4096 ticks, 30 people)
```

So the full 4096-sample history is about **7.09 MiB** (≈ 57.7 bytes per person
per tick), comfortably under the 16 MiB bound. `retained_bytes` excludes
allocator and `VecDeque` metadata, so the real figure is slightly higher, but the
2.25× margin covers it. Running 4096 ticks literally in a debug test would take
hours (160 ticks already take ~140 s), hence the extrapolation the brief allows.

## Known gaps

- The memory number is extrapolated from 160 measured ticks, not measured at
  literal 4096 samples. The per-tick buffers are stable after the first ticks
  (fixed population, no per-history growth besides the sample slots), so the
  extrapolation is representative; it is not a peak-RSS measurement.
- The two test hooks are `#[doc(hidden)] pub` inherent methods rather than a
  cargo test feature, because the crate's Cargo.toml was not an assigned file.
  They are absent from `LabBackend` and from the router.
- No UI component change was necessary: an answer with `people` (ring or
  history) was already drawn identically, and an answer with `people: null`
  already shows “local positions not retained for tick T”. Only the strict
  transport parse and its tests changed.
- A tick older than the first retained sample after a reset or import stays
  unanswerable by design; no history survives an epoch or a geometry change.
