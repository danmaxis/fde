# Laboratory tiles and Tiled authoring

> Note (2026-12-17): some statements below are older than the code. The recorded
> replay now has a Map tab too. The server also derives local positions and
> presentation paths; see "Local maps" and "Local positions" in
> [the live protocol](g07-live-protocol.md).

The optional laboratory addon lives in `fde-environment::laboratory`. It
generates a deterministic 24x24 world with 32x32 quadrants, or converts a
finite orthogonal Tiled JSON map into validated `LabWorld` data. Neither the
map nor the parser is a dependency of `fde-core`.

The live Vue inspector mounts a Phaser 3.90 canvas from the server's optional
map metadata. Phaser is loaded asynchronously; scripted replay does not load
the engine. World/quadrant navigation, selection and zoom are read-only.
The palette and facility symbols are generated locally, with no external
assets, CDN or inferred terrain from colors.

The default live server builds a spatial laboratory: the host translates
declared spawns into validated initial logical positions before binding actors.
The headless CLI retains its original fixture; `run --spatial` selects the same
generated spatial scenario explicitly. Saved scenarios and replay retain those
positions without depending on the map parser. Attaching geometry to an already
constructed headless backend does not relocate anyone. The renderer displays a person
that exists in the authoritative World and whose current known region matches
the declared initial placement. The world overview follows confirmed regional
positions even after a move or without a declared spawn. Travel, missing and
mismatched local coordinates are not guessed. Runtime route/start/relocation
inputs are audited and replayable; preexisting logical journeys progress once
per tick independently of actor automation and UI. Blocked routes pause and
reopening resumes without counting a progress tick immediately. Completing
the domain-backed autonomous scenario and local tile movement remains G07 work.

Run the authored fixture with `cargo run -p fde-server -- --population 1
--tiled-map scenarios/laboratory/tiled-demo.tmj`. Imported geometry survives
seed resets; shrinking past an authored person ID is rejected atomically.
Local tile coordinates currently describe initial placement, not simulated
locomotion. The viewer's explicit tile allocation budget is independent of
the configurable engine population.

## Tiled subset

Export JSON from Tiled. The importer uses the documented
[JSON map format](https://doc.mapeditor.org/en/stable/reference/json-map-format/)
plus these explicit custom properties:

| Element | Required data |
|---|---|
| Map | `orientation: orthogonal`, `infinite: false`, positive width/height/tilewidth/tileheight; integer `fde.quadrant_size` property |
| Embedded tileset tile | `fde.terrain`: `plain`, `forest`, `mountain`, `river`, `rural` or `urban` |
| Terrain layer | Name `terrain`, raw integer GID array, exact map dimensions |
| Spawn object | Type/class `spawn`; integer `fde.person_id`, `fde.local_x`, `fde.local_y` |
| Facility object | Type/class `facility`; unique nonempty name; string `fde.kind`; integer `fde.local_x`, `fde.local_y` |

Object x/y are grid-aligned world-map pixel coordinates; local x/y address the
quadrant. Place IDs are row-major and start at one. Person IDs are explicit
domain identities, independent of Tiled object IDs. Duplicate domain IDs,
missing terrain definitions and out-of-bounds placements fail validation.

Infinite/chunked maps, grouped or offset layers, external tileset files,
compressed/base64 terrain and flipped GIDs are unsupported and rejected. This
converter produces semantic geometry, not a lossless copy of Tiled artwork or
an importer for arbitrary external images. Facilities have unknown capacity;
rivers/forests expose potential with unknown quantity, and no stocks or native
production are credited.

Convert the included small fixture through the host-side stdin example:

```sh
cargo run -p fde-environment --example convert_tiled < scenarios/laboratory/tiled-demo.tmj
```

The default input budget is 16 MiB; `--max-input-bytes N` makes that host limit
explicit. Conversion writes canonical map JSON to stdout. It does not mutate
a running scenario. Runtime/host integration must validate identities and
import spatial facts as audited inputs before they affect simulation.

## Verification

```sh
cargo test -p fde-environment --test laboratory --example convert_tiled
cd lab/replay
npm test
npm run build
```

The real browser smoke test starts its own ephemeral loopback listener and
always closes that process. Build `fde-server` first, install a compatible
Chromium with `npx playwright-core install chromium`, then run `npm run
smoke:live` in `lab/replay`. Set `FDE_CHROMIUM_EXECUTABLE` to reuse an existing
browser, `FDE_SERVER` for another server build and `FDE_SCREENSHOT` for a local
screenshot. It checks canvas creation, inert map navigation, an actual tick,
population reset, identity rotation and absence of page errors.

`npm run smoke:fde15` drives the FDE-15 story through the Host controls in
Chromium against a real `fde-server --laboratory-kind fde15` on an ephemeral
loopback port: reset through the kind selector, scarcity, custody order and
execution, the case, an innocent finding, release and resupply, each queued as
an audited request and stepped. It builds the current UI sources into a
temporary directory (or uses `FDE_STATIC_ROOT`), asserts the outcome from the
rendered Institutions and Economy panels (commander detained and "suspended,
still titular", the deputy covering, no guilt from custody, then restoration,
the deputy's ended service and the resupply ledger entries) and always stops the
server. A control is re-clicked only while no request has been issued.
