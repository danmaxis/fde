# WORKER_REPORT — UI UX round 5, part B (`ux-cursor-replay`)

Worktree `ux-cursor-replay`, branch `Danilo/ux-cursor-replay`, base `f6de8f8`.
Scope: plan `docs/plans/2026-11-06-live-ui-ux-round5.md` **section B** only. Part A
(`ux-map-keyboard`) files were not touched. Nothing was pushed.

Commit series on the branch:

| commit | subject |
| --- | --- |
| `89f15c3` | `feat(lab-ui): step the live cursor one tick and name the event-window boundary` |
| `54e92ab` | `feat(lab-ui): replay playback shortcuts and a frame-tick cursor` |
| `2d27c07` | `test(lab-ui): assert the cursor boundary and replay playback keys in the smokes` |

`WORKER_REPORT.md` is this untracked file.

## Per-item status

| # | Plan item | Status | Commit | Tests / evidence |
| --- | --- | --- | --- | --- |
| B1a | `[`/`]` keep jumping between ticks with recorded events | done, unchanged | `89f15c3` | existing `moveCursor` tests still pass; `smoke:shell` bracket steps |
| B1b | Shift+`[` / Shift+`]` step the cursor exactly one tick in `0..current tick` | done | `89f15c3` | `tickCursor.test.ts` “stepping the cursor by one tick” (5); `liveView.test.ts` shift-bracket block (3); `smoke:shell` `shift_bracket_step: true` |
| B1c | A cursor older than the oldest returned event says “tick T is older than the returned event window (oldest O)” — every cursor count and the person inspector — instead of “0 records” | done | `89f15c3` | `tickCursor.test.ts` “the returned-window boundary notice” (4); `PersonInspector.test.ts` +1 SSR test; `CursorFilterToggle.test.ts` +1 SSR test; `smoke:shell` asserts chip **and** tab count |
| B1d | The top bar chip shows the same notice | done | `89f15c3` | `LiveTopBar.test.ts` “LiveTopBar cursor window notice” (2, chip text scraped from the `<p>`); screenshot set below |
| B2a | Replay space = play/pause, `.` = next frame, `,` = previous frame | done | `54e92ab` | `replayShell.test.ts` “resolveReplayAction” (6); `ReplayTimeline` is now controlled by `App.vue`; `smoke:replay` plays, pauses, and asserts a paused replay does not advance |
| B2b | `[`/`]` move between frames whose ticks differ; the selected frame tick is the cursor | done | `54e92ab` | `replayShell.test.ts` “replay frame stepping by tick” (3); `ReplayTopBar` renders `Cursor: tick T` (`ReplayTopBar.test.ts` +2); `smoke:replay` starts at frame 1 (four frames record tick 0) and proves `]` skips to the first different tick |
| B2c | Shortcuts ignored in a field or with a modifier, reusing the live guards | done | `54e92ab` | new `liveView.shortcutBlocked` shared by both shells; `resolveReplayAction` tests “ignores typing in a field and browser-modified keys”; live tests unchanged |
| B2d | Shortcuts hint and the top bar list the keys | done | `54e92ab` | `REPLAY_SHORTCUTS` (tested) rendered by `ReplayTopBar` and `ReplayTabs`; `smoke:replay` asserts the bar text names Space/period/comma/brackets/cursor |
| B2e | The hash keeps `frame`, nothing new is fetched | done | `54e92ab` | `smoke:replay`: every key block waits on `#tab=…&frame=N`, `replay_requests` unchanged, `non_get_requests: 0` |
| B3 | Pure functions first, in `tickCursor*.ts`, `liveView*.ts`, `replayShell*.ts` | done | `89f15c3`, `54e92ab` | `stepCursor`, `cursorWindowNotice`, `cursorCountText(…, windowMin)`, `personEventsAtCursor().olderThanWindow`, `ShortcutEvent.shiftKey`, `cursor-step`, `shortcutBlocked`, `REPLAY_SHORTCUTS`, `ReplayAction`/`resolveReplayAction`, `frameIndexAtDifferentTick` |
| B4 | `smoke:shell` gains the Shift+`[` step and the notice; `smoke:replay` gains space `.` `,` `[` `]` with frame changes and zero non-GET | done | `2d27c07` | both smokes pass 3/3 runs each (below) |

