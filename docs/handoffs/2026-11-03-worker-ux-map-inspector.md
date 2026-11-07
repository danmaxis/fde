# WORKER_REPORT — live simulation UI, UX round 2 (map inspector and PT-10)

Worktree `ux-map-inspector`, branch `Danilo/ux-map-inspector`, base `6a63344`.
Worker: opencode `synthetic/hf:deepseek-ai/DeepSeek-V4.1-Flash`.
Plan: `docs/plans/2026-11-03-live-ui-ux-round2.md` (approved). Doc 09 §4–§6, §10,
§11; doc 17 PT-10.

Not pushed. `WORKER_REPORT.md` is untracked. Only `lab/replay/**` changed; `crates/`,
`docs/`, the root Cargo files, `AGENTS.md` and `IMPLEMENTATION.md` are untouched.

---

## 1. Per-item status

| # | Item | Status | Commits | Tests / evidence |
|---|------|--------|---------|------------------|
| A1 | Map → inspector: person marker sets the shared selection | done | `54ea9d2` | `mapSelection` selection/intent tests (19); PT-10 click on person marker |
| A2 | Tile inspection: region, world cell, terrain, facilities, people | done | `54ea9d2` | `mapSelection` tile-fact tests; PT-10 tile click and inspector text |
| A3 | Visible selection: ring/outline, never colour alone; world click still opens a quadrant | done | `54ea9d2` | screenshots; PT-10 world↔quadrant actions |
| A4 | Inspector → map: selected person focuses the recorded region, unknown stays put | done | `54ea9d2` | `focusRegionForPerson` tests; PT-10 selector focus assertion; person inspector `Regional position` row |
| A5 | Layout/access: full-width canvas, non-pointer controls, Escape, hash, presentation only | done | `54ea9d2` | `liveView` hash tests; PT-10 Escape + deep-link reload; 390 px no overflow |
| B | PT-10 UI inertness smoke | done | `ca6d449` | real browser, real server, paused throughout; 0 non-GET `/api/` requests; identical tick/version/hash |

The unit suite went from **485 to 507** (22 added, none removed or weakened).
`package.json` gained one script entry (`smoke:map-inert`) and no dependency;
`package-lock.json` is untouched.

One pre-existing defect was found by the PT-10 smoke and fixed (commit `e4634d7`):
the Events tick-range filter threw `TypeError: …trim is not a function` because
`v-model` on `<input type="number">` stores a number. Without the fix, the filter
never applied and `Clear filters` stayed disabled. Details in §2.5 and §4.

---

## 2. RED → GREEN evidence (verbatim)

### 2.1 Selection/tile model absent → 19 pass

```
 ❯ src/model/mapSelection.test.ts (0 test)

 FAIL  src/model/mapSelection.test.ts [ src/model/mapSelection.test.ts ]
Error: Cannot find module './mapSelection' imported from /home/ai-debian/orca/workspaces/fde/ux-map-inspector/lab/replay/src/model/mapSelection.test.ts
 ❯ src/model/mapSelection.test.ts:4:1

 Test Files  1 failed (1)
      Tests  no tests
```

After the first implementation (18 tests) and the later `tileVisibleInView` test:

```
 ✓ src/model/mapSelection.test.ts (19 tests)
 Test Files  1 passed (1)
      Tests  19 passed (19)
```

### 2.2 Tile in the hash — 3 failures → 14 pass

```
 FAIL  src/model/liveView.test.ts > view hash routing > keeps a single selection: a person wins over a stale tile in the same hash
AssertionError: expected undefined to be null

- Expected:
null

+ Received:
undefined

 ❯ src/model/liveView.test.ts:61:25
 Test Files  2 failed (2)
      Tests  3 failed | 11 passed (14)
```

After extending `parseViewHash`/`viewHash`:

```
 ✓ src/model/liveView.test.ts (14 tests) 12ms
 ✓ src/model/mapSelection.test.ts (18 tests) 18ms
 Test Files  2 passed (2)
      Tests  32 passed (32)
```

(The nineteenth `mapSelection` test, `tileVisibleInView`, was added later; see §2.4.)

### 2.3 Regional position row missing → 12 pass

```
AssertionError: expected undefined to deeply equal …
+ Received:
undefined

 ❯ src/model/personInspector.test.ts:132:59
 Test Files  1 failed (1)
      Tests  1 failed | 11 passed (12)
```

After adding `Regional position` (the same `movement.positions[id].known_at` the map
focuses from):

