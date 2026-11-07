# Worker report — UX round 4, part A (`ux-theme-debug`)

Branch `Danilo/ux-theme-debug`, base `d94918a`. Scope: section A of
`docs/plans/2026-11-06-live-ui-ux-round4.md` (theme tokens, contrast, short Debug
tab, at-cursor record filter). Part B's files and plan are untouched.

Commit (one commit, so every commit on the branch is green; the work was
developed in three logical steps that share files and cannot be split into
green commits):

| Commit | Subject |
|---|---|
| `060f2db` | `feat(lab-ui): readable themes, a short Debug tab and an at-cursor record filter` |

Not pushed. `WORKER_REPORT.md` stays untracked. `crates/`, `docs/`, the root
Cargo files, `AGENTS.md`, `IMPLEMENTATION.md` and `package.json` are unchanged;
no dependency was added.

## Per-item status

| Plan item | Status | Commit | Tests |
|---|---|---|---|
| A1. Theme tokens only; surface tokens; no raw colour in `<style>` | done | `060f2db` | `src/components/theme.test.ts` (raw-colour guard, style-chip ground) |
| A2. AA contrast test for ink × surface and chip text × chip ground | done | `060f2db` | `theme.test.ts` (contrast, token parity, map tokens) |
| A3. Short Debug tab: collapsed, sized, copyable raw dumps; identity visible | done | `060f2db` | `src/model/rawDump.test.ts`, `src/components/RawDump.test.ts` |
| A4. "Only records at cursor" for Economy, Institutions, Events (before pagination, in the hash, unknown counted, cleared with the cursor) | done | `060f2db` | `tickCursor.test.ts` (+5), `liveView.test.ts` (+1), `CursorFilterToggle.test.ts`, `EconomyPanel.test.ts` (+3), `ScheduledWorkPanel.test.ts` (+3), `InstitutionsPanel.test.ts` (+3), `EventsTab.test.ts` (+4), `smoke:shell` step |

Verified Debug height at tick 12, 1440 px (`document.body.scrollHeight`, round-1
method): **13 069 px before, 912 px after** (target ≤ 2 500 px).

## RED → GREEN (verbatim)

### Theme guard and contrast — `npx vitest run src/components/theme.test.ts`

RED (before any change):

