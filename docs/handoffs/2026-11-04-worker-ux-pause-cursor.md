# WORKER REPORT — UX round 3: pause while running, tick cursor coverage

Worktree `ux-pause-cursor`, branch `Danilo/ux-pause-cursor`, base `14814d4`.
Worker: `synthetic/hf:deepseek-ai/DeepSeek-V4.1-Flash`.
Commit `9ad32de` (server), `5457851` (lab UI) and `7f8422d` (UI fixup: tick
buttons are siblings of interactive row toggles). Not pushed.

## Per-item status

| Item | Status | Commit | Tests |
|---|---|---|---|
| **A** Pause tolerates tick-only advances; every other control stays exact | done | `9ad32de` | `crates/fde-server/tests/pause_rule.rs` (4 new); existing `transport.rs::step_retry_and_conflict_are_atomic` unchanged and passing |
| **B1** Top bar cursor chip, `[` / `]` adjacency in the URL hash | done | `5457851` | `src/model/tickCursor.test.ts` (15), `src/model/liveView.test.ts` (2 new), `src/components/LiveTopBar.test.ts` (1 new), `LiveTabs` hint assertion |
| **B2** Economy receipts, ledger, scheduled work and flow window follow the cursor | done | `5457851`, `7f8422d` | `EconomyPanel.test.ts` (2 new), `ScheduledWorkPanel.test.ts` (1 new), projection-level counts in `tickCursor.test.ts` |
| **B3** Institutions filings, findings, orders, membership and scheduled work | done | `5457851`, `7f8422d` | `InstitutionsPanel.test.ts` (3 new) |
| **B4** Person inspector lists events at the cursor and states needs are current | done | `5457851` | `PersonInspector.test.ts` (5 new) |
| **B5** Every tab shows “N records at tick T” when a cursor is set | done | `5457851` | `tickCursor.test.ts` per-tab counts (3 tests) + `LiveSimulation` wiring |

No dependency was added and `package.json` was not touched. `npm ci` was run only to
materialise the existing lockfile in this fresh worktree.

## Test-first evidence (verbatim RED → GREEN)

### A. Pause rule

RED (`cargo test -p fde-server --test pause_rule`), before the server change:

```
running 4 tests
test pause_ahead_of_the_server_is_a_conflict ... ok
test pause_accepts_a_version_stale_only_by_pump_ticks ... FAILED
test other_controls_still_require_the_exact_version_after_ticks ... ok
test pause_older_than_the_last_control_is_still_a_conflict_without_mutation ... ok

---- pause_accepts_a_version_stale_only_by_pump_ticks stdout ----
thread 'pause_accepts_a_version_stale_only_by_pump_ticks' (3260620) panicked at crates/fde-server/tests/pause_rule.rs:142:5:
assertion `left == right` failed
  left: 409
 right: 200
...
test result: FAILED. 3 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out
```

The other three cases asserted behaviour that already existed (they were regression
guards, so they passed before the fix). GREEN after the implementation:

```
running 4 tests
test pause_ahead_of_the_server_is_a_conflict ... ok
test other_controls_still_require_the_exact_version_after_ticks ... ok
test pause_accepts_a_version_stale_only_by_pump_ticks ... ok
test pause_older_than_the_last_control_is_still_a_conflict_without_mutation ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

### B. Cursor model and bracket shortcuts

RED (`npx vitest run src/model/tickCursor.test.ts src/model/liveView.test.ts`):

```
FAIL  src/model/tickCursor.test.ts [ src/model/tickCursor.test.ts ]
Error: Cannot find module './tickCursor' imported from
/home/ai-debian/orca/workspaces/fde/ux-pause-cursor/lab/replay/src/model/tickCursor.test.ts

FAIL  src/model/liveView.test.ts > keyboard shortcuts > moves the tick cursor with the bracket keys, presentation only
AssertionError: expected null to deeply equal { kind: 'cursor', …(1) }

- Expected: { "direction": "previous", "kind": "cursor" }
+ Received: null

Test Files  2 failed (2)
     Tests  1 failed | 15 passed (16)
```

GREEN:

```
✓ src/model/liveView.test.ts (16 tests)
✓ src/model/tickCursor.test.ts (15 tests)

Test Files  2 passed (2)
     Tests  31 passed (31)
