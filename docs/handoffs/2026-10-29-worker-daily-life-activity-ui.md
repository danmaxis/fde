# Worker report — Stage 1 live activity/needs observability and `daily_life`

Base: `10d884e` (`docs(plan): record approved daily life and recovery stages`).
Scope: `lab/replay/src` only (model/components/tests) plus this report. No Rust, server,
docs, manifest, commit, push or nested-worker changes.

## Files changed

- `lab/replay/src/model/activity.ts` (new): pure read-only projection of activity,
  needs, cumulative receipts, latest decision evidence, scheduled block evidence
  and remote-contract dispatch.
- `lab/replay/src/model/activity.test.ts` (new): 13 fixture/projection tests.
- `lab/replay/src/components/ActivityPanel.vue` (new): read-only panel, all six
  needs, statuses, receipt totals, blockers/staleness, block evidence and HOST
  DISPATCH labels. Presentation pagination only (`pageSize`, default 10).
- `lab/replay/src/components/ActivityPanel.test.ts` (new): 8 server-rendered tests.
- `lab/replay/src/components/LiveSimulation.vue`: mounts `ActivityPanel`; the reset
  kind selector now iterates `LAB_KINDS` (so `daily_life` appears with the exact
  spelling) instead of a hardcoded list.
- `lab/replay/src/model/hostCommands.ts`: `LAB_KINDS` adds `'daily_life'`.
- `lab/replay/src/model/liveClient.ts`: reset-kind refusal message derives from
  `LAB_KINDS` instead of a hardcoded three-kind string.
- `lab/replay/src/model/hostCommands.test.ts`: exact-spelling + reset forwarding test.

## RED evidence (observed before implementation)

1. `npm test -- --run src/model/activity.test.ts src/model/hostCommands.test.ts`
   - `FAIL src/model/activity.test.ts` — `Cannot find module './activity'`.
   - `FAIL hostCommands.test.ts > advertises the exact daily_life spelling` —
     `AssertionError: expected [ Array(3) ] to include 'daily_life'`.
2. `npm test -- --run src/components/ActivityPanel.test.ts`
   - `FAIL` — `Cannot find module './ActivityPanel.vue'`.
3. First model run after implementation exposed three real projection defects,
   which were fixed in `activity.ts` rather than weakening the tests:
   - completion history stored the activity-event kind (`completed`) instead of
     the action kind (`work`);
   - the availability label text needed to match the recorded custody wording;
   - the latest selected action ID at tick 15 is 3 (the test initially asserted
     the tick-1 action ID 4).
4. First panel run exposed two test-only wording assumptions (the explanatory
   hint contains "failed actions"; an empty object is a readable World with
   missing collections, not an unreadable snapshot). The assertions now target
   rendered state (`data-status="failed"`, missing-collection notes), not prose.
5. Coordinator review feedback was addressed with new failing-then-passing
   regressions:
   - contract routes now expose `routeLocationLabels` as `Location N`; they are
     never mapped through `labels.accounts` (test asserts an account/location ID
     collision stays a location label);
   - `receiptsComplete` / `receiptsMalformed` distinguish a complete known total
     from partial evidence; a mixed valid/malformed fixture reports the readable
     total plus a partial warning, not a complete known zero;
   - production/maintenance blocks now carry `ageTicks`, `stale` and
     `laterOutcome`; a later same-schedule completion is shown as recovery
     evidence, so the panel does not call an old block a current shortage.

## GREEN evidence

- `cd lab/replay && npm test`
  - `Test Files  18 passed (18)`
  - `Tests  338 passed (338)`
- `cd lab/replay && npm run typecheck` (`vue-tsc --noEmit`) — passed.
- `cd lab/replay && npx vite build --outDir /tmp/opencode/fde-daily-life-ui-build --emptyOutDir`
  — `81 modules transformed`, build completed; no `dist/` created in the worktree.
- `git diff --check` — passed.
- Real read-only audit (`/tmp/fde-preview-tick85-audit.json`, not copied into the
  repo) was projected through `readActivity` in a temporary Vitest file, then the
  file was deleted: 30 people, statuses `{idle:23, pending:3, completed:4}`,
  2079 complete receipts, aggregate kinds rest 651 / socialize 643 / work 468 /
  purchase_food 257 / eat 60, production block tick 85 with resource 3 needed
  1.000 available 0.000, maintenance block tick 84 (age 1, stale) with resource 4
  needed 2.000 available 1.000, and 1 route-based remote contract. This confirms
  the projection handles the real 30-actor snapshot and full receipt history; it
  is understanding, not a hardcoded test fixture.