```
 ✓ src/model/personInspector.test.ts (12 tests) 9ms
      Tests  12 passed (12)
```

### 2.4 Selected tile drawn in the wrong region → 19 pass

The first paint path would draw a tile selected in region 2 onto quadrant 1 at the
same local coordinates. Test written first:

```
 Test Files  1 failed (1)
      Tests  1 failed | 18 passed (19)
```

After `tileVisibleInView` and its guard in `paintSelection`:

```
 ✓ src/model/mapSelection.test.ts (19 tests)
      Tests  19 passed (19)
```

### 2.5 PT-10 smoke: harness, then two real findings

First run failed because the canvas centre was below the viewport (the script did
not scroll the canvas into view):

```
{"status":"FAIL","check":"PT-10 UI inertness","browser_failure":"Error: Timed out: wheel zoom in; last={…\"worldView\":{\"x\":-107,\"y\":-16,\"width\":726,\"height\":545}…}"}
```

Then the People sort expectation was wrong (the first click sorts descending):

```
AssertionError [ERR_ASSERTION]: People sorting is presentation-only and responsive
0 !== 1
```

Then the event tick filter exposed a real defect; the browser console was:

```
console: APPLY 0
console: TypeError: l.value.trim is not a function
    at d (... index-08qFz99i.js:2:244446)
    at HTMLInputElement.n (...)
```

`v-model` on `type="number"` had assigned a number to `tickMinText`, and
`applyTickRange` called `.trim()` on it. Fixed in `e4634d7`; the smoke then passed:

```
{"status":"PASS","check":"PT-10 UI inertness","paused_throughout":true,
 "non_get_api_requests":0,"pan_supported":false,"page_errors":[]}
```

### 2.6 Phaser pointer bounds after a page scroll (screenshot harness finding)

While capturing the after-tile screenshot, the click landed two tiles lower:

```
Error: Timed out: tile selected; last="#tab=map&tile=1.10.12"
```

Phaser caches `canvasBounds` and refreshes it on its own ~500 ms interval, so after a
page scroll the cached top was stale and the click was mapped to the wrong tile.
`LabTileMap` now calls `scale.updateBounds()` on `scroll` (presentation-only input
geometry; no state) and detaches the listener on unmount/shutdown. `map-shots.cjs`
then passed with the expected `tile=1.10.10`.

---

## 3. Verification outputs

### 3.1 Baseline, measured before the first change

```
 Test Files  31 passed (31)
      Tests  485 passed (485)
```

### 3.2 Final, in `lab/replay`

```
 Test Files  32 passed (32)
      Tests  507 passed (507)
```

`npm run typecheck` → exit 0, no diagnostics.
`npm run build` →

```
dist/assets/index-BqqSJxqt.css     73.68 kB │ gzip:  11.56 kB
dist/assets/index-Ch5tskpr.js     366.39 kB │ gzip: 113.06 kB
dist/assets/phaser-BVZeF0AQ.js  1,194.43 kB │ gzip: 318.49 kB
✓ built in 1.09s
```

From the worktree root:

```
cargo build -p fde-server
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.19s
```

`FDE_CHROMIUM_EXECUTABLE` was set to
`~/.cache/ms-playwright/chromium_headless_shell-1223/chrome-headless-shell-linux64/chrome-headless-shell`
for every browser run. `fde-cli` was built once as well, because `smoke:live`
and `smoke:daily-life` compare CLI/server hashes.

### 3.3 All smokes (final run, exit 0 each)

| Script | Output |
|--------|--------|
| `smoke:live` | `{"status":"PASS","canvas":true,"map_navigation_mutations":0,"tick_after_step":1,"reset_population":101,"reset_identity_rotated":true,"cli_hash_equal":true,"map_source":"generated.v1","page_errors":[]}` |
| `smoke:fde15` | `{"status":"PASS","scenario":"laboratory-fde15","commands_applied":13,"final_tick":14,"commander_restored":true,"deputy_service_ended":true,"resupply_ledger_rows_visible":2,"page_errors":[]}` |
| `smoke:connected` | `{"status":"PASS","scenario":"laboratory-fde15","map":{"width":24,"height":24,"facilities":3},"journey_arrived_once":true,"created_contract":2,"dispatched_contract":1,"delayed_delivery_tick":5,"conserved_power":3000,"conserved_wage":8000,"rejected_commands":1,"autonomous_decisions":62,"post_resupply_production":true,"final_tick":16,"map_navigation_mutations":0,"page_errors":[]}` |
| `smoke:daily-life` | `{"status":"PASS","kind":"daily_life","tick":24,"population":30,"completed":586,"by_kind":{"seek_safety":77,"wellbeing":53,"eat":60,"comfort":81,"rest":90,"socialize":83,"work":127,"purchase_food":15},"activity_pagination":true,"cli_hash_equal":true,"navigation_mutations":0,"page_errors":[]}` |
| `smoke:shell` | `{"status":"PASS","tabs":7,"deep_link":true,"ignored_in_field":true,"space_toggle":true,"period_step":true,"modified_key_ignored":true,"navigation_mutations":0,"page_errors":[]}` |
| `smoke:map-inert` | see §4 (full JSON) |

