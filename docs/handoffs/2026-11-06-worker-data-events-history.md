# WORKER_REPORT — D1 event history (`data-events-history`)

Task: `docs/plans/2026-11-06-data-contracts.md` §Wave 1 D1. Worktree
`data-events-history`, branch `Danilo/data-events-history`, base `569c5d9`.
Nothing was pushed. Report is intentionally untracked.

## 1. Items

| # | D1 item (plan) | Status | Commit(s) | Tests |
|---|---|---|---|---|
| 1 | `GET /api/v1/events` with `from_tick`, `to_tick`, `actor`, `rule`, `after`, `limit` (1–256, default 100); `{schema_version, instance_id, state_version, tick, events, next_after, total_matching}`, ascending id | done | `54d7b7a` | `tests/events_api.rs`: `the_history_route_pages_the_retained_log_…`, `the_history_route_filters_by_tick_actor_and_rule_and_pages_by_cursor` |
| 2 | Read-only: no state version/hash/event-log change | done | `54d7b7a` | same tests assert the full snapshot JSON is identical before/after, including for rejected queries |
| 3 | Invalid/unknown parameters → `400` with a stable code; an empty result is a known empty list | done | `54d7b7a` | `the_history_route_refuses_invalid_queries_with_a_stable_code`, empty-list assertions in the paging tests |
| 4 | `GET /api/v1/events/{id}/causes`: recorded `caused_by` chain backwards + recorded consequences forwards, depth-bounded; unknown id `404` | done | `54d7b7a` | `the_causes_route_returns_the_recorded_neighbourhood_of_one_event` |
| 5 | Same origin/host/body rules as `GET /simulation/state` | done | `54d7b7a` | routes are mounted behind the existing `security::guard`; `map-inert`/`connected` also hit them from the browser |
| 6 | Document both routes in a new "Event history" section after "Pause and autonomous tick advances" | done | `988267a` | — |
| 7 | `liveClient` gains read-only `events(query)` and `causes(id)` | done | `a4c9019` | `src/model/eventTimelineHistory.test.ts` (`LiveClient history reads`) |
| 8 | Cursor older than the window: tab counts, person inspector and Events timeline read that tick's events and show real records; the notice remains for a failed fetch | done | `76f529b`, `a6b678a` | `src/model/tickCursorHistory.test.ts` (6), `map-inert` step "set the cursor to tick 1 and read its records" → `"history_cursor_read":"24 records at tick 1"` |
| 9 | Person inspector lists that person's recorded events, paged through `actor=` | done | `76f529b`, `91004f8` | `src/components/PersonInspector.history.test.ts` (6), `src/model/eventTimelineHistory.test.ts` (`loadPersonHistory`), both smokes |
| 10 | Events tab gets a "Load older events" button | done | `76f529b` | `src/components/EventsTab.history.test.ts` (5), `loadOlderEvents` tests, both smokes |
| 11 | The why view uses `causes` when a chain leaves the window | done | `76f529b` | `loadCausesFor` tests; `map-inert` shows the browser issuing `GET /api/v1/events/32/causes` |
| 12 | PT-10 still holds: every new request is a GET; `smoke:map-inert` asserts zero non-GET while driving these fetches | done | `91004f8` | `map-inert` ×3: `"non_get_api_requests":0`, 7 history GETs |

Commits (Conventional Commits, no push):

```
54d7b7a feat(fde-server): read-only event history and causal neighbourhood routes
988267a docs(protocol): document the read-only event history routes
a4c9019 feat(lab-ui): validate the read-only event-history wire shape
76f529b feat(lab-ui): page older and per-person history with visible failures
69b69d7 feat(lab-ui): read older events, person history and causal chains
91004f8 test(lab-ui): drive the read-only history routes in the smokes
a6b678a refactor(lab-ui): move cursor-tick history into its own model
```

## 2. RED → GREEN (verbatim)

### 2.1 Server routes (`crates/fde-server/tests/events_api.rs`, 6 tests)

RED, before any route existed (`cargo test -p fde-server --test events_api`):

