# WORKER_REPORT — D3 metric series (`data-metrics`)

Task: `docs/plans/2026-11-06-data-contracts.md` §"Wave 2 detail" D3, in the
`data-metrics` worktree, branch `Danilo/data-metrics`, base `7e4a6a8`. Nothing was
pushed. This report is intentionally untracked.

Summary: the runtime gained a read-only per-tick observer; the server samples a
bounded ring of integer aggregates and answers `GET /api/v1/metrics`; the Overview
trends read that route, `Sparkline` gained per-point tick + day/hour tooltips, and a
tick outside retention is named "not retained", never zero. State hashes, replay
goldens and existing assertions are unchanged.

## 1. Items

| # | D3 item (plan) | Status | Commit(s) | Tests |
|---|---|---|---|---|
| 1 | Runtime: read-only per-tick observer on the step path (`step_n_atomic_observed`), called once per committed tick with the post-tick `World`; cannot mutate; not in hash/snapshot; `step_n_atomic` and `pump_tick` delegate to the observed paths | done | `b2d53e9`, `4db8187` | `crates/fde-runtime/tests/observer.rs` (3) |
| 2 | Rolled-back atomic step discards the buffered samples; the observer receives them only after commit | done | `b2d53e9` | `a_rolled_back_batch_discards_every_buffered_sample` |
| 3 | Test: hash, events and input log byte-identical with/without the observer over the same ticks | done | `b2d53e9` | `the_observer_sees_every_committed_tick_and_changes_no_canonical_state` |
| 4 | Server: `RuntimeBackend` samples every committed tick into a bounded ring (`MAX_METRIC_SAMPLES = 4096`); reset clears it | done | `f3568fc` | `crates/fde-server/tests/metrics.rs` (5), `metrics::tests::the_ring_is_bounded_and_drops_only_the_oldest_sample` |
| 5 | Integer aggregates from the canonical `World`: population, independents, per-resource available/total stock, per-need sum/count, active crises, leaderless institutions; omissions recorded as gaps | done | `f3568fc` | `the_metrics_route_samples_every_committed_tick_without_touching_canonical_state` recomputes every aggregate from the snapshot World and compares |
| 6 | `GET /api/v1/metrics?from_tick&to_tick&series=` read-only, same origin/host rules, response `{schema_version, instance_id, state_version, tick, retained:{from_tick,to_tick}, samples}`; outside retention is an explicit range, not zeros | done | `f3568fc`, `f98d04c` | `the_metrics_route_...`, `a_window_outside_retention_...`, `the_metrics_route_refuses_a_malformed_query_...` |
| 7 | Document the route in a "Metric series" section of the protocol doc | done | `838a6ba`, `f98d04c` | — |
| 8 | UI: the Overview trends read `/api/v1/metrics` and stop accumulating/browser-deriving series | done | `0cc335c`, `10bc08c` | `src/model/metrics.test.ts`, `src/components/OverviewTab.test.ts`, `smoke:daily-life` |
| 9 | `Sparkline.vue`: per-point tooltips with tick and "Day D · HH:00", plus a text alternative (closes the wave 1 open item) | done | `0cc335c`, `5cd7760` | `src/components/OverviewTab.test.ts` (SSR titles), `smoke:daily-life` (hover tooltip), `src/components/Bar.test.ts` unchanged |
| 10 | A tick outside retention is shown as "not retained", never 0 | done | `0cc335c` | `metricSeries` tests, `OverviewTab` retention test, `smoke:daily-life` |
| 11 | `liveClient` gains a read-only `metrics()` GET | done | `0cc335c` | `LiveClient metric reads` (2 tests in `metrics.test.ts`) |
| 12 | Extend `smoke:daily-life` (steps only) to drive the read, the retention notice and a tooltip with GETs only | done | `0cc335c`, `ea0c469` | see §4 |
| 13 | Screenshots at 1440×900 and 390×844, light and dark, with a per-point tooltip and a tick outside retention | done | `0cc335c` | 8 PNGs in `/tmp/opencode/data-metrics-shots/` |
| 14 | Extra, needed for consistency: the Overview tiles read the recorded case stages and the recorded `titular`/`acting` assignments | done | `853f3e9` | `liveOverview.test.ts` +2 tests |

Commits (Conventional Commits, no push):

