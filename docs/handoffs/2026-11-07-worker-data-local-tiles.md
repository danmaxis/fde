# WORKER_REPORT — data wave 3, D5a (`data-local-tiles`)

Branch `Danilo/data-local-tiles`, base `f6469c5`. Task: design note
`docs/plans/2026-11-07-data-wave3-local-map-design.md` §3 (D5a) only.

## Changed files

New:

- `crates/fde-environment/src/local_map.rs`
- `crates/fde-server/src/local_api.rs`
- `crates/fde-server/tests/local_map.rs`
- `lab/replay/src/model/localMap.ts`
- `lab/replay/src/model/localMap.test.ts`

Modified:

- `crates/fde-environment/src/lib.rs` — export `local_map`.
- `crates/fde-server/src/lib.rs` — `local_api` module, `LocalMapExport`,
  `LabBackend::local_map` default (`Ok(None)` → 501), route wiring.
- `crates/fde-server/src/runtime_backend.rs` — implement `local_map`.
- `docs/g07-live-protocol.md` — new “Local maps (D5a)” section.
- `lab/replay/src/model/liveClient.ts` — `localMap(region, map)` GET.
- `lab/replay/src/components/LabTileMap.vue` — on-demand read, per-tile paint,
  ford/bridge swatch, visible not-loaded/replay note, read-only paint summary.
- `lab/replay/src/components/LabTileMap.test.ts` — three note tests.
- `lab/replay/src/components/TileInspector.vue` — local terrain, walkable,
  traversal cost and place.
- `lab/replay/src/components/MapTab.vue` — pass the local fetcher/state through.
- `lab/replay/src/components/LiveSimulation.vue` — wire `client.localMap`.
- `lab/replay/src/styles.css` — `--map-terrain-ford` in all three theme blocks.
- `lab/replay/scripts/map-inert-smoke.cjs` — added local-read/mixed-terrain steps.

Untouched, as required: `fde-core`, `fde-runtime`, root Cargo files,
`AGENTS.md`, `IMPLEMENTATION.md`, `package.json`. No dependency added; no
`CARGO_TARGET_DIR` outside the worktree.

## RED → GREEN evidence (verbatim)

### 1. `LocalMap` generator (`fde-environment`)

RED — `cargo test -p fde-environment local_map` with stubs returning
`Err(Unimplemented)`:

```
test local_map::tests::edge_tiles_blend_toward_the_recorded_neighbours ... FAILED
thread '...' panicked at crates/fde-environment/src/local_map.rs:329:61:
called `Result::unwrap()` on an `Err` value: Unimplemented
thread '...' panicked at ...:
assertion `left == right` failed
  left: Err(Unimplemented)
 right: Err(InvalidRegion)
test result: FAILED. 1 passed; 7 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

GREEN:

```
running 9 tests
test local_map::tests::a_generated_map_matches_the_quadrant_and_keeps_facilities_walkable ... ok
test local_map::tests::a_river_region_has_a_continuous_band_with_a_crossing ... ok
test local_map::tests::a_tiled_map_uses_the_documented_region_seed ... ok
test local_map::tests::an_unknown_region_is_refused ... ok
test local_map::tests::edge_tiles_blend_toward_the_recorded_neighbours ... ok
test local_map::tests::every_region_of_a_generated_world_validates ... ok
test local_map::tests::generation_is_deterministic_and_seed_sensitive ... ok
test local_map::tests::the_cost_table_is_the_accepted_one ... ok
test local_map::tests::the_legend_covers_every_accepted_terrain ... ok
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.14s
```

### 2. Server route and inertness (`fde-server/tests/local_map.rs`)

RED — the route did not exist yet:

```
---- the_local_route_answers_a_region_with_its_instance_and_epoch stdout ----
test result: FAILED. 0 passed; 7 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.99s
{"error":{"code":"NOT_FOUND","message":"Unknown API route"}}   left: 404  right: 200
{"error":{"code":"NOT_FOUND","message":"Unknown API route"}}   left: 404  right: 405
error: test failed, to rerun pass `-p fde-server --test local_map`
```

GREEN:

```
running 7 tests
test a_backend_without_local_geometry_reports_unavailable ... ok
test a_river_region_route_carries_a_crossing ... ok
test an_unknown_region_is_404_and_a_malformed_id_is_400 ... ok
test reading_a_local_map_changes_no_canonical_state_or_event ... ok
test the_local_route_answers_a_region_with_its_instance_and_epoch ... ok
test the_local_route_is_get_only ... ok
test the_same_seed_rebuilds_the_same_local_map_and_a_reset_advances_the_epoch ... ok
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.07s
```

### 3. UI model (`localMap.test.ts`)

RED — module absent:

```
Failed to resolve import "./localMap" from "src/model/localMap.test.ts".
 Test Files  1 failed (1)
      Tests  no tests
```

GREEN:

```
✓ src/model/localMap.test.ts (10 tests) 9ms
 Test Files  1 passed (1)
      Tests  10 passed (10)
