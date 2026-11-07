# Data wave 3 design note: local tiles and visible local positions (D5)

**Status:** approved (2026-11-07). The user asked for it with "yes, draft
the wave 3 design note" and decided §7 (see "User decisions" at the end). D5a starts first.


**Authority**:
- `FDE_Documentacao_v0.2/docs/02_mundo_territorios_mapas.md`:
  - §1: a 32×32 quadrant is a view and projection of the same state, not another
    universe or clock;
  - §2: `LocalMap` and `LocalTile { terrain, walkable, traversal_cost, occupancy,
    place_ref? }` are `LabEnvironment` structures, not `fde-core`;
  - §5: the quadrant uses A* over walkable tiles, and "the global cost of a trip does
    not depend on how many times the player opens the local map";
  - §7: the visible LOD never changes canonical decisions.
- `15_especificacao_exclusiva_laboratorio_mvp.md`:
  - local maps load on demand;
  - "Phaser only interpolates between confirmed states";
  - an NPC can be in `region A`, `facility market` and `local tile (6,8)` at once, all
    derived from one identity and epoch.
- `09_dashboard_mapas_debug_web.md` §5: rendering may interpolate two movement
  snapshots. With no detail data, it shows a stable simplified position.
- `08_arquitetura_rust_api_dados.md` §6: `GET /lab/regions/{id}`.
- `AGENTS.md`: the core stays free of tiles; unknown is not zero; explicit versions;
  no wall time.

## 1. What exists today

| Piece | Today |
|---|---|
| `LabWorld` (`crates/fde-environment/src/laboratory.rs`) | 24×24 `cells`, one `Terrain` per region, plus `quadrant_size: 32`. Spawns and facilities carry a region and a local `x, y`. Sources are `generated.v1` (seeded) and `tiled-json.v1` (one tile per region). |
| Transport | The whole `LabWorld` is sent in every snapshot as `scenario.map`, about 600 cells. There is no on-demand local route. |
| Canonical position | `world.movement.positions[person]` is `KnownAt(LocationId)`, `Unknown` or `InTransit { journey_id }`. A `TravelJourney` carries `path`, `from`, `to`, `started_at`, `eta`, `duration` and `remaining`. `position_history` keeps every change. |
| Quadrant render (`LabTileMap.vue`) | All 1024 tiles are painted with the region's single terrain. |
| Local people (`tileWorld.ts placedPeople`) | A person is drawn only at their **spawn** `x, y`, and only while the canonical region equals the spawn region. People who moved or are in transit vanish from the quadrant; the world view still shows them by region. |

So two things are missing: a local terrain grid, and a local position for anyone who is
not standing on their spawn tile.

## 2. Non-negotiable invariants

1. **No canonical change.** Local tiles and local positions stay out of `World`, the
   state hash, saves, the input log and the event log. All golden, hash and replay tests
   pass unchanged.
2. **Inert to observation.** Reading a local map or local positions changes nothing:
   not `state_version`, journeys, `eta` or decisions. A test steps two runtimes for N
   ticks, one with local reads on every tick and one with none, and requires
   byte-identical hashes and events (the doc 02 §5 rule). PT-10 (`smoke:map-inert`)
   keeps zero non-GET requests.
3. **Region is the authority.** A local position is drawn only inside the person's
   canonical region at that tick. It never contradicts `KnownAt` or `InTransit`, and
   it never creates a second canonical position.
4. **Deterministic and replayable.** The same map, seed, epoch, tick and world give the
   same local tiles and positions. No wall time and no RNG outside the seeded
   generator.
5. **Unknown is not zero.** These cases each render their own explicit state, never a
   guessed tile:
   - an `Unknown` canonical position;
   - a region without a local map;
   - a tick outside what can be derived;
   - an in-transit person whose journey is not recorded.
6. **No economic authority.** Local terrain never credits stocks or production. That
   stays with the region terrain and declared facilities, as today.

## 3. D5a: local tiles

Add an addon type in `fde-environment`, a schema version 1 `LocalMap`:

```text
LocalMap { schema_version: 1, region: LocationId, width, height,
           source: "generated-local.v1" | "uniform.v1",
           legend: [Terrain…], tiles: [u8 index into legend; width*height],
           walkable: bitset or [bool], traversal_cost: [u8],
           places: [{ id, kind, x, y }] }   // = facilities in this region
```

- **Derivation** (option A in §7, recommended). Use a pure function of `(map seed,
  region id, region terrain, the region's facilities)`:
  - **Tile mix:** the region's own terrain covers most tiles. The terrains of
    neighbouring regions blend in at the edges, so the quadrant borders agree with the
    world view.
  - **River:** a river region gets a continuous water band with at least one ford or
    bridge tile.
  - **Facilities:** every facility tile, and a path between them, is walkable.
  - `tiled-json.v1` maps use the same generator, since they have no local layer;
    local-layer import is out of scope.
