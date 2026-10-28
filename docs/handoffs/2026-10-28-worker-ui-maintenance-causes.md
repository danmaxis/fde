# WORKER_REPORT — scheduled-work panel: maintenance, justice, causal parents

Worktree `ui-maintenance-causes`, branched from `2eca672` of `g07-integration`.
Uncommitted diff is the deliverable. No commit, no push. Only files under
`lab/replay/src/**` were edited; the Rust crates, docs, `package.json`, lockfiles
and both fixtures are untouched, and `lab/replay/dist/` was never written.

## Changed files

| File | State | Purpose |
|---|---|---|
| `lab/replay/src/model/projections.ts` | modified | maintenance + justice kinds, typed maintenance reason, `receiptSequence` from `inputs.result`, generic `readEventView`, `resolveCausalParent` |
| `lab/replay/src/components/ScheduledWorkPanel.vue` | modified | maintenance/justice facts, causal buttons resolved against the complete supplied event set, non-interactive missing parents, external-parent inspector block |
| `lab/replay/src/components/LiveSimulation.vue` | modified (minimal) | `focusScheduledEvent` maps justice events to `justice` and never routes an out-of-list parent to a guessed journal |
| `lab/replay/src/model/scheduledWork.test.ts` | modified (additive, one rule-list expectation updated) | maintenance, receipt sequence, causal resolution and justice projection tests |
| `lab/replay/src/components/ScheduledWorkPanel.test.ts` | new | server-rendered markup tests for maintenance facts, typed reasons, external and missing causal parents |

## Test-first evidence

### RED (before implementation)

`cd lab/replay && npm test` — full log at `/tmp/opencode/red-ui-maintenance-causes.txt`
(session-local). Exact tail:

```
 FAIL  src/components/ScheduledWorkPanel.test.ts > ScheduledWorkPanel rendering > renders maintenance schedule, covers, quantity and typed reason legibly
AssertionError: expected '<section class="panel" aria-labelledb…' to contain 'Maintenance schedule'

 FAIL  src/components/ScheduledWorkPanel.test.ts > ScheduledWorkPanel rendering > renders an out-of-list command parent as an interactive causal link
AssertionError: expected '<section class="panel" aria-labelledb…' to contain 'data-causal-status="external"'

 FAIL  src/components/ScheduledWorkPanel.test.ts > ScheduledWorkPanel rendering > renders a parent missing from the supplied events as non-interactive with a reason
AssertionError: expected '<section class="panel" aria-labelledb…' to contain 'data-causal-status="missing"'

 FAIL  src/model/scheduledWork.test.ts > scheduled-work event projection > declares the rule ids it owns
AssertionError: expected [ 'world.production.v1', …(1) ] to deeply equal [ 'world.production.v1', …(2) ]

 FAIL  src/model/scheduledWork.test.ts > maintenance events (fuel-shortage laboratory fixture) > names maintenance_completed and maintenance_blocked instead of the generic fallback
AssertionError: expected 'unknown' to be 'maintenance_completed' // Object.is equality

 FAIL  src/model/scheduledWork.test.ts > maintenance events (fuel-shortage laboratory fixture) > keeps the typed insufficient_stock reason verbatim with scaled needed/available
AssertionError: expected [] to have a length of 1 but got +0

 FAIL  src/model/scheduledWork.test.ts > maintenance events (fuel-shortage laboratory fixture) > links a blocked production event to the maintenance event that denied it
TypeError: resolveCausalParent is not a function

 FAIL  src/model/scheduledWork.test.ts > maintenance events (fuel-shortage laboratory fixture) > reports an absent maintenance quantity as unknown, never as zero
AssertionError: expected undefined to deeply equal { kind: 'unknown' }

 FAIL  src/model/scheduledWork.test.ts > contract receipt sequences > reads receipt_sequence from inputs.result for contract receipts
AssertionError: expected null to be 3 // Object.is equality

 FAIL  src/model/scheduledWork.test.ts > causal parent resolution > resolves a real command_applied parent outside the scheduled-work list
TypeError: resolveCausalParent is not a function

 FAIL  src/model/scheduledWork.test.ts > causal parent resolution > marks a parent that is not in the supplied events as missing
TypeError: resolveCausalParent is not a function

 FAIL  src/model/scheduledWork.test.ts > justice events (projection unit test, minimal event literal) > projects justice_<kind>_applied and justice_<kind>_rejected as known kinds
AssertionError: expected [] to deeply equal [ …(2) ]

 FAIL  src/model/scheduledWork.test.ts > justice events (projection unit test, minimal event literal) > keeps kind, schedule_id, input_id, due and the result or error legible
Error: event 200 was not projected

 Test Files  2 failed | 6 passed (8)
      Tests  13 failed | 153 passed (166)
```

The existing suite already covered production/contracts; no existing assertion
was deleted or relaxed. The one changed expectation (`SCHEDULED_WORK_RULES` now
includes `world.justice.v1`) is the contract this task extends.

### GREEN (final)

`cd lab/replay && npm test`

