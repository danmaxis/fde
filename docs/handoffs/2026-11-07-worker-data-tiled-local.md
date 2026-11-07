# Worker report: data-tiled-local

Brief: `/tmp/opencode/fde-brief-data-tiled-local.md` (gap round §6.4).
Branch: `Danilo/data-tiled-local`, based on `fccf44b`.

## Outcome

Authored `local:<region>` Tiled layers are imported, bounded, validated against
their facilities, served as `terrain_source: "authored"` local maps, and shown
in the tile inspector. Generated maps and the existing demo keep their previous
wire form byte-for-byte. All required verification passes.

## Changed files

Assigned files:

- `crates/fde-environment/src/laboratory.rs`
- `crates/fde-environment/src/local_map.rs`
- `crates/fde-environment/tests/tiled_local.rs` (new)
- `crates/fde-server/tests/local_map.rs` (tests only)
- `scenarios/laboratory/tiled-local-demo.tmj` (new; `tiled-demo.tmj` untouched)
- `docs/g07-live-protocol.md` ("Local maps" section only)
- `lab/replay/src/model/localMap.ts`
- `lab/replay/src/model/localMap.test.ts`
- `lab/replay/src/components/TileInspector.vue`
- `lab/replay/src/components/TileInspector.test.ts` (new)
- `WORKER_REPORT.md` (new)

Unassigned files touched — **compile fallout only** (see Request to coordinator):

- `crates/fde-environment/src/local_positions.rs` — test helper `LocalMap`
  literal gained `terrain_source: TerrainSource::Generated` and the import moved
  into the `#[cfg(test)]` module.
- `crates/fde-environment/tests/local_positions.rs` — fixture `LocalMap`
  literal gained `terrain_source: TerrainSource::Generated`.
- `crates/fde-server/tests/local_positions.rs` — `LabWorld` literal gained
  `local_terrain: Default::default()`.

No root `Cargo.toml`/`Cargo.lock`, `AGENTS.md`, `IMPLEMENTATION.md` or `fde-core`
change. `.smoke-bin/` is present but uncommitted.

## Behaviour and evidence

### 1. `from_tiled_json` imports `local:<region>` layers

`crates/fde-environment/tests/tiled_local.rs`:

- `an_authored_local_layer_is_imported_and_used_verbatim`
- `authored_local_layers_reject_duplicates_wrong_sizes_unknown_gids_and_bad_regions`
- `authored_local_layers_are_bounded_before_allocation`

RED (first run, new API absent):

```
error[E0609]: no field `terrain_source` on type `LocalMap`
error[E0560]: struct `LabWorld` has no field named `local_terrain`
error[E0609]: no field `local_terrain` on type `&LabWorld`
error: could not compile `fde-environment` (test "tiled_local") due to 7 previous errors
```

GREEN:

```
running 6 tests
test generation_never_moves_a_facility_off_authored_water ... ok
test maps_without_authored_layers_keep_their_wire_form ... ok
test an_authored_local_layer_is_imported_and_used_verbatim ... ok
test a_facility_on_authored_water_or_a_disconnected_place_is_refused_at_import ... ok
test authored_local_layers_reject_duplicates_wrong_sizes_unknown_gids_and_bad_regions ... ok
test authored_local_layers_are_bounded_before_allocation ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

Typed refusals: duplicate region / wrong layer size → `InvalidGeometry`;
unknown gid → `InvalidTile`; `local:0`, `local:5`, `local:x`, `local:` →
`InvalidPlacement`; layer beyond `MAX_LOCAL_TILES` → `Unsupported`; running
total beyond `MAX_AUTHORED_LOCAL_TILES = 1_048_576` → `Capacity`. The size and
total checks run from the declared geometry before the layer terrain vector is
allocated (`try_reserve_exact` is the only allocation).

### 2. `LabWorld.local_terrain` and unchanged wire form

`crates/fde-environment/tests/tiled_local.rs::maps_without_authored_layers_keep_their_wire_form`
asserts for `generate`, `generate_fde15` and `tiled-demo.tmj`:

- `local_terrain` is empty;
- the serialized document contains no `local_terrain` member;
- the document round-trips;
- the demo's serialized bytes equal the frozen pre-change string:
  `{"schema_version":1,"source":"tiled-json.v1","seed":null,"width":2,...}`
  (facilities/spawns unchanged, no extra member).

Deserialization uses the same limits through `WorldWire` + `validate`:
`test authored_local_layers_are_bounded_before_allocation` exercises the import
path; `validate_authored_limits` enforces region range, layer length,
`MAX_LOCAL_TILES` and the `MAX_AUTHORED_LOCAL_TILES` running total on any
`LabWorld`, including one deserialized from JSON.

### 3. Authored generation and import-time facility validation

`LocalMap::generate` clones the authored layer verbatim (no blend, no invented
river band) and derives walkability/costs/gathering with the existing rules.
Facility forcing and corridor carving are skipped for authored grids.

- `an_authored_local_layer_is_imported_and_used_verbatim` — served tiles are the
  authored terrain, `terrain_source == Authored`, generated region 2 stays
  `Generated`, costs follow the accepted table.
- `generation_never_moves_a_facility_off_authored_water` — a hand-built world
  with a facility on authored river water still generates the map at `(2, 2)`
  and `validate` returns `Err(NotWalkable)`; the place is never moved or forced.
- `a_facility_on_authored_water_or_a_disconnected_place_is_refused_at_import` —
  `from_tiled_json` returns `InvalidPlacement` for both cases.

`from_tiled_json` calls `validate_authored_local`, which runs the same
`LocalMap::generate` + `LocalMap::validate` the server later runs, so import and
serving cannot disagree about walkability or connection.

`LocalMap::validate` additionally refuses a `terrain_source` that does not match
the world (`Authored` without a layer, or `Generated` with one) and, for
authored grids, checks every served tile equals the authored layer.

### 4. Wire form, parser and inspector

Server route (`crates/fde-server/tests/local_map.rs::
an_authored_local_layer_is_served_for_its_region_and_generated_elsewhere`):

```
running 13 tests
test an_authored_local_layer_is_served_for_its_region_and_generated_elsewhere ... ok
...
test result: ok. 13 passed; 0 failed
```

It imports `tiled-local-demo.tmj`, serves region 1 as `terrain_source:"authored"`
(forest at `(0,0)`, urban at `(20,20)`, impassable river at `(31,31)`, no
places, gathering `{16,16}`), and serves region 4 as `generated` equal to a
fresh `LocalMap::generate` including the market place.

TypeScript RED:

```
FAIL src/model/localMap.test.ts > local map parsing > reads the terrain source and defaults an older server to generated
AssertionError: expected undefined to be 'generated'
FAIL src/components/TileInspector.test.ts > tile inspector terrain source > labels an authored local layer as authored
...
Test Files 2 failed (2)
      Tests 4 failed | 12 passed (16)
```

TypeScript GREEN:

```
✓ src/model/localMap.test.ts (13 tests)
✓ src/components/TileInspector.test.ts (3 tests)
Test Files 2 passed (2)
     Tests 16 passed (16)