```
 ❯ src/components/theme.test.ts (11 tests | 9 failed) 18ms
   ❯ theme tokens only (2)
     × keeps every owned component style block free of raw colours 9ms
     × keeps the shared state chip on a named surface, not a raw ground 1ms
   ❯ theme contrast (9)
     ✓ defines the same tokens for the media and attribute light themes 1ms
     ✓ defines every colour token in all three theme blocks 2ms
     × defines the surface tokens the panels layer on 1ms
     × keeps ink tokens at AA on every surface in the dark theme 0ms
     × keeps state-chip text at AA on the chip ground in the dark theme 1ms
     × keeps ink tokens at AA on every surface in the light (media) theme 0ms
     × keeps state-chip text at AA on the chip ground in the light (media) theme 1ms
     × keeps ink tokens at AA on every surface in the light (attribute) theme 0ms
     × keeps state-chip text at AA on the chip ground in the light (attribute) theme 0ms

AssertionError: expected [ …(31) ] to deeply equal []
+   "ActivityPanel.vue:5: .hint { margin: 0; color: var(--ink-muted, #8fa3b8); ... }",
+   "EconomyPanel.vue:7: background: rgba(16, 28, 45, 0.7);",
+   "EconomyPanel.vue:90: background: rgba(8, 15, 26, 0.45);",
+   "EconomyPanel.vue:97: background: rgba(4, 10, 18, 0.45);",
+   "EconomyPanel.vue:175: border-color: rgba(111, 202, 143, 0.35);",
+   "EconomyPanel.vue:181: border-color: rgba(247, 192, 92, 0.4);",
+   "EconomyPanel.vue:187: border-color: rgba(226, 99, 95, 0.45);",
+   "EconomyPanel.vue:292: background: rgba(4, 10, 18, 0.75);",
+   "InstitutionsPanel.vue:7: background: rgba(16, 28, 45, 0.7);",
+   "InstitutionsPanel.vue:91: background: rgba(8, 15, 26, 0.45);",
+   "InstitutionsPanel.vue:97: background: rgba(4, 10, 18, 0.45);",
+   "InstitutionsPanel.vue:239: border-color: rgba(111, 202, 143, 0.35);",
+   "InstitutionsPanel.vue:246: border-color: rgba(247, 192, 92, 0.4);",
+   "InstitutionsPanel.vue:254: border-color: rgba(226, 99, 95, 0.45);",
+   "InstitutionsPanel.vue:265: border-color: rgba(247, 192, 92, 0.4);",
+   "InstitutionsPanel.vue:352: background: rgba(4, 10, 18, 0.75);",
+   "LabTileMap.vue:2: .lab-map-canvas { ... background: #101c2d; ... }",
+   "ScheduledWorkPanel.vue:7: background: rgba(16, 28, 45, 0.7);",
+   "ScheduledWorkPanel.vue:70: background: rgba(8, 15, 26, 0.45);",
+   "ScheduledWorkPanel.vue:149: border-color: rgba(111, 202, 143, 0.35);",
+   "ScheduledWorkPanel.vue:155: border-color: rgba(247, 192, 92, 0.4);",
+   "ScheduledWorkPanel.vue:162: border-color: rgba(226, 99, 95, 0.45);",
+   "ScheduledWorkPanel.vue:178: border-color: rgba(226, 99, 95, 0.45);",
+   "ScheduledWorkPanel.vue:183: border-color: rgba(247, 192, 92, 0.4);",
+   "ScheduledWorkPanel.vue:283: border-color: rgba(247, 192, 92, 0.4);",
+   "ScheduledWorkPanel.vue:290: background: rgba(4, 10, 18, 0.75);",
+   "TrendChart.vue:63: border: 1px dashed rgba(247, 192, 92, 0.35);",
+ ]

FAIL  src/components/theme.test.ts > theme contrast > defines the surface tokens the panels layer on
- [ "--surface-inset", "--surface-overlay", "--surface-page", "--surface-panel", "--surface-raised", "--surface-sunken" ]
+ []

FAIL  src/components/theme.test.ts > theme contrast > keeps ink tokens at AA on every surface in the dark theme
AssertionError: expected 0 to be greater than 0
```

GREEN (after adding the surface palette, the light muted-ink fix, the token
replacements and the map palette):

```
 ✓ src/components/theme.test.ts (12 tests) 14ms
 Test Files  1 passed (1)
      Tests  12 passed (12)
```

The light theme's `--ink-muted` was the real contrast defect: `#61748a` on
`--surface-inset` is **3.94:1**. It is now `#4a5c72`, worst case **5.39:1**.

### `rawDump` size helpers — `npx vitest run src/model/rawDump.test.ts`

RED:

```
 FAIL  src/model/rawDump.test.ts [ src/model/rawDump.test.ts ]
Error: Cannot find module './rawDump' imported from .../src/model/rawDump.test.ts
 ❯ src/model/rawDump.test.ts:3:1
     3| import { dumpBytes, dumpSizeText } from './rawDump'
 Test Files  1 failed (1)
      Tests  no tests
```

GREEN:

```
 ✓ src/model/rawDump.test.ts (2 tests) 3ms
 Test Files  1 passed (1)
      Tests  2 passed (2)
```

### `RawDump` markup — `npx vitest run src/components/RawDump.test.ts`

RED:

```
 FAIL  src/components/RawDump.test.ts [ src/components/RawDump.test.ts ]
Error: Cannot find module './RawDump.vue' imported from .../src/components/RawDump.test.ts
 Test Files  1 failed (1)
      Tests  no tests
```

GREEN:

```
 ✓ src/components/RawDump.test.ts (5 tests) 11ms
 Test Files  1 passed (1)
      Tests  5 passed (5)
```

One of the new tests was corrected before it ever passed: SSR escapes JSON
quotes (`&quot;`), so the content assertion now expects the escaped text. No
passing assertion was weakened.

### Cursor filter helpers — `npx vitest run src/model/tickCursor.test.ts`

RED:

```
 FAIL  src/model/tickCursor.test.ts > filtering records at the cursor > ...
TypeError: filterAtCursor is not a function
TypeError: filterRecordsAtCursor is not a function
TypeError: hiddenUnknownText is not a function
 Test Files  1 failed (1)
      Tests  5 failed | 15 passed (20)
```

GREEN:

```
 ✓ src/model/tickCursor.test.ts (20 tests) 38ms
 Test Files  1 passed (1)
      Tests  20 passed (20)
```

### Hash state — `npx vitest run src/model/liveView.test.ts`

RED:

```
 FAIL  src/model/liveView.test.ts > view hash routing > round-trips the only-at-cursor filter through the same hash
AssertionError: expected '#tab=economy&tick=12' to be '#tab=economy&tick=12&onlyAtCursor=1'
 Test Files  1 failed (1)
      Tests  1 failed | 16 passed (17)
```

GREEN:

```
 ✓ src/model/liveView.test.ts (17 tests) 9ms
 Test Files  1 passed (1)
      Tests  17 passed (17)
```

### Toggle component — `npx vitest run src/components/CursorFilterToggle.test.ts`

RED:

```
 FAIL  src/components/CursorFilterToggle.test.ts [ src/components/CursorFilterToggle.test.ts ]
Error: Cannot find module './CursorFilterToggle.vue' ...
 Test Files  1 failed (1)
      Tests  no tests
```

GREEN:

```
 ✓ src/components/CursorFilterToggle.test.ts (3 tests) 10ms
 Test Files  1 passed (1)
      Tests  3 passed (3)
```

### Economy ledger filter — `npx vitest run src/components/EconomyPanel.test.ts`

RED:

```
 × keeps only ledger rows recorded at the cursor, before pagination 9ms
 × says how many records with an unknown tick the filter hid 5ms
 Test Files  1 failed (1)
      Tests  2 failed | 26 passed (28)
```

GREEN:

```
 ✓ src/components/EconomyPanel.test.ts (28 tests) 336ms
 Test Files  1 passed (1)
      Tests  28 passed (28)
```

### Scheduled work filter — `npx vitest run src/components/ScheduledWorkPanel.test.ts`

RED, obtained by restoring the pre-change component from `HEAD` and re-running
the new tests (the component had already been edited):

```
 × hides receipts and events recorded at another tick 8ms
 × reports records whose tick the snapshot does not record 6ms
AssertionError: expected '<section class="panel" ...' not to contain 'data-cursor="false"'
AssertionError: expected '<section class="panel" ...' to contain '1 record with unknown tick hidden'
 Test Files  1 failed (1)
      Tests  2 failed | 5 passed (7)
```

GREEN:

```
 ✓ src/components/ScheduledWorkPanel.test.ts (7 tests) 44ms
 Test Files  1 passed (1)
      Tests  7 passed (7)
```

### Institutions filter — `npx vitest run src/components/InstitutionsPanel.test.ts`

RED:

```
 × keeps the records at the cursor and hides the other ticks 24ms
 × says how many records with an unknown tick the filter hid 8ms
 × keeps every record while the filter is off 13ms
AssertionError: expected '<section class="panel" ...' to contain 'Showing records recorded at tick 9'
AssertionError: expected '<section class="panel" ...' to match /\d+ records? with unknown tick hidden/
AssertionError: expected 42 to be greater than 42
 Test Files  1 failed (1)
      Tests  3 failed | 17 passed (20)
```

GREEN:

```
 ✓ src/components/InstitutionsPanel.test.ts (20 tests) 239ms
 Test Files  1 passed (1)
      Tests  20 passed (20)
```

### Events filter — `npx vitest run src/components/EventsTab.test.ts`

RED:

```
 × keeps the timeline rows recorded at the cursor 13ms
 × states the tick it shows and the unknown-tick rows it hid 5ms
 × says the cursor tick recorded nothing instead of claiming none exist 1ms
AssertionError: expected '<div class="events" onlyatcursor="tru…' not to contain 'Ana decided at four'
AssertionError: expected '<div class="events" onlyatcursor="tru…' to contain 'Showing events recorded at tick 5'
AssertionError: expected '<div class="events" onlyatcursor="tru…' to contain 'No event is recorded at tick 5'
 Test Files  1 failed (1)
      Tests  3 failed | 1 passed (4)
```