- **Cost table** (laboratory constants, versioned with the local schema; **draft values
  for review**):

  | Terrain | walkable | traversal_cost |
  |---|---|---|
  | plain, rural, urban | yes | 1 |
  | forest | yes | 2 |
  | mountain | yes | 4 |
  | river (water) | no | n/a |
  | river ford or bridge | yes | 3 |

  These costs drive only local A*, which is presentation. Canonical route durations
  keep coming from the core route inputs.
- **Validation:**
  - geometry must equal `quadrant_size`²;
  - the legend must hold only known terrains;
  - every place must sit on a walkable tile;
  - all places in a region must be connected over walkable tiles;
  - the derived map must be the same on every call.
- **Route:** `GET /api/v1/lab/regions/{id}/local` returns `{schema_version,
  instance_id, epoch, region, local_map}`. It is read-only, loaded on demand and
  cacheable per `(instance, epoch, region)`. The errors are:
  - `404 REGION_NOT_FOUND`;
  - `501 LOCAL_MAP_UNAVAILABLE` (no laboratory map, or `map_authority:"geometry-only"`
    without local support);
  - `400` for a malformed id.

  `scenario.map` in the snapshot stays as it is; the local grids, about 590k tiles in
  total, are never inlined.
- **UI:**
  - The quadrant paints per-tile terrain from the route.
  - While it loads, or if the read fails, the quadrant keeps the current uniform paint
    with a visible "local terrain not loaded" note, never a silent fallback.
  - `TileInspector` shows terrain, walkable, traversal cost and place.
  - Replay mode, which has no server, shows the uniform paint with "local terrain not
    recorded in this replay".

## 4. D5b: visible local positions

These positions are presentation-level. They are derived on the server by the addon,
following doc 15: "the synthetic provider confirms; Phaser only interpolates".

- **Anchor rule.** This is a pure function of the person's canonical state at tick T
  and the local map:
  - **`KnownAt(R)`:**
    - if the current activity is at a declared place in R (working at that region's
      market, generator or court), the anchor is that place's tile;
    - if sleeping or sheltered, the spawn or home tile when R is the spawn region,
      otherwise a stable rest tile, hashed from the person id over R's walkable tiles;
    - if socializing, a stable gathering tile in R;
    - otherwise the last anchor rule's tile, with idle at the home or rest tile.
  - **`InTransit(journey)`:** the person is in the region that the journey path
    implies at `progress = (duration - remaining) / duration`, which is presentation
    integer math. Within that region:
    - on the departure region, the person walks toward the edge facing the next path
      region;
    - on the arrival region, from that edge toward the anchor.

    If the journey is not recorded, the person is shown as "in transit, local
    position unknown", with no marker in the quadrant.
  - **`Unknown`:** no local marker. The inspector says "position unknown".
  - **Ties:** when several people share an anchor, they are spread over the nearest free
    walkable tiles in stable person-id order. That count is the `occupancy` field.
- **Path.** Between the anchor at T−1 and the anchor at T, the addon returns the A*
  path over walkable tiles, using `traversal_cost` with ties broken by `(y, x)`. Phaser
  tweens the marker along that path during the tick interval. When paused or stepped,
  it shows the end tile. A path is never used for any decision.
- **Route:** `GET /api/v1/lab/regions/{id}/positions` returns `{tick, epoch, people:
  [{person, x, y, anchor: "place:market"|"home"|"rest"|"gathering"|"edge"|"spawn",
  path: [[x,y]…]}], unknown: [person…], in_transit_unknown: [person…]}` for the
  **current** tick.
  - An older cursor tick is answered only if derivable from `position_history` and the
    retained activity history. Otherwise it returns `retained: false` and the UI says
    "local positions not retained for tick T", reusing the round-6 notice pattern.
- **Replay mode:** a stable simplified position (doc 09 §5): spawn tile if in the spawn
  region, else none, with the existing "not recorded" note. It shows no invented
  motion.

## 5. Proposed tasks and file ownership

There are two sequential worktrees, because D5b needs D5a's `LocalMap` type and route.

- **D5a `data-local-tiles`:**
  - `crates/fde-environment/src/local_map.rs` (new), plus the `lib.rs` export line;
  - `crates/fde-server/src/local_api.rs` (new), and route wiring in `lib.rs` and
    `runtime_backend.rs`;
  - `crates/fde-server/tests/local_map.rs`;
  - `lab/replay/src/model/localMap.ts` and its test;
  - `LabTileMap.vue` (quadrant paint only), `TileInspector.vue`, `liveClient.ts`
    (one method);
  - `docs/g07-live-protocol.md` (new section);
  - `scripts/map-inert-smoke.cjs` (added steps only).
