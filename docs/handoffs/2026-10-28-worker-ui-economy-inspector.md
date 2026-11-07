# WORKER_REPORT — read-only Economy panel (ui-economy-inspector)

Worktree: `/home/ai-debian/orca/workspaces/fde/ui-economy-inspector`
Branch: `Danilo/ui-economy-inspector`, seeded from `e3abc52` (`g07-integration`).
Status: implemented, verified; **not committed, not pushed** (per brief).
Deliverable: the uncommitted diff against `e3abc52`.

## Changed files

Modified:

- `lab/replay/src/model/projections.ts` (+142/−3)
  - Extends the **existing** contract projection: `ContractView` gains `resourceId`, `resourceLabel`,
    `holds`, `holdsKnown`, `pendingShipmentId`; new `ContractHoldView` and `contractHolds`
    (reservation-backed `standing: true | false | null`).
  - Extends the **existing** shipment projection: `ShipmentView` gains `route`, `routeLabels`,
    `routeRisk`, `maximumAcceptedRisk`, `routeCapacity`, `contractId`, `contractPeriod`,
    `contractPeriodCount`; `readShipments` and the new snapshot readers share one `shipmentViews`.
  - Adds snapshot readers `readContracts(worldSnapshot, labels)` and
    `readShipmentsFrom(worldSnapshot, labels)`; `readContractStatus` / `readShipments` delegate to
    the same implementations (no duplicated reader).
- `lab/replay/src/components/LiveSimulation.vue` (+7)
  - Minimal wiring: `<EconomyPanel :world :events :quantity-scale @select-event="focusScheduledEvent" />`
    between the institutions panel and the raw World inspector.

Added:

- `lab/replay/src/model/economy.ts` — read-only projections: grouped accounts + stock buckets,
  per-account ledger + `ledgerPage`, `accountPage`, recipe capacity + per-tick journal usage,
  contract events with recorded causal links, composed `readEconomy(world, labels, events)`.
- `lab/replay/src/components/EconomyPanel.vue` — the panel (accounts/ledger/production/contracts/
  logistics/contract events), reusing `resolveCausalParent` and the `select-event` flow.
- `lab/replay/src/model/economy.test.ts` — 36 projection tests against the real fixtures.
- `lab/replay/src/components/EconomyPanel.test.ts` — 23 SSR markup tests (node environment, no DOM).

Not touched: fixtures, `package.json`, lockfiles, `dist/`, Rust crates, docs, `institutions.ts`,
`quantity.ts`, `pagination.ts`. `git status` shows only the six files above.

## RED evidence (test-first)

### RED 1 — both new suites before any implementation

`npm test` in `lab/replay`:

```
 ❯ src/model/economy.test.ts (0 test)
 ❯ src/components/EconomyPanel.test.ts (0 test)
 ✓ src/model/live.test.ts (58 tests)
 ✓ src/model/projections.test.ts (35 tests)
 ✓ src/model/scheduledWork.test.ts (35 tests)
 ✓ src/model/replay.test.ts (18 tests)
 ✓ src/model/tileWorld.test.ts (3 tests)
 ✓ src/model/pagination.test.ts (2 tests)
 ✓ src/model/institutions.test.ts (33 tests)
 ✓ src/model/quantity.test.ts (12 tests)
 ✓ src/components/ScheduledWorkPanel.test.ts (3 tests)
 ✓ src/components/InstitutionsPanel.test.ts (14 tests)

⎯⎯⎯⎯ Failed Suites 2 ⎯⎯⎯⎯

 FAIL  src/components/EconomyPanel.test.ts
Error: Cannot find module './EconomyPanel.vue' imported from .../src/components/EconomyPanel.test.ts
 FAIL  src/model/economy.test.ts
Error: Cannot find module './economy' imported from .../src/model/economy.test.ts

 Test Files  2 failed | 10 passed (12)
      Tests  213 passed (213)
```

No pre-existing suite was weakened: the 213 existing tests stayed green throughout.

### RED 2 — projection implementation, first run (`vitest run src/model/economy.test.ts`)

```
 Tests  5 failed | 30 passed (35)
```

Four were wrong test expectations discovered against the **real fixtures** (corrected in the
tests, not by weakening behaviour):

