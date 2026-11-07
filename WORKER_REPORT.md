# Worker report: ux-replay-map

Brief: `/tmp/opencode/fde-brief-ux-replay-map.md`.
Plan: `docs/plans/2026-11-07-gap-round.md` §3; background in
`docs/plans/2026-11-07-data-wave3-local-map-design.md` §3–4.
Branch: `Danilo/ux-replay-map`, forked from `05f47eb`. Nothing pushed.

## Commits

| Commit | Content |
|---|---|
| `1772465` `test(replay): pin the replay map tab contract` | Map fixture and the failing tests, committed before the implementation so the RED state is auditable. |
| `e765a9e` `feat(replay): add the map tab from the optional recorded map` | Parser, sixth tab, `ReplayMapTab.vue`, `App.vue` wiring, smoke. |
| (this commit) `docs(replay): report the replay map tab round` | This report. |

## Changed files

- `lab/replay/src/model/replay.ts` — optional `ReplayDocument.map`, parsed with
  `parseTileWorld`; absent/null means no map; a malformed present map is an error
  `map is malformed: …`.
- `lab/replay/src/model/replay.test.ts` — map accepted, absent, explicit null,
  malformed, and non-object map tests.
- `lab/replay/src/model/replayShell.ts` — `map` as the sixth tab, digit `6`, labels,
  `1–6` shortcut text and header comment.
- `lab/replay/src/model/replayShell.test.ts` — six-tab pins and map hash/key tests.
- `lab/replay/src/model/testFixture.ts` — `replayMapFixture()` only.
- `lab/replay/src/components/ReplayMapTab.vue` (new) — reuses `MapTab.vue` /
  `LabTileMap.vue` with no local fetchers, and states a missing map instead of drawing
  a canvas.
- `lab/replay/src/components/ReplayMapTab.test.ts` (new) — SSR coverage.
- `lab/replay/src/components/ReplayTabs.test.ts` — six-tab SSR pins.
- `lab/replay/src/App.vue` — replay branch only: map panel, `selectedTile`, and the
  `SelectionIntent` handler.
- `lab/replay/scripts/replay-shell-smoke.cjs` — Map tab in the tab loop, the mapless
  note and no-canvas assertions, digit 6, and the export premise assertion.

`ReplayTabs.vue`, `MapTab.vue`, `LabTileMap.vue`, `public/replay.json`, Rust files,
`AGENTS.md` and `IMPLEMENTATION.md` were not edited. `ReplayTabs.vue` is fully
data-driven from `REPLAY_TABS`, `REPLAY_TAB_LABELS`, `REPLAY_TAB_DIGITS` and
`REPLAY_SHORTCUTS`, so it needed no source change.

## RED evidence

Command, after writing the tests and before the implementation:

```
npx vitest run src/model/replay.test.ts src/model/replayShell.test.ts \
  src/components/ReplayTabs.test.ts src/components/ReplayMapTab.test.ts
```

Summary line:

```
 Test Files  4 failed (4)
      Tests  13 failed | 38 passed (51)
```

Failing tests:

- `parseReplayDocument — accepted export shape > accepts an optional recorded map parsed by the shared tile-world parser`
- `parseReplayDocument — rejected documents > rejects a malformed map with an error naming the map field`
- `parseReplayDocument — rejected documents > rejects a map that is not an object without throwing`
- `replay tab shell > lists the six recorded-data tabs in the documented order`
- `replay tab shell > maps only the digits 1–6 to replay tabs`
- `parseReplayHash > restores the map tab from a hash`
- `resolveReplayShortcut > offers the map tab on digit 6`
- `resolveReplayAction > keeps the digits as tab switches`
- `REPLAY_SHORTCUTS > lists every key the replay viewer implements`
- `ReplayTabs > renders the six recorded-data tabs with their shortcut digits`
- `ReplayTabs > puts the map last with digit 6`
- `ReplayTabs > maps the active map tab to its panel`
- `ReplayTabs > advertises the 1–6 shortcuts, not the live shell's 1–7`
- `ReplayMapTab.test.ts` failed to load:
  `Error: Cannot find module './ReplayMapTab.vue' imported from …/ReplayMapTab.test.ts`

The two guard tests `keeps an absent map absent…` and `accepts an explicit null
map…` passed at RED because the field did not exist yet; they pin that an absent
map stays absent once parsing is added.

Representative failures:

```
FAIL  src/model/replayShell.test.ts > resolveReplayShortcut > offers the map tab on digit 6
AssertionError: expected null to be 'map' // Object.is equality

FAIL  src/model/replayShell.test.ts > REPLAY_SHORTCUTS > lists every key the replay viewer implements
AssertionError: expected 'Press 1–5 to switch tabs. Space plays…' to contain '1–6'
```

## GREEN evidence

Same four suites after the implementation:

```
 Test Files  4 passed (4)
      Tests  54 passed (54)
```

Full viewer suite in `lab/replay` (`npm test`), baseline was 60 files / 777 tests:

```
 Test Files  61 passed (61)
      Tests  789 passed (789)
   Duration  3.09s
```

`npm run typecheck` (`vue-tsc --noEmit`): clean, no diagnostics.

