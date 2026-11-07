# Worker report — UX round 5, part A (`ux-map-keyboard`)

Worktree `ux-map-keyboard`, branch `Danilo/ux-map-keyboard`, base `f6de8f8`.
Scope: map pan, keyboard focus on the map, and the PT-10 smoke extension from
`docs/plans/2026-11-06-live-ui-ux-round5.md` §A. Part B (`ux-cursor-replay`) was
not touched.

## Per-item status

| Plan item | Status | Commit | Evidence |
| --- | --- | --- | --- |
| A1. Drag pan, arrow-key pan, `Recentre`, drag-versus-click threshold, presentation only | Done | `a3e8b33` | `mapKeyboard.test.ts` (camera clamp, pan, reveal, threshold); `smoke:map-inert` drag/arrow/recentre steps, hash and bounds assertions |
| A2. Focusable map with visible ring; arrow-mode toggle and Shift; tile cursor; Enter/Space; `n`/`p`; `aria-live` facts; Escape order; camera follows | Done | `a3e8b33` | `mapKeyboard.test.ts` (keys, focus movement, marker order, announcements, focus point); `LabTileMap.test.ts`; `smoke:map-inert` keyboard steps; 8 focus screenshots |
| A3. Pure functions tested first | Done | `a3e8b33` | new `src/model/mapKeyboard.ts`; 19 model tests RED→GREEN |
| A4. PT-10 gains drag pan, arrow pan, tile focus + Enter, `n`/`p` + Enter; still zero non-GET and unchanged tick/version/hash | Done | `310a5c2` | `smoke:map-inert` 3/3 PASS after the final build |
| Screenshots at 1440×900 and 390×844, light and dark: tile focus cursor and focused marker | Done | `c83f2fa` | `/tmp/opencode/ux5-ux-map-keyboard-shots/` (40 PNGs + `map--metrics.json`) |

Files changed (all inside the owned list):

- `lab/replay/src/model/mapKeyboard.ts` (new)
- `lab/replay/src/model/mapKeyboard.test.ts` (new)
- `lab/replay/src/components/LabTileMap.vue`
- `lab/replay/src/components/LabTileMap.test.ts` (new)
- `lab/replay/scripts/map-inert-smoke.cjs`
- `lab/replay/scripts/map-shots.cjs`

`MapTab.vue`, `TileInspector.vue`, `mapSelection.ts`, `tileWorld.ts` and
`live-map-smoke.cjs` needed no change; they already pass the selection intent and
render the recorded facts. No crate, docs, root Cargo, `package.json`, `styles.css`,
`AGENTS.md` or `IMPLEMENTATION.md` change.

## RED → GREEN, verbatim

### Baseline, before the first change

```
 Test Files  42 passed (42)
      Tests  595 passed (595)
```

### Model RED 1 (new test, no module yet)

```
 ❯ src/model/mapKeyboard.test.ts (0 test)
⎯⎯⎯⎯⎯⎯⎯ Failed Suites 1 ⎯⎯⎯⎯⎯⎯⎯
 FAIL  src/model/mapKeyboard.test.ts [ src/model/mapKeyboard.test.ts ]
Error: Cannot find module './mapKeyboard' imported from
/home/ai-debian/orca/workspaces/fde/ux-map-keyboard/lab/replay/src/model/mapKeyboard.test.ts
 Test Files  1 failed (1)
      Tests  no tests
```

### Model RED 2 (implementation present, three expectations wrong)

```
 Test Files  1 failed (1)
      Tests  3 failed | 16 passed (19)
 FAIL  ... > tile focus movement > moves region cells in the world view without wrapping across rows
AssertionError: expected { region: 4, x: null, y: null } to deeply equal { region: 3, x: null, y: null }
 FAIL  ... > camera follows the focus cursor > points at the focused tile, then at the focused person placement or region
AssertionError: expected { x: 8, y: 8 } to deeply equal { x: 32, y: 32 }
 FAIL  ... > aria-live announcements > announces a focused person from the inspector fact rows, unknown included
Expected: "... Legal status: {"detained":{"since":3}} ..."
Received: "... Legal status: not recorded ..."
```

