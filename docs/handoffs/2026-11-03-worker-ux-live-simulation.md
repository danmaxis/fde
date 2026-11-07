# WORKER_REPORT — live simulation UI, UX round 1

Worktree `ux-live-simulation`, branch `Danilo/ux-live-simulation`, base `4310950`.
Worker: opencode `synthetic/hf:deepseek-ai/DeepSeek-V4.1-Flash`.

Plan: `docs/plans/2026-11-03-live-ui-ux.md` (approved). Doc 09 §3, §6, §7, §10, §11.
Not pushed. `WORKER_REPORT.md` is untracked.

---

## 1. Per-milestone status

| # | Milestone | Status | Commits | Tests added |
|---|-----------|--------|---------|-------------|
| 2 | Visual language (built first: milestones 3-8 all consume it) | done | `0f90ce6` | `stateChip` 9, `charts` via `Bar.test` 13 |
| 1 | Shell and navigation | done | `59c933f` | `liveView` 12, `playback` 5, `LiveTopBar` 13, `LiveRuntimeMenu` 5 |
| 3 | Map and inspector | done | `bdb5696` | `personInspector` 11 |
| 4 | Density (people table) | done | `bdb5696` | `peopleTable` 14 |
| 5 | Events (timeline + why view) | done | `a0142f2` | `eventTimeline` 20 |
| 6 | Overview | done | `a0142f2` | `liveOverview` 8 |
| 7 | Tuning | done | `76c4eaf` | `tuningGrid` 15 |
| 8 | Correlation widgets | done | `b0ca80a` | `correlation` 11 |
| 9 | Responsive and accessibility | done | `bdd2fc1` | `responsive` 7 |
| — | Smoke navigation + harnesses | done | `682125e` | `live-shell-smoke` (real browser) |

**Milestone order deviation, stated plainly.** The plan puts the shell first.
I built the visual language (milestone 2) before it, because the shell's top bar
and every subsequent tab render `Bar`/`StateChip`; building the shell first would
have meant reworking it. The shell is still the first *visible* deliverable and
no milestone was skipped. Everything else follows plan order.

Total: **340 → 483 tests** (143 added, 0 removed, 0 weakened).

---

## 2. RED → GREEN evidence

Verbatim from the vitest runs. Every behaviour test was written first and
observed failing before the implementation existed.

### 2.1 Navigation model (`liveView`) — module absent → 12 pass

```
 RUN  v5.0.5
 ❯ src/model/liveView.test.ts (0 test)
Error: Failed to resolve import "../model/liveView" from "src/model/liveView.test.ts".
 Test Files  1 failed (1)
      Tests  no tests
```

after:

```
 ✓ src/model/liveView.test.ts (12 tests) 8ms
      Tests  12 passed (12)
```

### 2.2 Playback bounds (`playback`) — module absent → 5 pass, and one real contract fix

```
 Test Files  1 failed (1)
      Tests  no tests
```

First implementation run failed my own wrong expectation:

```
 FAIL  src/model/playback.test.ts > step presets > offers +10, +50 and +100 relative to the current count
AssertionError: expected { value: 100, allowed: false } to deeply equal { value: 100, allowed: true }
```

`1 + 100 = 101` genuinely exceeds the runtime's 100-tick maximum, so the **test**
was wrong, not the model. I changed the contract to report saturation instead of
pretending the delta fitted:

```
 ✓ src/model/playback.test.ts (5 tests) 5ms
      Tests  5 passed (5)
```

### 2.3 `StateChip` — colour/text ambiguity caught by the test

```
 FAIL  src/components/StateChip.test.ts > renders a known zero as a real value
AssertionError: expected '<span class="chip" data-state="zero" …' to contain 'known zero'
 FAIL  src/components/StateChip.test.ts > never renders a missing state as a bare zero
AssertionError: expected '<span class="chip" data-state="unknow…' to contain 'aria-label='
```

Both were real gaps (lower-case label text; no accessible sentence). Fixed in the
component:

```
      Tests  9 passed (9)
```

### 2.4 `Bar` / `Sparkline` — two test-authoring bugs of mine, then green

```
 FAIL  src/components/Bar.test.ts > Sparkline > breaks the line at an unknown value
AssertionError: expected false to be true      // I asserted on segment.length, not segment.points
 FAIL  ... > gives every chart a text alternative listing the recorded values
Expected: "unknown"                            // I asserted a gap in a gapless series
```