### 3.4 Repeated runs (not flaky)

`smoke:shell` 3/3 exit 0:

```
run 1 exit=0 {"status":"PASS","tabs":7,"deep_link":true,"ignored_in_field":true,"space_toggle":true,"period_step":true,"modified_key_ignored":true,"navigation_mutations":0,"page_errors":[]}
run 2 exit=0 {"status":"PASS","tabs":7,"deep_link":true,"ignored_in_field":true,"space_toggle":true,"period_step":true,"modified_key_ignored":true,"navigation_mutations":0,"page_errors":[]}
run 3 exit=0 {"status":"PASS","tabs":7,"deep_link":true,"ignored_in_field":true,"space_toggle":true,"period_step":true,"modified_key_ignored":true,"navigation_mutations":0,"page_errors":[]}
```

`smoke:map-inert` 3/3 exit 0, each with the same before/after:

```
run 1 exit=0 {"status":"PASS","check":"PT-10 UI inertness","paused_throughout":true,
  "before":{"tick":0,"state_version":0,"state_hash":"90709627cf82c7c8bf2537fd3ea0bbafe2c24424eb4ae0fce12959fd3cfa71e8"},
  "after":{"tick":0,"state_version":0,"state_hash":"90709627cf82c7c8bf2537fd3ea0bbafe2c24424eb4ae0fce12959fd3cfa71e8"}}
run 2 exit=0  (same before/after, non_get_api_requests 0, page_errors [])
run 3 exit=0  (same before/after, non_get_api_requests 0, page_errors [])
```

`smoke:map-inert` was also run after each build during the round; every run passed
after the two fixes above. The three runs quoted here are against the final build.

---

## 4. PT-10 evidence

Full final output:

```json
{"status":"PASS","check":"PT-10 UI inertness","invariant":"map, zoom, filters and views produce no institutional command","paused_throughout":true,"before":{"tick":0,"state_version":0,"state_hash":"90709627cf82c7c8bf2537fd3ea0bbafe2c24424eb4ae0fce12959fd3cfa71e8"},"after":{"tick":0,"state_version":0,"state_hash":"90709627cf82c7c8bf2537fd3ea0bbafe2c24424eb4ae0fce12959fd3cfa71e8"},"hash":"#tab=map&tile=1.10.10","api_requests":[{"method":"GET","path":"/api/v1/simulation/state"},{"method":"GET","path":"/api/v1/stream"},{"method":"GET","path":"/api/v1/simulation/state"},{"method":"GET","path":"/api/v1/simulation/state"}],"non_get_api_requests":0,"pan_supported":false,"actions":["load the live shell","open the Map tab","switch to world view","switch to the quadrant view","change the map region to 2","change the map region to 1","wheel zoom in over the canvas","wheel zoom out over the canvas","click person 1 (Person 1) on the map","press Escape to close the person inspector","click tile 1.10.10 on the map","change the person to 2 through the inspector selector and focus region 1","clear the person through the inspector selector","sort the People table by satiety","apply and clear the event timeline tick filters (timeline rows: 0)","open the why view in its recorded-empty state","switch through all 7 tabs","reload a deep link to tile 1.10.10"],"page_errors":[]}
```

Server: real `target/debug/fde-server`, `--seed 42 --population 8`, built
`lab/replay/dist` as the static root. The server starts paused and is never
started.

- **Before:** tick `0`, state_version `0`, state_hash `90709627…71e8`.
- **After:** tick `0`, state_version `0`, state_hash `90709627…71e8` (byte-identical).
- **Requests observed:** four, all `GET` — `state`, `stream`, `state`, `state`.
  Zero non-GET requests to `/api/`.
