# WORKER_REPORT — data wave 3, D5b (`data-local-positions`)

- Worktree: `data-local-positions`
- Branch: `Danilo/data-local-positions`
- Base: `7c22f98` (`docs(plans): record D5a result`)
- Task: design note §4 (D5b), §2 invariants, §5 file ownership, §6 verification.
- Status: implementation, tests, verification and screenshots complete. The report is
  deliberately untracked; the code/docs/tests are committed.

## 1. Changed files

### New

- `crates/fde-environment/src/local_positions.rs` — anchor rule, stable tile hashing,
  in-transit region/side projection, deterministic A*, spreading and occupancy input.
- `crates/fde-environment/tests/local_positions.rs` — 12 environment tests.
- `crates/fde-server/tests/local_positions.rs` — 7 route/ring/inertness tests.
- `lab/replay/src/model/localPositions.ts` — strict wire parser, inspector-line
  projection and state types.
- `lab/replay/src/model/localPositions.test.ts` — 6 parser/projection tests.

### Modified

- `crates/fde-environment/src/lib.rs` — exports `local_positions`.
- `crates/fde-server/src/local_api.rs` — `LocalPositionRing`, per-tick projection,
  `GET /api/v1/lab/regions/{id}/positions`, strict tick query.
- `crates/fde-server/src/lib.rs` — `LocalPositionsExport` and related types, the
  `LabBackend::local_positions` default (501), route wiring.
- `crates/fde-server/src/runtime_backend.rs` — anchor ring field, combined metric +
  positions sampling in `pump` and `Control::Step`, reset/import clears, route impl.
- `lab/replay/src/model/tileWorld.ts` — `placedPeople` uses a derived page, keeps the
  spawn fallback; shared person display facts.
- `lab/replay/src/model/tileWorld.test.ts` — added one derived-position test.
- `lab/replay/src/model/localPositions.ts` / `.test.ts` — see new files.
- `lab/replay/src/model/mapKeyboard.ts` — optional positions page for marker order and
  camera focus.
- `lab/replay/src/model/liveClient.ts` — `localPositions(region, map, tick?)` GET.
- `lab/replay/src/components/LabTileMap.vue` — positions fetch/state, path tween,
  end tile when paused/stepped, selected-path overlay, notices, geometry projection,
  map-content-keyed terrain cache.
- `lab/replay/src/components/MapTab.vue` — positions state, inspector line, props.
- `lab/replay/src/components/LiveSimulation.vue` — positions fetcher and tick/running
  props.
- `lab/replay/src/components/PersonInspector.vue` — local-position line.
- `lab/replay/src/components/PersonInspector.test.ts` — 4 SSR tests.
- `lab/replay/src/components/LabTileMap.test.ts` — 3 SSR notice tests.
- `lab/replay/scripts/daily-life-smoke.cjs` — D5b steps and read recorder.
- `lab/replay/scripts/map-inert-smoke.cjs` — D5b steps, derived-marker click, output.
- `docs/g07-live-protocol.md` — “Local positions (D5b)” contract section.

No changes to `fde-core`, `fde-runtime`, root `Cargo.toml`/`Cargo.lock`, `AGENTS.md`,
`IMPLEMENTATION.md`, `package.json`, or any dependency manifest. No new dependency.

## 2. RED → GREEN evidence (verbatim)

### Environment (test-first)

RED, before the module existed:

```
error[E0432]: unresolved import `fde_environment::local_positions`
...
error: could not compile `fde-environment` (test "local_positions") due to 4 previous errors
```

GREEN:

```
running 12 tests
test an_anchor_always_lies_inside_the_canonical_region_and_on_a_walkable_tile ... ok
test declared_places_are_used_when_the_region_has_them ... ok
test home_uses_the_spawn_tile_only_in_the_spawn_region ... ok
test unknown_gives_no_marker ... ok
test in_transit_region_progress_is_monotonic_over_ticks ... ok
test transit_anchors_sit_on_the_edge_facing_the_next_or_previous_region ... ok
test a_missing_journey_is_in_transit_unknown ... ok
test astar_is_optimal_avoids_water_and_is_stable ... ok
test astar_refuses_an_unwalkable_endpoint ... ok
test spreading_is_deterministic_and_uses_the_nearest_free_tiles ... ok
test spreading_can_never_pick_water ... ok
test an_anchor_can_be_rendered_without_the_local_grid_leaving_the_addon ... ok

test result: ok. 12 passed; 0 failed
```

Two test-side mistakes were fixed while reaching GREEN: a fixture variable shadowed
`traversal_cost`, and the expected plain-detour cost was 5, not 4. No production
assertion was weakened.