Those three were authoring errors in the new test, fixed before GREEN and listed
under “Test and smoke edits” below. No assertion was weakened.

### Model GREEN

```
 ✓ src/model/mapKeyboard.test.ts (19 tests) 11ms
 Test Files  1 passed (1)
      Tests  19 passed (19)
```

### Component markup RED

```
 FAIL  src/components/LabTileMap.test.ts > ... > makes the canvas region focusable ...
Expected: "tabindex=\"0\""
Received: "<div class=\"lab-map-canvas\" role=\"img\" aria-label=\"world tile map, region 1\" ...>"
 FAIL  src/components/LabTileMap.test.ts > ... > has a live region, a visible arrow mode and a recentre control
Expected: "aria-live=\"polite\""
Received: "<section aria-labelledby=\"tile-map-title\" ...>"
 Test Files  1 failed (1)
      Tests  2 failed (2)
```

### Component markup GREEN

```
 ✓ src/components/LabTileMap.test.ts (2 tests) 9ms
 ✓ src/model/mapKeyboard.test.ts (19 tests) 11ms
 Test Files  2 passed (2)
      Tests  21 passed (21)
```

### Final suite

```
 Test Files  44 passed (44)
      Tests  616 passed (616)
```

## Verification

### `npm test`, `npm run typecheck`, `npm run build`

`npm test`: 44 files, **616 passed** (595 baseline + 21 new).

`npm run typecheck` (`vue-tsc --noEmit`): exit 0, no output.

`npm run build`:

```
dist/index.html                     0.46 kB │ gzip:   0.30 kB
dist/assets/index-Brerir8e.css     81.85 kB │ gzip:  12.57 kB
dist/assets/index-C6FqXC0Y.js     404.76 kB │ gzip: 122.63 kB
dist/assets/phaser-G4bsW4Z7.js  1,194.43 kB │ gzip: 318.49 kB
✓ built in 1.45s
```

The only build message is Vite's pre-existing chunk-size advisory.

### Smokes

Environment used for every run:

```
FDE_SERVER=/home/ai-debian/projects/fde/target/debug/fde-server
FDE_CLI=/home/ai-debian/projects/fde/target/debug/fde-cli
FDE_CHROMIUM_EXECUTABLE=$(ls ~/.cache/ms-playwright/chromium_headless_shell-1223/*/chrome-headless-shell)
```

`npm run smoke:live`:

```json
{"status":"PASS","canvas":true,"map_navigation_mutations":0,"tick_after_step":1,"reset_population":101,"reset_identity_rotated":true,"cli_hash_equal":true,"map_source":"generated.v1","page_errors":[]}
```

`npm run smoke:fde15`:

```json
{"status":"PASS","scenario":"laboratory-fde15","commands_applied":13,"final_tick":14,"commander_restored":true,"deputy_service_ended":true,"resupply_ledger_rows_visible":2,"page_errors":[]}
```

`npm run smoke:connected`:

```json
{"status":"PASS","scenario":"laboratory-fde15","map":{"width":24,"height":24,"facilities":3},"journey_arrived_once":true,"created_contract":2,"dispatched_contract":1,"delayed_delivery_tick":5,"conserved_power":3000,"conserved_wage":8000,"rejected_commands":1,"autonomous_decisions":62,"post_resupply_production":true,"final_tick":16,"map_navigation_mutations":0,"page_errors":[]}
```

`npm run smoke:daily-life`:

```json
{"status":"PASS","kind":"daily_life","tick":24,"population":30,"completed":586,"by_kind":{"seek_safety":77,"wellbeing":53,"eat":60,"comfort":81,"rest":90,"socialize":83,"work":127,"purchase_food":15},"activity_pagination":true,"cli_hash_equal":true,"navigation_mutations":0,"page_errors":[]}
```