GREEN:

```
 ✓ src/components/EventsTab.test.ts (4 tests) 11ms
 Test Files  1 passed (1)
      Tests  4 passed (4)
```

## Verification outputs

Baseline, before the first change (`npm test`): **34 files, 537 passed** (the
expected count).

Final, from `lab/replay`:

```
### npm test
 Test Files  39 passed (39)
      Tests  578 passed (578)
   Duration  1.86s

### npm run typecheck
npm run vue-tsc --noEmit      (exit 0, no diagnostics)

### npm run build
✓ 149 modules transformed.
✓ built in 1.07s
```

`cargo build` was not run (`crates/` unchanged). Server, CLI and browser came
from the prebuilt target:

```
export FDE_SERVER=/home/ai-debian/projects/fde/target/debug/fde-server
export FDE_CLI=/home/ai-debian/projects/fde/target/debug/fde-cli   # needed by smoke:live/daily-life/fde15
export FDE_CHROMIUM_EXECUTABLE=$(ls ~/.cache/ms-playwright/chromium_headless_shell-1223/*/chrome-headless-shell)
```

Smokes (exact PASS lines):

```
smoke:live
{"status":"PASS","canvas":true,"map_navigation_mutations":0,"tick_after_step":1,"reset_population":101,"reset_identity_rotated":true,"cli_hash_equal":true,"map_source":"generated.v1","page_errors":[]}

smoke:fde15
{"status":"PASS","scenario":"laboratory-fde15","commands_applied":13,"final_tick":14,"commander_restored":true,"deputy_service_ended":true,"resupply_ledger_rows_visible":2,"page_errors":[]}

smoke:connected
{"status":"PASS","scenario":"laboratory-fde15","map":{"width":24,"height":24,"facilities":3},"journey_arrived_once":true,"created_contract":2,"dispatched_contract":1,"delayed_delivery_tick":5,"conserved_power":3000,"conserved_wage":8000,"rejected_commands":1,"autonomous_decisions":62,"post_resupply_production":true,"final_tick":16,"map_navigation_mutations":0,"page_errors":[]}

smoke:daily-life
{"status":"PASS","kind":"daily_life","tick":24,"population":30,"completed":586,"by_kind":{"seek_safety":77,"wellbeing":53,"eat":60,"comfort":81,"rest":90,"socialize":83,"work":127,"purchase_food":15},"activity_pagination":true,"cli_hash_equal":true,"navigation_mutations":0,"page_errors":[]}

smoke:shell
{"status":"PASS","tabs":7,"deep_link":true,"ignored_in_field":true,"space_toggle":true,"period_step":true,"modified_key_ignored":true,"cursor_filter":true,"navigation_mutations":0,"page_errors":[]}

smoke:map-inert
{"status":"PASS","check":"PT-10 UI inertness",...,"paused_throughout":true,"before":{"tick":12,"state_version":1,"state_hash":"df37452f..."},"after":{"tick":12,"state_version":1,"state_hash":"df37452f..."},"non_get_api_requests":0,"page_errors":[]}
```

Copy was checked in the browser with `clipboard-write`/`clipboard-read` granted
(headless Chromium, Debug tab, tick 0): clicking Copy on "Raw recorded events"
left the disclosure closed (`openBefore=false`, `openAfter=false`), the status
said "Copied", and the clipboard held exactly the rendered text (`[]`, 2 bytes).

### Heights at tick 12, 1440 px (`document.body.scrollHeight`, round-1 method)

| Tab | Before | After |
|---|---|---|
| Overview | 1 711 | 1 711 |
| Map | 1 427 | 1 427 |
| People | 5 103 | 5 103 |
| Economy | 900 | 900 |
| Institutions | 4 682 | 4 737 |
| Events | 1 366 | 1 420 |
| **Debug** | **13 069** | **912** |

Institutions and Events grew by the visible filter toggle and its note (55 px /
54 px). No tab overflows horizontally at 390 px (`overflow=none` for all seven).

`scripts/ux4-shots.cjs` reproduced the measurement and wrote
`/tmp/opencode/ux4-metrics/{before,after}--metrics.json`.

