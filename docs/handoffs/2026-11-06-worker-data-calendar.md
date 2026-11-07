# WORKER_REPORT — data contracts wave 1, D2 (data-calendar)

- Worktree: `data-calendar`
- Branch: `Danilo/data-calendar`
- Base: `569c5d9`
- Plan: `docs/plans/2026-11-06-data-contracts.md`, section D2
- Status: complete except the Events-row rendering, which is in a D1-owned file (see Known gaps)

## Per-item table

| Plan item | Status | Commit | Tests |
|---|---|---|---|
| New `crates/fde-server/src/calendar.rs`: `LabCalendar` config, checked validation, derived clock | Done | `837ff2a` | 6 unit tests in `calendar.rs` |
| Snapshot `scenario.calendar` + `scenario.clock` | Done | `837ff2a` | 3 integration tests in `tests/calendar.rs` |
| "Calendar" protocol-doc section under the snapshot | Done | `837ff2a` | — |
| Pure `src/model/calendar.ts` deriving day/hour and refusing an invalid calendar | Done | `2c87bb8` | 12 tests in `calendar.test.ts` |
| Live top bar shows "Day D · HH:00" | Done | `2c87bb8` | 3 SSR tests in `LiveTopBar.test.ts` |
| Tick cursor chip shows day/hour next to the tick | Done | `2c87bb8` | 1 SSR test (cursor chip) |
| Overview trend axis names the current clock | Done | `2c87bb8` | 2 SSR tests in `OverviewTab.test.ts` |
| Trend-chart tooltips show day/hour next to the tick | Done (TrendChart) | `2c87bb8` | 3 SSR tests in `TrendChart.test.ts` |
| Events rows show day/hour | **Not done — D1 owns `EventsTab.vue`** | — | — |
| Snapshot without `calendar` shows the tick only and says "calendar not recorded" | Done (top bar, cursor, overview, replay) | `2c87bb8` | live + replay SSR tests, both smokes |
| Replay top bar says "calendar not recorded" | Done | `2c87bb8` | 1 SSR test, `smoke:replay` |
| Smoke assertions + screenshots | Done | `5b7743c` | `smoke:shell`, `smoke:replay` |
| Read-only contract proof | Done | `837ff2a` | `calendar_fields_are_a_read_only_projection_of_the_canonical_tick` |

## RED → GREEN (verbatim)

### 1. Server wire contract (test written before `calendar.rs` existed)

RED — `cargo test -p fde-server --test calendar`:

```
running 3 tests
test the_snapshot_carries_the_validated_mvp_calendar_and_a_derived_clock ... FAILED
test reset_keeps_the_calendar_configuration_and_returns_the_clock_to_its_epoch ... FAILED
test calendar_fields_are_a_read_only_projection_of_the_canonical_tick ... FAILED

failures:

---- the_snapshot_carries_the_validated_mvp_calendar_and_a_derived_clock stdout ----

thread 'the_snapshot_carries_the_validated_mvp_calendar_and_a_derived_clock' (1111311) panicked at crates/fde-server/tests/calendar.rs:72:5:
assertion `left == right` failed
  left: Null
 right: Object {"epoch_day": Number(1), "epoch_hour": Number(0), "hours_per_day": Number(24), "schema_version": Number(1), "ticks_per_hour": Number(1)}
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- reset_keeps_the_calendar_configuration_and_returns_the_clock_to_its_epoch stdout ----

thread 'reset_keeps_the_calendar_configuration_and_returns_the_clock_to_its_epoch' (1111310) panicked at crates/fde-server/tests/calendar.rs:183:5:
assertion `left == right` failed
  left: Null
 right: Object {"day": Number(1), "hour": Number(0), "tick_in_hour": Number(0)}

---- calendar_fields_are_a_read_only_projection_of_the_canonical_tick stdout ----

thread 'calendar_fields_are_a_read_only_projection_of_the_canonical_tick' (1111309) panicked at crates/fde-server/tests/calendar.rs:153:5:
assertion `left == right` failed
  left: Null
 right: Object {"day": Number(2), "hour": Number(0), "tick_in_hour": Number(0)}

failures:
    calendar_fields_are_a_read_only_projection_of_the_canonical_tick
    reset_keeps_the_calendar_configuration_and_returns_the_clock_to_its_epoch
    the_snapshot_carries_the_validated_mvp_calendar_and_a_derived_clock

test result: FAILED. 0 passed; 3 failed; 0 ignored; 0 measured; 0 filtered out; finished in 6.82s
```