- `expected [ 1, 5 ] to deeply equal [ 1 ]` — account 2 also holds a `power` balance; deleting only
  resource 2 leaves `[1, 5]`.
- `expected { kind: 'unknown' } to deeply equal { kind: 'invalid' }` — the shared `readBalance`
  reports the total as **unknown** when one bucket is invalid; the test now asserts the bucket is
  `invalid` and the total `unknown`.
- `expected [ Array(101) ] to have a length of 164` / `expected { total: 101, pages: 6 }` — 164 is
  the number of account *touches*; bucket movements touch one account twice, so 101 distinct rows.
- `expected 'Resource 2' to be 'fuel'` — the created fixture world carries no catalogue names; the
  test now supplies resource labels.

One was a **real implementation defect** found by RED:

```
 FAIL  src/model/economy.test.ts > ledger by account > pages a busy account...
AssertionError: expected 4 to be 189
 Tests  1 failed | 34 passed (35)
```

`ledgerPage` keyed its rows by `String(id)`; JavaScript re-orders integer-like object keys
ascending, so "most recent first" became "oldest first". Fixed by paging an **array** (comment in
`ledgerPage` records why). `pageCollection` itself is unchanged.

### RED 3 — panel, first run (`vitest run src/components/EconomyPanel.test.ts`)

```
 Tests  2 failed | 20 passed (22)
AssertionError: expected '<section class="panel" …' to contain 'event 62'
AssertionError: expected '<section class="panel" …' to contain 'Supplier worksite'
```

Both were test-side scope errors: ledger row 37 sits on page 3 of account 1's 43 rows in
`maintenanceFixture` (the panel assertion now uses row 57 / event 105, which is on page 1), and the
created fixture world has no account labels (the name assertions live in the projection test, which
supplies labels).

### RED 4 — pagination of the account list (added after the plan-review check)

```
 TypeError: accountPage is not a function
 Tests  1 failed | 35 passed (36)
...
AssertionError: expected '<section class="panel" …' to contain '33 accounts · page 1 / 2'
 Tests  1 failed | 22 passed (23)
```

## GREEN evidence

`npm test` (lab/replay), exit 0:

```
 ✓ src/model/institutions.test.ts (33 tests)
 ✓ src/model/projections.test.ts (35 tests)
 ✓ src/model/scheduledWork.test.ts (35 tests)
 ✓ src/model/live.test.ts (58 tests)
 ✓ src/model/economy.test.ts (36 tests)
 ✓ src/model/pagination.test.ts (2 tests)
 ✓ src/model/replay.test.ts (18 tests)
 ✓ src/model/tileWorld.test.ts (3 tests)
 ✓ src/model/quantity.test.ts (12 tests)
 ✓ src/components/ScheduledWorkPanel.test.ts (3 tests)
 ✓ src/components/InstitutionsPanel.test.ts (14 tests)
 ✓ src/components/EconomyPanel.test.ts (23 tests)

 Test Files  12 passed (12)
      Tests  272 passed (272)
```

`npm run typecheck` → exit 0 (`vue-tsc --noEmit`, no diagnostics).

`npm run build -- --outDir /tmp/ui-economy-inspector-dist` → exit 0:

```
✓ 68 modules transformed.
✓ built in 961ms
```

The tracked `dist/` was not rebuilt or modified (`git status` clean for it); the chunk-size warning
is pre-existing and informational.

## Decisions

1. **Extend, don't duplicate, contracts/shipments.** `ContractView`/`ShipmentView` grew the new
   fields, `readContractStatus`/`readShipments` still serve the replay path, and two snapshot
   readers (`readContracts`, `readShipmentsFrom`) expose the same implementations to the panel.
   `InspectorPanel`/`ScheduledWorkPanel` consume the extended views unchanged.
2. **Holds are evidence, not inference.** `goods_reservation`/`payment_reservation` ids are resolved
   against `economy.reservations`: id present → `standing: true`; id recorded but absent from an
   exported reservations map → `standing: false`; no id recorded, or no reservations map exported →
   `standing: null`. Quantity is `unknown` unless the reservation is exported.