```
thread 'a_backend_without_a_queryable_log_reports_history_unavailable' panicked at crates/fde-server/tests/events_api.rs:408:5:
assertion `left == right` failed: {"error":{"code":"NOT_FOUND","message":"Unknown API route"}}
thread 'the_history_route_refuses_invalid_queries_with_a_stable_code' panicked at crates/fde-server/tests/events_api.rs:279:9:
assertion `left == right` failed: ?limit=0 -> {"error":{"code":"NOT_FOUND","message":"Unknown API route"}}
thread 'the_history_route_pages_the_retained_log_without_touching_canonical_state' panicked at crates/fde-server/tests/events_api.rs:106:5:
assertion `left == right` failed: {"error":{"code":"NOT_FOUND","message":"Unknown API route"}}
test result: FAILED. 0 passed; 6 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.71s
```

GREEN:

```
running 6 tests
test a_backend_without_a_queryable_log_reports_history_unavailable ... ok
test the_history_route_refuses_invalid_queries_with_a_stable_code ... ok
test the_history_route_pages_older_events_the_snapshot_window_omitted ... ok
test the_history_route_filters_by_tick_actor_and_rule_and_pages_by_cursor ... ok
test the_history_route_pages_the_retained_log_without_touching_canonical_state ... ok
test the_causes_route_returns_the_recorded_neighbourhood_of_one_event ... ok
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.37s
```

### 2.2 UI model (`src/model/eventTimelineHistory.test.ts`, 23 tests)

The nine state-machine tests were written against the committed module that did not
yet have those exports; the implementation file was stashed to observe the RED:

```
⎯⎯⎯⎯⎯⎯⎯ Failed Tests 9 ⎯⎯⎯⎯⎯⎯⎯
TypeError: initialOlderHistory is not a function
TypeError: loadCausesFor is not a function
...
 Test Files  1 failed (1)
      Tests  9 failed | 14 passed (23)
```

GREEN:

```
 ✓ src/model/eventTimelineHistory.test.ts (23 tests) 31ms
 Test Files  1 passed (1)
      Tests  23 passed (23)
```

### 2.3 UI components (`EventsTab.history.test.ts` 5, `PersonInspector.history.test.ts` 6)

RED with the two components stashed at their pre-D1 state:

```
⎯⎯⎯⎯⎯⎯⎯ Failed Tests 9 ⎯⎯⎯⎯⎯⎯⎯
AssertionError: expected '<div class="events" data-v-52468299><…' to contain 'Older history'
AssertionError: expected '<div class="events" historybaseid="10…' to contain 'Load older events'
AssertionError: expected '<div class="events" historybaseid="10…' to contain '2 of 2 loaded events match'
AssertionError: expected '<div class="events" historybaseid="10…' to contain '3 of 3 loaded events match'
AssertionError: expected '<div class="inspector" role="region" …' to contain 'Recorded history'
...
      Tests  9 failed | 2 passed (11)
```

GREEN:

```
 ✓ src/components/EventsTab.history.test.ts (5 tests)
 ✓ src/components/PersonInspector.history.test.ts (6 tests)
 Test Files  2 passed (2)
      Tests  11 passed (11)
```

### 2.4 Cursor history (`src/model/tickCursorHistory.test.ts`, 6 tests)

RED with the module removed:

```
⎯⎯⎯⎯⎯⎯⎯ Failed Suites 1 ⎯⎯⎯⎯⎯⎯⎯
Error: Cannot find module './tickCursorHistory' imported from .../src/model/tickCursorHistory.test.ts
      Tests  no tests
```

GREEN:

```
 ✓ src/model/tickCursorHistory.test.ts (6 tests) 266ms
 Test Files  1 passed (1)
      Tests  6 passed (6)
```

## 3. Verification (exact outputs)

Baseline, before any change, same worktree:

```
cargo test -p fde-server → 15 + 4 + 16 + 13 + 8 = 56 passed, 0 failed
cd lab/replay && npm test →  Test Files  44 passed (44) / Tests  645 passed (645)
```

Final:

```
cargo test -p fde-server
running 0 tests   test result: ok. 0 passed
running 0 tests   test result: ok. 0 passed
running 6 tests   test result: ok. 6 passed; 0 failed   (events_api)
running 15 tests  test result: ok. 15 passed; 0 failed  (host_controls)
running 4 tests   test result: ok. 4 passed; 0 failed   (pause_rule)
running 16 tests  test result: ok. 16 passed; 0 failed  (runtime_backend)
running 13 tests  test result: ok. 13 passed; 0 failed  (transport)
running 8 tests   test result: ok. 8 passed; 0 failed   (tuning)
running 0 tests   test result: ok. 0 passed
=> 62 passed, 0 failed (56 existing unchanged + 6 new)

cargo clippy -p fde-server --all-targets -- -D warnings
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.12s
cargo fmt --check            → no diff (FMT_OK)

cd lab/replay
npm test                     →  Test Files  48 passed (48) / Tests  685 passed (685)
npm run typecheck            →  vue-tsc --noEmit, no diagnostics
npm run build                →  ✓ built in 963ms

cargo build -p fde-server -p fde-cli → Finished `dev` profile
```