### Server

RED (route temporarily unregistered, then restored):

```
test the_positions_route_answers_the_current_tick_with_anchors_and_paths ... FAILED

thread '...' panicked at crates/fde-server/tests/local_positions.rs:146:5:
assertion `left == right` failed: {"error":{"code":"NOT_FOUND","message":"Unknown API route"}}
  left: 404
 right: 200
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 6 filtered out
```

The first server run also exposed a fixture mistake: the standard laboratory fixture
has no spatial space, so every position is `Unknown` and `busy_region` panicked with
`at least one person has a confirmed region`. The test was corrected to build the
connected FDE-15 fixture with its own `space_for_map`. This was a test-fixture fix,
not a weakened assertion.

GREEN:

```
running 7 tests
test a_backend_without_local_geometry_reports_unavailable ... ok
test malformed_identities_ticks_and_unknown_regions_are_typed_refusals ... ok
test the_positions_route_is_get_only ... ok
test a_tick_outside_the_ring_answers_null_people_and_the_retained_range ... ok
test the_positions_route_answers_the_current_tick_with_anchors_and_paths ... ok
test a_reset_clears_the_retained_ring ... ok
test reading_positions_after_every_tick_changes_no_canonical_state ... ok

test result: ok. 7 passed; 0 failed
```

### UI

RED, before `localPositions.ts` and the component props existed:

```
Test Files  4 failed | 56 passed (60)
     Tests  4 failed | 762 passed (766)
```

The four failing files were `src/model/localPositions.test.ts`,
`src/model/tileWorld.test.ts`, `src/components/PersonInspector.test.ts` and
`src/components/LabTileMap.test.ts` (missing module and missing props/notices).

GREEN:

```
Test Files  60 passed (60)
     Tests  777 passed (777)
```

## 3. Verification outputs (after changes)

### Rust

`cargo test -p fde-environment -p fde-server`:

```
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

Summary: environment 44 passed, server 99 passed, 0 failed (baseline: environment 32,
server 89). `cargo clippy -p fde-environment -p fde-server --all-targets -- -D warnings`
finished clean; `cargo fmt --check` printed `fmt-ok`.

### UI

- `npm test`: `Test Files 60 passed (60)`, `Tests 777 passed (777)`.
- `npm run typecheck`: clean.
- `npm run build`: succeeded (`dist/assets/index-*.js`, Phaser chunk; only the existing
  chunk-size warning).

Baseline before the first change: `cargo test -p fde-environment -p fde-server` gave
environment 32 / server 89 / 0 failed; `npm test` gave 59 files, 763 tests.

### Smokes

All with `FDE_SERVER`, `FDE_CLI` and `FDE_CHROMIUM_EXECUTABLE` exported:

| Smoke | Result |
|---|---|
| `smoke:live` | PASS (canvas, map navigation mutations 0, CLI hash equal) |
| `smoke:fde15` | PASS (13 commands applied, tick 14) |
| `smoke:connected` | PASS (journey arrived once, conserved stock) |
| `smoke:shell` | PASS (7 tabs, deep link, cursor, calendar) |
| `smoke:replay` | PASS |
| `smoke:daily-life` 1× | PASS |
| `smoke:daily-life` 2× | PASS |
| `smoke:daily-life` 3× | PASS |
| `smoke:map-inert` 1× | PASS, `non_get_api_requests: 0` |
| `smoke:map-inert` 2× | PASS, `non_get_api_requests: 0` |
| `smoke:map-inert` 3× | PASS, `non_get_api_requests: 0` |

Daily-life D5b evidence (identical 3/3):

```json
{"status":"PASS","tick":26,"completed":586,
 "local_positions":{"region":1,"person":2,"from":[5,4],"to":[8,8],"path_length":8},
 "position_reads":4,"position_reads_get_only":true,
 "navigation_mutations":0,"page_errors":[]}
```

Map-inert D5b evidence (identical 3/3):

```json
{"status":"PASS",
 "before":{"tick":12,"state_version":1,
           "state_hash":"df37452f2bcd1d4f90e2b04756c66a9bb5bb9b6eb97a0580cdd6e279b605b070"},
 "after": {"tick":12,"state_version":1,
           "state_hash":"df37452f2bcd1d4f90e2b04756c66a9bb5bb9b6eb97a0580cdd6e279b605b070"},
 "non_get_api_requests":0,"position_reads":11,
 "position_reads_get_only":true,"page_errors":[]}