```
b2d53e9 feat(fde-runtime): sample each committed tick through a read-only observer
f3568fc feat(fde-server): bounded per-tick metric series route
838a6ba docs(protocol): document the metric series route
0cc335c feat(lab-ui): read the server metric series for the Overview trends
853f3e9 fix(lab-ui): read the recorded case stages and office assignments
f98d04c fix(fde-server): refuse a repeated metric series token
5cd7760 fix(lab-ui): keep the sparkline tooltip inside the chart
ea0c469 test(lab-ui): count the metric reads from the first snapshot
10bc08c fix(lab-ui): re-read the metric window only on a tick or instance change
4db8187 perf(fde-runtime): sample a pumped tick without the atomic batch wrapper
```

## 2. RED → GREEN (verbatim)

### 2.1 Runtime observer (`cargo test -p fde-runtime --test observer`)

RED, before the methods existed:

```
error[E0599]: no method named `step_n_atomic_observed` found for struct `Runtime` in the current scope
error[E0599]: no method named `step_n_atomic_observed` found for struct `Runtime` in the current scope
error[E0599]: no method named `step_n_atomic_observed` found for struct `Runtime` in the current scope
error[E0599]: no method named `pump_tick_observed` found for struct `Runtime` in the current scope
error[E0599]: no method named `pump_tick_observed` found for struct `Runtime` in the current scope
error: could not compile `fde-runtime` (test "observer") due to 5 previous errors
```

GREEN:

```
running 3 tests
test pumping_one_tick_samples_it_only_when_the_runtime_advanced ... ok
test a_rolled_back_batch_discards_every_buffered_sample ... ok
test the_observer_sees_every_committed_tick_and_changes_no_canonical_state ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.13s
```

### 2.2 Server route (`cargo test -p fde-server --test metrics`)

RED, before the route and the ring existed:

```
---- a_backend_without_a_metric_ring_reports_metrics_unavailable stdout ----
thread 'a_backend_without_a_metric_ring_reports_metrics_unavailable' panicked at crates/fde-server/tests/metrics.rs:339:5:
assertion `left == right` failed: {"error":{"code":"NOT_FOUND","message":"Unknown API route"}}
  left: 404
 right: 501

---- the_metrics_route_refuses_a_malformed_query_with_a_stable_code stdout ----
thread 'the_metrics_route_refuses_a_malformed_query_with_a_stable_code' panicked at crates/fde-server/tests/metrics.rs:295:9:
assertion `left == right` failed: /api/v1/metrics?limit=10 -> {"error":{"code":"NOT_FOUND","message":"Unknown API route"}}
  left: 404
 right: 400

---- a_window_outside_retention_is_the_retained_range_and_no_samples stdout ----
thread 'a_window_outside_retention_is_the_retained_range_and_no_samples' panicked at crates/fde-server/tests/metrics.rs:262:5:
assertion `left == right` failed: {"error":{"code":"NOT_FOUND","message":"Unknown API route"}}
  left: 404
 right: 200

---- the_metrics_route_samples_every_committed_tick_without_touching_canonical_state stdout ----
thread 'the_metrics_route_samples_every_committed_tick_without_touching_canonical_state' panicked at crates/fde-server/tests/metrics.rs:200:5:
assertion `left == right` failed: {"error":{"code":"NOT_FOUND","message":"Unknown API route"}}
  left: 404
 right: 200

test result: FAILED. 0 passed; 4 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.97s
```

GREEN (after the route, the ring and the duplicate-token rule):

```
running 5 tests
test a_backend_without_a_metric_ring_reports_metrics_unavailable ... ok
test the_metrics_route_refuses_a_malformed_query_with_a_stable_code ... ok
test a_reset_clears_the_retained_series_and_the_new_epoch_starts_at_its_first_tick ... ok
test a_window_outside_retention_is_the_retained_range_and_no_samples ... ok
test the_metrics_route_samples_every_committed_tick_without_touching_canonical_state ... ok

test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.60s
```

### 2.3 Reset clears the ring (behavioral RED)

The clearing line was temporarily removed after the test existed:

```
---- a_reset_clears_the_retained_series_and_the_new_epoch_starts_at_its_first_tick stdout ----
thread 'a_reset_clears_the_retained_series_and_the_new_epoch_starts_at_its_first_tick' (1725488) panicked at crates/fde-server/tests/metrics.rs:318:5:
assertion `left == right` failed
  left: Object {"from_tick": Number(1), "to_tick": Number(3)}
 right: Object {"from_tick": Null, "to_tick": Null}
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 4 filtered out
```

GREEN with the clear restored is in the 5-test run above.

### 2.4 UI metrics transport (`npx vitest run src/model/metrics.test.ts`)

RED, before `src/model/metrics.ts` existed:

```
 FAIL  src/model/metrics.test.ts [ src/model/metrics.test.ts ]
Error: Cannot find module './metrics' imported from /home/…/lab/replay/src/model/metrics.test.ts
 Test Files  1 failed (1)
      Tests  no tests
```

RED for the client read, before `LiveClient.metrics` existed:

```
 FAIL  src/model/metrics.test.ts > LiveClient metric reads > reads the metric window with GET only and never gates controls
TypeError: client.metrics is not a function
 FAIL  src/model/metrics.test.ts > LiveClient metric reads > reports a failed metric read without claiming an empty series
TypeError: client.metrics is not a function
 Test Files  1 failed (1)
      Tests  2 failed | 13 passed (15)
```

GREEN:

```
 ✓ src/model/metrics.test.ts (15 tests) 41ms
 Test Files  1 passed (1)
      Tests  15 passed (15)
```

### 2.5 Overview trends (`npx vitest run src/components/OverviewTab.test.ts`)

RED, before `OverviewTab` accepted metrics:

```
 FAIL  src/components/OverviewTab.test.ts > OverviewTab metric trends > draws the retained metric series with per-point tick and day/hour tooltips
AssertionError: expected '…' to contain 'Population per tick'
 FAIL  src/components/OverviewTab.test.ts > OverviewTab metric trends > marks a tick outside retention as not retained instead of zero
AssertionError: expected '…' to contain 'data-role="overview-retention"'
 FAIL  src/components/OverviewTab.test.ts > OverviewTab metric trends > names a failed metric read instead of drawing an empty series
AssertionError: expected '…' to contain 'The metric series could not be read (Metrics HTTP 503)'
 Test Files  1 failed (1)
      Tests  3 failed | 2 passed (5)
```

GREEN, together with the untouched existing Sparkline assertions:

```
 ✓ src/components/Bar.test.ts (13 tests) 22ms
 ✓ src/components/OverviewTab.test.ts (5 tests) 20ms
 Test Files  2 passed (2)
      Tests  18 passed (18)
```

### 2.6 Overview tiles read the real wire shape (`src/model/liveOverview.test.ts`)

RED:

```
 FAIL  … > reads the recorded case stages, not only the legacy closed names
- Expected
+ Received
  {
    "state": "known",
-   "value": 1,
+   "value": 2,
  }
 FAIL  … > reads the recorded titular and acting office assignments
- Expected
+ Received
  { "state": "known", - "value": 1, + "value": 2 }
 Test Files  1 failed (1)
      Tests  2 failed | 10 passed (12)
```

GREEN:

```
 ✓ src/model/liveOverview.test.ts (12 tests) 37ms
 Test Files  1 passed (1)
      Tests  12 passed (12)
```

## 3. Verification

### 3.1 Baseline, before any change

`cargo test -p fde-runtime -p fde-server` → **292 passed, 0 failed** (1 ignored in
`daily_life_characterization`), across 29 runtime targets (13 lib + 26 integration
targets) and 9 server targets:

```
fde-runtime lib 13 · admission_batch 4 · batch_profile 5 · budget_preflight 12 ·
connected_laboratory 8 · contract_commands 8 · contract_schedule 5 · daily_life 6 ·
daily_life_characterization 0 (1 ignored) · fde15_scenario 10 · followup_arrears 2 ·
followup_custody_travel 2 · followup_profile 3 · fuel_shortage 3 ·
institutions_schedule 21 · justice_activity 3 · justice_commands 11 ·
justice_schedule 8 · kind_reset 8 · laboratory_kind 14 · maintenance_schedule 7 ·
operations_schedule 12 · population 11 · production_schedule 4 · remote_arrivals 9 ·
runtime 18 · spatial_laboratory 9 · state_hash_oracle 3 · tick_cost 2
fde-server lib 6 · main 0 · calendar 3 · events_api 6 · host_controls 15 ·
pause_rule 4 · runtime_backend 16 · transport 13 · tuning 8
```