## Test-first: verbatim RED → GREEN

Baseline, before any edit (`npm test` in `lab/replay`):

```
 Test Files  42 passed (42)
      Tests  595 passed (595)
```

### RED (first run after the new tests, before any implementation)

```
 FAIL  src/components/CursorFilterToggle.test.ts > CursorFilterToggle > reports the returned-window boundary instead of a filter hint it cannot honour
AssertionError: expected '<label class="cursor-filter" cursorno…' not to contain 'Tick 3 · records with an unknown tick'
 FAIL  src/components/PersonInspector.test.ts > PersonInspector at the cursor > names the oldest returned tick when the cursor predates the event window
AssertionError: expected '<div class="inspector" role="region" …' to contain 'is older than the returned event wind…'

Expected: "is older than the returned event window (oldest 2)"
Received: "<div class="inspector" role="region" aria-label="Person inspector" … Tick 0 is outside the recorded event window (ticks 2–5). No per-person state is reconstructed for it. …"
 FAIL  src/components/ReplayTopBar.test.ts > ReplayTopBar > names the selected frame tick as the replay cursor
AssertionError: expected '<header class="topbar" role="banner" …' to contain 'Cursor: tick 10'
 FAIL  src/components/ReplayTopBar.test.ts > ReplayTopBar > lists the playback shortcuts in the bar
AssertionError: shortcut hint names Space: expected '<header class="topbar" role="banner" …' to contain 'Space'
 FAIL  src/model/liveView.test.ts > keyboard shortcuts > steps the cursor exactly one tick on shift+bracket
AssertionError: expected { kind: 'cursor', …(1) } to deeply equal { kind: 'cursor-step', ticks: -1 }

- Expected
+ Received

  {
-   "kind": "cursor-step",
-   "ticks": -1,
 FAIL  src/model/replayShell.test.ts > replay frame stepping by tick > moves to the next frame whose tick differs
TypeError: frameIndexAtDifferentTick is not a function
 FAIL  src/model/replayShell.test.ts > resolveReplayAction > plays and pauses recorded playback on space
TypeError: resolveReplayAction is not a function
 FAIL  src/model/replayShell.test.ts > REPLAY_SHORTCUTS > lists every key the replay viewer implements
AssertionError: the given combination of arguments (undefined and string) is invalid for this assertion. …
 FAIL  src/model/tickCursor.test.ts > stepping the cursor by one tick > steps exactly one tick in both directions
TypeError: stepCursor is not a function
 FAIL  src/model/tickCursor.test.ts > the returned-window boundary notice > names the oldest returned tick instead of reporting zero records
TypeError: cursorWindowNotice is not a function
 FAIL  src/model/tickCursor.test.ts > the returned-window boundary notice > reports the boundary on the selected person as well
AssertionError: expected undefined to be true // Object.is equality

- Expected:
true

+ Received:
undefined

 Test Files  6 failed | 36 passed (42)
      Tests  24 failed | 599 passed (623)
```

The `LiveTopBar` chip test also had to be made honest first: a first version
asserted `html` contains the notice, and passed vacuously because Vue puts an
unknown prop on the root element as an attribute. The rewritten test scrapes the
`<p class="topbar__cursor">` content, and its RED was:

```
 FAIL  src/components/LiveTopBar.test.ts > LiveTopBar cursor window notice > shows the same window notice as the cursor chip
AssertionError: expected '<!--[--><span class="topbar__label" d…' to contain 'Tick 3 is older than the eve…'

Expected: "Tick 3 is older than the returned event window (oldest 10)"
Received: "<!--[--><span class="topbar__label" data-v-57ed1518>Cursor: tick 3</span><button type="button" class="topbar__cursor-clear" data-v-57ed1518> Clear cursor </button><!--]-->"

 Test Files  1 failed (1)
      Tests  1 failed | 15 passed (16)
```

### GREEN (after implementation)