State-hash and replay golden tests: unchanged and passing (`runtime_backend`,
`transport`, `tuning`, `host_controls`, and `smoke:replay`/`smoke:fde15`).

Smokes, with `FDE_SERVER=$PWD/target/debug/fde-server`,
`FDE_CLI=$PWD/target/debug/fde-cli`,
`FDE_CHROMIUM_EXECUTABLE=…/chrome-headless-shell`:

```
smoke:live        {"status":"PASS","canvas":true,"map_navigation_mutations":0,"reset_identity_rotated":true,"cli_hash_equal":true,"page_errors":[]}
smoke:fde15       {"status":"PASS","scenario":"laboratory-fde15","commands_applied":13,"final_tick":14,"commander_restored":true,"page_errors":[]}
smoke:daily-life  {"status":"PASS","kind":"daily_life","tick":24,"population":30,"completed":586,"navigation_mutations":0,"page_errors":[]}
smoke:shell       {"status":"PASS","tabs":7,"cursor_window_notice":191,"oldest_returned":191,"navigation_mutations":0,"page_errors":[]}
smoke:map-inert   {"status":"PASS","non_get_api_requests":0,"history_requests":7,"history_cursor_read":"24 records at tick 1","page_errors":[]}   (3/3 runs identical)
smoke:replay      {"status":"PASS","non_get_requests":0,"api_requests":0,"screenshots":24,"page_errors":[]}
smoke:connected   {"status":"PASS","history_gets":2,"page_errors":[]}   (3/3 runs identical)
```

(Those smoke lines are abridged to their assertion-bearing fields; the full JSON of each
run is in the command output, and `smoke:daily-life` also reports `activity_pagination`,
`by_kind` and `cli_hash_equal`.)

`smoke:map-inert` and `smoke:connected` were each run three times as required; every
run passed, and the history GET counts were identical run to run.

Screenshots (PNG only) in `/tmp/opencode/data-events-history-shots/` — 16 files:
`person-inspector-history`, `person-inspector-history-panel`,
`events-older-loaded`, `cursor-older-than-window`, each at `1440x900` and `390x844`,
light and dark. The person history shot shows "132 recorded events name this person"
and real rows; the Events shot shows "356 of 356 loaded events match", "100 older
records loaded. 1184 retained records precede the window." and rows from `t46` while
the snapshot window starts at `t50`; the cursor shot shows "24 records at tick 46"
(no round-5 notice) with the tick-46 rows rendered.

## 4. Wire contract added

Both routes are mounted on the existing router, behind the existing Host/Origin/
`Sec-Fetch-Site` guard, take no body, and never mutate the backend.

### `GET /api/v1/events`

| Parameter | Type | Behaviour |
|---|---|---|
| `from_tick`, `to_tick` | nonnegative safe integer | inclusive tick bounds; absent = unbounded; `from_tick > to_tick` is `400` |
| `actor` | nonnegative safe integer | only events whose recorded `actor` is that person id |
| `rule` | 1–200 printable characters | exact `rule_id`; percent-encoded (`+` is a space, so a literal `+` is `%2B`) |
| `after` | nonnegative safe integer | exclusive lower event-id bound (`id > after`) |
| `before` | nonnegative safe integer | exclusive upper event-id bound (`id < before`); **additive to the plan's list** (see decisions) |
| `limit` | integer 1–256, default 100 | page size |

Response `200`:

```json
{"schema_version":1,"instance_id":"server-epoch","state_version":9,"tick":14,
 "events":[{"id":104,"tick":6,"kind":"needs_advanced","actor":3,"caused_by":[96],
            "rule_id":"people.needs.v1","inputs":{},"effects":[],"reason_code":"applied",
            "message":"Advanced core-managed needs once"}],
 "next_after":104,"total_matching":360}
```