`npm test` in `lab/replay` → **52 files, 708 passed** (the expected 708). The
worktree had no `node_modules`; `npm ci` installed the locked dependencies first.
No dependency was added or changed.

### 3.2 Final

`cargo test -p fde-runtime -p fde-server`: **303 passed, 0 failed, 1 ignored** across
42 targets (292 baseline + 3 `observer` + 5 `metrics` + 3 `metrics::tests`). Every
target that existed before reports the same count as the baseline, including
`state_hash_oracle` (3) and the replay/hash coverage; the three new/changed targets:

```
     Running tests/observer.rs (target/debug/deps/observer-eb5226f0cb58b11c)
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.16s

     Running unittests src/lib.rs (target/debug/deps/fde_server-f2bf39ac81619853)
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s

     Running tests/metrics.rs (target/debug/deps/metrics-42e78364a06edef2)
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.19s
```

`cargo clippy -p fde-runtime -p fde-server --all-targets -- -D warnings`: clean,
`Finished \`dev\` profile [unoptimized + debuginfo] target(s) in 1.98s`, exit 0.

`cargo fmt --check`: clean, exit 0.

`npm test`: **53 files, 728 passed** (708 baseline + 15 `metrics.test.ts` + 3
`OverviewTab` + 2 `liveOverview`).

`npm run typecheck`: clean. `npm run build`: clean (only the pre-existing chunk-size
advisory).

`cargo build -p fde-server -p fde-cli`: clean; smokes used
`$PWD/target/debug/fde-server` and `$PWD/target/debug/fde-cli`.

### 3.3 Smokes (all seven; `daily-life` and `map-inert` three times)

```
=== live ===        PASS
{"status":"PASS","canvas":true,"map_navigation_mutations":0,"tick_after_step":1,
 "reset_population":101,"reset_identity_rotated":true,"cli_hash_equal":true,
 "map_source":"generated.v1","page_errors":[]}
=== fde15 ===       PASS
{"status":"PASS","scenario":"laboratory-fde15","commands_applied":13,"final_tick":14,
 "commander_restored":true,"deputy_service_ended":true,
 "resupply_ledger_rows_visible":2,"page_errors":[]}
=== connected ===   PASS
{"status":"PASS","scenario":"laboratory-fde15","map":{"width":24,"height":24,"facilities":3},
 "journey_arrived_once":true,"created_contract":2,"dispatched_contract":1,
 "delayed_delivery_tick":5,"conserved_power":3000,"conserved_wage":8000,
 "rejected_commands":1,"autonomous_decisions":62,"post_resupply_production":true,
 "final_tick":16,"map_navigation_mutations":0,"history_gets":2,"page_errors":[]}
=== daily-life 1/3, 2/3, 3/3 === PASS
{"status":"PASS","kind":"daily_life","tick":24,"population":30,"completed":586,
 "by_kind":{"seek_safety":77,"wellbeing":53,"eat":60,"comfort":81,"rest":90,
            "socialize":83,"work":127,"purchase_food":15},
 "activity_pagination":true,"cli_hash_equal":true,"navigation_mutations":0,
 "metric_reads":2,"overview_retention":true,"spark_tooltip":true,"page_errors":[]}
=== shell ===       PASS
{"status":"PASS","tabs":7,"deep_link":true,"ignored_in_field":true,"space_toggle":true,
 "period_step":true,"modified_key_ignored":true,"cursor_filter":true,
 "shift_bracket_step":true,"cursor_window_notice":191,"oldest_returned":191,
 "calendar_day_hour":true,"navigation_mutations":0,…,"page_errors":[]}
=== map-inert 1/3, 2/3, 3/3 === PASS
{"status":"PASS","check":"PT-10 UI inertness","paused_throughout":true,
 "before":{"tick":12,"state_version":1,"state_hash":"df37452f…"},
 "after":{"tick":12,"state_version":1,"state_hash":"df37452f…"},
 "non_get_api_requests":0,"history_requests":7,"history_cursor_read":"24 records at tick 1",
 "page_errors":[]}
=== replay ===      PASS
{"status":"PASS","check":"replay shell",…,"calendar":"not recorded",
 "non_get_requests":0,"replay_requests":6,"api_requests":0,
 "horizontal_overflow_390":false,"console_errors":[],"page_errors":[],"screenshots":24,
 "out":"/tmp/opencode/data-calendar-shots"}
```