```

### Screenshots

Directory: `/tmp/opencode/data-local-positions-shots/`

| File | Size | State |
|---|---|---|
| `desktop-light.png` | 1440×900 | region 2, tick 26, selected path 21 tiles |
| `desktop-dark.png` | 1440×900 | region 2, tick 27, selected path 23 tiles |
| `phone-light.png` | 390×844 | region 2, tick 28, selected path 23 tiles |
| `phone-dark.png` | 390×844 | region 2, tick 30, selected path 23 tiles |

Each shows the running daily-life quadrant, derived markers, mixed local terrain and
the selected person's recorded path.

## 4. Test and smoke edits

### New tests

- Environment: 12 tests covering in-region walkable anchors, declared places, home vs
  rest, unknown outcomes, transit region monotonicity, departure/arrival edges, missing
  journeys, A* optimality/water/stability/unwalkable endpoints, deterministic spreading,
  water avoidance in spreading, anchor labels.
- Server: 7 tests covering the route envelope, null outside the ring, reset clearing,
  400/404/501 classes, GET-only, and the §2.2 inertness test (12 pumped + 6 stepped
  ticks, one positions read after every observed tick, byte-identical tick,
  `state_version`, `state_hash`, `events` and `world`).
- UI: 6 parser/projection tests in `localPositions.test.ts`; 1 derived-position test
  added to `tileWorld.test.ts`; 4 inspector-line SSR tests; 3 map-notice SSR tests.

### Smoke edits

- `daily-life-smoke.cjs`: added a geometry helper, a positions-read recorder, and a
  block that steps 2 ticks, finds a person whose recorded path has at least two tiles,
  verifies every path tile is walkable via `GET /local`, checks the marker at the new
  tick and at the previous cursor tick, and asserts the reads are GET-only.
- `map-inert-smoke.cjs`: added a positions-loaded read assertion, a cursor-at-tick-0
  not-retained assertion, live-position restoration, and a `position_reads` output
  field. The existing person-marker click now targets the derived marker tile instead
  of the spawn tile, because the feature intentionally moves the marker; the
  assertions themselves are unchanged. The final non-GET assertion remains 0.

## 5. Design decisions

### Anchor table

| Canonical state | Activity | Anchor |
|---|---|---|
| `KnownAt(R)` | `work` | First declared facility in R by id; `place:<kind>` |
| `KnownAt(R)` | `eat`, `purchase_food` | First `market` facility by id; `place:market` |
| `KnownAt(R)` | `rest`, `comfort`, `wellbeing` | `home`: spawn tile when R is the person's spawn region; otherwise hashed stable `rest` tile |
| `KnownAt(R)` | `seek_safety` | `home` or `rest` (same rule) |
| `KnownAt(R)` | `socialize`, `share_information` | Hashed stable `gathering` tile |
| `KnownAt(R)` | none / unknown future name | `home` or `rest` |
| `InTransit` with journey | — | Region from integer path progress; `edge` tile facing the next (departure/middle) or previous (arrival) region |
| `InTransit` without journey | — | `in_transit_unknown`, no marker |
| `Unknown` | — | `unknown`, no marker |

Additional choices:

- **Activity vocabulary.** `fde-environment` does not depend on `fde-core`. The module
  owns a nine-variant `ActivityKind` mirror; the server maps the core action's stable
  serde wire name (`work`, `purchase_food`, …) onto it. An unknown future name is
  treated as no activity (home/rest), never as a guessed place.
- **Canonical position input.** `PositionView::{KnownAt, InTransit{path,duration,
  remaining}, Unknown}`. The server reads the core position without naming the core
  enum by serializing that one small value and reading its wire name (`known_at`,
  `in_transit`, `unknown`), the same pattern the metric ring uses for enum wire names.
- **Stable hashing.** A splitmix-style mix with distinct salts for rest, gathering and
  edge tiles. Rest/gathering pick the nth walkable tile in row-major order; the same
  person, region and salt always pick the same tile.
- **Home.** There is no separate residence record, so `home` is the declared spawn tile.
  If that tile is not walkable (a spawn may predate the generated grid), the nearest
  walkable tile is used and the label remains `home`. The route reserves `spawn` but
  does not emit it.
- **Edge side.** The side is derived from the two regions' cells in `LabWorld`:
  horizontal delta wins on a tie, otherwise the dominant axis. A one-region journey has
  no facing side; its edge anchor is the nearest walkable tile to the region centre.
- **Edge tile.** Hashed from the person id over the walkable tiles of that edge, with a
  nearest-walkable fallback to the edge midpoint if the edge is impassable.
- **Intermediate transit regions.** The person uses the edge facing the next path
  region, the same as a departure region.
- **Spreading.** All anchors (not only visibly shared ones) are spread in stable
  person-id order: the first person keeps the preferred tile; each later person takes
  the nearest free walkable tile in Manhattan BFS rings, ties by `(y, x)`. The tile is
  resolved to walkable first. If no free tile exists, the preferred occupied tile is
  kept and its occupancy count becomes 2; the route exposes counts.
- **A\*.** `BinaryHeap` over 4-connected walkable tiles, weighted by `traversal_cost`,
  heap key `(f, g, y, x)` for deterministic ties, Manhattan heuristic (admissible
  because every walkable cost is at least 1). The path is inclusive of both endpoints.
  A same-tile interval returns a one-point path; a path is never routed through water.
- **Ring.** `MAX_LOCAL_POSITION_TICKS = 64` (about one minute at the default 1 tick/s).
  A sample is recorded in the same post-commit closure as the metric sample: `pump`
  pushes both in one observer, and `Control::Step` returns `(MetricSample,
  Option<LocalPositionTick>)` per tick and appends both only after the whole batch
  succeeds. The World is never cloned. The ring is cleared on every reset path and in
  `with_lab_world` (map import).
- **Path timing.** The path at tick T is computed while sampling T, from the retained
  T−1 anchor to the spread T anchor, within the same region. A region change yields no
  path. The oldest retained tick has no T−1 sample and therefore an empty path.
- **Unknown lists.** Canonically unknown and in-transit-unknown people have no derivable
  region, so they are listed on every region answer. When the requested tick is outside
  the ring, `people`, `occupancy`, `unknown` and `in_transit_unknown` are all `null`;
  a partial answer would be a lie.
- **Route.** Strict single `tick` parameter: nonnegative safe integer, no duplicates,
  no unknown members. The backend validates the region and that its local grid is
  derivable (same 501 capability as D5a) before answering.
- **UI read cadence.** Positions are read on a region, cursor-tick or instance change,
  never on a world repaint. The local terrain read is keyed to map content rather than
  the snapshot parser's fresh object identity, so it settles while the simulation runs.
- **UI fallback.** A derived page with `people: null` (tick outside the ring) or no page
  at all (replay) uses the stable spawn placement; a retained empty array means nobody
  is in the region and draws nobody. The selected person's recorded path is drawn as a
  line and the marker tweens along it for `1000 / speed_ticks_per_second` ms while
  running; paused and stepped views show the end tile.
- **Inspector.** `localPositionText` owns the four phrases: derived position + anchor,
  `position unknown`, `in transit, local position unknown`, and
  `Local positions not retained for tick T`; a person in another region is named
  explicitly rather than guessed.

## 6. Data gaps

- No residence/dwelling record exists, so “home” can only be the spawn tile.
- No gathering-place declaration exists; gathering/rest tiles are hashed over walkable
  tiles, not authored places.
- `LocalMap` has no occupancy member; occupancy is computed per route answer.
- No per-person activity history is retained in the ring. A cursor older than the
  64-tick ring cannot be reconstructed even though `position_history` may be older, so
  design-note option C (older cursor ticks) is not implemented; the UI shows the
  explicit not-retained state.
- No authored local layer; the map is the D5a generator projection.
- The replay shell has no map component yet, so the replay positions note is covered by
  SSR tests only (the D5a report recorded the same gap).
- The environment module does not depend on `fde-core`; the server's wire-name mapping
  is the one place that must gain a new arm if a core action is added. Unknown names
  fall back to home/rest.

## 7. Known gaps / limitations

- Per-tick sampling regenerates a `LocalMap` for every occupied region each tick. For a
  population spread over many regions this is more work than a cached map; the current
  laboratory populations occupy one to three regions, and the work is bounded.
- A 100-tick `Step` batch buffers up to 100 small anchor samples before appending them
  (never a World copy); memory is bounded by the batch and the person count.
- A region whose local grid cannot be derived (an oversized Tiled quadrant) is answered
  by `501 LOCAL_MAP_UNAVAILABLE`; its people are omitted from the ring rather than
  assigned an invented tile.
- Unknown and in-transit-unknown lists are region-independent, as documented above.
- The `spawn` anchor label is reserved but not emitted; the spawn tile is labelled
  `home`.
- The path overlay is drawn only for the selected person; other walkers tween but their
  routes are not painted.
- The local terrain read still refreshes when the map content key changes (for example
  a reset remounts the component by instance id); it no longer refreshes on every tick.

## 8. Commit

Conventional Commit on `Danilo/data-local-positions`, not pushed:

```
403fa9c feat(fde-environment): derive local positions and presentation paths (D5b)
```

The report is left untracked at the worktree root as requested.