```
 ✓ src/model/tickCursor.test.ts > stepping the cursor by one tick > steps exactly one tick in both directions 0ms
 ✓ src/model/tickCursor.test.ts > stepping the cursor by one tick > clamps to zero and to the current tick instead of leaving the range 0ms
 ✓ src/model/tickCursor.test.ts > stepping the cursor by one tick > starts from the edges of the range when no cursor is selected yet 0ms
 ✓ src/model/tickCursor.test.ts > stepping the cursor by one tick > never invents a tick when the snapshot reports no current tick 0ms
 ✓ src/model/tickCursor.test.ts > stepping the cursor by one tick > ignores a zero or non-integer step 0ms
 ✓ src/model/tickCursor.test.ts > the returned-window boundary notice > names the oldest returned tick instead of reporting zero records 0ms
 ✓ src/model/tickCursor.test.ts > the returned-window boundary notice > keeps the plain count when the cursor is inside or after the window 0ms
 ✓ src/model/tickCursor.test.ts > the returned-window boundary notice > has no notice without a cursor or without a readable window 0ms
 ✓ src/model/tickCursor.test.ts > the returned-window boundary notice > reports the boundary on the selected person as well 0ms
 ✓ src/model/liveView.test.ts > keyboard shortcuts > steps the cursor exactly one tick on shift+bracket 0ms
 ✓ src/model/liveView.test.ts > keyboard shortcuts > keeps the unshifted bracket a jump between recorded ticks 0ms
 ✓ src/model/liveView.test.ts > keyboard shortcuts > ignores shift+bracket while typing or with a browser modifier 0ms
 ✓ src/model/replayShell.test.ts > replay frame stepping by tick > moves to the next frame whose tick differs 0ms
 ✓ src/model/replayShell.test.ts > replay frame stepping by tick > moves to the previous frame whose tick differs 0ms
 ✓ src/model/replayShell.test.ts > replay frame stepping by tick > stays on the frame when no other tick is reachable 0ms
 ✓ src/model/replayShell.test.ts > resolveReplayAction > plays and pauses recorded playback on space 0ms
 ✓ src/model/replayShell.test.ts > resolveReplayAction > steps one frame forward on period and back on comma 0ms
 ✓ src/model/replayShell.test.ts > resolveReplayAction > moves to a frame with a different tick on the brackets 0ms
 ✓ src/model/replayShell.test.ts > resolveReplayAction > keeps the digits as tab switches 0ms
 ✓ src/model/replayShell.test.ts > resolveReplayAction > ignores typing in a field and browser-modified keys 0ms
 ✓ src/model/replayShell.test.ts > resolveReplayAction > leaves keys it has no action for to the browser 0ms
 ✓ src/model/replayShell.test.ts > REPLAY_SHORTCUTS > lists every key the replay viewer implements 2ms
 ✓ src/components/LiveTopBar.test.ts > LiveTopBar cursor window notice > shows the same window notice as the cursor chip 1ms
 ✓ src/components/LiveTopBar.test.ts > LiveTopBar cursor window notice > keeps the plain tick chip inside the window 0ms
 ✓ src/components/ReplayTopBar.test.ts > ReplayTopBar > names the selected frame tick as the replay cursor 1ms
 ✓ src/components/ReplayTopBar.test.ts > ReplayTopBar > lists the playback shortcuts in the bar 1ms
 ✓ src/components/CursorFilterToggle.test.ts > CursorFilterToggle > reports the returned-window boundary instead of a filter hint it cannot honour 1ms
 ✓ src/components/PersonInspector.test.ts > PersonInspector at the cursor > names the oldest returned tick when the cursor predates the event window 1ms

 Test Files  7 passed (7)
      Tests  102 passed (102)
```

Full suite after the change:

```
 Test Files  42 passed (42)
      Tests  623 passed (623)
```

(595 baseline + 28 new tests. Every pre-existing test still passes, unedited.)

## Verification outputs (exact)

Environment, as briefed:

```
FDE_SERVER=/home/ai-debian/projects/fde/target/debug/fde-server
FDE_CLI=/home/ai-debian/projects/fde/target/debug/fde-cli
FDE_CHROMIUM_EXECUTABLE=/home/ai-debian/.cache/ms-playwright/chromium_headless_shell-1223/chrome-headless-shell-linux64/chrome-headless-shell
```

`cargo build` was **not** run. `crates/` is unchanged (`git diff --stat f6de8f8..HEAD -- crates` is empty).