GREEN — `cargo test -p fde-server --test calendar`:

```
running 3 tests
test reset_keeps_the_calendar_configuration_and_returns_the_clock_to_its_epoch ... ok
test the_snapshot_carries_the_validated_mvp_calendar_and_a_derived_clock ... ok
test calendar_fields_are_a_read_only_projection_of_the_canonical_tick ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.06s
```

GREEN — `cargo test -p fde-server --lib calendar`:

```
running 6 tests
test calendar::tests::an_epoch_hour_carries_past_midnight ... ok
test calendar::tests::an_out_of_range_epoch_is_refused ... ok
test calendar::tests::overflowing_rates_and_ticks_are_refused ... ok
test calendar::tests::sub_hour_ticks_are_kept_as_ticks_not_minutes ... ok
test calendar::tests::mvp_boundaries ... ok
test calendar::tests::zero_divisors_and_unsupported_versions_are_refused ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

### 2. UI calendar model (test written before `calendar.ts` existed)

RED — `npx vitest run src/model/calendar.test.ts`:

```
 FAIL  src/model/calendar.test.ts [ src/model/calendar.test.ts ]
Error: Cannot find module './calendar' imported from /home/ai-debian/orca/workspaces/fde/data-calendar/lab/replay/src/model/calendar.test.ts
 ❯ src/model/calendar.test.ts:3:1

 Test Files  1 failed (1)
      Tests  no tests
```

GREEN — same command:

```
 ✓ src/model/calendar.test.ts (12 tests) 7ms

 Test Files  1 passed (1)
      Tests  12 passed (12)
```

The component SSR assertions were added with their component changes; their correctness is
evidenced by the full suite plus the two browser smokes (below). The derivation itself
(the behaviour that feeds every component) is the RED→GREEN pair above.

## Verification

### Baseline (before any change)

`cargo test -p fde-server`:

```
     Running unittests src/lib.rs (target/debug/deps/fde_server-f2bf39ac81619853)
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     Running unittests src/main.rs (target/debug/deps/fde_server-1ef48b30c40f1f23)
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     Running tests/host_controls.rs (target/debug/deps/host_controls-2d8396b6eb29d49a)
test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 5.01s
     Running tests/pause_rule.rs (target/debug/deps/pause_rule-516c1f1e29571a8b)
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     Running tests/runtime_backend.rs (target/debug/deps/runtime_backend-f06e8a5a4a1747da)
test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.92s
     Running tests/transport.rs (target/debug/deps/transport-ca0a2d4855ae99da)
test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.90s
     Running tests/tuning.rs (target/debug/deps/tuning-c9236a21426bcf35)
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.60s
```

(56 integration tests, 0 lib tests, 0 failures.)

`npm test` in `lab/replay`:

```
 Test Files  44 passed (44)
      Tests  645 passed (645)
   Start at  08:50:22
   Duration  5.04s (transform 50%, import 25%, tests 23%, worker 2%)
```

### After the changes

`cargo test -p fde-server`:

```
     Running unittests src/lib.rs (target/debug/deps/fde_server-f2bf39ac81619853)
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     Running unittests src/main.rs (target/debug/deps/fde_server-1ef48b30c40f1f23)
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     Running tests/calendar.rs (target/debug/deps/calendar-4d5d9d0de85c1bd9)
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.05s
     Running tests/host_controls.rs (target/debug/deps/host_controls-2d8396b6eb29d49a)
test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.96s
     Running tests/pause_rule.rs (target/debug/deps/pause_rule-516c1f1e29571a8b)
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     Running tests/runtime_backend.rs (target/debug/deps/runtime_backend-f06e8a5a4a1747da)
test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.97s
     Running tests/transport.rs (target/debug/deps/transport-ca0a2d4855ae99da)
