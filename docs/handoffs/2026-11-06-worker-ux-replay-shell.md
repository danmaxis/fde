# Worker report — UX round 4, part B (`ux-replay-shell`)

- Worktree: `/home/ai-debian/orca/workspaces/fde/ux-replay-shell`
- Branch: `Danilo/ux-replay-shell` (not pushed)
- Base: `d94918a`
- Plan: `docs/plans/2026-11-06-live-ui-ux-round4.md`, section B
- Commits:
  - `6e1fec2` `feat(lab-ui): replay tab shell with sticky timeline and hash state`
  - `e4c415c` `test(lab-ui): replay shell static-server smoke and screenshots`
  - `001888c` `test(lab-ui): check console errors on every replay screenshot page`

Agent completion is not coordinator acceptance. The one visible cross-worker dependency is the
Scheduled work panel's light-theme surfaces (part A's file); see Known gaps.

## Per-item status

| Plan B item | Status | Commit | Tests / evidence |
|---|---|---|---|
| 1. Tab shell: live-style top bar and tabs, recorded-data tabs only, tab+frame in hash, 1–5 shortcuts | Done | `6e1fec2` | `src/model/replayShell.test.ts` 11 tests; `ReplayTabs.test.ts` 3; `ReplayTopBar.test.ts` 3; `smoke:replay` |
| 2. Sticky timeline: slider and play/step controls in the sticky bar, frame and tick always shown | Done | `6e1fec2` | `ReplayTopBar.test.ts` (range, Previous/Next/Replay, Tick/Frame/`/ 3`) and `smoke:replay` frame 7→8→13 |
| 3. Tokens only in B's files | Done | `6e1fec2` | grep for `rgba(`, `rgb(`, `hsl(`, hex in the ten owned files: no matches |
| 4. `scripts/replay-shell-smoke.cjs` (`npm run smoke:replay`), static server, six assertions | Done | `e4c415c`, `001888c` | 7 of 7 runs PASS (three required, plus final three-run and artifact reruns) |

No existing test or smoke assertion was edited, removed or weakened. No `styles.css`, live smoke,
`crates/`, `docs/`, root Cargo file, `AGENTS.md` or `IMPLEMENTATION.md` change.

## RED → GREEN (verbatim)

RED, after writing the three new tests and before any implementation:

```
 FAIL  src/components/ReplayTabs.test.ts [ src/components/ReplayTabs.test.ts ]
Error: Cannot find module './ReplayTabs.vue' imported from /home/ai-debian/orca/workspaces/fde/ux-replay-shell/lab/replay/src/components/ReplayTabs.test.ts
 ❯ src/components/ReplayTabs.test.ts:5:1

 FAIL  src/components/ReplayTopBar.test.ts [ src/components/ReplayTopBar.test.ts ]
Error: Cannot find module './ReplayTopBar.vue' imported from /home/ai-debian/orca/workspaces/fde/ux-replay-shell/lab/replay/src/components/ReplayTopBar.test.ts
 ❯ src/components/ReplayTopBar.test.ts:5:1

 FAIL  src/model/replayShell.test.ts [ src/model/replayShell.test.ts ]
Error: Cannot find module './replayShell' imported from /home/ai-debian/orca/workspaces/fde/ux-replay-shell/lab/replay/src/model/replayShell.test.ts
 ❯ src/model/replayShell.test.ts:3:1

 Test Files  3 failed (3)
      Tests  no tests
   Start at  00:09:46
   Duration  231ms
```

GREEN, after implementing `replayShell.ts`, `ReplayTabs.vue`, `ReplayTopBar.vue` and
`ReplayTimeline.vue`:

```
 ✓ src/model/replayShell.test.ts (11 tests) 10ms
 ✓ src/components/ReplayTabs.test.ts (3 tests) 9ms
 ✓ src/components/ReplayTopBar.test.ts (3 tests) 10ms

 Test Files  3 passed (3)
      Tests  17 passed (17)
   Start at  00:10:38
   Duration  542ms
```

One typecheck-only authoring fix happened before GREEN: the third synthetic frame in
`ReplayTopBar.test.ts` was missing the required `tick` (`TS2741`). I added `tick: 30`; no
assertion changed. It was a fixture error, not a behavioural RED.

