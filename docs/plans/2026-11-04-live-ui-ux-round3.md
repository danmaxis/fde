# Live simulation UI: UX round 3 (pause while running, tick cursor coverage)

**Status**: requested by the user 2026-11-04. Worktree `ux-pause-cursor`, worker opencode
`synthetic/hf:deepseek-ai/DeepSeek-V4.1-Flash`.
**Builds on**: round 1 (`docs/plans/2026-11-03-live-ui-ux.md`) and round 2
(`docs/plans/2026-11-03-live-ui-ux-round2.md`), both with result sections.
**Authority**:
- `FDE_Documentacao_v0.2/docs/08_arquitetura_rust_api_dados.md` §API (commands carry
  `expected_state_version` as optimistic control);
- `docs/g07-live-protocol.md` (the live transport contract);
- `FDE_Documentacao_v0.2/docs/09_dashboard_mapas_debug_web.md` §7 (causality) and §10.

## Problem

1. **Pause can be refused while running.** Every control must carry the exact current
   `state_version`. A running simulation advances that version on every tick, so a pause
   built from the last snapshot often arrives one tick late and gets
   `409 STATE_VERSION_CONFLICT`. The user has to press pause again. `smoke:shell` hides
   this with a retry loop (`8d129c3`).
2. **The tick cursor covers only Overview and Events.** Economy and Institutions list
   tick-stamped records (receipts, scheduled-work events, filings, findings, orders), but
   none of them follow or set the shared cursor. The person inspector shows the cursor
   tick but nothing changes with it.

## Scope

### A. Pause tolerates tick-only advances (server contract, `crates/fde-server`)

Rule: a pause is accepted when the client's `expected_state_version` is **at least the
revision set by the last applied control** (or reset) and **at most the current
revision**. In other words, the only things that happened since the client looked are
autonomous ticks. Anything else stays a conflict:
- an `expected_state_version` older than the last control (another control was applied
  since): `409 STATE_VERSION_CONFLICT`, as today;
- a version ahead of the server: `409 STATE_VERSION_CONFLICT`;
- a wrong `expected_instance_id`: `409 INSTANCE_CONFLICT`;
- request-ID deduplication and every other check are unchanged.

Every other control (start, step, speed, reset, profiler, tuning, `/command`) keeps the
exact-version check. Pause never advances a tick, so canonical state, replay and the
state hash are unaffected. The existing test
`transport.rs::step_retry_and_conflict_are_atomic` (stale pause after a control is a
conflict) must keep passing unchanged.

Test-first in `crates/fde-server/tests/`:
- a pause with a version made stale only by pump ticks is accepted, and the simulation is
  then paused;
- a pause with a version older than the last control is still a conflict, with no
  mutation;
- a pause with a version ahead of the server is a conflict;
- start, step and speed with a tick-stale version are still conflicts.

Update `docs/g07-live-protocol.md` with the rule (the one documentation file the worker
may edit).

**Smoke.** `smoke:shell` currently retries the space-pause up to 5 times. Once the server
rule lands, the smoke must require that the **first** pause press while running succeeds.
This tightens the assertion. Keep the wait for `Running` before pressing.

### B. Tick cursor across tabs (`lab/replay`)

The cursor stays presentation-only, in the URL hash, as today.
1. **Top bar cursor chip.** It shows "Cursor: tick N" with a Clear button, or "No tick
   selected". `[` and `]` move the cursor to the previous or next tick that has a
   recorded event in the snapshot's event window. They are ignored while focus is in a
   field, like the other shortcuts.
2. **Economy.** Receipts, ledger rows, scheduled-work events and resource-flow windows:
   - rows recorded at the cursor tick are marked with an outline and the visible text
     "at cursor", never colour alone;
   - each tick label is a button that sets the cursor;
   - `ResourceFlowBars` "Select tick" is wired to the shared cursor on this tab too.
3. **Institutions.** Filings, findings, orders (issued, executed, expiry), membership
   changes and scheduled-work entries get the same marking and tick buttons. A record
   whose tick is unknown is never marked, and its label stays "tick unknown".