test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.89s
     Running tests/tuning.rs (target/debug/deps/tuning-c9236a21426bcf35)
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.59s
```

`cargo clippy -p fde-server --all-targets -- -D warnings`:

```
    Checking fde-server v0.1.0 (/home/ai-debian/orca/workspaces/fde/data-calendar/crates/fde-server)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.34s
```

`cargo fmt --check`: exit 0, no diff.

`npm test`:

```
 Test Files  47 passed (47)
      Tests  666 passed (666)
   Start at  09:00:04
   Duration  4.60s (tests 45%, import 38%, transform 14%, worker 3%)
```

`npm run typecheck`: `vue-tsc --noEmit` completed with no diagnostics.

`npm run build`:

```
transforming...
✓ 158 modules transformed.
rendering chunks...
computing gzip size...
dist/index.html                     0.46 kB │ gzip:  0.30 kB
dist/assets/index-oePUapdP.css     82.76 kB │ gzip:  12.68 kB
dist/assets/index-6rVE6Raz.js     411.94 kB │ gzip: 125.25 kB
dist/assets/phaser-DxjpqQsd.js  1,194.43 kB │ gzip: 318.49 kB
✓ built in 1.22s
```

`cargo build -p fde-server -p fde-cli`:

```
   Compiling fde-cli v0.1.0 (/home/ai-debian/orca/workspaces/fde/data-calendar/crates/fde-cli)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.77s
