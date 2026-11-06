# Data contracts for the live UI

**Status**: requested by the user 2026-11-06 ("do the smaller UI items first then the
data"). UX rounds 1–5 are merged. The work runs in waves, and each wave's workers run in
parallel worktrees on opencode `synthetic/hf:deepseek-ai/DeepSeek-V4.1-Flash`.

**Authority**:
- `FDE_Documentacao_v0.2/docs/08_arquitetura_rust_api_dados.md` §6, the API table:
  - `GET /events`, a feed paginated by tick, actor and type;
  - `GET /events/{id}/causes`;
  - `GET /metrics`, aggregated series with limited retention (§9);
  - `GET /lab/regions/{id}`;
- `07_motor_tempo_eventos_determinismo.md` §1: one canonical `SimClock`, with the MVP
  proposal that 1 tick is 1 simulated hour. Retain a bounded event history on the server;
- `09_dashboard_mapas_debug_web.md` §3 (tick, day and hour in the top bar), §6
  (inspector history) and §7 (the causal graph);
- `02_mundo_territorios_mapas.md` §2 (`Region` / `LocalTile`);
- `docs/g07-live-protocol.md` (the transport contract).

**Constraints (AGENTS.md)**:
- No wall time in canonical state. Explicit versions.
- Unknown is not zero.
- Tuning presets are validated, versioned configuration, and applying one goes through
  the audited revision.
- The core stays free of environment, HTTP and UI concerns.
- Existing state hashes, replay files and golden tests must not change unless a wave
  says so explicitly. None of the wave 1 items change them.

## Wave 1 (read-only, no canonical change)

### D1. Event history (`data-events-history`)

The runtime keeps every `CausalEvent` in memory (bounded by `RuntimeConfig.max_events`).
The snapshot carries only the last `MAX_RECENT_EVENTS = 256`.

Server, `crates/fde-server`:
- **`GET /api/v1/events`** with query parameters:
  - `from_tick`, `to_tick` (inclusive);
  - `actor` (person ID);
  - `rule` (`rule_id`);
  - `after` (an event-ID cursor);
  - `limit` (1–256, default 100).
- The response is `{schema_version, instance_id, state_version, tick, events, next_after,
  total_matching}`, in ascending event ID order.
- It is read-only and must not change the state version, the hash or anything else.
- Invalid or unknown parameters are `400` with a stable error code. An empty result is a
  known empty list, not an error.
- **`GET /api/v1/events/{id}/causes`** returns the recorded `caused_by` chain backwards
  and the recorded consequences forwards, with a depth bound. An unknown ID is `404`.
- The same origin, host and body rules apply as for `GET /simulation/state`.
- Document both routes in `docs/g07-live-protocol.md`, in a new "Event history" section
  placed after "Pause and autonomous tick advances".

UI, `lab/replay`:
- `liveClient` gains read-only `events(query)` and `causes(id)`.
- When the cursor is older than the window, the tab counts, the person inspector and the
  Events timeline fetch that tick's events through `GET /api/v1/events`. They then show
  real records instead of the round-5 "older than the returned event window" notice. The
  notice remains for a failed fetch, or for history the runtime itself no longer holds.
- **Person history.** The person inspector lists that person's recorded events, paged
  through `actor=`. This is doc 09 §6 "histórico".
- The Events tab gets a "Load older events" button.
- The why view uses `causes` when a chain leaves the window.
- PT-10 still holds: every new request is a `GET`. `smoke:map-inert` asserts zero
  non-GET requests while it drives these fetches.

### D2. Calendar (`data-calendar`)

Day and hour are derived from the canonical integer tick using a validated, versioned
laboratory calendar. **It is not stored in canonical state**, so the state hash and
existing snapshots do not change.

Server, `crates/fde-server`, a new `calendar.rs`:
- `LabCalendar { schema_version: 1, ticks_per_hour: 1, hours_per_day: 24, epoch_day: 1,
  epoch_hour: 0 }`, following doc 07's MVP proposal.
- It is validated with checked arithmetic. Zero divisors and overflow are refused.
- The snapshot's `scenario` object gains `calendar` (the config) and `clock` (`day`,
  `hour` and `tick_in_hour` for the current tick).
- Document it in `docs/g07-live-protocol.md`, in a "Calendar" section under the snapshot
  description.

UI:
- A pure `src/model/calendar.ts` derives day and hour for any tick from the snapshot's
  calendar, and refuses an invalid calendar.
- The live top bar shows "Day D · HH:00".
- The tick cursor chip, the Events rows and the trend-chart tooltips show day and hour
  next to the tick.
- A snapshot without `calendar` shows the tick only and says "calendar not recorded".
  The replay viewer (whose document has no calendar) does the same. Never guess 24
  hours.

### Wave 1 file ownership

D1 and D2 both touch `crates/fde-server` and `docs/g07-live-protocol.md`, so they keep
their edits apart:
- **D1 owns**:
  - `crates/fde-server/src/lib.rs` (routes) and a new `crates/fde-server/src/events_api.rs`;
  - `crates/fde-server/tests/events_api.rs`;
  - the "Event history" section of the protocol doc;
  - in `lab/replay`: `liveClient.ts`, `tickCursor*.ts`, `eventTimeline*.ts`,
    `EventsTab.vue`, `PersonInspector.vue`, `personInspector*.ts`, `MapTab.vue`,
    `EconomyTab.vue`, `InstitutionsPanel.vue`, `ScheduledWorkPanel.vue`,
    `EconomyPanel.vue`, `scripts/map-inert-smoke.cjs` and
    `scripts/connected-laboratory-smoke.cjs`.