`npm run smoke:shell`:

```json
{"status":"PASS","tabs":7,"deep_link":true,"ignored_in_field":true,"space_toggle":true,"period_step":true,"modified_key_ignored":true,"cursor_filter":true,"navigation_mutations":0,"page_errors":[]}
```

`npm run smoke:replay`:

```json
{"status":"PASS","check":"replay shell","tabs":["Overview","Accounts","Inspector","Scheduled work","Evidence"],"hash_round_trip":true,"shortcuts":["1","2","3","4","5"],"frames_moved":[7,8,13],"non_get_requests":0,"replay_requests":6,"api_requests":0,"horizontal_overflow_390":false,"console_errors":[],"page_errors":[],"screenshots":20,"out":"/tmp/opencode/ux4-ux-replay-shell-shots"}
```

`npm run smoke:map-inert`, three runs after the final build:

Run 1:

```json
{"status":"PASS","check":"PT-10 UI inertness","invariant":"map, zoom, filters and views produce no institutional command","paused_throughout":true,"before":{"tick":12,"state_version":1,"state_hash":"df37452f2bcd1d4f90e2b04756c66a9bb5bb9b6eb97a0580cdd6e279b605b070"},"after":{"tick":12,"state_version":1,"state_hash":"df37452f2bcd1d4f90e2b04756c66a9bb5bb9b6eb97a0580cdd6e279b605b070"},"hash":"#tab=map&tile=1.10.10","api_requests":[{"method":"GET","path":"/api/v1/simulation/state"},{"method":"GET","path":"/api/v1/stream"},{"method":"GET","path":"/api/v1/simulation/state"},{"method":"GET","path":"/api/v1/simulation/state"},{"method":"GET","path":"/api/v1/simulation/state"}],"non_get_api_requests":0,"pan_supported":true,"keyboard_map_focus":true,"actions":["load the live shell","open the Map tab","switch to world view","switch to the quadrant view","change the map region to 2","change the map region to 1","wheel zoom in over the canvas","wheel zoom out over the canvas","drag the canvas to pan the camera","pan with ArrowRight while the map has focus","recentre the camera","focus a tile with the arrow keys and press Enter (#tab=map&tile=1.17.17)","press n to focus person 1 and Enter to select","press p to focus person 8 and Enter to select","press Escape twice: focus cursor first, then the selection","click person 1 (Person 1) on the map","press Escape to close the person inspector","click tile 1.10.10 on the map","change the person to 2 through the inspector selector and focus region 1","clear the person through the inspector selector","sort the People table by satiety","apply and clear the event timeline tick filters (timeline rows: 256)","open the why view for the first recorded event","move the tick cursor with [ and ] and click Select tick","switch through all 7 tabs","reload a deep link to tile 1.10.10"],"page_errors":[]}
```

Run 2:

```json
{"status":"PASS","check":"PT-10 UI inertness","invariant":"map, zoom, filters and views produce no institutional command","paused_throughout":true,"before":{"tick":12,"state_version":1,"state_hash":"df37452f2bcd1d4f90e2b04756c66a9bb5bb9b6eb97a0580cdd6e279b605b070"},"after":{"tick":12,"state_version":1,"state_hash":"df37452f2bcd1d4f90e2b04756c66a9bb5bb9b6eb97a0580cdd6e279b605b070"},"hash":"#tab=map&tile=1.10.10","api_requests":[{"method":"GET","path":"/api/v1/simulation/state"},{"method":"GET","path":"/api/v1/stream"},{"method":"GET","path":"/api/v1/simulation/state"},{"method":"GET","path":"/api/v1/simulation/state"},{"method":"GET","path":"/api/v1/simulation/state"}],"non_get_api_requests":0,"pan_supported":true,"keyboard_map_focus":true,"actions":["load the live shell","open the Map tab","switch to world view","switch to the quadrant view","change the map region to 2","change the map region to 1","wheel zoom in over the canvas","wheel zoom out over the canvas","drag the canvas to pan the camera","pan with ArrowRight while the map has focus","recentre the camera","focus a tile with the arrow keys and press Enter (#tab=map&tile=1.17.17)","press n to focus person 1 and Enter to select","press p to focus person 8 and Enter to select","press Escape twice: focus cursor first, then the selection","click person 1 (Person 1) on the map","press Escape to close the person inspector","click tile 1.10.10 on the map","change the person to 2 through the inspector selector and focus region 1","clear the person through the inspector selector","sort the People table by satiety","apply and clear the event timeline tick filters (timeline rows: 256)","open the why view for the first recorded event","move the tick cursor with [ and ] and click Select tick","switch through all 7 tabs","reload a deep link to tile 1.10.10"],"page_errors":[]}
```

Run 3:

```json
{"status":"PASS","check":"PT-10 UI inertness","invariant":"map, zoom, filters and views produce no institutional command","paused_throughout":true,"before":{"tick":12,"state_version":1,"state_hash":"df37452f2bcd1d4f90e2b04756c66a9bb5bb9b6eb97a0580cdd6e279b605b070"},"after":{"tick":12,"state_version":1,"state_hash":"df37452f2bcd1d4f90e2b04756c66a9bb5bb9b6eb97a0580cdd6e279b605b070"},"hash":"#tab=map&tile=1.10.10","api_requests":[{"method":"GET","path":"/api/v1/simulation/state"},{"method":"GET","path":"/api/v1/stream"},{"method":"GET","path":"/api/v1/simulation/state"},{"method":"GET","path":"/api/v1/simulation/state"},{"method":"GET","path":"/api/v1/simulation/state"}],"non_get_api_requests":0,"pan_supported":true,"keyboard_map_focus":true,"actions":["load the live shell","open the Map tab","switch to world view","switch to the quadrant view","change the map region to 2","change the map region to 1","wheel zoom in over the canvas","wheel zoom out over the canvas","drag the canvas to pan the camera","pan with ArrowRight while the map has focus","recentre the camera","focus a tile with the arrow keys and press Enter (#tab=map&tile=1.17.17)","press n to focus person 1 and Enter to select","press p to focus person 8 and Enter to select","press Escape twice: focus cursor first, then the selection","click person 1 (Person 1) on the map","press Escape to close the person inspector","click tile 1.10.10 on the map","change the person to 2 through the inspector selector and focus region 1","clear the person through the inspector selector","sort the People table by satiety","apply and clear the event timeline tick filters (timeline rows: 256)","open the why view for the first recorded event","move the tick cursor with [ and ] and click Select tick","switch through all 7 tabs","reload a deep link to tile 1.10.10"],"page_errors":[]}
```

Result: **3/3 PASS**. Every run kept tick 12, `state_version` 1 and hash
`df3745…b070`, with zero non-GET `/api/` requests and no page errors.

### Screenshots

Output directory: `/tmp/opencode/ux5-ux-map-keyboard-shots/` (PNG only, plus
`map--metrics.json`). For each of `1440x900` and `390x844`, and each of
`light` and `dark`, the script captured fold and full-page shots in five states:

- `before--no-selection`
- `after--person-selected`
- `after--tile-selected`
- `focus--tile-cursor` — amber tile outline, focus status visible, canvas focus ring
- `focus--person-marker` — amber marker ring, focus status visible

Examples:

```
map--1440x900--dark--focus--tile-cursor--fold.png
map--1440x900--dark--focus--person-marker--fold.png
map--390x844--light--focus--tile-cursor--fold.png
map--390x844--light--focus--person-marker--fold.png
```