## Verification (exact outputs)

### Baseline, before the first change

`node_modules/` was absent in the fresh worktree, so `npm ci` (lockfile unchanged) ran first.

```
$ npm test
 Test Files  34 passed (34)
      Tests  537 passed (537)
   Start at  00:08:12
   Duration  4.05s
```

### Final, after all changes

```
$ npm test
 Test Files  37 passed (37)
      Tests  554 passed (554)
   Duration  1.78s

$ npm run typecheck
> vue-tsc --noEmit          (exit 0, no diagnostics)

$ npm run build
dist/index.html                     0.46 kB │ gzip:   0.30 kB
dist/assets/index-gZ7rDWkz.css     77.50 kB │ gzip:  11.93 kB
dist/assets/index-UhlPQqhw.js     380.49 kB │ gzip: 116.09 kB
dist/assets/phaser-8ZQ-gQJL.js  1,194.43 kB │ gzip: 318.49 kB
✓ built in 1.14s
```

### Live smokes

Environment: `FDE_SERVER=/home/ai-debian/projects/fde/target/debug/fde-server`,
`FDE_CHROMIUM_EXECUTABLE=~/.cache/ms-playwright/chromium_headless_shell-1223/chrome-headless-shell-linux64/chrome-headless-shell`.
`cargo build` was not run, per the brief. This worktree has no `target/`, so `smoke:live` and
`smoke:daily-life` (which spawn `target/debug/fde-cli` for hash parity) were additionally given
`FDE_CLI=/home/ai-debian/projects/fde/target/debug/fde-cli`. Their first attempts without it
failed with `spawnSync ... fde-cli ENOENT` / `null !== 0`; they pass with the prebuilt CLI.

```
smoke:live        exit=0
{"status":"PASS","canvas":true,"map_navigation_mutations":0,"tick_after_step":1,"reset_population":101,"reset_identity_rotated":true,"cli_hash_equal":true,"map_source":"generated.v1","page_errors":[]}

smoke:fde15       exit=0
{"status":"PASS","scenario":"laboratory-fde15","commands_applied":13,"final_tick":14,"commander_restored":true,"deputy_service_ended":true,"resupply_ledger_rows_visible":2,"page_errors":[]}

smoke:connected   exit=0
{"status":"PASS","scenario":"laboratory-fde15","map":{"width":24,"height":24,"facilities":3},"journey_arrived_once":true,"created_contract":2,"dispatched_contract":1,"delayed_delivery_tick":5,"conserved_power":3000,"conserved_wage":8000,"rejected_commands":1,"autonomous_decisions":62,"post_resupply_production":true,"final_tick":16,"map_navigation_mutations":0,"page_errors":[]}

smoke:daily-life  exit=0
{"status":"PASS","kind":"daily_life","tick":24,"population":30,"completed":586,"by_kind":{"seek_safety":77,"wellbeing":53,"eat":60,"comfort":81,"rest":90,"socialize":83,"work":127,"purchase_food":15},"activity_pagination":true,"cli_hash_equal":true,"navigation_mutations":0,"page_errors":[]}

smoke:shell       exit=0
{"status":"PASS","tabs":7,"deep_link":true,"ignored_in_field":true,"space_toggle":true,"period_step":true,"modified_key_ignored":true,"navigation_mutations":0,"page_errors":[]}

smoke:map-inert   exit=0
{"status":"PASS","check":"PT-10 UI inertness","invariant":"map, zoom, filters and views produce no institutional command","paused_throughout":true,"before":{"tick":12,"state_version":1,"state_hash":"df37452f2bcd1d4f90e2b04756c66a9bb5bb9b6eb97a0580cdd6e279b605b070"},"after":{"tick":12,"state_version":1,"state_hash":"df37452f2bcd1d4f90e2b04756c66a9bb5bb9b6eb97a0580cdd6e279b605b070"},...,"non_get_api_requests":0,"page_errors":[]}
```

### `smoke:replay`, three times (plus the final-artifact rerun)