```

### B1. Top bar chip

RED (`npx vitest run src/components/LiveTopBar.test.ts`):

```
AssertionError: expected '<header class="topbar" …' to contain 'Cursor: tick 12'
AssertionError: expected '<nav class="tabs" …' to contain 'brackets to move the tick cursor'

Test Files  1 failed (1)
     Tests  2 failed | 12 passed (14)
```

GREEN: `Test Files 1 passed (1) — Tests 14 passed (14)`.

### B2. Economy and scheduled work marking

RED (`npx vitest run src/components/EconomyPanel.test.ts`):

```
FAIL  EconomyPanel > EconomyPanel tick cursor > marks the ledger row recorded at the cursor with visible text and an outline
AssertionError: expected '<section class="panel" …' to contain 'at cursor'

FAIL  EconomyPanel > EconomyPanel tick cursor > never marks a record whose tick is unknown, and labels it tick unknown
AssertionError: expected '<section class="panel" …' to contain 'tick unknown'

Test Files  1 failed (1)
     Tests  2 failed | 23 passed (25)
```

GREEN: `Test Files 1 passed (1) — Tests 25 passed (25)`.

`ScheduledWorkPanel.test.ts` was added after the shared `CursorTick` component already
existed; it first failed on whitespace (`expected … to contain '>tick 1<'`, 1 failed |
3 passed), then passed after the label was rendered contiguously. Final:
`Test Files 1 passed (1) — Tests 4 passed (4)`.

### B3. Institutions marking

RED (`npx vitest run src/components/InstitutionsPanel.test.ts`):

```
FAIL  InstitutionsPanel > InstitutionsPanel tick cursor > marks filings and records recorded at the cursor, with tick buttons
FAIL  InstitutionsPanel > InstitutionsPanel tick cursor > marks an order issued and executed at their recorded ticks
AssertionError: expected '<section class="panel" …' to contain 'data-cursor="true"'

Test Files  1 failed (1)
     Tests  2 failed | 15 passed (17)
```

GREEN: `Test Files 1 passed (1) — Tests 17 passed (17)`.

### B4. Person inspector

RED (`npx vitest run src/components/PersonInspector.test.ts`):

```
FAIL  PersonInspector > PersonInspector at the cursor > lists the selected person's recorded events at the cursor tick
FAIL  PersonInspector > PersonInspector at the cursor > states that need values are the current snapshot, not the cursor tick
FAIL  PersonInspector > PersonInspector at the cursor > says when the cursor is outside the recorded event window
FAIL  PersonInspector > PersonInspector at the cursor > never treats an unknown tick as tick zero

Test Files  1 failed (1)
     Tests  4 failed | 2 passed (6)