### Screenshots

`/tmp/opencode/ux4-ux-theme-debug-shots/`, PNGs only, 1440×900 and 390×844 in
`colorScheme: 'light'` and `'dark'`:

- `after--economy-all-records--*` (filter off), `after--economy-at-cursor--*`
  (filter on), plus `--full` full-page captures;
- `after--institutions-all-records--*`, `after--institutions-at-cursor--*`, plus
  `--full` captures;
- `after--debug--*` and `after--debug-full--*` (every group collapsed).

32 PNGs. All captures were taken with the cursor at tick 12.

## Every test and smoke edit

New test files:

- `src/components/theme.test.ts` (12 tests): raw-colour guard for owned
  `src/components/*.vue` style blocks (part B's files named and excluded), the
  state chip's ground, token parity between the two light blocks, surface-token
  set, ink × surface contrast in all three theme blocks, state-chip contrast, and
  every `--map-*` token the canvas resolves.
- `src/model/rawDump.test.ts` (2), `src/components/RawDump.test.ts` (5),
  `src/components/CursorFilterToggle.test.ts` (3), `src/components/EventsTab.test.ts` (4).

Existing test files (additions only, no assertion changed or deleted):

- `src/model/tickCursor.test.ts`: imports `filterAtCursor`,
  `filterRecordsAtCursor`, `hiddenUnknownText`; new describe with 5 tests.
- `src/model/liveView.test.ts`: +1 hash round-trip test.
- `src/components/EconomyPanel.test.ts`: `render` helper gained
  `onlyAtCursor = false` and passes it; +3 tests.
- `src/components/ScheduledWorkPanel.test.ts`: +3 tests with a local render
  helper.
- `src/components/InstitutionsPanel.test.ts`: `render` helper gained
  `onlyAtCursor = false`; added `tickButtons` helper; +3 tests.

Smoke edits (steps added only):

- `scripts/live-shell-smoke.cjs`: new step — a deep link with
  `tick=12&onlyAtCursor=1` restores the checked filter, "Clear cursor" removes
  `onlyAtCursor` from the hash, leaves the box unchecked and disabled, and makes
  no request. `cursor_filter: true` added to the PASS record.
- `scripts/fde15-story-smoke.cjs`: `openGroup(page, 'Host commands')` after the
  first Debug open (the host form is now a collapsed group).
- `scripts/connected-laboratory-smoke.cjs`: same `openGroup` call at the five
  points where the Debug tab is opened for host work.
- New `scripts/ux4-shots.cjs`: per-tab height/overflow measurement plus the
  round's screenshots (not a smoke, no `package.json` entry, since
  `package.json` is off-limits).

## Design decisions

- **Solid surface tokens, not alpha washes.** Contrast cannot be asserted on a
  translucent colour, so the six surfaces are opaque and deliberately ordered
  (page < panel < raised; sunken/inset below panel in both themes). Panels now
  say which layer they sit on.
- **Semantic border colours** replace the `rgba(…, 0.35)` border tints with the
  existing `--ok-400`, `--amber-400`, `--danger-500` and `--teal-400` tokens.
  Dashed/unknown styles are unchanged.
- **Light `--ink-muted` is the only token changed for contrast** (`#61748a` →
  `#4a5c72`), because it was the only failure (3.94:1 on sunken/inset).
  Threshold untouched.
- **Map palette as tokens read at mount.** A Phaser canvas cannot use
  `var()`, so `LabTileMap` resolves `--map-*` with `getComputedStyle`. A missing
  token throws and the panel shows "Map renderer unavailable", rather than
  inventing a palette. Terrain keeps the same categorical six in both themes
  (they are filled tiles, not text); the ground, labels, facility and marker
  strokes follow the theme, so the map is no longer a dark island in light mode.
- **`RawDump` is one named component**: `name`, `records | null`, `bytes`,
  `text`, optional `unit`/`open`, default collapsed. It renders the summary
  (name · `<records> · <bytes> bytes` · Copy · live status) and the slot.
  `records: null` prints bytes only, so a non-collection world section is not
  described as "1 record".