All runs are identical at the summary level (three required runs, one after the final build, then
three more after the screenshot-page console check):

```
run 1 (exit=0)
{"status":"PASS","check":"replay shell","tabs":["Overview","Accounts","Inspector","Scheduled work","Evidence"],"hash_round_trip":true,"shortcuts":["1","2","3","4","5"],"frames_moved":[7,8,13],"non_get_requests":0,"replay_requests":6,"api_requests":0,"horizontal_overflow_390":false,"console_errors":[],"page_errors":[],"screenshots":20,"out":"/tmp/opencode/ux4-ux-replay-shell-shots"}

run 2 (exit=0)  ... identical PASS line ...
run 3 (exit=0)  ... identical PASS line ...
run 4 after the final `npm run build` (exit=0) ... identical PASS line ...
```

A further three runs after `001888c` (console errors are now asserted on every screenshot page,
not only the functional page) produced the same PASS line three times.

The smoke asserts every tab renders, the tab+frame hash round-trips through a reload and a deep
link, Previous/Next/the slider move frames and the tick readout follows, no non-GET request is
made, only static assets plus `replay.json` are fetched, no horizontal scroll at 390 px, and no
page/console errors.

### Screenshots

20 PNGs in `/tmp/opencode/ux4-ux-replay-shell-shots/`, one per tab × viewport × scheme:

```
replay-{overview,accounts,inspector,scheduled-work,evidence}-{1440x900,390x844}-{dark,light}.png
```

Playwright used `colorScheme: 'dark'` and `'light'` explicitly; no PNG of another type is written.
The light Overview, Accounts, Inspector and Evidence tabs are readable; the light Scheduled work
tab still shows part A's hard-coded dark panel (see Known gaps).

## Every smoke and test edit

- **New test** `src/model/replayShell.test.ts` (11 tests): tab order/labels, digit map, hash
  parse/fallback/clamp/round-trip, shortcut guards (field, modifier, live-only digits, playback
  keys).
- **New test** `src/components/ReplayTabs.test.ts` (3 tests): five tabs and labels, only one
  `aria-selected` with correct `id`/`aria-controls`, 1–5 hint.
- **New test** `src/components/ReplayTopBar.test.ts` (3 tests): Tick/Frame/`/ 3` readout, slider
  and Previous/Next/Replay, SCRIPTED REPLAY provenance.
- **New smoke** `scripts/replay-shell-smoke.cjs` (`npm run smoke:replay`). It also captures the 20
  screenshots; no separate `ux4-shots.cjs` was added because only the smoke was in B's owned list.
  `001888c` added a console-error assertion on every screenshot page (the smoke only gained steps).
- **`package.json`**: exactly one added line, `"smoke:replay": "node scripts/replay-shell-smoke.cjs"`.
- No existing test file, existing smoke, or assertion was modified. No smoke lost a step.

## Design decisions

1. **`ReplayTabs.vue` instead of editing `LiveTabs.vue`.** `LiveTabs` reads the module constants
   `LIVE_TABS`/`LIVE_TAB_LABELS`/`TAB_DIGITS`; it has no tab-list prop. The plan says to add a
   new component instead of editing it, so `ReplayTabs` mirrors its markup, classes and ARIA
   contract for the five recorded-data tabs. `LiveTabs.vue`, `Bar.vue` and `StateChip.vue` are
   untouched.
2. **Hash shape `#tab=<slug>&frame=<1-based>`.** `frame` matches the visible "Frame N / M", is
   always written (never implied), is clamped into the recorded range, and an unknown tab falls
   back to Overview. Frame 0 is never produced; a malformed or negative value becomes frame 1.
3. **Shortcuts reuse the live guards.** `resolveReplayShortcut` defers to `resolveShortcut` for
   field-focus, content-editable and Ctrl/Meta/Alt filtering, then maps only digits `1`–`5` to
   replay tabs. `6`/`7` (live Events/Debug) and space/period/brackets do nothing in replay.
