# Worker report: `data-local-records` (gap round after data wave 3)

Worktree: `/home/ai-debian/orca/workspaces/fde/data-local-records`
Base commit: `05f47eb` (`docs(plans): plan the post-wave-3 gap round`)
Branch: current worktree branch, no push.

## Changed files

Assigned files:

- `crates/fde-runtime/src/scenario.rs` — both laboratory scenario builders record
  `relations.residence` from the host space's declared start region.
- `crates/fde-runtime/tests/residence.rs` (new) — residence record of every lab
  kind, no-space kinds, daily-life's self-declared space, and residence not read
  by any rule.
- `crates/fde-environment/src/local_map.rs` — `LocalMap::gathering`;
  deterministic gathering derivation and validation; wire serialization.
- `crates/fde-environment/src/local_positions.rs` — residence-aware
  `anchor_for_resident`, `anchor_for` kept as the no-residence entry point,
  gathering anchor from the map.
- `crates/fde-server/src/local_map_cache.rs` (new) — `BTreeMap<u64, Arc<LocalMap>>`
  cache with an injected generator and counting tests.
- `crates/fde-server/src/local_api.rs` — reads `relations.residence` from the
  committed World, routes grids through the cache, uses `anchor_for_resident`.
- `crates/fde-server/src/runtime_backend.rs` — owns the cache, samples positions
  through it, clears it on reset/import/`with_lab_world`.
- `crates/fde-server/src/lib.rs` — one `mod local_map_cache;` line only.
- `crates/fde-server/tests/local_map.rs` — wire gathering, cached vs fresh grid,
  reset regeneration, import regeneration.
- `crates/fde-server/tests/local_positions.rs` — end-to-end residence rule with
  an imported map that declares no spawns.
- `docs/g07-live-protocol.md` — "Local maps (D5a)" and "Local positions (D5b)"
  only: gathering field/derivation, server cache, residence rule.
- `lab/replay/src/model/localMap.ts`, `lab/replay/src/model/localMap.test.ts` —
  parse optional/nullable `gathering`, malformed is an error.
- `WORKER_REPORT.md` (this file).

**One file outside the assigned list, disclosed:** the new required
`LocalMap::gathering` field makes the hand-built fixture literal in
`crates/fde-environment/tests/local_positions.rs` stop compiling. I added the
fixture's gathering tile (computed with the documented centre/nearest-walkable
rule) and nothing else; no assertion changed. The alternative — leaving that
integration test uncompilable — would fail the brief's own "every existing
local_positions test must pass unchanged". No other unassigned file was touched.

## RED evidence (test first)

### Task 1 — residence (new `crates/fde-runtime/tests/residence.rs`)

`cargo test -p fde-runtime --test residence` before the builder change:

```
test both_laboratory_families_record_the_start_region_as_residence ... FAILED
thread '…' panicked at crates/fde-runtime/tests/residence.rs:62:13:
assertion `left == right` failed: Standard records PersonId(1)'s start region as residence
  left: None
 right: Some(LocationId(1))
test result: FAILED. 2 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out
```

The other two tests already passed at that point (`a_scenario_without_a_space_records_no_residence`,
`recording_residence_changes_no_rule_outcome`); the daily-life self-declared
space test was added after discovering that daily life always synthesizes a
space (see Decisions).

### Tasks 2 and 3 — anchor residence and gathering

`cargo test -p fde-environment --lib` before the implementation:

```
error[E0425]: cannot find function `anchor_for_resident` in this scope
  --> crates/fde-environment/src/local_positions.rs:677:23
error[E0560]: struct `LocalMap` has no field named `gathering`
error: could not compile `fde-environment` (lib test) due to 8 previous errors
```

### Task 3 — replay parser (`lab/replay/src/model/localMap.test.ts`)

`npx vitest run src/model/localMap.test.ts` with the new tests but the old parser:

```
FAIL  src/model/localMap.test.ts > local map parsing > refuses a malformed gathering spot instead of guessing one
AssertionError: expected [Function] to throw an error
 Test Files  1 failed (1)
      Tests  2 failed | 10 passed (12)
```

### Task 4 — cache clearing wiring

Cache unit tests could not compile before the module existed. For the backend
wiring, the two new route/backend tests were run against a deliberately
uncleared cache (the two `clear()` calls removed):

```
test a_reset_that_replaces_the_geometry_clears_the_cached_local_map ... FAILED
  assertion `left == right` failed: {"error":{"code":"LOCAL_MAP_ERROR",
  "message":"Derived local tile geometry failed validation"}} left: 422 right: 200

test an_imported_map_clears_the_cached_local_map ... FAILED
  panicked at crates/fde-server/tests/local_map.rs:355:10:
  called `Result::unwrap()` on an `Err` value: BackendError { code: "LOCAL_MAP_ERROR",
  message: "Derived local tile geometry failed validation" }
test result: FAILED. 0 passed; 2 failed; 0 ignored; 0 measured; 10 filtered out
```

The stale entry is caught because the served grid is validated against the new
geometry, so a forgotten clear is a visible `422`, never a stale grid.