```
 ✓ src/model/quantity.test.ts (12 tests) 8ms
 ✓ src/model/pagination.test.ts (2 tests) 19ms
 ✓ src/model/replay.test.ts (18 tests) 28ms
 ✓ src/model/projections.test.ts (35 tests) 61ms
 ✓ src/model/live.test.ts (58 tests) 97ms
 ✓ src/model/scheduledWork.test.ts (35 tests) 106ms
 ✓ src/model/tileWorld.test.ts (3 tests) 13ms
 ✓ src/components/ScheduledWorkPanel.test.ts (3 tests) 28ms

 Test Files  8 passed (8)
      Tests  166 passed (166)
```

`npm run typecheck` (`vue-tsc --noEmit`) → exit 0, no output.

`npm run build -- --outDir /tmp/ui-maintenance-causes-dist` → `✓ built in 1.16s`
(only the pre-existing phaser chunk-size warning). `git diff --check` → exit 0.
`git status` after the build shows no change under `lab/replay/dist/`.

## Decisions

1. **Causal parents resolve against the supplied event set, not the filtered
   list.** `resolveCausalParent(events, id)` returns `scheduled` (listed, with
   its index), `external` (present under another rule) or `missing`. The panel
   resolves only ids actually referenced by listed events, renders a button only
   for `scheduled`/`external`, and renders `missing` as a dashed, non-interactive
   label plus “not in the supplied event window”. An external parent is shown in
   an inline block (kind, rule, tick, raw JSON) and is still published through
   the same `select-event` flow, so the host inspector keeps working.
2. **The panel still decides nothing.** A selected external parent is displayed
   verbatim as recorded. `LiveSimulation.focusScheduledEvent` no longer maps
   every non-production event to `contract_journal`; it maps production,
   contracts and justice to their existing World sections and selects no
   journal for any other rule.
3. **Maintenance is a first-class kind, not a fallback.** `maintenance_completed`
   and `maintenance_blocked` are named kinds. `covers`, `account`, `resource`,
   `quantity`, and `inputs.result.outcome` are projected from the event exactly
   as recorded. `quantity` uses `readScaledQuantity`, so the UI formats it with
   the existing canonical formatter and never divides floats.
4. **Typed maintenance reasons stay typed.** `inputs.result.reason` is read by
   its `kind` tag (`insufficient_stock`, `unknown_account`, `already_satisfied`,
   …). The kind is both the chip label and `data-state`, and `needed` /
   `available` / `remaining` stay scaled values. It is visibly distinct from the
   production-side `maintenance: denied` availability reason, which is unchanged.
   A maintenance event with no recorded quantity shows `—`, never `0`.
5. **`receiptSequence` prefers the top-level field and falls back to
   `inputs.result.receipt_sequence`.** Production events write the field at the
   top level of `inputs`; runtime contract receipts nest it under
   `inputs.result` (verified against `scheduledWorkFixture.json` events 5, 16).
   The full raw event remains available in the inspector, and a test asserts the
   raw shape is unchanged.
6. **Justice is projected generically by prefix.** `world.justice.v1` was added
   to `SCHEDULED_WORK_RULES`. `justice_<kind>_applied` / `_rejected` are matched
   by prefix, so a future host command slug stays legible instead of becoming
   “unknown”. The UI shows justice kind, outcome, schedule id, input id, due
   tick, and the verbatim result (JSON) or error string. An absent due tick or
   result renders `—` / “not recorded”, never a fabricated zero.
7. **Component tests are server-rendered.** The Vitest environment is `node`
   with no DOM and `@vue/test-utils` is not a dependency, so interaction is
   covered at the projection level (`resolveCausalParent` with the real fixture)
   and rendering is covered by SSR markup assertions (`vue/server-renderer` is
   already installed with Vue). No test-only public prop was added to the panel.

## Fixture facts used (not invented)

From the real `maintenanceFixture.json`:

- event 30 `maintenance_completed`: `overhaul`, covers `generator`, account 1,
  resource 4, quantity 2000, result `completed`;
- event 73 `maintenance_blocked`: result reason
  `insufficient_stock { needed: 2000, available: 1000, resource: 4 }`;
- event 74 `production_blocked`: reason `maintenance: denied`, `caused_by: [73]`;
- event 63 `production_completed`: `caused_by: [30, 62]`, where 62 is
  `command_applied` under `runtime.command.apply.v1` — the real inert-button
  case used by the F4 tests;
- events 5/16 contract settlements: `inputs.result.receipt_sequence` 3 and 5.

## Known gaps / notes

- There is still no justice runtime fixture. The justice tests use a minimal
  wire-shaped literal, as the brief allows, and the test file labels it
  explicitly. They do not claim recorded-output coverage.
- No click-level component test: `node` environment without a DOM harness. The
  SSR tests prove the three rendered branches (`scheduled`, `external`,
  `missing`); the resolver tests prove the real-fixture resolution. A later
  DOM-harness task could add click assertions.
- The panel renders the maintenance link and the generic “Caused by” link for
  the same parent; this is deliberate redundancy (labelled maintenance link for
  the requirement, generic list for completeness), not two different facts.
- The raw event list still includes only rules the panel owns; justice events
  now appear there when a runtime emits them. Nothing was inferred from
  `world.justice` state.
- Agent completion is not coordinator acceptance.