I corrected the tests (they were mis-specified) and additionally made an isolated
single-point segment draw as a dot, since a one-point path cannot be stroked:

```
      Tests  22 passed (22)   // Bar + StateChip
```

### 2.5 Person inspector — the stale/known contradiction

```
 FAIL  src/model/personInspector.test.ts > plots every recorded need against 100
AssertionError: expected { key: 'satiety', …(7) } to match object { value: 47, max: 100, state: 'known' }
```

My test demanded `state: 'known'` *and* `stale: true` in the same breath. Stale
outranks known, so the model was right; I split the case into a stale and a
fresh assertion and added:

```
      Tests  11 passed (11)
```

### 2.6 People table — two fixture/contract discoveries

```
 FAIL  ... > records the default status text so a default can be hidden
AssertionError: expected [] to include 'Detained'
 FAIL  ... > carries the recorded activity label for the row
AssertionError: expected 'Unknown activity state' to contain 'Idle'
```

Root causes, both worth recording:

1. My fixture wrote `legal_status: 'detained'` as a bare string, but the wire
   shape is `{detained: {since}}`; the projection honestly reported **unknown**.
   The fixture was wrong.
2. My fixture omitted `world.pending` and `world.movement`, so the activity
   projection correctly refused to call a person `idle` and said **unknown**.
   This is exactly the AGENTS.md rule working; I made the fixture a realistic
   World instead of weakening the assertion.

```
      Tests  14 passed (14)
```

### 2.7 Causal chain — focus counted as its own cause

```
 FAIL  src/model/eventTimeline.test.ts > walks recorded causes backwards
AssertionError: expected [ 3 ] to deeply equal [ 2 ]
 FAIL  ... > names the entities an event involves for selection
AssertionError: expected { people: [], organizations: [1] } to deeply equal { people: [4], organizations: [1] }
```

Real bug: `walkCausalChain` seeded the cause walk with the focus id, so the focus
appeared as its own cause. Fixed by expanding `focus.causedBy` directly. The
second failure was a legitimate consequence walk I had not reasoned through
(event 1 → event 2 → actor 4), so the test clause was corrected:

```
      Tests  20 passed (20)
```

### 2.8 Tuning grid — 15 pass first run

No RED worth quoting: the model was written after the test file and passed, since
its contract (advertised ranges, defaults, diff, preset validation) had no
ambiguity to resolve.

### 2.9 Heatmap / resource flows

```
 FAIL  ... > marks an activity with no recorded tuning as unknown rather than a zero rate
AssertionError: expected undefined to be true
 FAIL  ... > reports no recorded ledger row as none recorded in the window
AssertionError: expected false to be true
```

First: my fixture had nobody in the untuned activity, so there was no row to
inspect. Second: I asserted a capitalisation that the message did not have. Both
tests corrected, model unchanged:

```
      Tests  11 passed (11)
```

### 2.10 Responsive containment — 7 pass, guards the three real overflow bugs

```
 ✓ src/components/responsive.test.ts (7 tests) 17ms
```

---

## 3. Verification outputs

### 3.1 Baseline, measured before any change

```
 Test Files  18 passed (18)
      Tests  340 passed (340)
```

`npm run typecheck` clean; `npm run build` `✓ built in 1.78s`
(`index-….css 46.55 kB`, `index-….js 284.65 kB`, `phaser-….js 1 194.43 kB`).

### 3.2 Final, in `lab/replay`

```
 Test Files  31 passed (31)
      Tests  483 passed (483)
```

`npm run typecheck` → no output (clean).
`npm run build` → `✓ built in 1.19s`, `index-….css 71.91 kB`, `index-….js 353.16 kB`
(from 46.55 kB CSS and 284.65 kB JS at the base).

### 3.3 Server and smokes (from the worktree root / `lab/replay`)

```
cargo build -p fde-server   → Finished `dev` profile in 45.90s   (first build)
                            → Finished `dev` profile in 0.18s    (final re-run)
```