```

`parseLocalMap` treats an absent `terrain_source` as `generated` (older servers)
and refuses any other value. `TileInspector.vue` adds a "Terrain source" row:
`authored (Tiled local layer)` or `generated (seeded)`.

### 5. Demo

`scenarios/laboratory/tiled-local-demo.tmj` is `tiled-demo.tmj` plus one
`local:1` layer, 32×32, mostly plain with forest at `(0,0)`, urban at `(20,20)`
and river at `(31,31)`. `tiled-demo.tmj` is untouched (`git diff` has no entry
for it). Region 1 has no facility in the source demo; the only facility
(`market`) is in region 4, which the server test also serves as generated.

## Verification (summary lines)

Run on a worktree-local target (`$PWD/target`) because the shared
`$CARGO_TARGET_DIR` filesystem ran out of space; see the environment note below.

- `cargo test --workspace` — `exit=0`; 150 `test result: ok` suites, zero
  failures (`/tmp/opencode/fde-tiled/cargo-test-final.log`).
- `cargo clippy --workspace --all-targets -- -D warnings` —
  `Finished dev profile ... in 1.42s` with no warning.
- `cargo fmt --all --check` — clean (`FMT_OK`).
- `lab/replay`: `npm test` — `Test Files 63 passed (63)`, `Tests 803 passed (803)`.
- `lab/replay`: `npm run typecheck` — exit 0.
- `lab/replay`: `npm run build` — `✓ built in 1.36s` (only the existing
  chunk-size warning).
- `smoke:live` (generated fixture) —
  `{"status":"PASS","canvas":true,"map_navigation_mutations":0,"tick_after_step":1,"reset_population":101,"reset_identity_rotated":true,"cli_hash_equal":true,"map_source":"generated.v1","page_errors":[]}`
- `smoke:live` with `FDE_TILED_MAP=.../tiled-local-demo.tmj` —
  `{"status":"PASS","canvas":true,"map_navigation_mutations":0,"tick_after_step":1,"reset_population":101,"reset_identity_rotated":true,"cli_hash_equal":null,"map_source":"tiled-json.v1","page_errors":[]}`
- Binaries for the smokes were copied to `./.smoke-bin/` immediately after
  `cargo build -p fde-server -p fde-cli`; `.smoke-bin/` is uncommitted.

## Decisions

1. **Authored terrain is verbatim.** No neighbour blending, no edge-agreement
   requirement, no invented river band. A Tiled terrain layer carries no
   crossing marker, so authored river water is impassable and a ford/bridge is
   a non-river tile the author leaves in the band. Walkability, costs and the
   gathering rule otherwise reuse the existing functions unchanged.
2. **Import validation reuses the serving derivation.** `validate_authored_local`
   runs `LocalMap::generate` + `validate` per authored region. This adds a
   bounded startup cost (at most 1 048 576 authored tiles) and guarantees an
   import and a later GET cannot disagree.
3. **Error mapping.** Duplicate region / wrong size → `InvalidGeometry`; unknown
   gid → `InvalidTile`; bad or out-of-range region → `InvalidPlacement`;
   per-layer budget → `Unsupported`; total budget → `Capacity`. Deserialization
   and `validate` use the same mapping, so a forged saved map is refused.
4. **`source` is unchanged.** The wire keeps `source: "generated-local.v1"` and
   gains an orthogonal `terrain_source`; this avoids changing the reserved
   `uniform.v1` meaning. `LocalMap.terrain_source` is `#[serde(default)]` so old
   documents still deserialize, and the TS parser does the same for old servers.
5. **Limits live in `local_map`.** `MAX_AUTHORED_LOCAL_TILES` sits next to
   `MAX_LOCAL_TILES`; `laboratory` imports both. The module cycle is
   compile-time only and introduces no runtime dependency.

## Known gaps / notes

- **Out-of-list literal edits.** Adding a public field to `LabWorld` and
  `LocalMap` breaks struct literals in three test fixtures outside the assigned
  list (listed above). The edits are one added field each and are required to
  compile. Request to coordinator: review and accept these three mechanical
  edits, or fold them into the shared contract.
- **Environment: full shared target disk.** `$CARGO_TARGET_DIR`
  (`/home/ai-debian/projects/fde/target/gap2-workers`) is on a 147 GB filesystem
  that reached 100% (0 bytes) during this task; a retry after external cleanup
  grew `gap2-workers` to 44 GB and filled it again (`rustc-LLVM ERROR: IO
  failure on output stream: No space left on device`, exit 101). All reported
  verification therefore ran with `CARGO_TARGET_DIR=$PWD/target`, a worktree
  directory on `/` (54 GB free) that is git-ignored. This deviates from the
  brief's "never change it", which was impossible to honour; no other worker's
  artifacts were deleted.
- `LocalMap::generate` itself does not reject an unwalkable/disconnected authored
  place; `LocalMap::validate` (and therefore the server route and import) does.
  This mirrors the existing contract that `validate` is the gate, but a direct
  caller that skips `validate` can still obtain such a grid. Making `generate`
  return `NotWalkable`/`Disconnected` for authored grids would be a small
  follow-up if required.
- The authored plan is not covered by a dedicated browser smoke; the SSR
  inspector tests plus the two live smokes (one with the authored demo) cover
  the wire and rendering paths.