```

### 4. Quadrant notices (`LabTileMap.test.ts`)

The component change and its three SSR notice assertions were written together
after the model/generator work; they were not a separate RED-first step. Final:
`✓ src/components/LabTileMap.test.ts (5 tests)`.

## Verification outputs (final build)

Baselines (before any change):

- `cargo test -p fde-environment -p fde-server`: 103 `... ok` test lines; every
  suite `test result: ok`.
- `npm test` in `lab/replay` (after `npm ci`): `Test Files 58 passed (58)` /
  `Tests 750 passed (750)`.

After changes:

- `cargo test -p fde-environment -p fde-server` → exit 0, every suite ok:
  env lib `9`, env integration `5/5/12/9`; server lib `0`; server integration
  `3/6/15/7/5/4/16/13/10/0/0`.
- `cargo clippy -p fde-environment -p fde-server --all-targets -- -D warnings`
  → exit 0, `Finished dev profile`.
- `cargo fmt --check` → exit 0, empty output.
- `npm test` → exit 0: `Test Files 59 passed (59)`, `Tests 763 passed (763)`.
- `npm run typecheck` → exit 0 (`vue-tsc --noEmit`, no diagnostics).
- `npm run build` → exit 0; Vite built `dist` (pre-existing >500 kB chunk warning
  only).

Smokes (binaries `$PWD/target/debug/fde-server`, `fde-cli`; Chromium 1223):

```
smoke:live      {"status":"PASS","map_navigation_mutations":0,"cli_hash_equal":true,...}
smoke:fde15     {"status":"PASS","scenario":"laboratory-fde15","commands_applied":13,...}
smoke:connected {"status":"PASS","journey_arrived_once":true,"history_gets":2,...}
smoke:daily-life{"status":"PASS","kind":"daily_life","tick":24,"completed":586,...}
smoke:shell     {"status":"PASS","tabs":7,"navigation_mutations":0,...}
smoke:replay    {"status":"PASS","check":"replay shell","api_requests":0,...}
smoke:map-inert ×3 (five clean runs total on the final build)
  {"status":"PASS","non_get_api_requests":0,
   "actions":[... "read and paint local terrain for region 1 (3 terrains, 0 crossings)" ...]}
```

One of three **simultaneously parallel** `map-inert` invocations aborted with no
JSON (three Chromium instances + three servers contending); it was rerun
sequentially twice and passed both times, and five clean passes exist on the
final build. No non-GET request was ever observed.

Screenshots (PNG only), region 3, 3 terrains, 4 ford tiles, no page errors:

```
/tmp/opencode/data-local-tiles-shots/local-quadrant--1440x900--light.png
/tmp/opencode/data-local-tiles-shots/local-quadrant--1440x900--dark.png
/tmp/opencode/data-local-tiles-shots/local-quadrant--390x844--light.png
/tmp/opencode/data-local-tiles-shots/local-quadrant--390x844--dark.png
```

## Tests and smoke edits

Rust tests added:

- `local_map.rs` unit tests: determinism/seed sensitivity; geometry and
  facility walkability/connectivity; river band plus crossing; edge agreement
  with neighbours; Tiled seed rule; unknown region; accepted cost table; full
  legend; every region of a generated world validates.
- `fde-server/tests/local_map.rs`: response has `instance_id`/`epoch`/region and
  full grid; read inertness (snapshot byte-identical, repeated read identical);
  404/400 codes; GET-only (405 on POST); a river region carries a crossing;
  same seed rebuilds the same grid and a reset advances the epoch; a backend
  without geometry reports 501.

Vitest tests added:

- `localMap.test.ts`: accepted grid; wrong geometry/source/schema/cost table;
  legend/terrain/tile-index faults; walkable/cost inconsistency; place bounds
  and walkability; region mismatch; tile projection (terrain, walkable, cost,
  crossing, place); page envelope success and six malformed cases.
- `LabTileMap.test.ts`: replay note, live not-loaded note, no note in world view.
  The shared `render()` helper gained an optional overrides argument; no existing
  assertion was changed or removed.

Smoke edit (`map-inert-smoke.cjs`, additive only): after opening the spawn-region
quadrant, wait for `geo.local.status === "loaded"` and
`geo.local.distinct_terrains > 1`, assert at least one
`/api/v1/lab/regions/{id}/local` request was seen and that every such request is
a GET; add one action line. `non_get_api_requests: 0` remains asserted by the
existing code.

## Design decisions

### `LocalMap` schema (`generated-local.v1`, schema 1)

```text
LocalMap { schema_version:1, region, width, height, source,
           legend:[Terrain ×6], tiles:[u8 index], walkable:[bool],
           traversal_cost:[u8], places:[{id,kind,x,y}], cost_table_version:1 }