`map--metrics.json` records `horizontalOverflow: false` for all 20 states, the
hash, the live-region text and the active element (`lab-map-canvas` in both
focus states).

## Test and smoke edits

No pre-existing assertion was removed or weakened. `theme.test.ts`,
`responsive.test.ts` and every other existing test pass unchanged.

New tests:

- `src/model/mapKeyboard.test.ts` — 19 tests: camera clamp/pan/reveal, drag
  threshold, key resolution, tile focus movement, marker order and stepping,
  focus point, tile/person announcements including unknown positions.
- `src/components/LabTileMap.test.ts` — 2 SSR markup tests: focusable canvas with
  `aria-describedby`/`aria-keyshortcuts`, live region, arrow-mode toggle,
  `Recentre`.

Authoring corrections to the new tests before GREEN (not weakening any
pre-existing assertion):

1. World-row clamp expectation used region 3 with a width-4 map; region 4 is the
   last column, so the correct expectation is `region 4` for both the clamp and
   the downward move (`region 8`).
2. The “regional person without a local placement” case used person 9, who does
   have a spawn in region 1. The fixture now moves that person to region 3, which
   has no spawn.
3. The person announcement expectation for a structured `legal_status` was
   changed to `Legal status: not recorded`, because `PersonInspector` reads
   `legal_status` only as a string. The announcement mirrors the inspector
   exactly; see “Data gaps”.

`scripts/map-inert-smoke.cjs` (gained steps only):

- Replaced the “pan is not implemented” comment with the round-5 pan steps.
- Added five wheel-zoom-in notches so both camera axes are larger than the
  viewport, then a real 90×60 px drag and an `ArrowRight` pan.
- Added assertions: drag and arrow pan leave the URL hash unchanged; a drag
  opens no selection; both pans keep `worldView` inside the map bounds; the map
  region owns keyboard focus; `Recentre` restores the fitted zoom; the arrow mode
  is a visible pressed toggle; the tile announcement starts with
  `Tile focus: region …`; `Enter` selects that tile and opens the tile
  inspector; `n`/`p` announce and select person markers; the first `Escape`
  clears the focus cursor while keeping the selection, and the second clears the
  selection.
- `pan_supported` changed from `false` to `true`; `keyboard_map_focus: true`
  added to the JSON result.
- All pre-existing actions and assertions are still present and still pass.

`scripts/map-shots.cjs` (capture script, not a test):

- Output moved to `/tmp/opencode/ux5-ux-map-keyboard-shots/`.
- Added the light/dark loop (`colorScheme`), scheme in every filename and record,
  and the two focus states (keyboard tile cursor, focused marker).
- Added `focusCanvasByKeyboard` (focus `Recentre`, then `Tab`) so the screenshots
  show a real `:focus-visible` ring, and recorded the live-region text and active
  element in the metrics.
- Existing before/person/tile captures are unchanged in intent.

## Design decisions

- **Pure camera in visible-world units.** `clampCameraScroll`, `panCamera`,
  `centerCameraOn` and `revealPoint` speak in visible-world coordinates. Phaser's
  `scrollX` is *not* the visible left edge once zoomed: `worldView.x = scrollX +
  (width − width/zoom)/2`. `LabTileMap` converts at the boundary. This was found
  during smoke work: the first implementation clamped the raw Phaser scroll and
  let the view cross the map edge at zoom > 1. The smoke now asserts
  `worldView` stays inside the map bounds.
- **A view larger than the world is centred.** Clamping returns
  `(world − view)/2` instead of pinning to zero, so a fitted quadrant is centred
  and panning is honestly unavailable until the user zooms in.
- **Drag threshold 4 px.** A press that moves ≤ 4 px stays a click; anything more
  is a pan. Selection moved from `pointerdown` to `pointerup` so a drag never
  selects, without changing what a click means.
