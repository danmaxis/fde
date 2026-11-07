# WORKER_REPORT — gap round, `ux-all-paths`

- Worktree: `ux-all-paths`
- Branch: `Danilo/ux-all-paths`
- Base: `053f2db` (`docs(plans): add all-paths task to the gap round`)
- Task: gap-round plan §5 (`docs/plans/2026-11-07-gap-round.md`), background
  D5b in `docs/plans/2026-11-07-data-wave3-local-map-design.md`.
- Status: implementation, tests, verification and the daily-life smoke complete.
- Scope: UI presentation only. No Rust, no core contract, no `AGENTS.md` or
  `IMPLEMENTATION.md`, no dependency change. `package-lock.json` is untouched.

## 1. Changed files

- new `lab/replay/src/model/localPaths.ts` — pure `pathStrokes(people, region,
  selected)` helper and its two exported types.
- new `lab/replay/src/model/localPaths.test.ts` — 7 unit tests (ordering,
  selection, region/path filtering, input immutability).
- `lab/replay/src/components/LabTileMap.vue` — imports the helper, reads
  `--map-path` through `tokenColour` in `mapPalette`, draws every stroke in the
  quadrant, publishes `paths: {drawn, selected}`, and documents the two path
  styles in the map legend.
- `lab/replay/src/components/LabTileMap.test.ts` — 1 SSR legend test.
- `lab/replay/src/styles.css` — `--map-path` in the three theme blocks only
  (`--map-path` entries; no other token touched).
- `lab/replay/scripts/daily-life-smoke.cjs` — `paths.drawn` assertion, map-read
  recorder, `non_get` assertion and output fields.
- `WORKER_REPORT.md` — this report.

`npm ci` was run in `lab/replay` to install the worktree's `node_modules`
(the lockfile was already committed and is unchanged).

## 2. Behaviour

`pathStrokes` takes the placed people already produced by `placedPeople` (the
derived positions page, or the stable spawn fallback), the visible region and
the selected person:

- one stroke per person whose `region` equals the visible region and whose
  recorded `path` has at least two tiles;
- ordered by numeric person id (so `9` sorts before `101`, unlike a string
  sort);
- the selected person's stroke is moved last, so the canvas's later-drawn shape
  sits on top;
- no path, an empty path, a one-tile path, another region or a selection with no
  drawn path gives no stroke / no selected flag.

`LabTileMap.vue` paints each stroke before the markers: unselected `2 px` in
`--map-path` at alpha `0.45`, selected `3 px` in `--map-selection` at alpha
`0.7`, exactly the previous selected style. World mode still paints no path.
The helper is called from `paint()` only; it makes no request and no decision.

`data-map-geometry` gains `paths: {drawn, selected}`. `drawn` is the length of
the stroke list actually painted in the last frame; `selected` is the selected
person's id when their stroke was painted, otherwise `null`. In world mode both
are `0` / `null`.

### Colour decision

The categorical six already use green (plain/forest), grey (mountain/urban),
blue (river) and tan (rural/ford). The free hue is magenta, which keeps a thin
45%-opacity line distinguishable by hue on every terrain even where luminance is
close. Chosen tokens:

| Theme | Token | Contrast on `--map-ground` |
|---|---|---|
| dark (`:root`) | `--map-path: #e6a6d2` | 8.77:1 |
| light (media) | `--map-path: #a5448c` | 6.04:1 on `#f7f9fc` |
| light (attribute) | `--map-path: #a5448c` | 6.04:1 on `#f7f9fc` |

At the mandated 0.45 alpha the line blends toward the terrain, so hue rather
than luminance does most of the separation; the selected path stays white (dark)
or dark ink (light), and is also thicker, so the two states never rely on colour
alone. `theme.test.ts` passes unchanged: it discovers the new quoted token in
`LabTileMap.vue`, requires it in `:root`, and requires a colour value in all
three theme blocks.

## 3. RED → GREEN evidence (verbatim)

### `pathStrokes` (test-first)

RED, before `localPaths.ts` existed:

```
 RUN  v5.0.5 /home/ai-debian/orca/workspaces/fde/ux-all-paths/lab/replay

 ❯ src/model/localPaths.test.ts (0 test)

⎯⎯⎯⎯⎯⎯ Failed Suites 1 ⎯⎯⎯⎯⎯⎯

 FAIL  src/model/localPaths.test.ts [ src/model/localPaths.test.ts ]
Error: Cannot find module './localPaths' imported from /home/ai-debian/orca/workspaces/fde/ux-all-paths/lab/replay/src/model/localPaths.test.ts
 ❯ src/model/localPaths.test.ts:3:1
      1| import { describe, expect, it } from 'vitest'
      2|
      3| import { pathStrokes } from './localPaths'
       | ^
      4|

 Test Files  1 failed (1)
      Tests  no tests
```

GREEN:

```
 ✓ src/model/localPaths.test.ts (7 tests) 6ms

 Test Files  1 passed (1)
      Tests  7 passed (7)
```