| command | result |
| --- | --- |
| `npm test` (baseline, before first change) | `Test Files 42 passed (42)` · `Tests 595 passed (595)` |
| `npm test` (final) | `Test Files 42 passed (42)` · `Tests 623 passed (623)` |
| `npm run typecheck` | exit 0, no diagnostics |
| `npm run build` | exit 0 (only the pre-existing chunk-size warning) |
| `smoke:live` | exit 0 — `{"status":"PASS","canvas":true,"map_navigation_mutations":0,"tick_after_step":1,"reset_population":101,"reset_identity_rotated":true,"cli_hash_equal":true,"map_source":"generated.v1","page_errors":[]}` |
| `smoke:fde15` | exit 0 — `{"status":"PASS","scenario":"laboratory-fde15","commands_applied":13,"final_tick":14,"commander_restored":true,"deputy_service_ended":true,"resupply_ledger_rows_visible":2,"page_errors":[]}` |
| `smoke:connected` | exit 0 — `{"status":"PASS","scenario":"laboratory-fde15","map":{"width":24,"height":24,"facilities":3} …}` |
| `smoke:daily-life` | exit 0 — `{"status":"PASS","kind":"daily_life","tick":24,"population":30,"completed":586 …}` |
| `smoke:map-inert` (PT-10, part A’s) | exit 0 — `{"status":"PASS","check":"PT-10 UI inertness",…,"paused_throughout":true …}` |
| `smoke:shell` run 1 | exit 0 — `{"status":"PASS","tabs":7,"deep_link":true,"ignored_in_field":true,"space_toggle":true,"period_step":true,"modified_key_ignored":true,"cursor_filter":true,"shift_bracket_step":true,"cursor_window_notice":191,"oldest_returned":191,"navigation_mutations":0,"page_errors":[]}` |
| `smoke:shell` run 2 | exit 0 — identical JSON |
| `smoke:shell` run 3 | exit 0 — identical JSON |
| `smoke:replay` run 1 | exit 0 — `{"status":"PASS",…,"playback_shortcuts":[" ",".",",","[","]"],"playback_frames":{"start":7,"played":8,"paused":8,"tick_step":4},"non_get_requests":0,"replay_requests":6,"api_requests":0,"horizontal_overflow_390":false,"console_errors":[],"page_errors":[],"screenshots":24}` |
| `smoke:replay` run 2 | exit 0 — identical JSON |
| `smoke:replay` run 3 | exit 0 — identical JSON |

Logs: `/tmp/opencode/ux5-ux-cursor-replay-logs/` (`red-model.log`, `red-livetopbar.log`,
`green-verbose.log`, `final-test.log`, `final-build.log`, `smoke-*.log`).

### Screenshots

`/tmp/opencode/ux5-ux-cursor-replay-shots/`, PNG only, 1440×900 and 390×844, light and dark:

- `live-topbar-notice-{1440x900,390x844}-{light,dark}.png` — the top bar chip carrying
  `Tick 190 is older than the returned event window (oldest 191)`, with the same notice in
  the tab count;
- `replay-topbar-{1440x900,390x844}-{light,dark}.png` — the replay top bar with
  `Cursor: tick 0`, frame/tick, the slider, Previous/Next/Replay and the key list;
- plus the smoke’s own 20 tab shots (`replay-<tab>-<size>-<scheme>.png`), regenerated in the
  round-5 directory.

## Every test and smoke edit

### Tests — additions only (no assertion edited, removed or loosened)

| file | change |
| --- | --- |
| `src/model/tickCursor.test.ts` | +9 tests: “stepping the cursor by one tick” (5) and “the returned-window boundary notice” (4); imports `cursorWindowNotice`, `stepCursor` |
| `src/model/liveView.test.ts` | +3 tests inside the existing “keyboard shortcuts” block: shift+bracket step, unshifted bracket unchanged, shift+bracket ignored in a field/modifier |
| `src/model/replayShell.test.ts` | +10 tests: “replay frame stepping by tick” (3), “resolveReplayAction” (6), “REPLAY_SHORTCUTS” (1); imports the new exports |
| `src/components/LiveTopBar.test.ts` | +2 tests: new `describe('LiveTopBar cursor window notice')` with its own render helper (the existing `renderBar` helper is untouched) |
| `src/components/ReplayTopBar.test.ts` | +2 tests: cursor chip, bar key list |
| `src/components/CursorFilterToggle.test.ts` | +1 test using the existing generic `render(props)` helper |
| `src/components/PersonInspector.test.ts` | +1 test: the cursor predating the window |

