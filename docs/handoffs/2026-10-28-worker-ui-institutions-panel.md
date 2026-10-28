# WORKER_REPORT — Institutions panel (`ui-institutions-panel`)

Worktree: `ui-institutions-panel`, branched from `7db2ac1` (`g07-integration`).
Not committed, not pushed. Deliverable is the uncommitted diff plus the two new test files.

## Changed files

| File | State | Nature |
|---|---|---|
| `lab/replay/src/model/institutions.ts` | new (untracked) | Read-only projection module: factions/governance/members/capacities, offices and tri-state assignments, people life/legal/guilt, cases + office links + findings/evidence/filings, legal orders + execution state, institution-event selection, and `focusSectionForEvent`. |
| `lab/replay/src/model/institutions.test.ts` | new (untracked) | 33 Vitest tests against the real `fde15Fixture.json` (plus constructed snapshots from clones of it). |
| `lab/replay/src/components/InstitutionsPanel.vue` | new (untracked) | Read-only panel rendering the projection; reuses `resolveCausalParent` and emits `select-event`. |
| `lab/replay/src/components/InstitutionsPanel.test.ts` | new (untracked) | 14 SSR markup tests (`vue/server-renderer`) against the real fixture. |
| `lab/replay/src/components/LiveSimulation.vue` | modified (+14/−13) | Minimal wiring: render `InstitutionsPanel` beside `ScheduledWorkPanel`, route its `select-event` into the existing inspector, and replace the hard-coded rule→section mapping with `focusSectionForEvent` (which reads recorded effect paths/rule/payload and still returns `production_journal`, `contract_journal` or `justice` for existing events). |

No Rust crate, docs, fixture, `package.json`, lockfile, `AGENTS.md`, `IMPLEMENTATION.md`, root `Cargo.*`,
tracked `dist/` or `node_modules/` change. No formatter run, no commit, no push.

## Test-first: exact RED

### RED 1 — the modules did not exist

```
$ npm test
 FAIL  src/components/InstitutionsPanel.test.ts [ src/components/InstitutionsPanel.test.ts ]
Error: Cannot find module './InstitutionsPanel.vue' imported from /home/ai-debian/orca/workspaces/fde/ui-institutions-panel/lab/replay/src/components/InstitutionsPanel.test.ts
 ❯ src/components/InstitutionsPanel.test.ts:7:1

 FAIL  src/model/institutions.test.ts [ src/model/institutions.test.ts ]
Error: Cannot find module './institutions' imported from /home/ai-debian/orca/workspaces/fde/ui-institutions-panel/lab/replay/src/model/institutions.test.ts
 ❯ src/model/institutions.test.ts:5:1

 Test Files  2 failed | 8 passed (10)
      Tests  166 passed (166)
```

### RED 2 — review found an over-claim, asserted before fixing it

An acting assignment with an unrecorded `suspended` flag was being reported as an active holder.
The new test was run against the implementation before the fix:

```
$ npx vitest run src/model/institutions.test.ts
 × does not claim a temporary holder whose suspension flag is unrecorded 11ms
AssertionError: expected [ { personId: 2, …(8) } ] to deeply equal []
 Tests  1 failed | 31 passed (32)
```

Fix: `office.status` is `unknown` and `activeHolders` is empty unless the assignment is recorded
`active: true`; initial implementation had `activeCover = currentActing`.

### RED 3 — a recorded name was discarded, and a filing authority was mislabelled

Live snapshots carry no labels, so the World's recorded `person.name` must be used. Review also
found that a case filing's `authority` (an organization) was labelled as a person. Both assertions
were added and observed failing against the previous implementation:

```
$ npx vitest run src/model/institutions.test.ts
 × uses the name recorded in the World when the export supplies no label 10ms
 × keeps every filing and the recorded evidence verbatim 5ms
AssertionError: expected 'Person 3' to be 'Market Steward'
AssertionError: expected 'Person 3' to be 'District Court'
 Tests  2 failed | 31 passed (33)
```

Fix: a single `personNameResolver` (label → recorded World name → `Person N`) is threaded through
members, assignments, people, case links/orders; filing authorities resolve through
`organizationLabel`.

## GREEN (final, in this worktree)