* `events` — the runtime's own causal-event records, ascending event id.
* `next_after` — the forward cursor for the next page (`id > next_after`), or `null`
  when no retained event newer than the page matches the tick/actor/rule filters.
  It is not a backward cursor; a caller paging backwards already holds the oldest
  returned id. It is therefore also `null` on an empty page.
* `total_matching` — number of retained events matching the tick/actor/rule filters
  **inside** the `after`/`before` bounds, regardless of `limit`.
* An empty page is `200` with `"events":[]`, `"next_after":null`, `"total_matching":0`.

### `GET /api/v1/events/{id}/causes`

| Parameter | Type | Behaviour |
|---|---|---|
| `depth` | integer 1–32, default 12 | how many recorded links are followed in each direction |

Response `200`:

```json
{"schema_version":1,"instance_id":"server-epoch","state_version":9,"tick":14,
 "focus":{"id":104,"tick":6,"caused_by":[96],"…":"…"},
 "causes":[96,98],"consequences":[108,121],"events":["…"],"depth":12,"truncated":false}
```

* `focus` — the requested record.
* `causes` — transitive recorded `caused_by` ancestors, ascending id (direct causes
  plus their causes, bounded by `depth`).
* `consequences` — records whose recorded `caused_by` cites the focus (transitively),
  ascending id.
* `events` — focus + both directions as full records, ascending id, so the client can
  walk the chain without a second request.
* `truncated` — a record at the depth bound has recorded links that were not followed.

### Errors

| Status | Code | When |
|---|---|---|
| `400` | `INVALID_EVENT_QUERY` | malformed/duplicate/unknown query parameter, non-integer or unsafe value, out-of-range `limit`/`depth`, `from_tick > to_tick`, malformed event id in the path, malformed percent encoding, empty or control-character `rule` |
| `404` | `EVENT_NOT_FOUND` | well-formed id the retained log does not record |
| `501` | `EVENT_HISTORY_UNAVAILABLE` | the backend retains no queryable log (the `LabBackend` default) |
| `405` | `METHOD_NOT_ALLOWED` | any non-GET method (existing guard) |

No error mutates state; the tests compare the complete snapshot JSON before and after
both success and failure paths.

## 5. Test, smoke and shared-file edits

**New test files (nothing existing was edited, weakened or deleted):**

- `crates/fde-server/tests/events_api.rs` — 6 tests (paging, filters/cursors, older
  than the window, invalid queries, causes, unavailable backend), each asserting
  read-only behaviour.
- `lab/replay/src/model/eventTimelineHistory.test.ts` — 23 tests (query string,
  page/chain validation, merge/oldest, tick paging, older paging, person paging,
  causal extra, LiveClient GET-only reads and failures).
- `lab/replay/src/model/tickCursorHistory.test.ts` — 6 tests (read once per tick,
  notice cleared/kept, failure text, truncated tick, superseded response, inside
  window).
- `lab/replay/src/components/EventsTab.history.test.ts` — 5 SSR tests.
- `lab/replay/src/components/PersonInspector.history.test.ts` — 6 SSR tests.

**Smoke edits (additions only; no existing smoke assertion changed):**

- `scripts/map-inert-smoke.cjs`: the recorded API request gains a `query` field; three
  new steps (load older events, cursor at a tick older than the window, person history
  selection + read); three new final assertions (`before=` cursor used, `from_tick`/
  `to_tick` cursor read, `actor=` person read); two new output fields
  (`history_requests`, `history_cursor_read`). The D1 steps run after the round-5
  `[`/`]` block so they cannot alter the cursor that block starts from, and they leave
  the shell with no person and no cursor.
- `scripts/connected-laboratory-smoke.cjs`: a `gets` recorder for
  `/api/v1/events`; one new section (Events "Load older events", person inspector
  history) before the final assertions; three new assertions (`before=` used,
  `actor=` used, no mutation POST, canonical hash and state version unchanged); one
  new output field (`history_gets`).