## GREEN evidence

Targeted runs (all pass):

- `cargo test -p fde-runtime --test residence` — `4 passed; 0 failed`.
- `cargo test -p fde-environment` — lib `20 passed; 0 failed` (new gathering and
  residence tests included), integration `local_positions` `12 passed`,
  `semantic_graph` `12 passed`.
- `cargo test -p fde-server --test local_map --test local_positions` —
  `local_map` `12 passed; 0 failed`, `local_positions` `8 passed; 0 failed`,
  including `the_local_route_records_the_region_gathering_spot`,
  `a_cached_local_map_equals_a_freshly_generated_one`,
  `a_reset_that_replaces_the_geometry_clears_the_cached_local_map`,
  `an_imported_map_clears_the_cached_local_map`,
  `a_recorded_residence_anchors_home_without_a_map_spawn`, and the unchanged
  inertness test `reading_positions_after_every_tick_changes_no_canonical_state`.
- `cargo test -p fde-server --lib` — `16 passed`, including the four injected
  generator cache tests.
- `cargo test -p fde-runtime` — all runtime suites pass unchanged (laboratory,
  daily life, FDE-15, connected, fuel shortage, state-hash oracle, spatial).
- `npx vitest run src/model/localMap.test.ts` — `12 passed`.

Workspace verification:

- `cargo test --workspace` — see summary below.
- `cargo clippy --workspace --all-targets -- -D warnings` — clean
  (`Finished dev profile`, no warnings).
- `cargo fmt --all --check` — clean (`FMT_OK`).
- `lab/replay`: `npm test` — `Test Files 60 passed (60)`, `Tests 779 passed
  (779)`. `npm run typecheck` — clean (no diagnostics).

## Decisions

- **Daily life always has a space.** `build_daily_life_laboratory` synthesizes
  `scenario.daily_life.v1` when the host passes `None`, so its residence is
  recorded even without a host space. The no-residence test therefore covers
  standard, fuel-shortage and FDE-15 only; a separate test asserts daily life
  records the space it declares. This matches the plan's "scenarios without a
  space keep `None`" for the kind that can actually have no space.
- **Backward-compatible anchor API.** `anchor_for` is kept as the previous entry
  point (residence `None` = the old spawn-region rule). `anchor_for_resident`
  adds the `Option<LocationId>` parameter and is what the server calls. This
  keeps every existing environment test compiling and passing unchanged while
  the residence rule still has one implementation.
- **Gathering wire form.** `LocalMap::gathering` is `Option<(u32, u32)>` as the
  plan specifies, with field-level serde helpers so the wire form is
  `{"x":…,"y":…}` or `null` (a bare tuple would serialize as an array). The
  deserializer accepts the same object form, so the field roundtrips.
- **Validation is derivation-checked.** `LocalMap::validate` recomputes the
  gathering tile and rejects a map whose recorded tile is not the one its grid
  implies. This also makes a forgotten cache clear fail visibly (`422`) instead
  of serving stale geometry.
- **Cache generator is per-lookup, not stored.** `LocalMapCache::get(region,
  generate)` receives an `FnOnce`, so the backend derives from whatever world is
  current and a test can inject a counting closure. Failed derivations are not
  cached. The cache lives in `Mutex<LocalMapCache>` because the `LabBackend`
  trait's read methods take `&self`.
- **No schema bump.** `gathering` is additive and optional; local schema stays
  version 1, as in the plan.
- **Residence is canonical but unread.** The test `recording_residence_changes_no_rule_outcome`
  runs the same FDE-15 scenario with and without residence and compares the
  observable world (residence blanked) and the event log after 8 ticks.

## Known gaps

- The route-level `gathering: null` case is unreachable through
  `LocalMap::generate` (a generated or imported region always has at least one
  walkable tile), so it is covered by the module serialization test and the
  replay parser, not by a live route test.
- The replay UI parses `gathering` but does not yet paint or inspect it; the
  brief assigns only the model and its test.
- Locally cached grids are cloned on each `GET /local` because
  `LocalMapExport` owns a `LocalMap` (editing `lib.rs` beyond the `mod` line was
  not permitted). The grid is presentation-only and the clone is bounded by the
  65,536-tile budget.
- Browser-level smokes (`npm run smoke:*`) were not run; the brief's verification
  list requires `npm test` and `npm run typecheck`, both green.

## Workspace verification summary

- `cargo test --workspace` — `EXIT=0`; 149 test suites, **1459 passed, 0 failed**
  (3 ignored, all pre-existing). The two long suites finished in 330.25 s and
  264.69 s; every suite line is `test result: ok`.
- `cargo clippy --workspace --all-targets -- -D warnings` — `Finished dev
  profile`, no warnings.
- `cargo fmt --all --check` — clean (`ALL_CRATES_CLEAN`).
- `lab/replay`: `npm test` — `Test Files 60 passed (60)`, `Tests 779 passed
  (779)`; `npm run typecheck` — clean.

Run with `export CARGO_TARGET_DIR=$PWD/target` (never under `/tmp`).