- **Arrow modes.** The visible `Arrow keys: pan` / `Arrow keys: move tile cursor`
  toggle stores `aria-pressed`; `Shift+Arrow` always moves the focus cursor
  regardless of the toggle. Arrows pan the camera in the default mode.
- **Focus cursor is not the selection.** The amber outline is a separate,
  presentation-only cursor. On the world view, `Enter` opens the focused region’s
  quadrant exactly as a click does; in a quadrant it emits the same
  `select-tile` intent as a click. `Enter` on a marker emits `select-person`.
- **Escape order.** With a focus cursor, the first `Escape` stops propagation and
  clears only the cursor; with no cursor, the event is left to the shell, so the
  existing “Escape clears the selection” behaviour is unchanged.
- **Announcements are projections, not prose.** Tile text comes from
  `readTileInspector`; person text comes from `readPersonInspector`’s fact rows
  (`Life`, `Health`, `Legal status`, `Employment`, `Regional position`) plus the
  inspector’s membership. “not recorded” / “unknown” are preserved. The same
  text is rendered visibly and in `aria-live="polite"`.
- **Camera follow is a minimal reveal** (with a two-tile margin), not a recentre
  on every key. `Recentre` is the explicit full reset of zoom and scroll.
- **Roles and names kept.** The canvas stays `role="img"` with its existing
  accessible name (extended with the keyboard description), gains `tabindex="0"`,
  `aria-describedby` and `aria-keyshortcuts`. No existing role or name used by a
  smoke was changed.
- **Tokens only.** The focus outline uses the existing `--amber-300`,
  `--teal-400` and `--focus-ring` tokens. `styles.css` was not edited and no raw
  colour was added, so `theme.test.ts` still passes.
- **PT-10 stays paused.** The smoke performs its setup step before recording and
  keeps the simulation paused; every new interaction is presentation-only.

## Data gaps

- **Structured `legal_status` in the person inspector.** The inspector reads
  `legal_status` as a string only, so a person recorded as
  `{ detained: { since } }` is announced as `Legal status: not recorded`, while
  the map marker correctly draws the detained ring/label. The announcement is
  deliberately consistent with the inspector; fixing the inspector is outside
  this worktree’s owned files.
- **Regional-only positions.** A person with `movement.positions[id].known_at`
  but no `map.spawns` placement has no local tile. The map outlines the region
  and the announcement says “Regional position: region N”; no local coordinate is
  invented.
- **Missing movement registry.** `readTileInspector` reports
  `positionsRecorded: false`; the announcement says presence is unknown, never
  zero. The smoke confirms this in unit tests, not against a live snapshot that
  lacks positions.
- **No per-tile terrain.** The map document still records terrain per region
  only; the tile inspector and announcement keep local terrain unknown.
- **No per-region facility layer beyond the map document.** Facility facts come
  from `map.facilities`; a runtime facility absent from the map document is not
  shown.

## Known gaps

- Arrow-key focus movement stays inside the current view. The world view opens a
  region with `Enter`; there is no keyboard transition from one quadrant directly
  to a neighbouring region (use the region control).
- At fit zoom the whole world is visible, so pan does nothing until the user
  zooms in (wheel). This is honest clamping, not a hidden feature.
- Camera follow uses the minimal reveal; it does not centre each focused item.
- With a single marker in view, `p` stays on that marker (wrap-around of one).
- `role="img"` was retained for compatibility. A screen reader still announces
  the canvas as an image; the focusability, `aria-keyshortcuts`, hint and live
  region carry the keyboard interaction. Changing the role would have changed the
  existing accessible name/role contract.
- No pan buttons or pinch handling for touch beyond drag panning
  (`touch-action: none` is set on the canvas region).
- The screenshots are at tick 0 with the default paused laboratory; they show the
  focus cursor and marker focus, not a running simulation.

## Shared/token changes needed but not made

None. `--amber-300`, `--teal-400` and `--focus-ring` already exist in both
themes; no `styles.css` change, no shared component change and no new token were
required.