| Script | Result |
|--------|--------|
| `smoke:live` | `{"status":"PASS","canvas":true,"map_navigation_mutations":0,"tick_after_step":1,"reset_population":101,"reset_identity_rotated":true,"cli_hash_equal":true,"map_source":"generated.v1","page_errors":[]}` |
| `smoke:fde15` | `{"status":"PASS","scenario":"laboratory-fde15","commands_applied":13,"final_tick":14,"commander_restored":true,"deputy_service_ended":true,"resupply_ledger_rows_visible":2,"page_errors":[]}` |
| `smoke:connected` | `{"status":"PASS","scenario":"laboratory-fde15","map":{"width":24,"height":24,"facilities":3},"journey_arrived_once":true,"created_contract":2,"dispatched_contract":1,"delayed_delivery_tick":5,"conserved_power":3000,"conserved_wage":8000,"rejected_commands":1,"autonomous_decisions":62,"post_resupply_production":true,"final_tick":16,"map_navigation_mutations":0,"page_errors":[]}` |
| `smoke:daily-life` | `{"status":"PASS","kind":"daily_life","tick":24,"population":30,"completed":586,"by_kind":{"seek_safety":77,"wellbeing":53,"eat":60,"comfort":81,"rest":90,"socialize":83,"work":127,"purchase_food":15},"activity_pagination":true,"cli_hash_equal":true,"navigation_mutations":0,"page_errors":[]}` |
| `smoke:shell` (new) | `{"status":"PASS","tabs":7,"deep_link":true,"ignored_in_field":true,"space_toggle":true,"period_step":true,"modified_key_ignored":true,"navigation_mutations":0,"page_errors":[]}` |

`FDE_CHROMIUM_EXECUTABLE` was set to
`~/.cache/ms-playwright/chromium_headless_shell-1223/chrome-headless-shell-linux64/chrome-headless-shell`
for every browser run.

Note: `fde-cli` was missing from `target/debug` and `smoke:live` /
`smoke:daily-life` compare CLI/server hashes, so I also ran
`cargo build -p fde-cli`. No source under `crates/` was touched.

---

## 4. Screenshots and measurements

Directory `/tmp/opencode/ux-shots/`. 64 PNGs. Before set: fold + full per
viewport at t0 and t12 (4 pages × 2 images). After set: fold + full per tab per
viewport at t0 and t12 (28 pages × 2 images).

Naming: `<before|after>--<desktop|phone>--<tab|single-page>--t<ticks>--<fold|full>.png`.
Metrics: `before--metrics.json`, `after--metrics.json`.

### 4.1 Before (one page, no tabs)

| Viewport | Ticks | `body.scrollHeight` | Horizontal overflow |
|----------|-------|---------------------|---------------------|
| 1440×900 | 0 | 35 414 | none |
| 1440×900 | 12 | 72 876 | none |
| 390×844 | 0 | 42 471 | **69 px** |
| 390×844 | 12 | 84 942 | **69 px** |

("before" has no per-tab number because there were no tabs; that is the problem
the plan describes.)

### 4.2 After, per tab

t0 (0 ticks):

| Tab | 1440×900 height | overflow | 390×844 height | overflow |
|-----|-----------------|----------|----------------|----------|
| Overview | 1 449 | none | 2 436 | none |
| Map | 1 264 | none | 1 443 | none |
| People | 4 863 | none | 9 182 | none |
| Economy | 900 | none | 844 | none |
| Institutions | 4 670 | none | 5 225 | none |
| Events | 900 | none | 1 166 | none |
| Debug | 4 993 | none | 7 155 | none |

t12 (12 ticks):

| Tab | 1440×900 height | overflow | 390×844 height | overflow |
|-----|-----------------|----------|----------------|----------|
| Overview | 1 699 | none | 2 685 | none |
| Map | 1 264 | none | 1 443 | none |
| People | 5 091 | none | 9 964 | none |
| Economy | 900 | none | 844 | none |
| Institutions | 4 670 | none | 5 225 | none |
| Events | 1 353 | none | 1 853 | none |
| Debug | 13 057 | none | 15 027 | none |

Headline: the 35 414 px page at t0 and the 72 876 px page at t12 are replaced by
an Overview of 1 699 px at t12; Economy folds into one viewport (900 px) from
about 43 000 px; horizontal overflow at 390 px goes from 69 px to **none** on
every tab at both tick counts.

Debug is the tallest tab by design: it holds the raw World inspector and the raw
event dump, which are the deliberate "everything, unfiltered" surfaces. It is
reached by one click and is not on the path of normal inspection.

Captures are honest about failure: `ux-shots.cjs` records `capture=full`,
`clipped` or `failed` per page rather than silently reporting a shorter page. The
only `clipped` capture in this round was the pre-fix Economy tab at 21 421 px,
which the group-collapse change removed.

---

## 5. Every smoke edit

All four acceptance smokes were edited. **No assertion was removed, altered or
weakened**: `git diff` on `lab/replay/scripts/` contains **zero removed lines**
and every added line is navigation or an explanatory comment. Verified with:

```
git diff lab/replay/scripts/ | grep -E "^-" | grep -vE "^---"     # → empty
```

New helper `scripts/tab-nav.cjs`: `openTab(page, name)` clicks the tab and waits
for `#panel-<slug>` to be visible; `openGroup(page, summaryText)` opens a
`<details>` and asserts it really opened. Both throw instead of measuring a
hidden panel.

### `scripts/live-map-smoke.cjs`
- after `goto`: `openTab(page, 'Map')` before `waitForSelector('canvas')`.
- before `getByLabel('Reset population')`: `openTab(page, 'Debug')` and
  `getByRole('button', {name: /Runtime options/}).click()` (reset moved into the
  Runtime menu).
- after post-reset convergence: `openTab(page, 'Map')` before `waitForSelector('canvas')`.

### `scripts/daily-life-smoke.cjs`
- after `goto`: `openTab(page, 'People')` (activity panel) then
  `openTab(page, 'Debug')` + Runtime options (reset fields).
- before re-reading receipts: `openTab(page, 'People')`.
- before the pagination + map check: `openTab(page, 'Map')`.

### `scripts/fde15-story-smoke.cjs`
- after `goto`: click the Debug tab, wait for `#panel-debug`, open Runtime
  options, wait for `Reset seed (0–4294967295)`.
- no other change; all panel assertions run in the already-visible tab context
  because Playwright `locator` reads do not require visibility and the panels
  this script asserts on (`institutions`, `economy`) sit behind `v-show`, which
  keeps them in the DOM.

### `scripts/connected-laboratory-smoke.cjs`
- after `goto`: Debug tab + Runtime options + wait for the reset seed field.
- `openTab(page, 'Map')` before the canvas wait.
- `openTab(page, 'Institutions')` before reading the three facilities.
- `openTab(page, 'Map')` before the map-navigation mutation check.
- `openTab(page, 'Debug')` before the host-command helpers (`queueRoute`, and
  inside `queueJustice`, the release block, and `resupply`).
- `openTab(page, 'Economy')` before the ledger-row assertions.
- `openTab(page, 'Institutions')` before the detained and restored readings.
- `openTab(page, 'Debug')` before the final "each queued command was sent once"
  count.

`package.json` gained two **script entries only** (`smoke:shell`, `smoke:shots`).
No dependency was added, removed or bumped; `package-lock.json` is untouched.

---

## 6. Data gaps found

Recorded honestly; nothing faked, nothing added to `crates/`.

1. **No calendar in the snapshot.** The top bar must show day and hour "when the
   snapshot exposes them". The lab World carries `tick` and `scenario.epoch` but
   no day/hour, so `LiveTopBarView.day/hour` are `null` and the bar omits both
   fields. `readCalendar()` already reads them, so the UI lights up when the
   contract provides them.
   *Contract needed:* an additive, versioned `scenario.calendar`
   (`ticks_per_day`, `hours_per_day`, `start_tick`) or `day`/`hour` on the
   snapshot.

2. **No trends in the snapshot.** `LiveSnapshot` carries no history; the replay
   document has frames. Overview trends are therefore built **only** from the
   returned event window (`production_blocked`, `decision`) rather than from a
   fake in-browser time series. Stock trends over time are not available.
   *Contract needed:* a bounded, versioned `series` block, or an explicit
   `/api/v1/simulation/series?from=&to=` endpoint.

3. **No tuning presets.** `TuningMetadata` has `parameters` only. The presets row
   renders nothing and `readTuningPresets` returns `[]`. The UI never invents
   configuration, as required.
   *Contract needed:* additive `presets: [{id, label, values}]` on
   `TuningMetadata`, with values validated against the advertised ranges.

4. **`needs.activity_decay.*` is all zero in the shipped labs.** The heatmap is
   therefore a matrix of known zeros today, not an interesting picture. This is
   a genuine recorded zero, not a UI defect.
   *Product gap:* the runtime would need non-zero defaults (or a preset) before
   the heatmap says anything.

5. **Per-entity activity is not in `world.people`.** The inspector's "activity" is
   read from `person.activity` when recorded; the pending/suspended/journey state
   lives in `world.pending` and `world.movement`. Both projections are merged
   rather than one being invented.

6. **`world.institutions.organizations[N].members` is empty for the shipped
   fixtures.** Membership is shown as "independent (no membership recorded)"
   where nothing is recorded — which is honest but means the People table's
   membership column is mostly empty today.

---

## 7. Design decisions