- **D2 owns**:
  - `crates/fde-server/src/runtime_backend.rs` (snapshot `scenario` only) and a new
    `crates/fde-server/src/calendar.rs`;
  - `crates/fde-server/tests/calendar.rs`;
  - the "Calendar" section of the protocol doc;
  - in `lab/replay`: a new `src/model/calendar*.ts`, `LiveTopBar.vue`,
    `ReplayTopBar.vue`, `TrendChart.vue`, `OverviewTab.vue`, `scripts/live-shell-smoke.cjs`
    and `scripts/replay-shell-smoke.cjs`.
- **Shared, each with a one-line edit only:**
  - `crates/fde-server/src/lib.rs`: D2 adds only `mod calendar;`;
  - `LiveSimulation.vue`: D1 wires the client, D2 passes the calendar prop.

  Both list these lines in their reports, and the coordinator resolves any conflict.

## Wave 2 (planned after wave 1 merges)

- **D3. Metric series.**
  - `GET /api/v1/metrics?from_tick&to_tick&series=`.
  - Bounded server-side retention of per-tick aggregates: population, independents,
    per-resource available and total stock, need means, and active crises.
  - Each aggregate is computed from canonical state after each tick, and is not part of
    the hash or of canonical state. Reset clears it.
  - The Overview trends use it. Today the UI only has the series it accumulated since the
    page loaded.
- **D4. Tuning presets.**
  - Validated, versioned presets in `crates/fde-runtime/src/tuning.rs` metadata
    (`tuning.presets[]`, each a named set of changes within the validated ranges).
  - The UI applies a preset by queueing the existing audited revision with the preset's
    changes, so no new mutation path is added.
  - Also fix the all-zero `needs.activity_decay` defaults only if the specification
    gives values. Otherwise record them as a gap.

## Wave 3 (planned after wave 2)

- **D5. Per-tile terrain and local coordinates.**
  - The environment addon (`crates/fde-environment`) exposes `LocalTile { terrain,
    walkable, traversal_cost }` per doc 02 §2 through the map document or
    `GET /lab/regions/{id}`.
  - Visible local movement positions are presentation-level, derived from the region
    graph without changing canonical travel (doc 02: "the global cost of a trip does not
    depend on how many times the player opens the local map").
  - This needs its own design note before implementation.

## Verification (each wave)

- `cargo test -p fde-server`, `cargo clippy -p fde-server --all-targets -- -D warnings`,
  `cargo fmt --check`, and `cargo test --workspace` once at the end.
- The existing state-hash and replay golden tests must pass unchanged.
- `npm test`, `npm run typecheck` and `npm run build`.
- All seven smokes. `smoke:map-inert` and the smoke each worker extends run three times.

## Wave 1 result (2026-11-06)

Both items merged into `g07-integration`.

**D2, calendar.** Merged `8dc8109`, with worker commits `837ff2a`..`520b290`. Report:
`docs/handoffs/2026-11-06-worker-data-calendar.md`.
- `crates/fde-server/src/calendar.rs` adds `LabCalendar` (the MVP values, validated,
  with checked arithmetic). The snapshot's `scenario` carries `calendar` and `clock`.
  Tests assert that the state hash and version do not change.
- The UI shows "Day D · HH:00" in the top bar, the cursor chip, `TrendChart` and the
  Overview. The replay viewer says "calendar not recorded".

**D1, event history.** Merged `ad48acd`, with worker commits `54d7b7a`..`a6b678a`. Report:
`docs/handoffs/2026-11-06-worker-data-events-history.md`.
- `GET /api/v1/events` takes `from_tick`, `to_tick`, `actor`, `rule`, `after`, `before`
  and `limit` (≤ 256). `GET /api/v1/events/{id}/causes` has a depth limit of at most 32.
- `LabBackend::event_log` is a trait default that returns `None`, so a backend without a
  log answers `501 EVENT_HISTORY_UNAVAILABLE`.
- The UI:
  - reads cursor ticks older than the window (`CursorHistory`);
  - adds person history paged by actor;
  - adds "Load older events";
  - completes why-view chains through `causes`.
- The only merge conflict was the two `mod` lines in `lib.rs`.

**Coordinator fixes.**
- `5233860`: D1 reported that `smoke:shell`, a D2 file, asserted the round-5 notice,
  which now appears only while a history read is pending or after it failed. The check
  passed only by catching the moment before the fetch finished. The smoke now:
  - refuses `GET /api/v1/events` through Playwright routing;
  - asserts the notice, including "The history read failed", and asserts no zero;
  - then allows the read and asserts the stepped tick's real count, using only GET
    reads.

  The notice screenshots are renamed `live-topbar-notice-failed-read-*`.
- `c7fd10f`: Events rows show "t6 · Day 1 · 06:00" when a calendar is recorded. This was
  the D2 bullet blocked by file ownership. It was written test-first: the new
  `EventsTab.calendar.test.ts` was RED, then GREEN. `smoke:map-inert` parsed the row
  label by stripping the "t" and failed on the new suffix; it now reads the leading
  `t<tick>`, and the assertion is unchanged.

Verification on `g07-integration` at `c7fd10f`:
- `cargo test -p fde-server`: 71 passed.
- `cargo test --workspace`: 1374 passed, 0 failed.
- Clippy with `-D warnings` and fmt: clean.
- `npm test`: 52 files, 708 passed.
- Typecheck and build: clean.
- Smokes:
  - `live`, `fde15`, `connected`, `daily-life` and `replay`: pass;
  - `shell`: 3 of 3;
  - `map-inert`: 3 of 3, with `non_get_api_requests: 0`.
- State-hash and replay golden tests: unchanged.

Open item: live trend sparklines (`Sparkline.vue`) have no per-point tooltip, so the clock
appears only in `TrendChart` and the Overview section. That is better handled together
with D3.