3. **Stock buckets.** The four canonical buckets are read in order, then any extra recorded key is
   shown verbatim (`canonical: false`). `recorded` distinguishes an absent bucket (unknown) from a
   recorded `0` (known zero, rendered `0.000` plus a "known zero" chip). The total comes from the
   shared `readBalance` (unknown if any bucket is unreadable). Resources with no balance row are not
   rendered; an account with an empty balance map says "none recorded".
4. **Grouping through the institutions projection.** `readInstitutions` supplies faction names and
   person membership; a person with no recorded membership is *independent*, a missing relations
   block is *affiliation unknown* (a separate group, never independent), and an owner kind other
   than person/organization gets its own "owner not recorded" group with the recorded kind verbatim.
   Accounts are listed ascending by id, 25 per presentation page; every account stays reachable.
5. **Ledger per account.** Rows are included when `from` or `to` is the account (de-duplicated, so a
   bucket movement is counted once), ordered tick-desc then id-desc, and paged 20 at a time with the
   shared `pageCollection` — over an array, because numeric-keyed records are re-ordered by JS.
6. **Causal evidence is literal.** A recorded event effect path `/economy/ledger/<n>` carries the
   written row; the **row id comes from `after.id`**, not from the path index (the index is 0-based,
   ids are 1-based — verified in `fde15Fixture` and `maintenanceFixture`, where the path number is
   one less than the row id). `/economy/contract_events/<n>` links only when the recorded `after`
   record equals the exported contract event on `contract`/`kind`/`period`/`tick` (with an exact
   value fallback). Nothing is linked by cause-string matching. The panel resolves each id through
   `resolveCausalParent(props.events, id)`, renders `scheduled`/`external` as a button, `missing` as
   a non-interactive dashed chip, and emits the same `select-event` used by the other panels.
7. **Production capacity is a limit, not stock.** `economy.recipes` is the only capacity source (the
   journal's `bootstrap.recipes` is not counted again). Per-tick usage is grouped from
   `production_journal.receipts`: `planned` (recorded plan quantity), `completed` (only completed
   plans; a blocked tick is a **known zero**), and `labour` from completed plans. Sums use checked
   integer addition. Declared capacity is never folded into usage, no stock is derived from a recipe
   or feature, and a standing note says so. Receipts for recipes outside the catalogue are not
   merged (a note counts them).
8. **Recorded none ≠ unknown.** `shipmentsKnown`/`contractsKnown`/`contractEventsKnown`/
   `recipesKnown`/`ledgerKnown`/`accountsKnown` are true only when the field is exported. An empty
   `shipments {}` renders "none recorded"; a missing `shipments` renders "unknown, not none".
9. **Resource labels** come from export labels first, then the serialized catalogue names (a live
   snapshot has no labels), then `Resource N`.

## Known gaps

- **Live account labels.** The live snapshot has no `labels` block, so accounts render as
  `Account N` (owner names still resolve from the World/institutions). A live account-name source
  would need a runtime export change.
- **Employment-only affiliation.** Account grouping uses the institutions projection, which
  classifies a person by `relations.membership` only; a person with `employment` but no membership
  lands in "Owner affiliation unknown". `AccountView` (replay) ORs membership and employment, so the
  two views can disagree for that shape. Aligning needs an `institutions.ts` change outside this
  task's file scope.
- **Causal window.** Links come from the supplied event window; rows written by events older than
  the window show "No causal event recorded in the supplied window" (explicitly not a claim that no
  cause exists).
- **No selection into `InspectorPanel`.** Selecting a contract/account in the raw inspector is not
  wired; only the causal-event flow is (per the brief). Economy events focus through the existing
  `focusSectionForEvent`, which maps `world.production.v1`/`world.contracts.v1` to
  `production_journal`/`contract_journal` rather than the new panel.
- **SSR-only component tests.** The Vitest environment is `node` with no DOM, so pagination buttons
  are covered by `ledgerPage`/`accountPage` projection tests, not by simulated clicks; a browser E2E
  of the live server is still outstanding (acceptance-level work).
- **Rendering scale.** Account and ledger lists are paginated, but the panel still renders every
  faction group and the full page body in one pass; a 3,000-person snapshot would render many
  faction groups at once. No virtualization was added (not required by this task, but relevant to
  the plan's §2 inspector requirement).
- The `pageCollection` `RangeError` on invalid page/size is unchanged; the panel always passes
  non-negative integers and clamps through `ledgerPage`/`accountPage`.