-rwxrwxr-x 2 ai-debian ai-debian 175083760 Nov  6 09:00 target/debug/fde-cli
-rwxrwxr-x 2 ai-debian ai-debian 219526736 Nov  6 08:53 target/debug/fde-server
```

### Smokes (this worktree's binaries, `FDE_CHROMIUM_EXECUTABLE` set)

All passed. `smoke:shell` and `smoke:replay` ran three times each; every run printed
`"status":"PASS"`.

```json
{"status":"PASS","tabs":7,"deep_link":true,"ignored_in_field":true,"space_toggle":true,"period_step":true,"modified_key_ignored":true,"cursor_filter":true,"shift_bracket_step":true,"cursor_window_notice":191,"oldest_returned":191,"calendar_day_hour":true,"navigation_mutations":0,"screenshots":["/tmp/opencode/data-calendar-shots/live-topbar-notice-1440x900-light.png","/tmp/opencode/data-calendar-shots/live-topbar-notice-390x844-light.png","/tmp/opencode/data-calendar-shots/live-topbar-notice-1440x900-dark.png","/tmp/opencode/data-calendar-shots/live-topbar-notice-390x844-dark.png","/tmp/opencode/data-calendar-shots/live-topbar-calendar-1440x900-light.png","/tmp/opencode/data-calendar-shots/live-cursor-chip-1440x900-light.png","/tmp/opencode/data-calendar-shots/live-topbar-calendar-390x844-light.png","/tmp/opencode/data-calendar-shots/live-cursor-chip-390x844-light.png","/tmp/opencode/data-calendar-shots/live-topbar-calendar-1440x900-dark.png","/tmp/opencode/data-calendar-shots/live-cursor-chip-1440x900-dark.png","/tmp/opencode/data-calendar-shots/live-topbar-calendar-390x844-dark.png","/tmp/opencode/data-calendar-shots/live-cursor-chip-390x844-dark.png"],"page_errors":[]}
{"status":"PASS","check":"replay shell","tabs":["Overview","Accounts","Inspector","Scheduled work","Evidence"],"hash_round_trip":true,"calendar":"not recorded","shortcuts":["1","2","3","4","5"],"playback_shortcuts":[" ",".",",","[","]"],"playback_frames":{"start":7,"played":8,"paused":8,"tick_step":4},"frames_moved":[7,8,13],"non_get_requests":0,"replay_requests":6,"api_requests":0,"horizontal_overflow_390":false,"console_errors":[],"page_errors":[],"screenshots":24,"out":"/tmp/opencode/data-calendar-shots"}
{"status":"PASS","canvas":true,"map_navigation_mutations":0,"tick_after_step":1,"reset_population":101,"reset_identity_rotated":true,"cli_hash_equal":true,"map_source":"generated.v1","page_errors":[]}
{"status":"PASS","scenario":"laboratory-fde15","commands_applied":13,"final_tick":14,"commander_restored":true,"deputy_service_ended":true,"resupply_ledger_rows_visible":2,"page_errors":[]}
{"status":"PASS","scenario":"laboratory-fde15","map":{"width":24,"height":24,"facilities":3},"journey_arrived_once":true,"created_contract":2,"dispatched_contract":1,"delayed_delivery_tick":5,"conserved_power":3000,"conserved_wage":8000,"rejected_commands":1,"autonomous_decisions":62,"post_resupply_production":true,"final_tick":16,"map_navigation_mutations":0,"page_errors":[]}
{"status":"PASS","kind":"daily_life","tick":24,"population":30,"completed":586,"by_kind":{"seek_safety":77,"wellbeing":53,"eat":60,"comfort":81,"rest":90,"socialize":83,"work":127,"purchase_food":15},"activity_pagination":true,"cli_hash_equal":true,"navigation_mutations":0,"page_errors":[]}
{"status":"PASS","check":"PT-10 UI inertness","invariant":"map, zoom, filters and views produce no institutional command","paused_throughout":true,"before":{"tick":12,"state_version":1,"state_hash":"df37452f2bcd1d4f90e2b04756c66a9bb5bb9b6eb97a0580cdd6e279b605b070"},"after":{"tick":12,"state_version":1,"state_hash":"df37452f2bcd1d4f90e2b04756c66a9bb5bb9b6eb97a0580cdd6e279b605b070"},"hash":"#tab=map&tile=1.10.10","api_requests":[{"method":"GET","path":"/api/v1/simulation/state"},{"method":"GET","path":"/api/v1/stream"},{"method":"GET","path":"/api/v1/simulation/state"},{"method":"GET","path":"/api/v1/simulation/state"},{"method":"GET","path":"/api/v1/simulation/state"}],"non_get_api_requests":0,"pan_supported":true,"keyboard_map_focus":true,"actions":["load the live shell","open the Map tab","switch to world view","switch to the quadrant view","change the map region to 2","change the map region to 1","wheel zoom in over the canvas","wheel zoom out over the canvas","drag the canvas to pan the camera","pan with ArrowRight while the map has focus","recentre the camera","focus a tile with the arrow keys and press Enter (#tab=map&tile=1.17.17)","press n to focus person 1 and Enter to select","press p to focus person 8 and Enter to select","press Escape twice: focus cursor first, then the selection","click person 1 (Person 1) on the map","press Escape to close the person inspector","click tile 1.10.10 on the map","change the person to 2 through the inspector selector and focus region 1","clear the person through the inspector selector","sort the People table by satiety","apply and clear the event timeline tick filters (timeline rows: 256)","open the why view for the first recorded event","move the tick cursor with [ and ] and click Select tick","switch through all 7 tabs","reload a deep link to tile 1.10.10"],"page_errors":[]}
```

`smoke:map-inert` is the PT-10 proof for the new UI code: zero non-GET API requests and an
unchanged tick, version and state hash.

### Screenshots (`/tmp/opencode/data-calendar-shots/`, PNG)

At 1440×900 and 390×844, light and dark:

- `live-topbar-calendar-<viewport>-<scheme>.png` — live top bar with "TICK 201 DAY 9 · 09:00".
- `live-cursor-chip-<viewport>-<scheme>.png` — "Cursor: tick 191 · Day 8 · 23:00".
- `replay-topbar-<viewport>-<scheme>.png` — replay top bar with "calendar not recorded".
- Existing notice screenshots were regenerated in the same directory.

## Wire contract added

No new route. Both members are additive to the existing snapshot (`GET /api/v1/simulation/state`
and every successful control response, which returns the same snapshot), v1.

### `scenario.calendar`

| Field | Type | Rule |
|---|---|---|
| `schema_version` | integer | Exactly `1`; any other version is refused. |
| `ticks_per_hour` | integer | `>= 1`; `0` is refused (zero divisor). |
| `hours_per_day` | integer | `>= 1`; `0` is refused. |
| `epoch_day` | integer | `>= 1`; `0` is refused. |
| `epoch_hour` | integer | `< hours_per_day`; an hour outside the day is refused. |

The compiled-in MVP configuration is:

```json
{"schema_version":1,"ticks_per_hour":1,"hours_per_day":24,"epoch_day":1,"epoch_hour":0}
```

### `scenario.clock`

| Field | Meaning |
|---|---|
| `day` | One-based day for the snapshot `tick`. |
| `hour` | Hour of that day, `0..hours_per_day-1`. |
| `tick_in_hour` | Integer tick index inside the hour, `0..ticks_per_hour-1`. |

Example at tick 0:

```json
{"scenario":{
  "id":"laboratory","title":"FDE Simulation Lab","epoch":0,
  "calendar":{"schema_version":1,"ticks_per_hour":1,"hours_per_day":24,
              "epoch_day":1,"epoch_hour":0},
  "clock":{"day":1,"hour":0,"tick_in_hour":0}}}