4. **Sticky bar composition.** `ReplayTopBar.vue` (new) is the sticky header: scenario, SCRIPTED
   REPLAY badge, tick, frame/total, frame id, provenance line and the controls. `ReplayTimeline.vue`
   (owned) was rewritten from a long page section into the compact slider/Previous/Next/Replay
   cluster inside that header. `AppHeader.vue` was slimmed to the masthead and notice; its old
   Tick/Frame block was removed because the sticky bar now owns that readout (no value lost: frame
   id is in the bar, scenario note in the masthead).
5. **The 13-frame list left the timeline.** A list of every frame cannot live inside a sticky bar.
   Every frame is still reachable by slider, Previous and Next, and the current frame's title and
   description remain in the Evidence tab. If the coordinator wants the browsable list back, it
   belongs inside the Overview tab, not the bar.
6. **Five `v-show` tabpanels**, mirroring the live shell's one-visible-panel pattern, with
   `role=tabpanel`, `aria-labelledby=panel-<slug>-heading`, and focus moved to the panel `h1` on
   tab change. Panel ids are `panel-overview|accounts|inspector|scheduled-work|evidence`.
7. **Read-only contract unchanged.** The only fetch is still `GET replay.json`; tab/frame changes
   use `history.replaceState`, not navigation requests. `smoke:replay` records every static-server
   request and asserts all methods are GET and no `/api/` path is touched.
8. **Tokens.** B's files now use only declarations from `styles.css` (plus `color-mix()` over those
   tokens, the pattern `LiveTopBar` already uses) for surfaces, state borders and tints. No
   `styles.css` edit. Panel surfaces use `--navy-800`, rows `--navy-750`, sunken JSON `--navy-900`;
   teal/danger/amber/ok borders use `color-mix(... transparent)`.
9. **Selection stays in memory.** The plan requires only tab and frame in the hash. The selected
   account/person survives frame changes, as before, and resets on reload.
10. **Screenshots live in the smoke.** They are produced on every run (20 files) so the required
    evidence is reproducible with one command.

## Token / shared-component changes needed but not made

- A generic `tabs`/`labels`/`digits` prop on `LiveTabs.vue` would let replay reuse it directly;
  B created `ReplayTabs.vue` instead, per the plan's escape hatch.
- A new `--surface-panel` token, plus part A's planned `--surface-sunken` and `--surface-overlay`,
  would express the panel/row/sunken hierarchy without aliasing `--navy-800/750/900`. B did not
  add them because B may not edit `styles.css`.
- `ScheduledWorkPanel.vue` still has raw `rgba(...)` surfaces; it is part A's file. Its light
  theme must come from A's tokenisation.

## Data gaps

- The replay export carries World snapshots plus per-frame evidence, **no runtime event window
  and no tick cursor**. The Scheduled work tab states this in a lead sentence and therefore shows
  no event rows; it never claims the World is event-free.
- No calendar day/hour exists in the export; the replay bar shows tick and frame only.
- Non-selected frames' titles/descriptions are not visible without selecting them (the old list
  showed them; see design decision 5).
- Frame `f00-opening` records no contracts or shipments; the Inspector shows the existing honest
  "No … recorded" states rather than zeros.
- No per-person history exists; the Inspector reports the selected frame's snapshot, as before.

## Known gaps

- **Cross-worker:** the light-theme Scheduled work tab is unreadable until part A tokenises
  `ScheduledWorkPanel.vue`. The dark theme and all other replay tabs are correct now.
- The top bar follows `LiveTopBar`'s responsive rule and becomes `position: static` at ≤700 px, so
  on phones the tick/frame scroll away with the page. Desktop keeps the sticky bar and readout.
- Replay implements only the `1`–`5` shortcuts (the plan's requirement). Space/period and `[`/`]`
  do nothing; there is no tick cursor in recorded mode.
- Replay playback uses the pre-existing fixed 1 200 ms interval; there is no speed control.
- `smoke:replay` requires a prior `npm run build` (it asserts `dist/index.html` and
  `dist/replay.json` exist) and writes 20 full-page PNGs per run.
- Selected account/person are not part of the URL hash (only tab and frame are specified).
- `smoke:live` and `smoke:daily-life` need `FDE_CLI` pointing at a prebuilt `fde-cli` in this
  worktree because `cargo build` was prohibited and the worktree has no `target/`.
