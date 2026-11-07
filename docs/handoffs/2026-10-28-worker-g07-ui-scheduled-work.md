> Worker report from the Orca worktree `g07-ui-scheduled-work`, branch `Danilo/g07-ui-scheduled-work`, baseline `f1e810a`.
> Kept verbatim for history. Coordinator review, fixes and re-verification are in `docs/progress/g07-ledger.md`.

# Worker report — G07 read-only "Scheduled work" view

Branch: `Danilo/g07-ui-scheduled-work` · worktree `/home/ai-debian/orca/workspaces/fde/g07-ui-scheduled-work`
Baseline (local): `f1e810a` · deliverable = working-tree diff against the baseline (not committed)

## 1. Scope delivered

A read-only scheduled-work view built only from what the snapshot records:

1. **Production receipts** — `world.production_journal.receipts`: sequence, tick, `input_id`,
   command, recipe (id + output resource), recipe input quantities, and the outcome
   (`registered` / `completed` / `blocked`). Blocked bottlenecks are projected as typed,
   verbatim reasons (`{maintenance: "unknown"}` → tag `maintenance`, state `unknown`,
   label `maintenance: unknown`). `unknown`, `unsupported`, `temporarily_unavailable` and
   `denied` remain four distinct states; nothing is normalised into a `blocked` verdict and
   unknown is never rendered as zero.
2. **Contract lifecycle** — the existing `readContractStatus` projection was extended (not
   duplicated) with `failureCause`, and the recorded lifecycle flags (`active`, `suspended`,
   `failed`, `cancelled`) plus a new `cancelled` status. Arrears, last paid period, next period,
   period length, per-period quantity and wage are projected as recorded.
3. **Scheduled-work events** — events whose `rule_id` is `world.production.v1` or
   `world.contracts.v1`. Known kinds: `production_completed`, `production_blocked`,
   `contract_period_settled`, `contract_period_arrears`, `contract_period_rejected`,
   `contract_failed`. Unknown future kinds (e.g. `contract_shipment_arrived`,
   `contract_arrival_rejected`) are kept and rendered generically (`kind: 'unknown'`,
   `rawKind` verbatim, "unrecognised kind" flag) instead of being dropped or throwing.
   Selecting an event opens its recorded causal detail (`caused_by` links are themselves
   selectable, plus `reason_code`, `cause`, ids and raw JSON) and emits `select-event`; the
   live host uses that to point the existing raw World inspector at the journal that recorded it.
4. **Quantities** — every quantity is a `ScaledValue` read by `readScaledQuantity` and rendered
   through the existing `quantityText` / `formatScaledValue`. No float arithmetic touches a
   scaled integer; a fractional/negative/overflowing wire value stays `invalid`, and unknown
   renders as `—`.

## 2. Changed files

| File | Change |
|---|---|
| `lab/replay/src/model/projections.ts` | New "Scheduled work" section: `SCHEDULED_WORK_RULES`, `SCHEDULED_WORK_EVENT_KINDS`, `PRODUCTION_OUTCOMES`, `BlockedReasonView`, `readBlockedReasons`, `ProductionReceiptView`/`readProductionReceipts`, `ScheduledWorkEventView`/`readScheduledWorkEvents`, `ScheduledWorkView`/`readScheduledWork`. `readWorld` refactored onto `readWorldSnapshot(value)` so replay frames and live snapshots share one reader; `readContractStatus` refactored onto `contractViews(...)` and extended with `failureCause` + lifecycle flags + `cancelled` status. |
| `lab/replay/src/model/scheduledWork.test.ts` | **New** 23-test Vitest suite driving the real fixture (`scheduledWorkFixture.json`) via `readFileSync`, covering receipts, blocked-reason distinctness, contract lifecycle, event filtering/known+unknown kinds, malformed input, and snapshot immutability. |
| `lab/replay/src/components/ScheduledWorkPanel.vue` | **New** read-only panel: production receipts (expandable raw receipt + scaled inputs), contract lifecycle (with failure cause), and the selectable scheduled-work event list with causal detail. Empty/unknown/not-recorded states are explicit. |
| `lab/replay/src/components/LiveSimulation.vue` | Minimal wiring: mounts `ScheduledWorkPanel` with the live snapshot `world` + `events` and the canonical quantity scale; `focusScheduledEvent` points the existing raw World inspector at `production_journal` / `contract_journal` when the snapshot has it. |
| `lab/replay/src/App.vue` | Minimal wiring: mounts `ScheduledWorkPanel` in the scripted-replay `main` with the frame `world`, export `labels` and `quantityScale`. Replay frames carry no event list, so that section reports "no events recorded in this snapshot" rather than inventing any. |
| `lab/replay/src/components/InspectorPanel.vue` | Extends the existing contract inspector with the `Cancelled` status label and the recorded `failure_cause`. |
| `lab/replay/src/model/quantity.ts` | Adds `CANONICAL_QUANTITY_SCALE = 1_000` (live snapshots carry no `quantity_scale` field; the runtime scale is canonical 1/1000) so live views do not guess a scale per value. |