```

- `legend` is always the stable order plain, forest, mountain, river, rural,
  urban.
- `walkable=false` implies `traversal_cost=0` (“not applicable”); a walkable
  tile costs 1–4. Water is the only impassable terrain.
- A ford/bridge is a **walkable river tile** (cost 3), not a separate terrain;
  the UI paints it with the distinct `--map-terrain-ford` token and the
  inspector labels it “(ford or bridge)”.
- `places` are exactly the facilities the world map declares in the region,
  sorted by id.

### Generator algorithm (integer math, splitmix-style hash)

- `effective_seed = world.seed`, or for a Tiled map (`seed: null`)
  `mix64(0x7469_6c65_642d_7631, region, 0)`. `TILED_SEED_SALT` and the rule are
  public and documented.
- Base terrain is the region's own terrain; a **river region's local ground is
  its bank (plain)** and the water is the explicit band. This avoids an
  all-water region and keeps the world-view agreement.
- Blend band width `clamp(size / 8, 1, 4)` (4 at 32). Nearest side wins with
  tie order left, right, top, bottom. The outer ring is exactly the neighbour's
  terrain; inner band tiles take it when
  `mix64(seed, region, tile) % blend < blend − distance`.
- A neighbour whose terrain is river contributes its bank (plain), so stray
  water never crosses a region boundary and the region's water stays one
  component.
- River band: thickness `max(height/8, 1)`; deterministic start derived from
  the hash (leaving at least two rows at top and bottom when the size allows);
  one deterministic crossing column spans the whole band as walkable river
  (cost 3).
- Facilities are marked walkable and chained by `(y, x, id)` with a
  horizontal-then-vertical corridor; a corridor over water becomes a ford.
- No `rand`, no wall time, no floating point in the grid.

### Validation

`LocalMap::validate(&world)` enforces: schema/cost-table version, region in the
world map, `width == height == quadrant_size`, legend non-empty/unique and only
known terrains, array lengths, legend indices, cost/walkability consistency,
places exactly equal to the region's facilities and on walkable tiles, all
places connected over walkable tiles, a river region's river tiles all
4-connected and at least one walkable, and every non-corner outer-ring tile
equal to its neighbour's projected terrain (the region's own river band is the
only allowed exception). The inner blend band is intentionally not validated
tile-by-tile.

### Route and backend contract

- `GET /api/v1/lab/regions/{id}/local` returns
  `{schema_version, instance_id, epoch, region, local_map}`.
- `LabBackend::local_map(region) -> Result<Option<LocalMapExport>, BackendError>`
  defaults to `Ok(None)`; `None` → `501 LOCAL_MAP_UNAVAILABLE`.
- `RuntimeBackend` returns `REGION_NOT_FOUND` (404) outside its world map, derives
  and validates the grid, and returns `epoch: runtime.epoch()`.
- Malformed ids (empty/non-digit/zero/negative/fractional/oversized) → `400
  INVALID_REGION_ID`; the route is GET-only.
- The grid is never inlined in `scenario.map`; the snapshot, state hash and
  events are byte-identical before/after a read (tested).
- No server-side cache: derivation is pure and cheap (32×32); the client caches
  per region for the mounted map, and `MapTab` remounts on a new `instance_id`.

### UI

- `LabTileMap` owns the read for its visible region, caches it, and cancels a
  stale answer by generation + region check.
- Loading/error/replay keeps the uniform region paint and renders visible text
  (`data-local-map-status`): “local terrain not loaded [yet]” or “local terrain
  not recorded in this replay”.
- `localMap.ts` strictly validates the wire shape against the recorded map
  document; another region's grid cannot paint.
- `TileInspector` shows local terrain, walkable, traversal cost and place, or an
  explicit unknown/not-loaded state.
- The canvas palette gains one swatch for ford/bridge; all colours come from
  `--map-*` tokens (theme guard passes).
- A read-only local paint summary (`status`, region, distinct terrains,
  crossings, places) is published in `data-map-geometry` so the smoke can assert
  mixed terrain without pixel reads; it changes no state.

## Data gaps

- D5b (local positions, anchors, occupancy, A*) is intentionally absent.
- Tiled local-layer import is out of scope, as the design says; Tiled uses the
  same generator with the documented region seed.
- The scripted replay shell does not currently render `LabTileMap` at all, so the
  “local terrain not recorded in this replay” state is implemented and
  SSR-tested but not reachable in today's replay UI.
- `uniform.v1` is reserved in the schema and not emitted.

## Known gaps

- Ford/bridge is inferred from “river + walkable”; there is no separate bridge
  kind or crossing asset.
- Only the outer edge ring is validated against neighbours; the inner blending
  band is presentation noise and is not asserted.
- The server regenerates the grid per request (no memoisation). It is deterministic
  and small, and the browser caches it per mount.
- One three-way parallel smoke attempt aborted without JSON (resource
  contention); five clean sequential/interleaved runs followed.

## Shared-contract change needed but not made

- Design §5 lists `LabTileMap.vue`, `TileInspector.vue` and `liveClient.ts` for
  the UI. Passing the fetcher, the fetched state and the `--map-terrain-ford`
  token required three small mechanical edits outside that list:
  `MapTab.vue`, `LiveSimulation.vue` and `styles.css`. No API/domain contract
  changed. If the coordinator wants those pass-through points centralised
  elsewhere, they are the only cross-file wiring additions.
- `fde_environment::local_map` re-exports `fde_types::LocationId` so
  `fde-server` needs no new `fde-types` dependency.

## Commit

Local Conventional Commit(s) on `Danilo/data-local-tiles`; not pushed.