`daily-life` reads `/api/v1/metrics` twice (the initial snapshot and the 24-tick
advance) and both are GETs; `map-inert` reports `non_get_api_requests: 0` with the
metric reads included in the captured API list, and `history_requests: 7` unchanged
from the baseline.

One extra observation, reported honestly: `map-inert` run 3 of the first batch (before
the final `LiveSimulation` watcher change, while the sibling worker's build and this
task's screenshot run shared the machine) failed at the pre-existing
`page.waitForSelector('canvas', { timeout: 15000 })` with "34 × locator resolved to
hidden <canvas>". `map-inert-smoke.cjs` and `MapTab.vue` are untouched by this task;
the two runs before it passed, and the final batch above passed three times in a row
(`non_get_api_requests: 0`). It is recorded as a load-sensitive flake of the Phaser
canvas becoming visible, not as a D3 regression.

Screenshots (PNG only, `/tmp/opencode/data-metrics-shots/`):

```
overview-trends-1440x900-light-tooltip.png
overview-trends-1440x900-light-not-retained.png
overview-trends-1440x900-dark-tooltip.png
overview-trends-1440x900-dark-not-retained.png
overview-trends-390x844-light-tooltip.png
overview-trends-390x844-light-not-retained.png
overview-trends-390x844-dark-tooltip.png
overview-trends-390x844-dark-not-retained.png
```

Each was taken after a real 24-tick step; the tooltip shots hover the tick-24 point
(`tick 24 · Day 2 · 00:00: 30`), the not-retained shots hover the tick-0 marker
(`tick 0 · not retained`) and the retention notice is visible under the trends.

## 4. Exact wire contract added

### `GET /api/v1/metrics`

Same local-only Host/Origin policy as `GET /simulation/state`; no body; no control.

| Parameter | Type | Behavior |
|---|---|---|
| `from_tick` | nonnegative safe integer | Inclusive lower bound. Absent = unbounded. `from_tick > to_tick` → `400`. |
| `to_tick` | nonnegative safe integer | Inclusive upper bound. Absent = unbounded. |
| `series` | comma-separated list | Members: `population`, `independents`, `active_crises`, `leaderless_institutions`, `stocks`, `needs`, `stock.<resource-id>`. Absent = every member. Unknown, empty or repeated member → `400`. Repeated query parameter → `400`. |

`+` is a space and `%XX` is decoded, as on the event routes. Unknown query
parameters → `400`. The response is `200`:

```json
{
  "schema_version": 1,
  "instance_id": "server-epoch-identifier",
  "state_version": 9,
  "tick": 14,
  "retained": {"from_tick": 1, "to_tick": 14},
  "samples": [
    {"tick": 1, "population": 30, "independents": 4, "active_crises": 0,
     "leaderless_institutions": 2,
     "stocks": {"1": {"available": 5250, "total": 6250}},
     "needs": {"satiety": {"sum": 2100, "count": 30}}}
  ]
}
```

- `samples` are ascending by tick and carry only the requested members: an absent
  member is "not requested or not recorded", never a recorded zero.
- `retained` is the ring's range at this moment, regardless of the request;
  `from_tick`/`to_tick` are both `null` when nothing is retained. A request outside
  retention is `200` with `samples: []` and that range.
- `stocks.<id>.available|total` are canonical scaled integers summed over accounts;
  `total` includes reserved, in-transit and inaccessible stock. `null` means the sum
  could not be represented as a safe integer.
- `needs.<name>.sum|count` are integers; the client divides.
- `population`/`independents`/`active_crises`/`leaderless_institutions` are counts.

Errors:

| Status | Code | Cause |
|---|---|---|
| `400` | `INVALID_METRIC_QUERY` | invalid, duplicate or unknown parameter; non-integer, unsafe or negative bound; `from_tick > to_tick`; unknown/empty/repeated series member |
| `501` | `METRICS_UNAVAILABLE` | the backend implements no metric ring (the `LabBackend::metric_log` default) |
| `4xx/5xx` | usual transport/backend classes | e.g. `BACKEND_UNAVAILABLE` when faulted |

Read-only: the route never applies a control, advances the tick or the state
version, appends an event or changes the hash. The integration test compares the
whole snapshot JSON before and after, including for rejected queries.

### Runtime API (host-side, not HTTP)

```rust
pub fn step_n_atomic_observed(&mut self, count: u32, observer: &mut impl FnMut(&World))
    -> Result<Vec<StepResult>, RuntimeError>;
pub fn pump_tick_observed(&mut self, observer: &mut impl FnMut(&World))
    -> Result<Option<StepResult>, RuntimeError>;
pub fn step_n_atomic(&mut self, count: u32) -> Result<Vec<StepResult>, RuntimeError>; // delegates
pub fn pump_tick(&mut self) -> Result<Option<StepResult>, RuntimeError>;              // delegates
```

`World` is now re-exported from `fde_runtime` (`pub use fde_core::world::World;`) so
a host can name the observer's argument type.

## 5. Test and smoke edits

New files:

- `crates/fde-runtime/tests/observer.rs` — 3 tests.
- `crates/fde-server/tests/metrics.rs` — 5 tests.
- `crates/fde-server/src/metrics.rs` — route, sample/ring types and 3 unit tests.
- `lab/replay/src/model/metrics.ts` and `metrics.test.ts` — 15 tests.

Extended (no existing assertion edited or removed):

- `lab/replay/src/model/liveOverview.test.ts` — +2 tests (case stages; titular/acting).
  The two existing fixture-style tests still pass unchanged, so `assignments` and the
  legacy stage names remain readable.
- `lab/replay/src/components/OverviewTab.test.ts` — +3 tests; the `snapshot` helper
  gained an optional `tick` and `render` an optional `metrics` prop. The two existing
  clock tests are untouched and pass.
- `lab/replay/scripts/daily-life-smoke.cjs` — steps only: the metric request listener
  is registered before the first snapshot so every read is counted; after the CLI
  parity check the script opens Overview, waits for the server trends, asserts the
  tick-0 retention notice, hovers the last point and asserts
  `tick 24 · Day 2 · 00:00`, asserts `/api/v1/metrics` reads are GET-only and that no
  POST occurred, then returns to People for the pre-existing pagination step
  (required because the smoke must now leave the People tab to exercise Overview).
  No existing assertion was weakened; the final log line gained `metric_reads`,
  `overview_retention`, `spark_tooltip`.
- `crates/fde-server/src/lib.rs` — `mod metrics;`, the route, the `MetricLog` export
  and the `LabBackend::metric_log` default (all part of the D3 route work).
- `crates/fde-server/src/runtime_backend.rs` — sampling on `Step` and `pump`, clearing
  on both reset paths, `metric_log`.

Shared one-line edits (conflict surface with the D4 worker):

- `lab/replay/src/components/LiveSimulation.vue` — a `metricRead` state, one watcher
  and the `:metrics="metricRead"` prop on `OverviewTab`. D4 also edits this file; the
  coordinator resolves the overlap.
- `crates/fde-runtime/src/lib.rs` — the `pub use fde_core::world::World;` re-export
  (with a three-line doc comment) required by the observer's public signature. It is
  additive and does not change any hash.

## 6. Design decisions

1. **Buffered committed Worlds, not an observer with rollback callbacks.** The plan's
   example signature is `FnMut(&World)`, and the batch is all-or-nothing, so the
   runtime holds each committed `World` until the last tick commits and only then
   calls the observer. Cost: one extra `World` clone per tick on the *observed batch*
   path, bounded by `max_step_n` (the HTTP step control caps at 100). The single-tick
   pump samples the committed `World` directly after `step()` returns (no batch, no
   extra clone), and the unobserved batch path is unchanged. A trait with an explicit
   `discard()` would avoid the batch clones but is a larger public surface and further
   from the approved shape.
2. **Tick 0 is not sampled.** The plan says a reset clears the ring and that a sample
   is taken after each committed tick. Seeding tick 0 at reset would contradict
   "reset clears it"; instead the series honestly starts at the first committed tick
   and the UI shows tick 0 as "not retained" on a fresh run. That is also the natural
   demonstration of the not-retained rule.
3. **Group-level `series` tokens.** `stocks` and `needs` are groups; only a resource
   is individually addressable (`stock.<id>`), because the need names are a closed
   six-member map and per-need selection would add a second spelling of the wire
   names in the host. A requested but unrecorded resource simply has no entry.
4. **Absent member = not requested or not recorded.** The sample is built member by
   member, so a filtered response never carries a zero it was not asked for. `null`
   is reserved for an aggregate that cannot be represented as a safe integer.
5. **Terminal case stage = `archived` or `finalized`.** These are the only stages the
   core's own transition table treats as finalisable ends; `insufficient_evidence`
   can still become `finalized` or `archived`, so it counts as active, matching the
   tile's rule. This is a presentation definition, documented in the protocol.
6. **Overview trends replaced the two event-count sparklines.** The approved
   aggregate list has no event-kind counts, and the plan says the browser must stop
   deriving series. The trends now show population, independents, active crises,
   institutions without a leader and mean satiety — five server series, each with
   per-point tick/clock tooltips.
7. **The UI requests a bounded 200-tick window and an explicit series list.** The
   ring holds 4096 samples, but a 200-tick window keeps each read small; a stale
   answer is dropped by a generation counter in `LiveSimulation`.
8. **The tiles were corrected to the real wire shape.** `active_crises` would
   otherwise disagree between the tile (which never matched a real stage name) and
   the series, and `leaderless_institutions` counted every organization with offices
   because it looked for a JSON member the World never writes. Both fixes are
   additive (legacy names remain readable) so no existing test changed.
9. **`metric_log` defaults to `None`.** It mirrors D1's `event_log`: a backend that
   keeps no series answers `501 METRICS_UNAVAILABLE` instead of inventing samples,
   and the transport tests can use a fake backend without a ring.
10. **Query parsing is a local copy of the event-route rules** (percent decoding, `+`
    as space, duplicate-parameter rejection). Sharing the helper would mean a new
    cross-module surface outside the owned files; the duplication is small and
    covered by the malformed-query test.

## 7. Data gaps

What the `World` does not record, and what was therefore omitted rather than
invented:

- **Event-kind counts per tick** (for example production blocks or decisions). The
  old Overview sparklines derived these in the browser from whatever events the
  client had received; the server does not aggregate them, and the approved
  aggregate list does not include them, so they are gone rather than re-derived.
- **Faction/organization-scoped series.** Doc 08 names `/metrics` as "por
  intervalo/facção"; D3 specifies only world-wide aggregates. No per-faction series
  exists.
- **Living-only population.** `population` counts recorded people, who remain in the
  `World` after death; a "living" aggregate is not defined by the plan.
- **Crisis severity or per-case stage series.** Only the count of active cases is
  recorded; there is no severity field in the `World`.
- **Ledger flow aggregates per tick.** `ResourceFlowBars` still sums the snapshot's
  ledger window; no per-tick flow series is sampled.
- **Wall-clock time.** By design: every axis is a tick, and day/hour come only from
  the validated presentation calendar.
- **Samples before the first committed tick.** A freshly started or reset process
  retains nothing until its first tick; `retained` is `{"from_tick":null,
  "to_tick":null}` and the UI says so.

## 8. Known gaps

- The UI window is fixed at `METRIC_WINDOW_TICKS = 200`; there is no "load older
  metrics" control for the remaining retained ticks (up to 4096). The route can
  answer them; the Overview does not ask.
- Each tick advance re-reads the whole 200-tick window. Payload is bounded (about
  30–60 KiB for five series) but it is not an incremental read.
- The retention bound is unit-tested on `MetricRing` (4097 pushes → oldest dropped)
  and exercised by the route's real ring, but no integration test pushes 4096 real
  ticks through the runtime.
- `Sparkline` tooltips are an HTML overlay plus an SVG `<title>`/`aria-label`
  fallback; there is no touch-specific interaction beyond focus.
- `smoke:map-inert` failed once across the attempts made on this loaded machine, at
  the pre-existing `page.waitForSelector('canvas')` (a hidden Phaser canvas), with the
  script and `MapTab` untouched by this task; the two runs before it passed, and the
  final three consecutive runs passed (`non_get_api_requests: 0`). Exact evidence is
  in §3.3.
- The screenshots demonstrate "tick 0 not retained" rather than the 4096-sample
  boundary; taking the boundary would require thousands of steps.