```
$ npm test
 RUN  v5.0.5 /home/ai-debian/orca/workspaces/fde/ui-institutions-panel/lab/replay

 ✓ src/model/pagination.test.ts (2 tests) 30ms
 ✓ src/model/projections.test.ts (35 tests) 46ms
 ✓ src/model/live.test.ts (58 tests) 104ms
 ✓ src/model/scheduledWork.test.ts (35 tests) 71ms
 ✓ src/components/ScheduledWorkPanel.test.ts (3 tests) 34ms
 ✓ src/model/replay.test.ts (18 tests) 21ms
 ✓ src/model/tileWorld.test.ts (3 tests) 11ms
 ✓ src/model/quantity.test.ts (12 tests) 10ms
 ✓ src/model/institutions.test.ts (33 tests) 290ms
 ✓ src/components/InstitutionsPanel.test.ts (14 tests) 189ms

 Test Files  10 passed (10)
      Tests  213 passed (213)
```

```
$ npm run typecheck      # vue-tsc --noEmit
exit 0 (no diagnostics)

$ npm run build -- --outDir /tmp/ui-institutions-panel-dist
✓ 64 modules transformed.
...
/tmp/ui-institutions-panel-dist/index.html                     0.46 kB │ gzip:   0.30 kB
/tmp/ui-institutions-panel-dist/assets/index-*.css            37.72 kB │ gzip:   6.34 kB
/tmp/ui-institutions-panel-dist/assets/index-*.js            203.32 kB │ gzip:  66.18 kB
/tmp/ui-institutions-panel-dist/assets/phaser-*.js         1,194.43 kB │ gzip: 318.49 kB
✓ built in 900ms
```

The only build warning is the pre-existing Phaser chunk-size notice. `git status --short` after the
run lists only the five files above (plus this untracked report); the tracked `dist/` is untouched.

### Mutation checks (the tests bite)

Each mutation was applied to `institutions.ts` / `InstitutionsPanel.vue`, the tests run, and the file
restored immediately.

1. Treat every current titular as active (drop the `active === true` filter): **3 failed** —
   `shows a suspended titular as still titular…`, `reports an unrecorded suspension flag…`,
   `reports a suspended titular with no cover honestly`.
2. Default a missing `suspended` flag to `false`: **2 failed** — `renders an unrecorded assignment
   flag as unknown, never as false`, `reports an unrecorded suspension flag…`.
3. Return `not_established` when no finding recorded: **2 failed** — `reports unknown guilt for
   custody with no recorded finding`, `renders custody as custody…`.
4. Remove `suspended, still titular` and force `data-current="true"`: **2 failed** — `keeps the ended
   temporary service in history…`, `renders a suspended titular as still titular…`.
5. (Accidental, kept as evidence) replace the first `return 'unknown'` in `readLife`: **1 failed** —
   `reads a dead person and an unrecorded life as distinct states`.
6. Revert the person-name resolver to the id fallback: **1 failed** — `uses the name recorded in the
   World when the export supplies no label`.

## What the panel shows, and where each fact comes from

* **Factions** — `institutions.organizations`: name, lifecycle mode, dissolved (tri-state),
  governance (`policy`, office + office name, `local_limit`, and any unnamed fields verbatim),
  members (`person`, `joined`, `left`, current/former), capacities (name + recorded integer), and
  offices. Members/capacities/offices absent from the wire produce `membersKnown`,
  `capacitiesKnown`, `officesKnown = false` and an explicit note, never an empty success.
* **Independents** — people whose `relations.membership` is explicitly `null`. A missing
  `membership` field is `affiliation: unknown` and is **not** grouped as independent. Former members
  stay in the faction record with their `left` tick.
* **Offices/assignments** — titular, acting and history are read with tri-state `temporary` and
  `suspended`. `current = end === null`; `active = current && suspended !== true`. `activeHolders` is
  the active titular(s), else confirmed active cover; `suspendedTitular` is rendered as
  “suspended, still titular” and the office status distinguishes `filled`,
  `covered_by_acting`, `titular_suspended_uncovered`, `vacant`, `unknown`. A deduplicated
  `recordedAssignments` union keeps an ended temporary service visible in the assignment record when
  `history` is not written by a future World; the fixture’s ended deputy (end 14,
  `temporary_service_ended`) is shown as ended, excluded from `currentActing`.
* **People** — life (`alive`/`dead`/`unknown`) and legal status (`free`/`detained`/`convicted`/
  `acquitted`/`unknown`, with `since`/`at` tick and the recorded label). **Guilt is derived only from
  `justice.effects` `LegalFinding` records** (`guilty` → established, `innocent` → not established,
  otherwise unknown). Custody never establishes or clears guilt: the fixture commander is `detained`
  + innocent finding → “guilt not established”; a detained person with no finding → “guilt unknown”.