`npm run build`:

```
dist/assets/index-DnTcEQf9.js    453.13 kB │ gzip: 137.21 kB
✓ built in 1.34s
```

The only build message is the pre-existing >500 kB Phaser chunk warning.

`npm run smoke:replay` — PASS, with
`FDE_CHROMIUM_EXECUTABLE=~/.cache/ms-playwright/chromium_headless_shell-1223/chrome-headless-shell-linux64/chrome-headless-shell`:

```json
{"status":"PASS","check":"replay shell","tabs":["Overview","Accounts","Inspector","Scheduled work","Evidence","Map"],"hash_round_trip":true,"calendar":"not recorded","shortcuts":["1","2","3","4","5","6"],"playback_shortcuts":[" ",".",",","[","]"],"non_get_requests":0,"replay_requests":6,"api_requests":0,"horizontal_overflow_390":false,"console_errors":[],"page_errors":[],"screenshots":28}
```

The smoke asserts `replay.map === undefined` (the shipped export), the Map tab's
`no map recorded in this replay`, zero `.lab-map-canvas` nodes, and that digit 6 opens
Map while 7 stays ignored.

`npm run smoke:shell` — PASS, with
`FDE_SERVER=/home/ai-debian/projects/fde/target/debug/fde-server` (prebuilt base
binary; this worktree has no `target/`) and the same Chromium:

```json
{"status":"PASS","tabs":7,"deep_link":true,"ignored_in_field":true,"space_toggle":true,"period_step":true,"modified_key_ignored":true,"cursor_filter":true,"shift_bracket_step":true,"navigation_mutations":0,"page_errors":[]}
```

`npm ci` was run once in `lab/replay` because this fresh worktree had no
`node_modules`; no dependency file changed.

## Decisions

1. **Null is absence, not malformed.** `map: null` is accepted as “no recorded
   map”, matching how `LiveSimulation.vue` already treats `scenario.map` null.
   A present non-object or a map that fails `parseTileWorld` is rejected with an
   error containing `map`, and the document is not repaired.
2. **Parse once at the trust boundary.** `ReplayDocument.map` is the validated
   `TileWorld`; components never see a partially accepted map. The map fixture is
   parsed by the same `parseTileWorld`, so the test exercises the real boundary.
3. **Reuse without fetchers.** `ReplayMapTab` renders `MapTab` with `loadLocal`,
   `loadPositions` and `loadEvents` absent. Therefore `LabTileMap` keeps the uniform
   quadrant paint and its existing `local terrain not recorded in this replay` and
   `local positions not recorded in this replay` notes, and `placedPeople` uses the
   spawn fallback: a marker exists only while the frame's canonical region equals the
   spawn region. `running` is not passed (false), so no tween or path is drawn between
   frames. `cursorTick` is the selected frame's tick.
4. **No map means no canvas.** A mapless replay renders only
   `no map recorded in this replay`; it does not render `MapTab`'s empty inspector,
   which could read as a map that failed to load.
5. **Opaque world.** `Frame.world` is `unknown`; `ReplayMapTab` passes
   `isRecord(frame.world) ? frame.world : {}` so the map reports unknown population
   counts instead of inventing people. The map itself still renders from the validated
   map document.
6. **Presentation selection only.** `App.vue` shares `selectedPersonId` with the
   Inspector tab and adds a replay-only `selectedTile`; `applyMapIntent` maps the
   closed `SelectionIntent` union onto that state and cannot produce a command.

## Existing tests extended to six tabs (required by the plan)

- `replayShell.test.ts`: five→six `REPLAY_TABS`, digit 6 now maps to `map`
  (`replayTabForKey`, `resolveReplayShortcut`, `resolveReplayAction`), and the
  shortcut text is `1–6`. Digit 7 and `1–7` remain rejected, so the live-shell
  boundary assertions are retained, not loosened. Added map hash round-trip coverage.
- `ReplayTabs.test.ts`: the label list gains `Map`, the hint becomes `1–6`, and the
  former `expect(html).not.toContain('Map')` is removed because the plan explicitly
  adds that tab. Added a map-panel `aria-controls` check and a “map last, digit 6”
  check.

No other existing test was weakened, deleted or skipped.

## Known gaps

- No real-browser assertion for a **mapped** replay: `public/replay.json` has no map
  and the brief forbids editing it, so `smoke:replay` can only assert the mapless note.
  The SSR fixture test covers the mapped path (summary `The quadrant shows 2 local
  placements`, both replay notes, no loading notes), but not canvas pixels or a
  click-through. A coordinator-produced mapped export is the missing end-to-end check.
- The terrain/position notes are quadrant-mode text from `LabTileMap`; the Map tab opens
  in world view, so a visitor sees them after opening a quadrant, exactly as the live
  shell does.
- The Rust exporter still writes no `map` field. This round widens the viewer contract
  only; the plan assigns no Rust change here.
- `smoke:replay` must use the Playwright headless-shell binary in this environment.
  The full `chromium-1223` binary logs the pre-existing `/favicon.ico` 404 as a console
  error, which trips the unchanged no-console-error assertion; the headless shell does
  not. No smoke assertion was relaxed for this.

## Requests for other files

None.