Note on `replayShell.test.ts` “ignores playback keys the replay viewer does not
implement” (pre-existing, untouched): it asserts the *tab* resolver
`resolveReplayShortcut` returns `null` for ` `, `.`, `[`. That stays literally true,
because that resolver only ever returns a tab, and the playback keys now resolve
through the separate `resolveReplayAction`. No assertion was changed.

### Smokes — steps gained, nothing lost

`scripts/live-shell-smoke.cjs`:
- new `SHOTS`, `VIEWPORTS`, `SCHEMES` constants and `require('node:fs')`;
- after the cursor-filter block: two `+N ticks` clicks (100 ticks each) so the returned
  event window (limit 256) starts after tick 0; assert `oldest_returned > 0`; `]` then
  Shift+`[`; assert the chip names `(oldest N)`, the hash tick is exactly `N-1`, the
  Overview count repeats the same notice, the count never says `0 records`, and Shift+`]`
  returns into the window; assert `posts.length` unchanged by cursor stepping;
- four top-bar-notice screenshots (both sizes, both schemes) by reopening
  `?mode=live#tab=overview&tick=<oldest-1>`, asserting no page errors per shot;
- summary JSON gains `shift_bracket_step`, `cursor_window_notice`, `oldest_returned`,
  `screenshots`; existing fields and every existing assertion are unchanged.

`scripts/replay-shell-smoke.cjs`:
- `OUT` moved from `/tmp/opencode/ux4-ux-replay-shell-shots` to
  `/tmp/opencode/ux5-ux-cursor-replay-shots` (the round-5 brief);
- new functional block after “Previous moves back one frame”: `.` advances one frame and
  the cursor chip follows; `,` steps back; space starts playback (frame advances on its
  own, `Pause replay` pressed state) and space pauses it (frame frozen after 1500 ms);
  slider to frame 1, then `]` skips the three frames repeating tick 0 to the first
  different tick, `[` returns to the previous different tick, and a `[` at the left edge
  leaves the frame; tab stays Inspector only; `replay.json` request count unchanged;
- asserts the top bar text names Space/period/comma/brackets/cursor;
- one element screenshot of `header.topbar` per viewport/scheme;
- summary JSON gains `playback_shortcuts` and `playback_frames`; all previous fields and
  assertions remain.

## Design decisions

1. **Shift is not “a modified key”.** `resolveShortcut` keeps treating Ctrl/Meta/Alt as
   browser-owned (unchanged), but `shiftKey` is now read explicitly: Shift+bracket is a
   cursor step. The new shortcut is `{ kind: 'cursor-step', ticks: ±1 }`, never a runtime
   `step`, so it is presentation-only and cannot submit a command.
2. **`stepCursor(current, delta, latest)`** clamps to `0..latest` and, with no cursor,
   starts at the same edges `moveCursor` uses for recorded ticks (`0` forward, `latest`
   backward). An unknown `latest` leaves the cursor alone instead of inventing tick 0.
3. **One notice string.** `cursorWindowNotice(cursor, windowMin)` is the only source of the
   sentence; `cursorCountText` takes an optional `windowMin` (default `null`, so every old
   call site keeps its exact text) and the components print the same value.
4. **“Older than the window” is a distinct state from “outside the window”.**
   `personEventsAtCursor` now returns `olderThanWindow`, and `PersonInspector` renders the
   boundary notice first, then the existing newer-than-window branch. The older notice also
   says “outside the recorded event window”, so the pre-existing assertion
   `toContain('outside the recorded event window')` stays true without editing the test.
5. **One notice prop, one line per panel.** `LiveSimulation` computes `eventWindowMin` and
   `cursorNotice` once and passes them to `LiveTopBar`, `CursorFilterToggle`, `EconomyTab`
   → `EconomyPanel`, `InstitutionsPanel`, `ScheduledWorkPanel` and `EventsTab`. Each panel
   renders it in the status line it already had (`Showing records …` → the boundary +
   “This filter can only show records the returned window still carries”), and `EventsTab`
   also replaces its single “No event is recorded at tick T” empty state.