- **Paused throughout:** asserted before load and after the actions (`running:false`).
- **Actions performed:** the 18 entries in `actions` above. Panning is not
  implemented by this renderer, so the smoke records `pan_supported:false`
  instead of pretending to exercise it.
- **Why view:** the paused tick-0 window records 0 events, so the why view was
  exercised in its recorded-empty state (`Select an event…`). Clicking a timeline
  row would require advancing a tick, which would break the paused invariant.
  Recorded as a gap below.

The check name and JSON `check` field state PT-10 explicitly, so the evidence is
findable.

---

## 5. Screenshots and measurements

Directory `/tmp/opencode/ux2-shots/`, PNG only. The **before-build** rows come
from a temporary detached worktree at base `6a63344` (its own `npm ci` and
`npm run build`, removed afterwards with `git worktree remove --force` and
`git worktree prune`). The **after** rows are the final build in this worktree.
On the base build a person can only be selected through the selector (there is
no map click yet), and no tile can be selected at all.

| Viewport | Build | State | `body.scrollHeight` | Overflow | Hash |
|----------|-------|-------|---------------------|----------|------|
| 1440×900 | before | no selection | 1 264 | none | `#tab=map` |
| 1440×900 | before | person selected (selector) | 1 302 | none | `#tab=map&person=1` |
| 1440×900 | after | no selection | 1 415 | none | `#tab=map` |
| 1440×900 | after | person selected | 1 415 | none | `#tab=map&person=1` |
| 1440×900 | after | tile selected | 1 806 | none | `#tab=map&tile=1.10.10` |
| 390×844 | before | no selection | 1 443 | none | `#tab=map` |
| 390×844 | before | person selected (selector) | 2 251 | none | `#tab=map&person=1` |
| 390×844 | after | no selection | 1 732 | none | `#tab=map` |
| 390×844 | after | person selected | 2 549 | none | `#tab=map&person=1` |
| 390×844 | after | tile selected | 2 900 | none | `#tab=map&tile=1.10.10` |

Files: `map--<viewport>--before-build--<state>--{fold,full}.png` and
`map--<viewport>--after--<state>--{fold,full}.png`, twenty PNGs plus
`map--metrics.json` and `map--metrics-before-build.json`. The base heights
(1 264 / 1 443) reproduce round 1's Map tab metrics exactly.

At 1440 px the canvas box is about 922×691 (the 800 px cap is gone). The selected
person has a white ring, a small triangle marker and (in a quadrant) the only ID
label; the selected tile has a white double outline. Neither uses colour alone.
At 390 px the canvas is about 371×278 and the page has no horizontal overflow.

Full-page captures stitch the sticky top bar at its scrolled position (a Chromium
full-page artefact, visible in `--full.png`); the `--fold.png` captures show the
real layout and are the authoritative ones for the fold.

---

## 6. Every smoke edit

No existing smoke was edited. `git diff` on the four acceptance smokes and
`live-shell-smoke.cjs` is empty. The only additions are:

- **`lab/replay/scripts/map-inert-smoke.cjs`** (new, PT-10): drives the real page
  against the real server; records every `/api/` request; asserts all are `GET`,
  the paused tick/version/hash are byte-identical, and no page errors occurred.
- **`lab/replay/scripts/map-shots.cjs`** (new): Map-tab screenshot/measurement
  harness at 1440×900 and 390×844.
- **`lab/replay/package.json`**: one new script entry,
  `"smoke:map-inert": "node scripts/map-inert-smoke.cjs"`. No dependency change.

The existing smokes only needed to keep working; they did (see §3.3). The new
smoke was built on the same server/browser/cleanup pattern as
`live-shell-smoke.cjs`.

---

## 7. Data gaps

Nothing was faked and nothing in `crates/` changed.

1. **No per-tile terrain.** The map document records one terrain per region
   (`cells[region-1]`). The quadrant renders that region terrain on every cell,
   and the tile inspector says so; it shows **local tile terrain = unknown**
   rather than inferring one from colour or a neighbour.
   *Contract needed:* an optional per-tile terrain layer if a scenario ever
   records one.
2. **No local coordinates for movement.** `movement.positions[id]` records a
   region (`known_at`), not a tile. Only `map.spawns` declares local `x/y`.
   The tile inspector separates “recorded at this region” from “recorded on this
   local tile”, and never promotes the first to the second.
   *Contract needed:* a recorded local position (or a placement record) for
   confirmed local movement.