Not changed: `scheduledWorkFixture.json`, `package.json`, lockfiles, `node_modules`, Rust crates,
`docs/`, `AGENTS.md`, `IMPLEMENTATION.md`. `lab/replay/dist/` is tracked in this repo and
`npm run build` rewrites it; the generated bundles it produced were reverted (`git checkout --
lab/replay/dist` plus removal of the newly emitted asset files) so the deliverable diff stays
inside `lab/replay/src/**`.

## 3. Test-first evidence

### Baseline before any change

```
$ cd lab/replay && npm test
 Test Files  6 passed (6)
      Tests  128 passed (128)
```

### RED — new suite against the unchanged projections

Command (implementation temporarily stashed so the failure is reproducible):

```
git stash push -- lab/replay/src/model/projections.ts lab/replay/src/model/quantity.ts
cd lab/replay && npx vitest run src/model/scheduledWork.test.ts
```

Exact output (full log kept at `/tmp/opencode/red.log`; the run before the implementation
existed produced the same 23 failures inside the full `npm test`: `Tests 23 failed | 128 passed (151)`):

```
 ❯ src/model/scheduledWork.test.ts (23 tests | 23 failed) 26ms
   ❯ production receipts projection (7)
     × projects sequence, tick, input id, recipe and outcome for every receipt 5ms
     × classifies registered, completed and blocked outcomes without inventing one 1ms
     × keeps each blocked bottleneck verbatim as a typed reason 1ms
     × never collapses unknown, unsupported, temporarily_unavailable and denied into one reason 2ms
     × reports an unrecognised outcome as unknown instead of a domain decision 1ms
     × reads recipe input quantities as scaled values, never floats 1ms
     × keeps a missing production journal unknown rather than empty-success 1ms
   ❯ contract lifecycle projection (5)
     × extends the contract view with failure cause, arrears and period terms 1ms
     × formats per-period quantities through the existing scaled formatter 1ms
     × reads a cancelled contract as cancelled, not as a payment failure 1ms
     × reads a suspended contract as suspended 1ms
     × does not fabricate a failure cause or arrears count 1ms
   ❯ scheduled-work event projection (8)
     × declares the two rule ids it owns 2ms
     × selects only production and contract rule events, in recorded order 1ms
     × projects the known scheduled-work kinds as known 1ms
     × keeps recorded cause, reason code and causal links for a failed contract period 1ms
     × keeps the blocked reasons recorded on a production_blocked event 1ms
     × renders unknown future kinds generically without dropping them 1ms
     × ignores malformed events instead of throwing 0ms
     × exposes no events for a snapshot without recorded events 0ms
   ❯ scheduled work view (3)
     × composes receipts, contracts and events from one snapshot 1ms
     × degrades to empty world views with a note when the world is unreadable 1ms
     × projects the snapshot without mutating it or inferring stocks 1ms

⎯⎯⎯⎯⎯⎯ Failed Tests 23 ⎯⎯⎯⎯⎯⎯⎯

 FAIL  src/model/scheduledWork.test.ts > production receipts projection > projects sequence, tick, input id, recipe and outcome for every receipt
TypeError: readScheduledWork is not a function
 ❯ src/model/scheduledWork.test.ts:49:18

 FAIL  src/model/scheduledWork.test.ts > scheduled-work event projection > declares the two rule ids it owns
AssertionError: expected undefined to deeply equal [ 'world.production.v1', …(1) ]

- Expected:
[
  "world.production.v1",
  "world.contracts.v1",
]

+ Received:
undefined

 ❯ src/model/scheduledWork.test.ts:221:34

… (all 23 failures are `readScheduledWork` / `readScheduledWorkEvents` / `SCHEDULED_WORK_RULES`
missing from the unchanged module; no existing test failed)

 Test Files  1 failed (1)
      Tests  23 failed (23)
```

### GREEN — after implementation

```
$ cd lab/replay && npm test

 RUN  v5.0.5 /home/ai-debian/orca/workspaces/fde/g07-ui-scheduled-work/lab/replay

 ✓ src/model/scheduledWork.test.ts (23 tests) 59ms
 ✓ src/model/quantity.test.ts (12 tests) 19ms
 ✓ src/model/pagination.test.ts (2 tests) 43ms
 ✓ src/model/tileWorld.test.ts (3 tests) 14ms
 ✓ src/model/replay.test.ts (18 tests) 62ms
 ✓ src/model/live.test.ts (58 tests) 130ms
 ✓ src/model/projections.test.ts (35 tests) 62ms

 Test Files  7 passed (7)
      Tests  151 passed (151)
   Start at  17:15:07
   Duration  542ms (tests 48%, import 31%, transform 14%, worker 7%)
```