```

At tick 24 the same snapshot reports `{"day":2,"hour":0,"tick_in_hour":0}`. With
`ticks_per_hour = 4`, tick 5 is `{"day":1,"hour":1,"tick_in_hour":1}`; the
sub-hour tick is never converted into minutes.

### Errors and absence

- There is no input route, so there are no request parameters or validation codes
  visible to a client. An invalid compiled-in configuration or an inexpressible tick
  would surface as `422` with `error.code = "INVALID_CALENDAR"`; the MVP constants and
  the server's safe-integer tick bound make this unreachable, and tests assert the
  refusal at the module boundary instead.
- An absent `scenario.calendar` means **not recorded** (e.g. a scripted replay
  document). Clients show the tick only and the text "calendar not recorded"; they
  must not assume 24 hours.

### Read-only proof

`tests/calendar.rs` asserts, in one test:

1. two snapshots have the same `state_version`, `state_hash`, `tick`, `events` and
   `world`;
2. after stepping 24 ticks through HTTP, `tick`, `state_hash` and the serialized
   `events` window equal a bare `fde_runtime::Runtime` driven from the same immutable
   `Scenario`;
3. the reset test asserts the calendar configuration survives a reset and the clock
   returns to its epoch at tick 0.

## Test and smoke edits

### New tests

- `crates/fde-server/src/calendar.rs` — 6 unit tests (MVP boundaries, sub-hour ticks,
  epoch carry, zero divisors/schema, epoch range, overflow).
- `crates/fde-server/tests/calendar.rs` — 3 integration tests (wire shape + derived
  clock, read-only projection against `Runtime`, reset epoch).
- `lab/replay/src/model/calendar.test.ts` — 12 tests (parse/refuse, boundaries,
  epoch carry, safe range, text, suffix, per-tick read).
- `lab/replay/src/components/TrendChart.test.ts` — 3 SSR tests.
- `lab/replay/src/components/OverviewTab.test.ts` — 2 SSR tests.

### Edited tests (additive only — no existing assertion changed or deleted)

- `lab/replay/src/components/LiveTopBar.test.ts` — new `describe('LiveTopBar calendar')`
  with 3 tests. Existing tests untouched; a formatting-only restore of one unchanged
  `describe` line is `520b290`.
- `lab/replay/src/components/ReplayTopBar.test.ts` — 1 new test. Existing tests
  untouched.

### Smoke edits

- `scripts/live-shell-smoke.cjs`:
  - screenshot directory moved to `/tmp/opencode/data-calendar-shots`;
  - new assertions that `.topbar__tick` contains a day and `HH:00` and that the cursor
    chip contains `Cursor: tick N · Day D · HH:00`, with no POST;
  - new screenshot loop for the top bar and the cursor chip at both viewports/schemes;
  - result JSON gains `calendar_day_hour: true`.
- `scripts/replay-shell-smoke.cjs`:
  - screenshot directory moved to `/tmp/opencode/data-calendar-shots`;
  - new assertion that `[data-role=calendar]` reads `calendar not recorded` and the bar
    never contains `Day `;
  - result JSON gains `calendar: 'not recorded'`.

## Shared one-line edits

1. `crates/fde-server/src/lib.rs` — added exactly `mod calendar;` (next to
   `mod runtime_backend;`). Private module; the integration contract is tested through
   HTTP.
2. `lab/replay/src/components/LiveSimulation.vue` — added the single attribute
   `:scenario="view.snapshot?.scenario"` to the existing `<LiveTopBar>` element. The
   prop is the snapshot's scenario projection because `src/model/live.ts` is not in the
   Wave 1 ownership list; extending `LiveSnapshot.scenario` there would have been a
   second shared edit. `calendar.ts` validates the untrusted projection itself.
   Coordinator note: D1 also edits this file to wire its client; the lines do not
   overlap, but the coordinator resolves any conflict.

No other shared file, root Cargo file, `Cargo.lock`, `AGENTS.md`, `IMPLEMENTATION.md` or
other crate was touched. No dependency was added. Nothing was pushed.

## Design decisions

- **Compiled-in, validated configuration.** The MVP calendar is a constant, validated
  on every snapshot with checked arithmetic. No route accepts a calendar, so no new
  mutation surface or authorization decision was introduced.
- **Clock derivation.** `day = epoch_day + tick/ticks_per_day + carry`, where the carry
  comes from `epoch_hour + hour_in_day` crossing midnight. `tick_in_hour` is kept as an
  integer tick index; the UI prints `HH:00` and states the sub-hour tick explicitly
  when `ticks_per_hour > 1`, rather than inventing minutes.
- **Defence in depth in the client.** `readCalendar` re-validates every rule the server
  enforces (version, positive rates, epoch range, safe-integer product) and returns
  `null` rather than a partial calendar. `calendarClock` refuses a tick whose day would
  leave the safe integer range.
- **Not recorded is a first-class state.** No calendar renders as
  "calendar not recorded" in the live bar, the cursor chip, the overview and the replay
  bar. No code path defaults to 24 hours.
- **Backwards-compatible bar.** `LiveTopBarView.day/hour` stays as a presentation
  override; the validated snapshot calendar wins when present. This kept the existing
  SSR contract intact while adding the real derivation.
- **OverviewTab needs no extra prop.** It already receives the whole `snapshot`, so it
  derives the clock directly; the D2 shared edit stayed at one line.
- **TrendChart takes an optional validated calendar.** The replay document has none, so
  the component demonstrates the "not recorded" path; a live caller can pass a calendar
  without changing the replay contract.

## Data gaps

- The calendar is not configurable through the wire in this wave. A non-MVP calendar
  (different `ticks_per_hour`/`epoch`) exists only in unit tests; the plan did not ask
  for a configuration route.
- The replay document records ticks only and carries no calendar; it will always say
  "calendar not recorded" until a replay format change is specified.
- `src/model/liveChrome.ts` still exposes the older `day`/`hour`/`readCalendar`
  placeholder (reading non-existent top-level snapshot members). It is not in the
  Wave 1 ownership list and was left untouched; the new model is authoritative.

## Known gaps

- **Events rows are not wired.** `EventsTab.vue` is owned by D1, so D2 could not add
  the day/hour text to event rows. `calendar.ts` exports `tickClockText(calendar, tick)`
  and `clockSuffix(scenario, tick)` for that wiring; the coordinator/D1 can pass the
  scenario projection to `EventsTab` and append the suffix. This is the one D2 plan
  bullet not delivered.
- **Live trend tooltips.** The live overview renders `Sparkline.vue` (not owned), which
  has no per-point tooltips — only a text alternative. The clock was added to the
  overview section and to `TrendChart.vue` (owned). Adding it to Sparkline's text
  alternative needs a shared edit outside D2's files.
- `smoke:shell` and `smoke:replay` screenshot directories are now the D2 directory;
  anything else still writing to the old `ux5-ux-cursor-replay-shots` directory was not
  changed.
