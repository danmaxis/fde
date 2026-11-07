# Worker report: UX round 6 (per-group cursor lines say unknown, not none)

Worktree `ux-group-cursor`, branch `Danilo/ux-group-cursor`, base `889ed89`.
Task brief: `/tmp/opencode/fde-brief-ux-group-cursor.md`.
Plan: `docs/plans/2026-11-06-live-ui-ux-round6.md` (approved).

## Changed files

Tracked (committed):

- `lab/replay/src/model/tickCursor.ts` — added the pure helper `cursorGroupEmptyText(subject, cursor, notice)`.
- `lab/replay/src/model/tickCursor.test.ts` — RED→GREEN unit tests for the helper.
- `lab/replay/src/components/InstitutionsPanel.vue` — 10 per-group cursor lines now use the helper and switch to `unknown-note` when `cursorNotice` is set.
- `lab/replay/src/components/EconomyPanel.vue` — 3 per-group cursor lines.
- `lab/replay/src/components/ScheduledWorkPanel.vue` — 2 per-group cursor lines.
- `lab/replay/scripts/live-shell-smoke.cjs` — one added step (new page), no existing step changed.

New untracked test files (committed as new files):

- `lab/replay/src/components/InstitutionsPanel.groupCursor.test.ts`
- `lab/replay/src/components/EconomyPanel.groupCursor.test.ts`
- `lab/replay/src/components/ScheduledWorkPanel.groupCursor.test.ts`

Untracked deliverable (not committed, per brief):

- `WORKER_REPORT.md`

No `package.json`, `crates/`, `docs/`, root file or `AGENTS.md` change. No dependency added.

## Test-first: RED → GREEN

### RED

Command:

```
cd lab/replay && npx vitest run src/model/tickCursor.test.ts \
  src/components/InstitutionsPanel.groupCursor.test.ts \
  src/components/EconomyPanel.groupCursor.test.ts \
  src/components/ScheduledWorkPanel.groupCursor.test.ts
```

Verbatim summary and representative failures:

```
 FAIL  src/model/tickCursor.test.ts > the per-group empty line at the cursor > keeps the known-none wording while the cursor is inside the window
TypeError: cursorGroupEmptyText is not a function
 ❯ src/model/tickCursor.test.ts:315:12
     313| describe('the per-group empty line at the cursor', () => {
     314|   it('keeps the known-none wording while the cursor is inside the wind…
     315|     expect(cursorGroupEmptyText('membership record', 5, null))
       |            ^

 FAIL  src/model/tickCursor.test.ts > the per-group empty line at the cursor > says the group is unknown, not none, when the cursor predates the window
TypeError: cursorGroupEmptyText is not a function
 ❯ src/model/tickCursor.test.ts:321:18
     319|     const notice = 'Tick 2 is older than the returned event window (ol…
     321|     const text = cursorGroupEmptyText('membership record', 2, notice)

 FAIL  src/components/InstitutionsPanel.groupCursor.test.ts > InstitutionsPanel per-group line at an unknown cursor > words an empty group as unknown, not none, when the cursor predates the window
AssertionError: expected '<section class="panel" aria-labelledb…' to match /<p class="unknown-note">The [^<]+ at …/

 FAIL  src/components/ScheduledWorkPanel.groupCursor.test.ts > ScheduledWorkPanel per-group line at an unknown cursor > words an empty group as unknown, not none, when the cursor predates the window
AssertionError: expected '<section class="panel" aria-labelledb…' to match /<p class="unknown-note"[^>]*>The (?:p…/

 FAIL  src/components/EconomyPanel.groupCursor.test.ts > EconomyPanel per-group line at an unknown cursor > words an empty group as unknown, not none, when the cursor predates the window
AssertionError: expected '<section class="panel" aria-labelledb…' to contain '<p class="unknown-note">The ledger en…'

 Test Files  4 failed (4)
      Tests  6 failed | 31 passed (37)
```

The three SSR failures were RED for the right reason: the panels still rendered
`No … at tick …` with `class="row__line muted"` / `class="empty"` under a
non-null `cursorNotice`.

Two assertions then failed only because SSR adds the scoped `data-v-…`
attribute to `<p>`; the regexes were corrected to allow attributes, not the
implementation. The corrected RED run (same command) was:

```
 Test Files  2 failed | 2 passed (4)
      Tests  2 failed | 35 passed (37)
```

Both remaining failures were the attribute-strict regexes in the two panel
tests; helper tests were green by then.

### GREEN

Command:

```
cd lab/replay && npx vitest run src/model/tickCursor.test.ts \
  src/components/InstitutionsPanel.groupCursor.test.ts \
  src/components/EconomyPanel.groupCursor.test.ts \
  src/components/ScheduledWorkPanel.groupCursor.test.ts
```

Verbatim:

```
 ✓ src/model/tickCursor.test.ts (31 tests) 71ms
 ✓ src/components/EconomyPanel.groupCursor.test.ts (2 tests) 17ms
 ✓ src/components/ScheduledWorkPanel.groupCursor.test.ts (2 tests) 21ms
 ✓ src/components/InstitutionsPanel.groupCursor.test.ts (2 tests) 34ms

 Test Files  4 passed (4)
      Tests  37 passed (37)
```

## Full verification

### Baseline before the first change

```
cd lab/replay && npm test
 Test Files  54 passed (54)
      Tests  722 passed (722)
```

Note: the worktree had no `node_modules`; it was populated by copying the
identical `package.json`/`package-lock.json` install from
`/home/ai-debian/projects/fde/lab/replay` (same base commit `889ed89`). No
dependency was added or changed.

### `npm test` after the change

```
 Test Files  57 passed (57)
      Tests  730 passed (730)
```

730 = 722 baseline + 2 helper tests + 2 tests per new panel test file (3 files).

### `npm run typecheck`

```
npm notice run fde-replay-viewer@0.0.0 typecheck
npm notice run vue-tsc --noEmit
```

Exit 0, no diagnostics.

### `npm run build`

```
vite v8.3.5 building client environment for production...
transforming...
✓ 161 modules transformed.
dist/index.html                     0.46 kB │ gzip:   0.30 kB
dist/assets/index-OZDPsk3b.css     84.17 kB │ gzip:  12.85 kB
dist/assets/index-DPdN_ipm.js     426.25 kB │ gzip: 129.38 kB
dist/assets/phaser-iB1Dofam.js  1,194.43 kB │ gzip: 318.49 kB
✓ built in 1.66s
```

(The pre-existing >500 kB chunk warning remains; it is not introduced here.)

### Smokes

Prebuilt binaries, as instructed (no cargo run):

```
export FDE_SERVER=/home/ai-debian/projects/fde/target/debug/fde-server
export FDE_CLI=/home/ai-debian/projects/fde/target/debug/fde-cli
export FDE_CHROMIUM_EXECUTABLE=$(ls ~/.cache/ms-playwright/chromium_headless_shell-1223/*/chrome-headless-shell)
```

`npm run smoke:live`:

```
{"status":"PASS","canvas":true,"map_navigation_mutations":0,"tick_after_step":1,"reset_population":101,"reset_identity_rotated":true,"cli_hash_equal":true,"map_source":"generated.v1","page_errors":[]}
```

`npm run smoke:fde15`:

```
{"status":"PASS","scenario":"laboratory-fde15","commands_applied":13,"final_tick":14,"commander_restored":true,"deputy_service_ended":true,"resupply_ledger_rows_visible":2,"page_errors":[]}
```

`npm run smoke:connected`:

```
{"status":"PASS","scenario":"laboratory-fde15","map":{"width":24,"height":24,"facilities":3},"journey_arrived_once":true,"created_contract":2,"dispatched_contract":1,"delayed_delivery_tick":5,"conserved_power":3000,"conserved_wage":8000,"rejected_commands":1,"autonomous_decisions":62,"post_resupply_production":true,"final_tick":16,"map_navigation_mutations":0,"history_gets":2,"page_errors":[]}
```

`npm run smoke:daily-life`:

```
{"status":"PASS","kind":"daily_life","tick":24,"population":30,"completed":586,"by_kind":{"seek_safety":77,"wellbeing":53,"eat":60,"comfort":81,"rest":90,"socialize":83,"work":127,"purchase_food":15},"activity_pagination":true,"cli_hash_equal":true,"navigation_mutations":0,"page_errors":[]}
```

`npm run smoke:map-inert`:

```
{"status":"PASS","check":"PT-10 UI inertness","invariant":"map, zoom, filters and views produce no institutional command","paused_throughout":true,"before":{"tick":12,"state_version":1,"state_hash":"df37452f2bcd1d4f90e2b04756c66a9bb5bb9b6eb97a0580cdd6e279b605b070"},"after":{"tick":12,"state_version":1,"state_hash":"df37452f2bcd1d4f90e2b04756c66a9bb5bb9b6eb97a0580cdd6e279b605b070"},"hash":"#tab=map&tile=1.10.10","non_get_api_requests":0,"history_requests":7,"history_cursor_read":"24 records at tick 1","pan_supported":true,"keyboard_map_focus":true,"page_errors":[]}
```