All 128 pre-existing tests still pass; no existing test was modified, weakened or deleted
(`projections.test.ts`, `replay.test.ts`, `live.test.ts`, `quantity.test.ts`,
`tileWorld.test.ts`, `pagination.test.ts` are untouched).

## 4. Verification

```
$ cd lab/replay && npm run typecheck
npm notice run vue-tsc --noEmit
(exit 0, no diagnostics)

$ cd lab/replay && npm run build
vite v8.3.5 building client environment for production...
✓ 60 modules transformed.
dist/index.html                     0.46 kB │ gzip:   0.30 kB
dist/assets/index-BED5qCYB.css     31.46 kB │ gzip:   5.78 kB
dist/assets/index-2cRZqh1C.js     165.07 kB │ gzip:  56.82 kB
dist/assets/phaser-CNqO4LIh.js  1,194.43 kB │ gzip: 318.49 kB
✓ built in 987ms
(!) Some chunks are larger than 500 kB after minification.  ← pre-existing phaser bundle warning
```

Generated `dist/` bundles were reverted afterwards so the diff stays inside `lab/replay/src/**`.

## 5. Decisions

- **One reader for replay and live.** `readWorld` now delegates to `readWorldSnapshot(value)`;
  `readScheduledWork(worldSnapshot, labels, events)` therefore accepts either a replay frame's
  `world` or a live snapshot's `world`, with no second parser and no shape guessing.
- **Extend, don't duplicate, the contract projection.** `readContractStatus(frame, document)`
  keeps its public signature; its body moved to `contractViews(world, labels)` shared with the
  scheduled-work view. New status `cancelled` (after `failed`, before `suspended`).
- **Missing flags stay unknown.** `active`/`suspended`/`failed`/`cancelled` are `boolean | null`;
  a wire record without the flag yields `null`, not `false`. `failureCause` and
  `arrearsPeriods` are `null` when absent — a recorded `arrears: 0` stays a known zero (tested).
- **Blocked reasons are data, not a verdict.** Each reason keeps its raw tag and state string;
  the label is `${tag}: ${state}` verbatim. A `blocked` outcome with no reason list is shown as
  "Blocked with no reason recorded", and an unrecognised outcome string (e.g. `rejected`) becomes
  `outcome: 'unknown'` + `rawOutcome`, never `blocked`.
- **Unknown event kinds are first class.** The projection returns `kind: 'unknown'`,
  `knownKind: false`, `rawKind` verbatim, so `contract_shipment_arrived` /
  `contract_arrival_rejected` render through the same row with an "unrecognised kind" flag.
  Malformed entries (non-objects, missing `rule_id`, non-array `caused_by`) are skipped or read as
  empty without throwing.
- **Event selection reuses the existing inspector flow.** The panel opens the record's causal
  detail (`caused_by` links selectable, `reason_code`, `cause`, ids, raw JSON — the same
  expand/raw-JSON idiom as `EvidencePanel`) and emits `select-event`; `LiveSimulation` uses it to
  focus `production_journal` / `contract_journal` in the existing raw World inspector, and does
  nothing when the snapshot lacks that section.
- **Scale for live.** Live snapshots carry no `quantity_scale`. Added the documented canonical
  `CANONICAL_QUANTITY_SCALE = 1_000` in `quantity.ts` and used it for live views instead of
  hard-coding a magic number at the call site. Replay keeps using the export's own scale.
- **Fixture used read-only.** Tests read it with `readFileSync(new URL(...))` (no
  `resolveJsonModule`, no `tsconfig` change); mutations are applied to deep copies only, and one
  test asserts the original fixture object is byte-identical after projection.

## 6. Known gaps

- No component/DOM test for `ScheduledWorkPanel.vue`: the suite runs in vitest `node` environment
  and `@vue/test-utils` is not installed; adding it would require `package.json`/lockfile changes
  that are out of scope. The component is covered indirectly by `vue-tsc` (template type-check)
  and `vite build`.
- `contract_period_arrears` and `contract_period_rejected` are declared as known kinds and render
  through the generic path, but the supplied fixture contains no such event, so their projection
  is proven only by the unknown-kind/generic and malformed-event tests, not by a real record.
- The `cancelled` flag is not present in the current wire output; it is read only when the record
  serializes `cancelled: true` (tested by mutating a copy). If the runtime later expresses
  cancellation differently, the contract falls back to `inactive`/`unknown` — deliberately not
  inferred.
- Replay frames carry no event list by contract, so the event section in the scripted-replay app is
  empty with an explicit note; scheduled events are only renderable in live mode today. If the
  export contract later adds per-frame events, `App.vue` can pass them without touching the
  projection.
- `contract_period_settled` receipts are shown as events only; the panel does not join a contract
  event to its `contract_journal` receipt body beyond the recorded `receipt_sequence`.
- Build still reports the pre-existing >500 kB chunk warning (phaser), unchanged by this work.