```

GREEN: `Test Files 1 passed (1) — Tests 6 passed (6)`.

### Count-expectation correction (disclosed)

The first per-tab count test used values I derived by hand. After implementation the
projection returned different numbers, and inspection of the real fixture showed why:
the hand count had omitted institution events and had counted a justice event twice
(once as an institution event, once as a scheduled-work entry). The implementation now
shares one `event:` key for both lists, so the recorded event is counted once. The test
expectations were corrected to the independently re-derived values:

- tick 12: institutions `14 → 15` (8 institution events + 2 scheduled events + 4 filings
  + 1 evidence);
- tick 11: institutions `5 → 12 → 11` after the justice-event de-duplication
  (9 distinct events + 1 assignment + 1 order);
- tick 9: institutions `3 → 4` (3 distinct events + 1 order).

No assertion was removed or loosened; only a wrong expected number in a new test was
corrected.

## The pause rule as implemented

Code: `crates/fde-server/src/lib.rs`.

- `Owner` gains `last_control_revision: u64` (line ~266), initialised to `0` in
  `build_app` (line ~627).
- Every accepted control, including `reset`, sets
  `self.last_control_revision = next` next to `self.revision = next` in
  `Owner::apply` (line ~526). `pump_once` advances only `revision`.
- The version check in `Owner::apply` (line ~479) is:

```rust
if request.expected_state_version != self.revision
    && !(matches!(&control, Control::Pause)
        && request.expected_state_version >= self.last_control_revision
        && request.expected_state_version <= self.revision)
{
    return error(
        StatusCode::CONFLICT,
        "STATE_VERSION_CONFLICT",
        "State changed; fetch a fresh snapshot",
    );
}
```

Exact rule: a pause is accepted when
`last_control_revision <= expected_state_version <= current revision`.
Every other control keeps the exact check. Request-ID deduplication, instance
validation, history limits, body validation and the reset identity are untouched.
`docs/g07-live-protocol.md` documents the rule under “Pause and autonomous tick
advances”.

## Verification outputs

### Baseline (before any change)

- `cargo test -p fde-server`: **52 passed** — `host_controls` 15, `runtime_backend` 16,
  `transport` 13, `tuning` 8.
- `lab/replay` `npm test`: **33 files, 508 passed**.

### After

- `cargo test -p fde-server`: **56 passed** — `host_controls` 15, `pause_rule` 4,
  `runtime_backend` 16, `transport` 13, `tuning` 8. Zero failed.
- `cargo clippy -p fde-server --all-targets -- -D warnings`: `Finished` (clean).
- `cargo fmt --check`: clean.
- `cargo test --workspace`: all test-result lines `ok`; zero failed (the existing
  `runtime` suite takes ~276 s).
- `npm test`: **34 files, 537 passed**.
- `npm run typecheck`: clean.
- `npm run build`: clean (`✓ built in 1.55s`; the pre-existing >500 kB chunk warning
  remains).
- `cargo build -p fde-server` and `cargo build -p fde-cli` (the latter is required by
  two smokes and was missing in this fresh worktree).

### Smokes (final `dist`, `FDE_CHROMIUM_EXECUTABLE` set)

| Smoke | Runs | Result |
|---|---|---|
| `smoke:live` | 1 | PASS |
| `smoke:fde15` | 1 | PASS |
| `smoke:connected` | 1 | PASS |
| `smoke:daily-life` | 1 | PASS |
| `smoke:shell` | 5 | 5/5 PASS |
| `smoke:map-inert` | 3 | 3/3 PASS, `non_get_api_requests: 0`, tick/version/hash unchanged |

These final runs were repeated after `7f8422d` and after the final `dist` build. The
screenshot harness also fails if any page renders a nested `<button>`; both tabs passed.

`smoke:live` and `smoke:daily-life` initially failed because `target/debug/fde-cli` had
not been built; after `cargo build -p fde-cli` both passed, with `cli_hash_equal: true`.

### Screenshots (PNG only)

`/tmp/opencode/ux3-shots/`:

- `economy-1440x900.png`, `economy-390x844.png` — cursor 12, marked ledger rows with the
  tick button and visible “AT CURSOR”, plus the per-tab count;
- `institutions-1440x900.png`, `institutions-390x844.png` — cursor 12, marked
  scheduled-work rows in the Institutions tab;
- `topbar-1440x900.png`, `topbar-390x844.png` — “Cursor: tick 12” and “Clear cursor”.

The screenshot harness is `lab/replay/scripts/ux3-shots.cjs` (not registered in
`package.json`). It runs the FDE-15 fixture at population 8, steps 12 ticks, and captures
the two widths.

## Every smoke edit

1. `lab/replay/scripts/live-shell-smoke.cjs` — **tightened assertion**. The previous
   five-attempt retry loop around the space pause was removed. The smoke still waits for
   the page to show `Running`, then presses space exactly once and requires the server to
   report `running === false` within 5 s. A refusal is now a real failure.
2. `lab/replay/scripts/map-inert-smoke.cjs` — **added steps only**. On Overview it
   presses `]` (cursor set), records the hash, presses `[` (previous tick) and clicks
   `Select tick`. These actions are appended to the existing action log; the zero
   non-GET assertion and the unchanged tick/version/hash assertions are untouched.

No other smoke assertion was changed or removed.

## Data gaps (stated in the UI, not invented)

- The snapshot carries **no per-person history**. The person inspector lists recorded
  events at the cursor tick but states plainly that need values are the current snapshot,
  not values at the cursor tick.
- An event whose tick is absent is never marked and never treated as tick 0; the
  inspector says the tick window is unknown rather than empty.
- The returned event window is not complete history. `[` / `]` can only move among ticks
  in that window; a tick outside it is reported as outside, not reconstructed.
- Economy/Institutions counts cover the records those projections actually display. A
  finding shown on both a person and a case, or a justice event shown as both an
  institution event and scheduled work, is counted once via a shared key.
- Evidence rows now show their recorded tick; an absent evidence tick stays “tick
  unknown”.

## Design decisions

- **Pause marker, not a fudge.** `last_control_revision` is the only new state. It is
  updated by accepted controls (including reset) and never by pumps, so the accepted gap
  can only be autonomous ticks. No canonical state, tick, hash, event or replay changes.
- **Pure cursor model.** `src/model/tickCursor.ts` owns matching, adjacency, person-event
  selection and per-tab counts. It is presentation-only; no function returns a host or
  runtime command payload, and `viewHash` remains the only persistence.
- **One visible tick component.** `CursorTick.vue` renders a recorded tick as a button
  (with an optional inline prefix such as “Executed at ”), an unknown tick as plain “tick
  unknown”, and the visible “at cursor” text. Panels add a row outline, so the signal is
  never colour alone.
- **Counts from projections, not from a second parser.** `tabCursorCounts` reuses
  `readEconomy`, `readInstitutions` and `readScheduledWork`, de-duplicating with stable
  keys. With no cursor it returns zeros before running any projection, so the running
  hot path pays nothing.
- **Shortcuts reuse the field guard.** `[` and `]` are resolved by the existing
  `resolveShortcut`, so they are ignored in inputs/textareas/selects and with modifiers
  exactly like the other shortcuts.
- **No nested interactive controls.** Scheduled-work receipts/events and institution
  events are themselves toggle buttons. The tick button is rendered as a sibling in a
  `.row__head`, never nested inside the toggle. `ux3-shots.cjs` asserts
  `document.querySelectorAll('button button').length === 0` on both tabs in a real
  browser.
- **Tabs show the shared count line.** Overview, Map, People, Economy, Institutions,
  Events and Debug each render `N record(s) at tick T` when a cursor is set. Map/People
  count actor-bearing events; Economy/Institutions count their displayed records.

## Known gaps

- Cursor selection **marks and counts** rows; it does not filter, sort or truncate them.
  Pagination still applies before marking (an at-cursor row on page 2 requires paging).
- Economy/Institutions groups start collapsed by design; their tick buttons are visible
  after opening the group, not on first paint.
- The Events tab count is the raw event-window count at the cursor, independent of the
  tab’s own filters.
- `[` / `]` move only among ticks recorded in the event window, not across every tick in
  the simulation’s tick range.
- No per-person need history, calendar, bounded stock series or tuning presets were added
  (contract requests from rounds 1–2 still stand).
- The institutions screenshot shows the scheduled-work section of that tab rather than a
  filing/order row; the filing/finding/order marking is covered by SSR tests and by the
  shared `CursorTick` used throughout the panel.
- Debug tab remains the longest page; no virtualization was added.

## Files changed

Server/documentation (commit `9ad32de`):

- `crates/fde-server/src/lib.rs`
- `crates/fde-server/tests/pause_rule.rs` (new)
- `docs/g07-live-protocol.md`

Lab UI (commit `5457851`):

- `lab/replay/src/model/tickCursor.ts` (new), `tickCursor.test.ts` (new)
- `lab/replay/src/model/liveView.ts`, `liveView.test.ts`
- `lab/replay/src/model/personInspector.ts`
- `lab/replay/src/components/CursorTick.vue` (new)
- `lab/replay/src/components/LiveSimulation.vue`, `LiveTopBar.vue`, `LiveTopBar.test.ts`,
  `LiveTabs.vue`, `MapTab.vue`, `EconomyTab.vue`, `EconomyPanel.vue`,
  `EconomyPanel.test.ts`, `InstitutionsPanel.vue`, `InstitutionsPanel.test.ts`,
  `ScheduledWorkPanel.vue`, `ScheduledWorkPanel.test.ts`, `PersonInspector.vue`,
  `PersonInspector.test.ts`
- `lab/replay/scripts/live-shell-smoke.cjs`, `map-inert-smoke.cjs`,
  `ux3-shots.cjs` (new)

UI fixup (commit `7f8422d`):

- `lab/replay/src/components/ScheduledWorkPanel.vue`
- `lab/replay/src/components/InstitutionsPanel.vue`
- `lab/replay/scripts/ux3-shots.cjs`