(The full output also lists the recorded `actions` array and the GET
`api_requests`; `non_get_api_requests` is 0.)

`npm run smoke:replay`:

```
{"status":"PASS","check":"replay shell","tabs":["Overview","Accounts","Inspector","Scheduled work","Evidence"],"hash_round_trip":true,"calendar":"not recorded","shortcuts":["1","2","3","4","5"],"playback_shortcuts":[" ",".",",","[","]"],"playback_frames":{"start":7,"played":8,"paused":8,"tick_step":4},"frames_moved":[7,8,13],"non_get_requests":0,"replay_requests":6,"api_requests":0,"horizontal_overflow_390":false,"console_errors":[],"page_errors":[]}
```

`npm run smoke:shell`, run 3× — the same PASS JSON on all three runs:

```
{"status":"PASS","tabs":7,"deep_link":true,"ignored_in_field":true,"space_toggle":true,"period_step":true,"modified_key_ignored":true,"cursor_filter":true,"shift_bracket_step":true,"cursor_window_notice":191,"oldest_returned":191,"calendar_day_hour":true,"navigation_mutations":0,"screenshots":["/tmp/opencode/data-calendar-shots/live-topbar-notice-failed-read-1440x900-light.png","/tmp/opencode/data-calendar-shots/live-topbar-notice-failed-read-390x844-light.png","/tmp/opencode/data-calendar-shots/live-topbar-notice-failed-read-1440x900-dark.png","/tmp/opencode/data-calendar-shots/live-topbar-notice-failed-read-390x844-dark.png","/tmp/opencode/data-calendar-shots/live-topbar-calendar-1440x900-light.png","/tmp/opencode/data-calendar-shots/live-cursor-chip-1440x900-light.png","/tmp/opencode/data-calendar-shots/live-topbar-calendar-390x844-light.png","/tmp/opencode/data-calendar-shots/live-cursor-chip-390x844-light.png","/tmp/opencode/data-calendar-shots/live-topbar-calendar-1440x900-dark.png","/tmp/opencode/data-calendar-shots/live-cursor-chip-1440x900-dark.png","/tmp/opencode/data-calendar-shots/live-topbar-calendar-390x844-dark.png","/tmp/opencode/data-calendar-shots/live-cursor-chip-390x844-dark.png"],"page_errors":[]}
```

## Every smoke edit

Only one addition, inside the existing forced history-read failure block, after
the overview count assertions and before `page.unroute(historyRoute)`. No
existing line, predicate or assertion was changed.

```js
    // The per-group lines inside the panels share that honesty. Under the same
    // forced history-read failure, a group whose rows are not in the returned
    // window says it is unknown, not none, and never claims it recorded no
    // record at that tick. The hash reopens the same recorded state.
    const groupPage = await browser.newPage({ viewport: { width: 1280, height: 1000 } })
    const groupErrors = []
    groupPage.on('pageerror', (error) => groupErrors.push(String(error)))
    await groupPage.route(historyRoute, (route) => route.fulfill({
      status: 503, contentType: 'application/json',
      body: JSON.stringify({ error: { code: 'SMOKE_HISTORY_DOWN', message: 'history read refused by the smoke' } }),
    }))
    await groupPage.goto(`${origin}/?mode=live#tab=economy&tick=${noticeOldest - 1}&onlyAtCursor=1`)
    await groupPage.waitForFunction(() => (document.querySelector('.topbar__cursor')
      ?.textContent ?? '').includes('The history read failed'), { timeout: 20000 })
    await eventually(() => groupPage.locator('#panel-economy .unknown-note').allTextContents(),
      (texts) => texts.some((text) => /The .+ at tick \d+ is unknown, not none:/.test(text)),
      'the economy panel words an empty group as unknown, not none')
    const groupLines = await groupPage.locator('#panel-economy p').allTextContents()
    assert.ok(!groupLines.some((text) => /No [^\n]* at tick \d+/.test(text)),
      `no per-group line claims the group recorded nothing at the tick: ${
        groupLines.filter((text) => /No [^\n]* at tick \d+/.test(text)).join(' | ')}`)
    assert.deepEqual(groupErrors, [], 'no page errors on the per-group notice page')
    await groupPage.close()