6. **Replay playback ownership moved up.** The timer used to live in `ReplayTimeline`;
   with space as a shortcut there would have been two producers. `App.vue` now owns
   `playing` + the 1200 ms timer, stops at the last frame, restarts from frame 1 when
   replaying from the last frame, and stops on unload/document change. `ReplayTimeline` is
   a controlled renderer (`playing` prop, `toggle` emit) that keeps every existing
   accessible name (`Previous`, `Next`, `Replay`/`Pause replay`, `Frame position`).
7. **Replay key resolver.** `resolveReplayAction` maps the keys itself and reuses the new
   `shortcutBlocked(event)` guard exported from `liveView.ts`, so both shells ignore typing
   and browser-modified keys through exactly one implementation. `.`/`,` are *frames* in
   replay while `[`/`]` are *ticks-that-differ*: recorded frames repeat ticks (the export
   has `0,0,0,0,10,10,13,13,14,20,20,20,30`), so frame and tick stepping must be separate
   keys, as the plan says.
8. **The frame tick is the cursor.** The replay bar renders `Cursor: tick <frame.tick>`
   rather than storing a second value that could disagree with the frame.
9. **Discoverability.** The live shell had no hint for the new Shift keys (`LiveTabs.vue`
   is not an owned file). `LiveSimulation` renders a one-line `<kbd>` hint under the top
   bar with tokens only (`--mono`, `--line`, `--ink-muted`). The replay keys are listed in
   both the top bar and the tab hint via the exported `REPLAY_SHORTCUTS`.
10. **Screenshots live in the smoke scripts** because those are the two scripts part B owns;
    they already drive a real browser, so no new script or dependency was added.

## Data gaps (host/data contracts, not fixed here)

- **Older events are not fetchable.** The snapshot returns at most 256 events
  (`MAX_RECENT_EVENTS`); the browser cannot page further back. Fetching older events
  remains the data contract for the next round, as the plan states. The UI now says so
  instead of reporting zero.
- **No per-person history.** `PersonInspector` still shows current-snapshot needs; the
  cursor only filters recorded events and never reconstructs state at a tick.
- **No event window in the replay export.** `replay.json` frames carry ticks but no runtime
  event window, so replay cursor work is frame/tick only.
- **No calendar.** The live bar still shows `day`/`hour` as unknown (`null`); untouched.
- `tabCursorCounts` counts only the returned window, so for a pre-window cursor the honest
  answer is the notice, not a number — there is no count to show.

## Known gaps

- The per-group empty states inside `EconomyPanel` (“No ledger entry is recorded at tick T
  …”), `InstitutionsPanel` (“No membership record at tick T …”) and `ScheduledWorkPanel`
  still use their old wording under the new top-of-panel notice. The plan allowed editing
  “only the line in each component that renders it”, so I changed the single top status line
  per component and left the many per-group lines; the notice directly above them states
  that only the returned window can be shown. If the coordinator wants each group to repeat
  the boundary, that is ~15 more one-line edits in files part B only partly owns.
- `LiveTabs.vue`’s shortcut hint (not an owned file) still says only “brackets to move the
  tick cursor”; Shift+brackets are named in the new `LiveSimulation` hint instead.
- Cursor stepping stops at the oldest *returned* tick going down only at 0, so within
  `0..windowMin-1` the counts are notices by design; stepping cannot produce a number there
  because the window has no records to count.
- The Shift+`[` step in `smoke:shell` needs a full 256-event window; it pumps 200 ticks
  first (asserting `oldest_returned > 0`), which adds a few seconds to that smoke.
- The replay `.`/`,` keys mean “frame” in replay and “one simulation tick” in live. That is
  the plan’s intent (recorded frames are the replay’s unit) and is stated in both hints, but
  it is a deliberate cross-viewer difference.

## Token or shared-component change needed but not made

- **None required.** No new design token: the notice uses the existing `--state-unknown`
  (already the unknown-value token in `PersonInspector`), and the new keycaps use `--mono`,
  `--line`, `--ink-muted` and the existing `4px` radius pattern from `ReplayTabs`.
  `theme.test.ts` (raw-colour guard + WCAG AA token checks) and the contrast tests pass
  untouched.
- `styles.css`, `LiveTabs.vue`, `CursorTick.vue`, `StateChip.vue`, `AppHeader.vue`,
  `package.json`, `crates/`, `docs/` and the root Cargo files were not touched. No
  dependency was added. `shortcutBlocked` was added to `liveView.ts` (an owned file) rather
  than exporting a new shared helper from a non-owned module.