## What the panel shows

- Per person: stable numeric ID plus recorded/replay label or existing generated
  display alias; recorded location ID; status `pending | suspended | journey |
  completed | idle | unknown`; busy flag; availability (`Available`,
  `Unavailable — dead/in custody`, or `unknown`).
- Current action kind/action ID/remaining/started tick from `world.pending`,
  `person.activity` and `person.suspended_activity`; journeys only from
  `world.movement.active_journeys` / `journeys` with `in_transit` or `paused`.
  A work/rest activity never becomes walking.
- All six needs in fixed order with recorded values and recorded mappings;
  missing values and `unsupported` mappings remain `unknown`, never `0`.
- Cumulative completed action totals and kind distributions from
  `world.receipts` (e.g. fde15: 91 total, person 1 = 10), unaffected by an empty
  or partial event window. Malformed receipt rows make the total explicitly
  partial (`receiptsMalformed`, `receiptsComplete: false`), never a silent skip.
- Latest `decision` / `decision_skipped`: tick, age vs snapshot tick, stale flag,
  outcome (`selected`, `no_candidate`, `busy`, `unavailable`, `unknown`), and
  recorded rejected candidates with raw reason codes. Busy and unavailable are
  labelled "not a failure"; an absent decision event is explicitly unknown.
- Last recorded `production_blocked` / `maintenance_blocked` events with
  schedule, block tick, age relative to the snapshot, stale flag, resource IDs,
  scaled needed/available quantities and any later same-schedule completion as
  recovery evidence. The panel says "last recorded block", not "current
  shortage".
- Remote contracts (contracts with a recorded route): outstanding undispatched
  periods say `HOST DISPATCH` and "not implemented before Stage 2"; a recorded
  pending shipment is shown as dispatched; cancelled/inactive contracts are not
  called outstanding. Route labels come from StockLocation IDs (`Location N`),
  never `labels.accounts`.
- Presentation pagination reports the full recorded population and never caps
  or filters the population; out-of-range pages clamp.

## Tests worth noting

- Cumulative receipts vs. an empty event window (old events outside the window).
- Pending/completed/idle from the real fde15 fixture; suspended and in-transit
  states from field patches on that fixture; no fabricated walking.
- Busy vs. in-custody unavailable vs. no-candidate blocked, all distinct from
  failed.
- Site 1/2/4 food decisions rejected as `known_unavailable`, plus an actual
  supplier input shortage with resource 3, needed 5000, available 0.
- Absent people/receipts/contracts/movement: unknown, not zero.
- Explicit replay labels/custom names preserved; reading and paging leave the
  input World/events byte-identical.
- 120-person pagination without a simulated cap.

## Decisions

- `world.receipts` is the only source of cumulative completed counts; the event
  window is used only for latest-decision evidence and scheduled shortages.
- "Completed" means the latest recorded activity-history completion is at the
  snapshot tick; older completions remain visible as `lastCompleted` history but
  the current status becomes `idle` (or `unknown` when the required collections
  are absent).
- "Busy"/"unavailable" are decision/availability facts, not action failures; no
  failure field was invented.
- Remote-contract detection uses the recorded route summary (`route.locations`),
  never a name or host assumption. Stage 1 dispatch is reported as host-owned.
- Activity edits remain confined to the viewer modules; the Rust runtime and
  canonical contracts are untouched.

## Known gaps / follow-ups for the coordinator

- The Rust runtime does not yet accept `kind: "daily_life"`; the UI now offers the
  exact spelling and `LiveClient` forwards it unchanged, but a real daily-life
  reset will be rejected until the coordinator's runtime/scenario change lands.
  No live daily-life snapshot exists yet, so tests use the real fde15 fixture with
  field-level patches instead of a copied fake scenario.
- `ActivityPanel` is mounted only in `LiveSimulation.vue`; scripted replay mode
  keeps its existing panels. Wiring it into replay would require choosing how a
  frame's evidence window maps to decisions/shortages.
- No optional `daily-life-smoke.cjs` was added: without the runtime kind there is
  no honest end-to-end smoke target yet, and adding a script entry alone would
  imply coverage that does not exist.
- Browser visual acceptance of the new panel against a live snapshot is still
  pending; only SSR rendering, full unit tests, typecheck and a scratch build were
  verified here. The existing preview process/static root was not touched.