Test names:

- `orders strokes by numeric person id with the selected stroke last`
- `keeps the recorded points of every drawn path unchanged`
- `draws every path in person-id order when nobody is selected`
- `draws no stroke for another region, a one-tile path, an empty path or no path`
- `marks no stroke selected when the selection has no drawn path`
- `draws nothing for a region with no recorded path`
- `does not mutate the input people`

### `LabTileMap` SSR legend (test-first)

RED:

```
 FAIL  src/components/LabTileMap.test.ts > all-path drawing notice > says every recorded path is drawn and the selected one keeps the thick line
AssertionError: expected '<section aria-labelledby="tile-map-ti…' to contain 'every person whose recorded path walk…'

Expected: "every person whose recorded path walks at least two tiles"
Received: "<section aria-labelledby="tile-map-title" …>…</section>"

 Test Files  1 failed (1)
      Tests  1 failed | 8 passed (9)
```

GREEN:

```
 ✓ src/components/theme.test.ts (12 tests) 14ms
 ✓ src/components/LabTileMap.test.ts (9 tests) 15ms

 Test Files  2 passed (2)
      Tests  21 passed (21)
```

## 4. Verification (in `lab/replay`, final tree)

- `npm test` → `Test Files  61 passed (61)` / `Tests  785 passed (785)`.
  (D5b record: 60 files / 777 tests; the delta is the 7 new `localPaths` tests
  plus the SSR legend test.)
- `npm run typecheck` → `vue-tsc --noEmit` with no diagnostics.
- `npm run build` → `✓ built in 1.38s` (only the pre-existing >500 kB chunk
  advisory).
- `npm run smoke:daily-life` with `FDE_SERVER` / `FDE_CLI` from
  `/home/ai-debian/projects/fde/target/debug` and
  `FDE_CHROMIUM_EXECUTABLE=…/chromium_headless_shell-1223/…/chrome-headless-shell`:

```
{"status":"PASS","kind":"daily_life","tick":26,"population":30,"completed":586,"by_kind":{"seek_safety":77,"wellbeing":53,"eat":60,"comfort":81,"rest":90,"socialize":83,"work":127,"purchase_food":15},"activity_pagination":true,"cli_hash_equal":true,"navigation_mutations":0,"metric_reads":3,"overview_retention":true,"spark_tooltip":true,"local_positions":{"region":1,"person":2,"from":[5,4],"to":[8,8],"path_length":8},"paths":{"drawn":1,"selected":null},"map_reads":5,"non_get":0,"position_reads":4,"position_reads_get_only":true,"actions":["step 2 ticks and follow person 2 from (5,4) to (8,8) in region 1"],"page_errors":[]}
```

The smoke now asserts `paths.drawn === positions.people.filter(path.length >= 2)
.length` (here `1 === 1`), asserts the projection's `paths.selected` is a person
id or `null`, and asserts `non_get === 0` for the map's own reads. `non_get`
counts non-GET requests to `/api/v1/lab/regions/{id}/positions` and
`/api/v1/lab/regions/{id}/local`, because this smoke deliberately drives ticks
through the control POST; the pre-existing `posts` invariant (no mutation from
navigation, pagination or position reads) is unchanged. Existing assertions were
not weakened or removed.

## 5. Decisions

- The helper lives in `model/` and is pure/structural so the SSR-friendly vitest
  suite can cover it without Phaser. `LabTileMap.vue` only consumes strokes.
- The projection stores the counts set by `paint()` rather than recomputing in
  `publishGeometry()`, so `paths.drawn` describes exactly what was painted.
- Spawn-fallback placements carry no `path`, so they draw nothing; an unretained
  `people: null` tick likewise draws nothing instead of inventing a path.
- `selected` in the projection is the selected person id only when that person's
  stroke was actually drawn; a selection outside the region reports `null`
  rather than pretending a path is on screen.
- The legend sentence was added so the all-path behaviour is visible text and
  has SSR coverage; it states that width and colour both separate the styles.

## 6. Known gaps

- vitest cannot execute the Phaser canvas; all-path painting is covered by the
  pure helper tests plus the browser smoke's `paths.drawn` projection. The smoke's
  chosen region/tick had exactly one drawn path (`drawn: 1`), so it proves the
  filter/equality but not a multi-stroke frame in the browser; multi-stroke
  ordering is covered by `localPaths.test.ts`.
- At the mandated 0.45 alpha, light-theme contrast against the mid/dark terrain
  colours relies on the magenta hue rather than luminance; no token can be both
  light enough for the dark ground and dark enough for the pale ground, so each
  theme uses its own magenta.
- The plan's opening table still calls "painting every person's path" out of
  scope; §5 (added later) supersedes it. Both lines are in the plan; this worker
  followed §5 as instructed and did not edit the plan.
- Drawing only exists in quadrant mode with a retained positions page; replay
  and out-of-ring ticks keep the spawn fallback with no paths, as before.