```

A dedicated page is used so the existing main-page cursor flow (`overview`
count, `Shift+]`, history read) keeps its tab and state. `page.route` is
per-page, so the new page installs its own 503 handler for the same
`**/api/v1/events?**` route.

Two intermediate smoke-authoring mistakes, corrected without changing the
meaning of the step:

1. `allInnerTexts()` returned empty strings for the panel notes (the panel's
   off-screen/filtered nodes report an empty rendered text), so the step uses
   `allTextContents()`.
2. The "no `No … at tick`" check originally ran on the whole panel's
   `textContent`, where the missing newlines let `[^\n]*` bridge across
   unrelated sentences. It now checks each `<p>` separately, which is the
   intended per-group scope.

## Every test edit

### `lab/replay/src/model/tickCursor.test.ts`

- Added `cursorGroupEmptyText` to the existing import list (no other import
  edit).
- Appended one new `describe` with two tests:
  - inside the window (`notice === null`) the exact known-none sentence
    `No membership record at tick 5; the filter hides the other ticks.`;
  - with a notice, the text contains `unknown, not none` and
    `older than the returned event window`, does not start with `No `, and does
    not contain `No membership record at tick 2`.

No existing test or assertion was edited, weakened or deleted.

### New SSR panel test files

Each file uses the panel's existing real fixture and renders with
`cursorTick: 0` (older than the returned window), `onlyAtCursor: true`, and
`cursorNotice` either the window notice or `null`.

- `InstitutionsPanel.groupCursor.test.ts` (`fde15Fixture.json`): with the
  notice, at least one `<p class="unknown-note">The … at tick 0 is unknown, not
  none:` exists and no per-group line matches
  `No … at tick 0; the filter hides`; without the notice, a known-none line is
  present and `unknown, not none:` is absent.
- `EconomyPanel.groupCursor.test.ts` (small recorded economy world with ledger
  rows at tick 3 and unknown tick): asserts the exact
  `The ledger entry at tick 0 is unknown, not none:` note and its class, and
  the known-none fallback `No ledger entry at tick 0; the filter hides the
  other ticks.`.
- `ScheduledWorkPanel.groupCursor.test.ts` (`maintenanceFixture.json`): asserts
  a `production receipt` or `scheduled-work event` unknown-not-none note with
  `class="unknown-note"`, and the known-none fallback for the same groups.

## Decisions

1. **Helper contract.** `cursorGroupEmptyText(subject, cursor, notice)` returns
   two sentences:
   - notice null/undefined:
     `No ${subject} at tick ${cursor}; the filter hides the other ticks.`
   - notice set:
     `The ${subject} at tick ${cursor} is unknown, not none: the tick is older
     than the returned event window, so an empty list here is not evidence of
     absence.`
   `notice` is typed `string | null | undefined` because the panels declare
   `cursorNotice` as an optional prop; `undefined` means no notice.
2. **Subjects are noun phrases** (`membership record`, `titular record`,
   `temporary-holder record`, `assignment record`, `finding`, `filing`,
   `evidence`, `legal order`, `institution event`, `ledger entry`, `recorded
   usage`, `contract event`, `production receipt`, `scheduled-work event`) so
   both sentences stay grammatical. This normalises a few no-notice strings
   that previously said `is recorded` / `recorded` (`No legal order is recorded
   at tick T` → `No legal order at tick T`, `No filing recorded at tick T` →
   `No filing at tick T`). Meaning is unchanged and no existing assertion
   pinned those panel strings. `EventsTab`'s own wording is untouched.
3. **`empty` lines.** Four lines used `class="empty" role="status"` rather than
   `row__line muted` (Institutions legal orders and institution events,
   Scheduled work receipts and events). They keep `empty` inside the window and
   switch to `unknown-note` under a notice, preserving `role="status"`.
4. **No parameterised class expression** beyond the ternary
   `cursorNotice ? 'unknown-note' : '<old class>'`, so the rendered class is a
   single token and no raw colour enters a component style.
5. **Smoke scope.** The brief asks for "one per-group line" under the forced
   history failure; the added step uses the Economy tab (`ledger entry` is the
   most reliably present per-group list in a live snapshot) on its own page.
6. **Unknown vs zero.** The unknown line never says the group recorded nothing;
   the total-count suffix (`N recorded in total.`) still refers to the returned
   window and stays accurate.

## Known gaps

- The smoke step checks one panel (Economy). The per-panel unit tests cover the
  Institutions and Scheduled work lines; no live smoke exercises those two
  panels under the failed history read.
- The return-to-window behaviour is unchanged: once the read succeeds,
  `cursorNotice` is null and the known-none wording returns. That path is
  covered only by the existing overview smoke and the panel unit tests, not by
  a new panel-level live step.
- `dist/` and the copied `node_modules/` are untracked build artefacts in this
  worktree; they are not part of the change.