- **D5b `data-local-positions`:**
  - `crates/fde-environment/src/local_positions.rs` (anchors and A*);
  - `crates/fde-server/src/local_api.rs` (positions route);
  - `crates/fde-server/tests/local_positions.rs`, including the inertness test in §2.2;
  - `lab/replay/src/model/localPositions.ts` and its test;
  - `tileWorld.ts`: `placedPeople` reads derived positions when present, with the
    spawn fallback kept;
  - `LabTileMap.vue`: marker tweening;
  - `PersonInspector.vue` (local position line);
  - `smoke:daily-life` and `smoke:map-inert` (added steps).

Neither task touches `fde-core`, `fde-runtime` canonical code, the root Cargo files,
`AGENTS.md` or `IMPLEMENTATION.md`. The new `fde-environment` modules need no new
dependency, because A* is a small `BinaryHeap` over at most 1024 nodes.

## 6. Verification

- **Rust:** `cargo test -p fde-environment -p fde-server`, clippy `-D warnings` and fmt.
  The coordinator runs `cargo test --workspace`, and the state-hash, replay and golden
  tests must be unchanged.
- **D5a tests:**
  - generation is deterministic across calls and seeds;
  - every place is walkable and connected;
  - river regions have at least one crossing;
  - edges agree with neighbours;
  - reading the route leaves `state_version` and the hash unchanged.
- **D5b tests:**
  - an anchor is always inside the canonical region;
  - `Unknown` gives no marker;
  - in-transit progress is monotonic over ticks;
  - A* is optimal and stable on fixtures;
  - observed and unobserved runtimes are byte-identical (§2.2).
- **UI:**
  - `npm test`, typecheck and build;
  - all seven smokes;
  - `map-inert` run 3×, with non-GET requests at 0;
  - `daily-life` run 3×, asserting at least one marker moves between two stepped
    ticks along a walkable path.
- **Screenshots:** 1440×900 and 390×844, light and dark, for the quadrant with mixed
  terrain and a moving marker.

## 7. Decisions for the user

1. **Local terrain source.**
   - **A (recommended).** Deterministic generator from seed, region, region terrain,
     neighbours and facilities, as `generated-local.v1`. It works for every existing
     map and scenario at no authoring cost.
   - **B.** Uniform: each local tile equals the region terrain, and only facilities are
     marked. This is the smallest change. It looks as today, but walkable and cost
     become explicit.
   - **C.** Authored per-region local layers in the Tiled import, plus A as the
     fallback. This is the most faithful option and adds importer work.