**Shared-file edits (the plan's shared list):**

- `lab/replay/src/components/LiveSimulation.vue` — 45 added / 17 removed lines
  against base. Concretely: two import lines; the `readEvents`/`readCauses` readers and
  one `new CursorHistory({…})` (6 lines) with `mergedEvents`, `cursorNotice`,
  `countWindowMin` and `eventWindowFirst` derived from it; `cursorCounts` now reads
  `mergedEvents`; 7 count-phrase calls swap `eventWindowMin` → `countWindowMin`;
  `:events="mergedEvents"` on Economy/Institutions/ScheduledWork/Map, and
  `:load-events` on Map, `:load-events`/`:load-causes`/`:history-base-id`/
  `:instance-id` on EventsTab. The logic itself lives in the owned
  `src/model/tickCursorHistory.ts` precisely to keep this diff small. The coordinator
  should expect a conflict here with D2's calendar prop and resolve it.
- `crates/fde-server/src/lib.rs` — D1's own routes plus `mod events_api;`, the
  `EventLog` struct and the default `LabBackend::event_log` method. D2 adds only
  `mod calendar;` in the same module list; the lines are adjacent, so a trivial
  conflict is possible.
- `crates/fde-server/src/runtime_backend.rs` — **the one edit outside D1's file list**:
  an 8-line `fn event_log` appended at the very end of `impl LabBackend for
  RuntimeBackend`, after `pump` and far from `snapshot`'s `scenario` JSON (D2's edit).
  It is required: the runtime's retained log is reachable only through this adapter.
  The coordinator should confirm it against D2's diff.
- `crates/fde-server/src/events_api.rs` (new, 410 lines) and
  `lab/replay/src/model/eventTimelineHistory.ts` (new, 364 lines) — D1-owned new files.

No dependency, root Cargo file, `Cargo.lock`, other `docs/`, `AGENTS.md` or
`IMPLEMENTATION.md` was touched. One protocol-doc section was added, as specified.

## 6. Design decisions

1. **`before` is an addition to the plan's parameter list.** The plan lists `after`
   (an event-id cursor) and requires a "Load older events" button, but `after` pages
   forwards: with only `after`, the page adjacent to the window's oldest record cannot
   be requested without walking the whole history from id 0 (and the client cannot know
   where to start). `before` is a read-only exclusive upper bound; when it is the only
   cursor, the page is the *newest* `limit` records below the boundary, still ascending,
   so consecutive reads leave no gap. `next_after` keeps its forward meaning and is
   therefore honest in both directions. If the coordinator prefers the plan's literal
   parameter set, the UI button degrades to walking history from the beginning; I would
   not recommend it.
2. **Capability, not a fake log.** `LabBackend::event_log` defaults to `None`, so the
   existing fake backends (transport/SSR tests) need no change and the route answers
   `501 EVENT_HISTORY_UNAVAILABLE` instead of inventing records. `RuntimeBackend`
   overrides it with `runtime.events()` (the full bounded log, ids dense from 0).
3. **`state_version` is the transport revision, `tick` the runtime tick.** Both are
   read under the same owner lock as the log, so a page is always internally
   consistent; nothing is derived from the events themselves.
4. **One stable 400 code.** `INVALID_EVENT_QUERY` covers every malformed parameter
   (with a specific message); `EVENT_NOT_FOUND` and `EVENT_HISTORY_UNAVAILABLE` are
   separate because they mean different things (missing record vs. missing capability).
5. **Cursors are validated manually.** `fde-server` has no `serde_urlencoded`/`url`
   dependency and adding one is forbidden, so the query string is parsed with a small
   percent-decoder that refuses duplicates, unknown keys, empty values and
   non-ASCII-digit integers above 2^53−1.
6. **The causal walk is recorded-only.** Backwards follows `caused_by`, forwards scans
   for events citing the id; both are depth-bounded and report `truncated` instead of
   guessing. A node whose id the log does not contain marks the result truncated.