3. **No pan.** The renderer supports wheel zoom only; PT-10 records
   `pan_supported:false` for the optional pan step.
4. **No events while paused at tick 0.** The Events tab correctly shows a
   recorded-empty window, so the PT-10 smoke exercises the tick filters and the
   why view's empty state, not a clicked causal chain. Advancing a tick is
   forbidden by the PT-10 paused rule.
5. Round-1 gaps still stand and are unchanged: no calendar (day/hour), no
   bounded series in the snapshot, no validated tuning presets, all-zero
   `needs.activity_decay.*` in the shipped labs.
6. **`world.institutions.organizations[N].members` remains empty** in the
   shipped fixtures, so membership is mostly “independent (no membership
   recorded)” — honest, but the map marker membership colour is therefore
   mostly neutral.

---

## 8. Design decisions

- **One selection, two kinds.** The shell keeps `{ person, tile }` with exactly
  one non-null. A stale hash containing both keeps the person; selecting either
  clears the other. This keeps the inspector deterministic and matches the
  round-1 `person` parameter.
- **Phaser emits intents; the pure model decides.** `SelectionIntent` is a closed
  union with no `operation`, `expected_state_version` or payload field. Clicks
  are converted with `tileAtWorldPoint`; the scene never submits anything.
- **Read-only test geometry.** The scene publishes
  `data-map-geometry` on the canvas container: mode, region, tile size,
  `worldView` (x/y/width/height), camera size and game size. It is written only
  by the renderer, is never read back by app logic, and cannot change state. The
  PT-10 and screenshot scripts use it to click tile centres deterministically.
- **Focus is a request, not a mode lock.** A changed `focusRegion` switches the
  map to that quadrant; choosing “World map” afterwards is respected. An unknown
  position yields `null`, so the map does not move and the inspector's
  `Regional position` row says `not recorded`.
- **Local terrain is unknown, by construction.** The inspector labels regional
  terrain separately and explains why local terrain has no recorded value.
- **Labels only for the selected person in a quadrant.** Thirty IDs on adjacent
  16 px cells overlapped into an unreadable band; the inspector still lists every
  recorded person at the region as text, and the marker ring/triangle carry the
  selection. Facility labels stay.
- **Scroll refresh of Phaser bounds.** Cached `canvasBounds` made a click after a
  page scroll land on the wrong tile for up to the scale manager's interval. The
  scroll listener calls `updateBounds()` and is detached on unmount/shutdown
  (this also fixed a page error seen in `smoke:fde15`/`smoke:connected` when a map
  remounted).
- **Event tick filter normalisation.** `v-model` on a number input yields a
  number; both fields are normalised before trimming. The filter now applies and
  `Clear filters` enables, which is what PT-10 exercises.
- **Canvas uses the available width.** The 800 px `max-width` is removed; the
  existing `minmax(0, 2.1fr)` grid column and `width:100%` do the work.
- **No new dependency.** `phaser` and `vue` remain the only dependencies.

---

## 9. Known gaps

1. **Keyboard users cannot tab to an individual marker/tile on the canvas.** The
   required non-pointer alternative exists — the person selector and the tile
   coordinate control (region or `region.x.y`) — and the inspector is fully text,
   but the Phaser canvas itself remains a single `role="img"`.
2. **The why view is covered only in its empty state** for the PT-10 paused run
   (§4). A separate test that steps to a tick with events would need a different
   invariant (state changes are the point), so it belongs outside PT-10.
3. **No pan** (§7.3).
4. **Local positions for movement** are not in the snapshot (§7.2); the map shows
   a person known at a region without a local spot as a region outline plus text,
   not as a fabricated tile.
5. **Full-page sticky-bar stitching** is a Chromium capture artefact; fold
   captures are authoritative (§5).
6. **The marker ring is drawn on the canvas**, which is not announced by screen
   readers; the same selection is announced in the `role="status"` line above the
   canvas (`Selected person … / Selected tile …`) and in the inspector.
7. **The EventsTab fix has no component unit test** (no DOM component test
   harness in this project); the PT-10 smoke is its regression test, and it fails
   with the filter disabled if the defect returns.

---

## 10. Commits

```
e4634d7 fix(lab-ui): normalise event tick filter text
54ea9d2 feat(lab-ui): two-way map selection and tile inspector
ca6d449 test(lab-ui): prove PT-10 map inertness in a real browser
```

Agent completion is not coordinator acceptance.