2. **Where local positions are derived.**
   - **A (recommended).** Rust addon (`fde-environment`) behind the read-only route.
     This gives one tested deterministic implementation, matches doc 15 ("provider
     confirms, Phaser interpolates"), and keeps A* out of the browser. Replay mode
     shows only the stable simplified position.
   - **B.** A pure TypeScript projection of the snapshot. It works the same in live and
     replay, but adds a second implementation of the anchor rules beside the Rust
     environment.
3. **Movement fidelity for this wave.**
   - **A (recommended).** Activity anchors, with A* tweens between consecutive ticks,
     plus edge exit and entry for in-transit people.
   - **B.** Anchors only, with markers jumping to their new tile per tick and no
     paths.
   - **C.** A plus position history for older cursor ticks. This needs retained
     activity history, so it is larger.
4. **The traversal cost table** in §3: accept the draft values (1/2/4, with
   ford/bridge 3 and water impassable) or give your own.

## User decisions (2026-11-07)

1. **Terrain:** A, the seeded generator `generated-local.v1`.
2. **Positions:** A, the Rust addon behind the read-only route.
3. **Movement:** A, activity anchors and A* walks between consecutive ticks, with edge
   exit and entry for in-transit people.
4. **Costs:** the draft table is accepted: plain, rural and urban 1; forest 2;
   mountain 4; ford or bridge 3; river water not walkable.

## D5a result (2026-11-07)

The `data-local-tiles` work is merged into `g07-integration`.

- **Generator:** `fde-environment::local_map` provides the schema version 1
  `LocalMap` with a deterministic `generated-local.v1` generator.
  - It uses splitmix mixing per region.
  - Tiled maps use `splitmix64(0x74696c65642d7631, region, 0)`.
  - Edges blend toward the neighbouring regions' terrain.
  - River regions get a continuous band with a ford or bridge.
  - Facilities are walkable and connected by carved corridors.
  - The cost table is the accepted one.
- **Route:** read-only `GET /api/v1/lab/regions/{id}/local`.
  - Errors are `400 INVALID_REGION_ID`, `404 REGION_NOT_FOUND` and
    `501 LOCAL_MAP_UNAVAILABLE`.
  - It carries `instance_id` and `epoch`.
  - It is never inlined into the snapshot.
  - Inertness is tested: tick, `state_version`, hash, world and events are unchanged.
- **UI:**
  - The quadrant paints per-tile terrain, with a `--map-terrain-ford` swatch.
  - It shows a "local terrain not loaded" note, and "not recorded in this replay" when
    there is no server.
  - `TileInspector` shows terrain, walkable, cost and place.
  - `smoke:map-inert` asserts the GET read and the mixed paint, and keeps non-GET
    requests at 0.
- **Accepted wiring outside the §5 file list:** a `MapTab.vue` prop pass-through, the
  `LiveSimulation.vue` fetcher, and the `--map-terrain-ford` token in all three theme
  blocks of `styles.css`.
- **Coordinator fix `d5d0920` (test-first):**
  - A Tiled map may declare any `fde.quadrant_size`, and the GET allocated size² tiles.
  - The generator now refuses grids over `MAX_LOCAL_TILES = 65536`, the renderer's
    budget, before allocating, and the server answers `501 LOCAL_MAP_UNAVAILABLE`.
    - Environment RED: a 257² grid was generated.
    - Server RED: 422 `LOCAL_MAP_ERROR`.
  - An unused `Unimplemented` stub variant is removed.
- **Report:** `docs/handoffs/2026-11-07-worker-data-local-tiles.md`.
- **Verification on `g07-integration`:**
  - `cargo test --workspace` gave 1413 passed and 0 failed; clippy and fmt are clean.
  - `npm test` gave 59 files, 763 passed; typecheck and build are clean.
  - All smokes pass, with `map-inert` 3/3 and `shell` 2/2.
- **Known gaps:**
  - The replay shell has no map component yet, so the replay note is covered by SSR
    tests only.
  - Tiled local-layer import is out of scope.

## D5b result (2026-11-07)

The `data-local-positions` work is merged into `g07-integration`. Wave 3 is complete.

- **Anchors:** `fde-environment::local_positions` derives deterministic activity anchors:
  - `place:<kind>` for work and for eat or purchase food;
  - `home`, the spawn tile, or a hashed `rest` tile for rest, comfort, wellbeing,
    seek safety and no activity;
  - a hashed `gathering` tile for socialize and share information;
  - `edge` for in-transit people, from integer path progress.

  `Unknown` and an unrecorded journey give no marker. Spreading follows stable person-id
  BFS order. A* uses a `BinaryHeap` over `traversal_cost` with `(f, g, y, x)`
  tie-breaking and never routes through water.
- **Server:**
  - a 64-tick non-canonical anchor ring, sampled in the same post-commit closures as
    the metric ring (one combined sample, with no World clone), and cleared on reset
    and import;
  - read-only `GET /api/v1/lab/regions/{id}/positions?tick=T`, which returns
    `people: null` outside the ring, `400 INVALID_POSITION_QUERY`, 404 and 501;
  - an inertness test: 12 pumped plus 6 stepped ticks, with a positions read after
    every tick, are byte-identical in tick, `state_version`, hash, events and world.
- **UI:**
  - `placedPeople` reads derived positions and keeps the spawn fallback;
  - markers tween along their paths while running and show the end tile while paused;
  - the selected person's path is drawn;
  - the inspector shows the local position line, or "position unknown", "in transit,
    local position unknown", or "local positions not retained for tick T".
- **Smokes:**
  - `daily-life` asserts that a marker moves along a walkable path over GET-only reads;
  - the `map-inert` person click now targets the derived marker and asserts it exists;
  - `non_get_api_requests` stays at 0.
- **Report:** `docs/handoffs/2026-11-07-worker-data-local-positions.md`.
- **Verification on `g07-integration` (after `c5624bc`):**
  - `cargo test --workspace` gave 1435 passed and 0 failed; clippy and fmt are clean.
  - `npm test` gave 60 files, 777 passed; typecheck and build are clean.
  - All smokes pass, with `daily-life` 3/3, `map-inert` 3/3 and `shell` 2/2.
- **Gaps:**
  - There are no residence or gathering records, so home is the spawn tile and
    rest and gathering tiles are hashed.
  - Older cursor ticks beyond the 64-tick ring are not reconstructed, which was option
    C and is not chosen.
  - Occupied regions' local maps are regenerated each tick, with no cache; this is
    bounded at laboratory scale.
  - Only the selected person's path is painted.
  - The replay shell has no map component.
  - A new core `ActionKind` needs one arm in the server's wire-name mapping; unknown
    names fall back to home or rest.