- **Byte counts are measured from the rendered text** (`TextEncoder`), so the
  summary cannot drift from the `<pre>`/clipboard payload.
- **Debug composition**: identity lines stay visible; Runtime keeps its own
  disclosure; Scenario tuning, Host commands and the profiler are collapsed
  groups; Authoritative World and Raw recorded events are `RawDump`s; the
  profiler's two internal dumps are `RawDump`s with sample counts.
- **One shared `onlyAtCursor` flag, in the hash as `onlyAtCursor=1`.** The
  cursor is shared, so one mode is less surprising than three independent ones;
  all three toggles mirror it. `viewHash` omits the parameter when off, so every
  existing link and hash literal is unchanged.
- **Filter before pagination.** `ledgerPage` receives a copy of the account whose
  `ledger` is already filtered, so page one is the first page *of the filtered
  set*; recipe usage, contract events, receipts, events, filings, evidence,
  findings, members, assignments and orders are filtered in place.
- **Containers stay, records filter.** Faction, office, person, case, order and
  event rows are current-state summaries; their record lists are filtered and an
  empty filtered list says "No X is recorded at tick N; the filter hides the
  other ticks. M recorded in total." The toggle hint and each panel say that
  current-state fields stay at the latest snapshot.
- **Scheduled work is filtered too**, because it is rendered inside both the
  Economy and Institutions tabs; contracts are current state and stay visible.
- **Unknown is counted, never zero.** Null ticks are hidden by the filter and
  reported with `hiddenUnknownText` ("3 records with unknown tick hidden"); the
  pure helpers are tested for the tick-0 case.
- **Clearing the cursor turns the filter off** (watch in the shell), and an
  edited hash that carries `onlyAtCursor=1` without a `tick` is normalised away
  on mount.
- **`details:not(.group, .dump)`** in the Debug panel's scoped style, so the new
  disclosures do not inherit the old per-record `border-top` rule.

## Data gaps (cannot be fixed in the browser)

- The snapshot carries no per-tick history of balances, stock, office status or
  person state. The filter therefore filters **recorded records only**; the
  current-state fields it leaves visible are the latest snapshot, and the UI says
  so. A historical *snapshot* at the cursor is a data-contract request.
- No calendar (day/hour) contract; `LiveTopBar` still receives `day: null,
  hour: null` as before.
- No per-group byte size for the tuning/host/profiler groups (only raw dumps
  carry a byte count); the profiler group states its retained sample count.
- Map palette is resolved once at mount: an OS theme change after mount does not
  repaint the canvas until the tab is remounted (`data-theme` switching could
  re-resolve it later).

## Known gaps

- `[` / `]` still move only within the returned event window (round-3 open item).
- With the filter on, an account with no ledger row at the cursor prints one
  "No ledger entry is recorded at tick N" line per account (17 on a 30-person
  lab run). Honest, but repetitive.
- The ledger pager wording "1 recorded entries" is pre-existing and untouched.
- The Institutions fixture in a live lab run records no faction members or
  offices, so the filtered view there is mostly "No membership record at tick N";
  that is the recorded state, not a filter defect.
- The Debug tab's 912 px is with every group collapsed, as required; expanding
  groups of course grows the tab.
- No UI theme switch yet: tokens support `:root[data-theme='light']`, but nothing
  sets the attribute.

## Token / shared-component changes requested but not made

- B (`ux-replay-shell`) must not edit `styles.css`. This branch added the six
  `--surface-*` tokens B needs (including `--surface-overlay` and
  `--surface-sunken`) plus the `--map-*` palette. If B needs another token, it
  should request it from the coordinator; none was missing for part A.
- `StateChip.vue` changed only its background declaration (`--navy-800` →
  `--surface-panel`, same colour in both themes); its props, markup and
  accessible name are unchanged, so B can keep reusing it read-only.
- `LiveTabs.vue` and `Bar.vue` were not modified.

## Notes

- `smoke:live` needs `FDE_CLI` pointed at the prebuilt CLI; the default
  `$worktree/target/debug/fde-cli` does not exist in a worktree and the smoke
  reports `null !== 0` before any UI assertion. This is environmental, not a
  change in behaviour.
- Agent completion is not coordinator acceptance.