* **Cases** — from `justice.cases`: stage, stage-since, opened, allegation, subject, outcome,
  jurisdiction, appeal pending, deadline, filings (stage/tick/authority/note), evidence
  (id/origin/polarity/reliability/admissible/accessible/tick) and recorded findings. Associated
  offices come from `cases.assignments` with organization/office/person labels, the recorded
  association state and restoration record.
* **Orders** — from `justice.orders`: action, issuer, target, executor, jurisdiction, issued,
  expiry, executed-at, `virtual_only` and execution input ids from `cases.order_inputs`.
  `executed` is tri-state: absent → `Execution unknown`, not “not executed”.
* **Events** — justice-rule events plus host command events whose recorded payload kind is
  `justice`/`status` or whose recorded `effects[].path` touches `/institutions`, `/justice`,
  `/cases`, `/people` or `/status`. Selecting an event emits the same `ScheduledWorkEventView`
  through `select-event`. Causal parents are resolved with the imported `resolveCausalParent` over
  the complete supplied window (no duplicate resolver); a parent outside the selection is shown as
  `external` and remains selectable, a parent absent from the window is a non-interactive
  `missing` span. `focusSectionForEvent` maps the selection onto the existing raw World inspector:
  recorded effect paths first (institutions → cases → justice → people → status), then the rule
  (`production_journal`/`contract_journal`/`justice`) and the command payload kind.

## Decisions

* **New module instead of editing `projections.ts`.** The existing `AssignmentView` uses plain
  booleans; the institutions view needs tri-state flags for “absent means unknown”, plus organization,
  case, order and event shapes. Keeping it in `institutions.ts` leaves every existing projection and
  its tests untouched.
* **Reuse, don't duplicate, causal resolution.** `resolveCausalParent` and `readEventView` are
  imported from `projections.ts`; the panel mirrors ScheduledWorkPanel’s selection/external-parent
  pattern so the host flow is identical.
* **Relevance is recorded evidence, not a decision.** An event is listed only when the wire recorded
  a justice rule, a justice/status command payload, or an effect path in the institutional sections.
  The applied event that only scheduled the custodian (id 233, no effects) is not invented into the
  list, but it is still reachable as the recorded `external` parent of `justice_execute_order_applied`.
* **Confirmed holders only.** A suspension flag this viewer cannot read makes the office `unknown`
  and no active holder; the panel never promotes an unknown acting assignment to holder.
* **Guilt from findings only.** `legal_status.convicted` is still displayed as the recorded legal
  status but does not by itself set `guilt: established`; only a recorded `LegalFinding` does.
* **Minimal host wiring.** The panel is rendered in live mode (the only mode whose snapshot carries
  an event window); the replay path keeps `InspectorPanel` as-is. The `focusScheduledEvent` rewrite is
  a behaviour-preserving generalisation for existing production/contract/justice events, verified by
  tests for all three rule mappings plus institution-path priority.

## Known gaps

* **Fixture is the wire truth.** The fde15 fixture has no ended titular (removal is exercised only on
  clones), one case, one order and no rejected/unknown justice kinds. The projection keeps
  unreachable branches explicit (unknown execution, unknown outcome/stage) but they are not covered
  by real runtime output.
* **No pagination/virtualisation.** The panel lists every faction/office/person/case/event in the
  snapshot. The plan asks for paginated inspectors at scale; the laboratory fixture is small and
  `pageCollection` was not wired in, to keep this change within the assigned files.
* **Event relevance is a path/payload heuristic.** A future runtime that changes institutional state
  without a `/institutions`, `/justice`, `/cases`, `/people` or `/status` effect path and without a
  `justice`/`status` payload would not appear in the list (though a justice-rule event always does).
  The full raw event window remains available in the existing events section.
* **Deadline/expiry semantics.** A wire `null` is rendered as “not recorded”/“none recorded”; the
  snapshot does not distinguish “no deadline” from “deadline unrecorded”, so the panel does not claim
  to.
* **`guilt` covers only exact `guilty`/`innocent` findings.** A future finding vocabulary (e.g. a
  mitigated verdict) is kept in the findings list but leaves `guilt: unknown` rather than guessing.
* **No DOM interaction tests.** The Vitest environment is `node`; click behaviour (selection, external
  parent, inspector focus) is covered by projection tests and SSR markup attributes
  (`data-causal-status`, `aria-expanded`), not by simulated events.
* **No labels in live mode.** Live snapshots carry no `labels`; names now fall back to the World’s
  recorded person/organization names (covered by a test), and replay-export labels take precedence
  when supplied.