4. **Person inspector.** It lists the selected person's recorded events at the cursor
   tick, from the snapshot's event window. It states plainly that need values are the
   current snapshot and not the values at the cursor tick, because the snapshot carries
   no per-person history. If the cursor tick is outside the event window, it says so.
5. **Counts.** Each tab shows "N records at tick T" when a cursor is set, so users can see
   where the cursor matters without scrolling.

Pure functions in `src/model/` decide matching, adjacency (`[` / `]`) and counts, and are
tested first. They also assert that cursor changes produce no host or runtime command
payload.

## Invariants

- The browser makes no domain decisions. Only the pause rule in `crates/fde-server`
  changes, and no other crate.
- Unknown is not zero: an unknown tick is never treated as tick 0.
- Existing roles and accessible names keep working. Smokes may gain steps, but no
  assertion is removed or weakened. The `smoke:shell` change above tightens one.
- `smoke:map-inert` (PT-10) still passes: cursor actions add no non-GET request.
- No new runtime dependencies.

## Verification

- `cargo test -p fde-server`, `cargo clippy -p fde-server --all-targets -- -D warnings`,
  `cargo fmt --check`, and `cargo test --workspace` once at the end.
- `npm test`, `npm run typecheck` and `npm run build` in `lab/replay`.
- All smokes: `smoke:live`, `smoke:fde15`, `smoke:connected`, `smoke:daily-life`,
  `smoke:shell` and `smoke:map-inert`. Run `smoke:shell` five times and `smoke:map-inert`
  three times.
- Screenshots at 1440×900 and 390×844 of Economy and Institutions with a cursor set, and
  of the top bar chip.

## Round 3 result (2026-11-04)

Merged `9f83291`. Worker report: `docs/handoffs/2026-11-04-worker-ux-pause-cursor.md`.
Worker commits are `9ad32de` (server pause rule), `5457851` (cursor marking and counts)
and `7f8422d` (tick buttons kept out of row toggles).

- **Pause.** `Owner` tracks `last_control_revision`, which only accepted controls and
  reset move. A pause is accepted when `last_control_revision ≤ expected_state_version ≤
  revision`, and every other control keeps the exact check. The new
  `crates/fde-server/tests/pause_rule.rs` covers the four plan cases, and
  `step_retry_and_conflict_are_atomic` passes unchanged. `docs/g07-live-protocol.md`
  documents the rule. `smoke:shell` dropped its 5-press retry, so the first press while
  Running must pause.
- **Cursor.** `src/model/tickCursor.ts` holds matching, `[` / `]` adjacency, per-tab
  counts and person events at the cursor. The top bar shows the cursor chip with a Clear
  button. Economy, Institutions and scheduled-work rows show tick buttons and a visible
  "at cursor" label. The person inspector lists events at the cursor and says needs are
  current values. `smoke:map-inert` now also drives `[`, `]` and Select tick, with zero
  non-GET requests.

Coordinator review found no defects. The removed test lines are render-helper signature
changes only.

Verification in the worktree:
- `cargo test -p fde-server`: all suites ok, with 4 new pause tests.
- Clippy with `-D warnings` and fmt: clean.
- `npm test`: 34 files, 537 passed.
- Typecheck and build: clean.
- `smoke:live`, `smoke:fde15`, `smoke:connected` and `smoke:daily-life`: pass.
- `smoke:shell` passed 3 of 3 coordinator runs and 5 of 5 worker runs.
- `smoke:map-inert` passed 2 of 2 coordinator runs and 3 of 3 worker runs.

Open items:
- the cursor marks rows but does not filter them, and paging applies first;
- `[` / `]` move only within the returned event window;
- the Economy ledger panel keeps its older dark styling, with low-contrast muted text
  (this predates the round);
- the round-1 and round-2 data contracts still stand: calendar, series, presets, per-tile
  terrain, local coordinates and per-person history;
- Debug tab height and the replay viewer are still open.