7. **UI reads never gate controls.** `liveClient.events`/`causes` return
   `{ok:false,error}` instead of setting `client.error`, so a failed history read does
   not disable Play/Step and is shown only where it matters (the "older history" note,
   the why view, the inspector's history section).
8. **The boundary notice is state, not decoration.** `CursorHistory` keeps the round-5
   text while the read is pending or after it failed (with the failure reason and
   "unknown, not empty"), clears it when the tick was read (an empty list is then a
   known "recorded none"), and replaces it with a "partly loaded" phrase if a tick
   needs more pages than the cap (8 × 256). Reads are cached per (instance, tick)
   because recorded history is append-only; a superseded response is discarded.
9. **Ticks are read as a tick, not as a page.** A single tick can exceed 256 events
   (the laboratory emits ~24 per tick at population 8, but a large population can blow
   past the page size), so the shell follows `next_after` up to the cap and says so
   when the cap is hit.
10. **Person history is newest-first read, oldest-first shown.** The inspector pages
    backwards from `newestId + 1` with `actor=`, merges ascending and offers "Load older
    events"; the first page's `total_matching` is kept as "N recorded events name this
    person" rather than being re-derived (it would shrink as pages load).
11. **The Events tab's "load older" starts at the window boundary, not at the oldest
    loaded row.** It uses `historyBaseId` (the snapshot window's first id) for the first
    page and the oldest loaded id afterwards, so pages are adjacent and the timeline
    (which sorts by tick) shows a contiguous older range.
12. **Reset clears history state.** A reset restarts event ids, so the events tab drops
    its loaded pages and selection and the inspector drops the person's page when the
    instance id changes.

## 7. Data gaps

- **No per-tick aggregates or retention window.** Everything is read from the runtime's
  in-memory log; a restart loses it (no save/replay read path for history). The plan's
  `GET /metrics` (D3) is the intended answer, not this route.
- **History is complete only while `max_events` holds.** The runtime *refuses* a tick
  that would exceed `RuntimeConfig::max_events` (`LimitExceeded`) instead of evicting,
  so a recorded id is never silently dropped. There is no way for a client to tell
  "the runtime restarted and lost history" from "nothing happened"; the instance id
  changes on reset, which is the only signal available.
- **Causal depth is bounded at 32 (default 12).** Deeper recorded chains are reported
  as `truncated`, not followed.
- **Person history counts only recorded `actor` fields.** Events that concern a person
  without recording `actor` (e.g. some organizational records) do not appear in that
  person's history, because the route filters on the recorded field and nothing here
  infers involvement from effect paths.
- **`rule` matching is exact.** There is no prefix or category filter, and no
  "unknown rule" distinction: an unknown rule id is a known empty list.
- **The UI does not merge the fetched tick's events into the Overview tab** (owned by
  D2) or the replay viewer (a different, scripted document). Their counts stay
  window-based by design.

## 8. Known gaps and conflicts for the coordinator

1. **`lab/replay/scripts/live-shell-smoke.cjs` belongs to D2 but asserts round-5
   behaviour that D1 changes.** Lines ~183–236 wait for the top bar chip to contain
   "is older than the returned event window" for a cursor one tick older than the
   window, assert the tab count repeats it, and take four screenshots named
   `live-topbar-notice-*`. After D1 the notice is replaced, as soon as the read
   resolves, by that tick's real count (whatever the retained log records for it). The
   smoke still passes today only
   because its `waitForFunction`/`eventually` catch the pre-fetch transient, and its
   screenshots now show the loaded state under a stale name. I did not edit that file.
   Recommendation: D2 (or the coordinator) replaces those assertions with "the cursor
   tick was read and the count is a known number", and renames or re-scopes the four
   screenshots to the history-loaded state.
2. **`LiveSimulation.vue` is a real, not one-line, shared edit** (45/17). The logic was
   moved out to `src/model/tickCursorHistory.ts` to keep it as small as reasonably
   possible, but the prop/argument wiring remains. Coordinate the merge with D2's
   calendar prop.
3. **`crates/fde-server/src/runtime_backend.rs`** carries the 8-line `event_log`
   override described above — the only file outside D1's ownership list.
4. **`after` + `before` together** return the forward page from `after` (ascending);
   the pair is accepted but not otherwise meaningful. Documented, not exercised by the
   UI.
5. **No server-side ordering option (`order=desc`)** and no ETag/conditional GET; each
   page re-serializes the records it returns. Fine at the tested sizes (1350–1500
   records), but a 100k-record log is paged in 256-record requests by design.
6. **The Events tab's "Load older events" label carries no remaining count** (the note
   states the retained total before the window instead). Showing "N more" would need a
   count below the current oldest id, i.e. another request or another wire field.
7. **Screenshots were taken from a 60-tick, population-8 laboratory** so that the
   window genuinely omits history (`windowMinTick` 50, cursor 46). The 16 PNGs are in
   `/tmp/opencode/data-events-history-shots/` (`person-inspector-history[-panel]`,
   `events-older-loaded`, `cursor-older-than-window` × 1440x900/390x844 × light/dark).

Agent completion is not coordinator acceptance.