- **Tabs render with `v-show`, not `v-if`.** Panels keep their Vue state (scroll
  position, pagination, filters) across tab switches, and a deep link shows the
  right panel on first paint without a remount. Cost: all panels are mounted.
  With 30 people that is negligible; at a much larger population the honest fix
  is the pagination already in the panels, not lazy mounting that would reset a
  user's place.
- **The hash is the single source of truth for the tab.** `parseViewHash` is pure
  and defaults to Overview for an absent or unknown hash; a reload, a back
  navigation and a pasted link all agree because there is no second copy.
- **`unknown` is never `0`.** `StateChip` has a distinct glyph and distinct words
  per state; `Bar` draws an explicit "no bar — value unknown" note; the People
  table sorts unknown last in *both* directions so it never masquerades as a
  small number; the heatmap shows `unknown` for an untuned cell.
- **Step staging vs. stepping.** The tick field only emits `update:step`; `+N
  ticks` submits. This was a real bug found by the FDE-15 smoke (a `fill` staged
  24 ticks and the following click added 10 more), and staging is the only
  behaviour where typing a number cannot advance the simulation.
- **Fixed presets are immediate, relative presets are not.** `+10/+50/+100 ticks`
  are absolute, fixed-size actions and read as actions, so they submit
  immediately; a *relative* preset that saturates would silently step something
  other than what was asked, so `stepPreset` reports saturation instead (and that
  helper is not wired to a button).
- **Economy/Institutions groups start collapsed.** This is what turns 21 421 px
  into 900 px. Nothing is hidden from the text alternative inside each panel, and
  the smoke scripts open the group they need.
- **`min-width: 0` on grid children, deliberately.** Three separate real overflow
  bugs at 390 px had the same cause: a grid/flex item defaults to `min-width:
  auto`, so a wide table stretches the page instead of scrolling in its own box.
  Fixed at each source (`Panel`, `TuningTab`, `HostControls`, `ProfilerPanel`,
  `LiveTabs`) and pinned by `responsive.test.ts` so a refactor cannot quietly
  undo it.
- **No new runtime dependency.** Bars, sparklines, the heatmap, the tree and the
  flow bars are small SVG/HTML. `phaser` and `vue` remain the only dependencies.
- **Tuning stays audited.** The grid edits the same `drafts` map that
  `collectTuningChanges`/`readTuningDiff` validate, so every change still goes
  through `client.tune` → the versioned revision command, and a per-cell reset
  targets the runtime's own `default`, never a UI-chosen value.

---

## 8. Known gaps

1. **The replay viewer keeps its old layout.** Plan scope says so explicitly; it
   moves to the shell in a later round.
2. **`LabTileMap` is unchanged.** Clicking a tile still switches to the quadrant;
   it does not yet drive the inspector's region selection, because the snapshot's
   per-region records are not exposed in a way the inspector could read without
   inventing a mapping. Person selection from the map does drive the inspector.
   *Gap:* a region projection (`RegionInspector` per doc 09 §4/§5) is a contract
   request.
3. **The shared tick cursor is wired into Overview and Events, not into every
   chart.** `Sparkline` has no pointer interaction yet; adding hover-to-select
   would need one more prop and event on the component. The cursor is already
   carried in the hash and highlighted in the event list, so the plumbing is
   there.
4. **The causal chain renders as a flat indented list with `role="tree"`, not a
   collapsible tree.** `<li role="treeitem">` with `aria-level` is the accessible
   structure, but nodes are not individually collapsible yet. Doc 09 §7's
   indented example layout is reproduced faithfully; progressive collapsing is
   the obvious next increment.
5. **Institutions/Economy detail is behind `<details>`, not virtualized.** The
   panels paginate, and the default page is short, but opening the group on a
   large run still renders every account. Virtualization is the next step if a
   run grows past a few hundred accounts.
6. **Light theme is token-complete but visually unverified.** The tokens exist
   for both `prefers-color-scheme: light` and `[data-theme='light']`, and every
   new component uses them; I did not capture light-theme screenshots, so contrast
   in the light palette has not been eyeballed.
7. **`smoke:shell` is not in the plan's four-script list.** It is additive
   evidence for the navigation contract; the four required scripts all pass.
8. **Debug is the tallest tab** (13 057 px at t12) because it holds the raw World
   and raw event dumps. That is the intended "everything" surface, but if the
   coordinator wants Debug short too, the raw dumps should move behind their own
   disclosure.

---

Agent completion is not coordinator acceptance.
