# Stage 2 design packet — bounded organization planner

Read with the coordinator's [execution map](2026-10-30-stage2-execution-map.md),
which owns final phase/version choices and shared-contract acceptance limits.

Status: **DESIGN PACKET ONLY (2026-10-30, review corrections).** Stage 2 coding
remains gated behind the pending v1 freeze and G17 acceptance. Base `84da46a`;
corrected packet commit follows. No production code, contract, manifest or
original documentation is changed. "Proposed" means it does not exist yet.

Scope: a bounded deterministic organization planner every four ticks, ordered
essentials/obligations → replenishment → expansion, using real suppliers,
contracts, escrow, dispatch, transit, arrival, payment, recruitment and wages.
Host owns geometry/observation authority; core stays synchronous/deterministic.
No new laboratory kind: this is a versioned `daily_life` config extension.

## 1. Verified current baseline (read, not assumed)

| Fact | Evidence at `84da46a` |
|---|---|
| Transfers require equal locations; no instant inter-site stock move | `economy.rs:1982`, `world/runtime.rs:107` |
| Remote contract is the inter-site path: provider goods reserved, customer-funded escrow reserved **at provider origin**, dispatch, pay on arrival | `economy.rs:2689-2760`, `world/contracts.rs:632-670` |
| Remote invariants: `customer != provider`; goods **and** `wage_per_period` non-zero; route starts at provider/ends at customer, `duration > 0`, `capacity >= quantity`; `escrow.owner == customer.owner`, `escrow.location == provider location` | `economy.rs:2703-2740` |
| Escrow cannot be the provider: arrival runs `transfer_reserved(escrow → shipment.from)`, rejecting `x.account == to` | `economy.rs:2232`, `3633` |
| Control is owner assertion, not authentication; one org may be both `customer_by` and `provider_by` | `world/logistics.rs:519-536` |
| `wage_per_period` is the contract **goods price** paid to the provider on arrival — not payroll, not employment | `economy.rs:2772-2908`, `3633` |
| Arrivals are scheduler-owned; remote `DispatchPeriod` has no automatic dispatcher (only local periods settle automatically) | `runtime/lib.rs:889`, `1762` |
| Recurring production already runs every four ticks in `daily_life`; maintenance (spare parts) precedes production | `runtime/lib.rs:900`, `scenario.rs:1568-1590` |
| `RouteObservation` has duration/costs/fees/status but **no capacity or risk**; `RouteEvidence` requires both | `world/movement.rs:47-71`, `world/logistics.rs:42-47` |
| `start_travel_at` consumes costs/fees at departure; the wallet does not move and no cargo relocation API exists | `movement.rs:535-688` |
| Production `labor` is aggregate capacity without worker identity; `ProductionAuthority::{Game,Fde}`; native output is observed, never minted by FDE | `world/production.rs:1-20`, `resources.rs:358-361` |
| `Feature`/`Opportunity` are declarations of access/potential, not stocks; only ledger Source rows create stock | `resources.rs:322-337`, `production.rs:16-20` |
| Paid work is a bound `ActionTemplate` payout from a real org account; `employment` is scenario-set; no hire command exists | `world/actions.rs:373-390`, `530-535`; `people.rs:118` |
| No construction/project API and no materials resource; facilities are declared assets | no construction module; `assets.rs:184-380` |
| `daily_life` site accounts 95/96 are owned by the **same** org as market 2, at generator/court sites | `scenario.rs:1073-1093` |
| 1,000-tick close: market 2 food 0/credits 0; 95 food 921,000; 96 food 960,000 (artifact scale 1,000); 190/190 production/maintenance blocks `InsufficientResources` | `docs/handoffs/2026-10-29-daily-life-1000-characterization.json` |

Consequences: a same-org contract is legal but needs a **third** customer-owned
escrow account at the supplier site (95/96 are the providers); market 2 has zero
credits, so funding moves same-site surplus (95 has 322,000), never mint; the
planner cannot synthesize lane evidence; fuel/parts have no chain or refill.

## 2. Placement and versioning (proposed)

- Planner lives in `fde-runtime` (`src/planner.rs`), not core; it emits existing
  `ContractCommand`s and uses shared construction/travel interfaces.
- The new phase between scheduled work and needs changes tick semantics, so it
  requires the coordinator-reserved next `PIPELINE_VERSION` and runtime
  `SCHEMA_VERSION` (for `Canonical.planner` and `RuntimeConfig.planner`).
  **This packet does not claim those numbers**; v1 stays default and its replay
  untouched until the explicit freeze.
- `period_ticks` (default 4) and `reorder_periods` (default 2) are **approved
  profile policy, not immutable core domain invariants**. They are validated,
  versioned and audited with the profile; changing them requires a new config
  version and appears in the replay hash. Conservation checks are domain
  invariants and are never configurable.
- World schema is unchanged; no new core journal or command. Planner config and
  journal versions are coordinator-assigned with the other Stage 2 packets.
- Shared IDs/enums crossing core/runtime/host/UI (`PlanKey`, `PlanCategory`,
  `PlanBlockedReason`, lane-catalogue ID) belong in `fde-types` per AGENTS;
  additions are coordinator-owned requests, not this packet's edit.
- `BudgetInputs` gains `plans`; its estimator version bumps when it changes.

## 3. Proposed state and events

```rust
// crates/fde-runtime/src/planner.rs (proposed)
pub const PLANNER_INPUT_PREFIX: &str = "planner:"; // reserved, like contract:/justice:
pub struct PlannerConfig {
    version: u32,               // coordinator-assigned; audited on change
    period_ticks: u64,          // approved policy, default 4
    operating_period_ticks: u64,
    reorder_periods: u32,       // approved policy, default 2
    target_periods: u32, max_orders_per_run: u16, max_orders_per_org: u16,
    blocked_cooldown_ticks: u64, max_decisions: u32, max_commitments: u32,
    wage_reserve_periods: u32, chain_profile: ChainProfileId, // scenario-owned catalogue
    suppliers: Vec<Supplier>, blueprints: Vec<BlueprintRef>,
}
pub struct Supplier { customer, provider, escrow, site, resource,
                      payment_resource, lane_id, capacity_per_period }
pub struct PlannerJournal {   // inside Canonical, serialized
    version: u32, last_run: Option<Tick>, next_decision: u64,
    rotation_cursor: Option<OrganizationId>, // persisted, bounded
    decisions: Vec<PlanDecision>, commitments: BTreeMap<PlanKey, Commitment>,
    cooldowns: BTreeMap<PlanKey, Tick>,
}
pub struct PlanDecision { id, tick, org, category, key, outcome, config_version,
                          cover: CoverEvidence, ledger_ids } // own rows only
pub enum PlanOutcome { Ordered{input_ids,contract,shipment}, Proposed{project},
                       Skipped, Blocked{reason} }
pub enum PlanCategory { Essentials, Obligations, Replenishment, Expansion }
pub struct PlanKey { org, category, target } // lane ID or blueprint ID
```

Events: `planner_run` (`planner.run.v1`), `planner_order`, `planner_blocked`,
`planner_commitment`, `planner_expansion_deferred`. Every decision carries the
observed usable stock, deduplicated inbound, committed outflow, burn, threshold
and config version. Reasons keep unknown distinct from zero: `NoSupplier`,
`LaneUnknown`, `LaneUnsupported`, `LaneTemporarilyUnavailable`, `LaneStale`,
`LaneCapacityExhausted`, `LeadTimeExceedsCover`, `CustomerFundsUnavailable`,
`EscrowUnfunded`, `EscrowNotAtOrigin`, `EscrowEqualsProvider`,
`ProviderStockUnavailable`, `WageReserveProtected`, `NoEligibleLabor`,
`NoBlueprint`, `BlueprintUnauthorized`, `ConstructionInputsUnavailable`,
`SiteNotAuthorized`, `ExpansionDeferred`, `Cooldown`, `RetentionLimit`,
`NoDemandDeclared`, `ArithmeticOverflow`.

## 4. Deterministic phase, rotation, idempotency

On each tick `t` with `t % period_ticks == 0` and `t > 0`, after arrivals,
maintenance, production and local settlement, before needs and decisions:

1. Freeze: tick, organizations/accounts/balances by bucket, open
   contracts/shipments/ETAs, completed facilities, commitments, cooldowns,
   `rotation_cursor` (all ascending).
2. Category-major order `[Essentials, Obligations, Replenishment, Expansion]`.
   Inside each category, examine organizations in ascending stable ID starting
   at the successor of `rotation_cursor` (wrap to smallest). After each accepted
   order, advance `rotation_cursor` to that organization; the cursor persists
   even when the run ends on a cap.
3. Candidates within an org ascend `(resource, target, provider, escrow)`.
   Enforce `max_orders_per_org` then `max_orders_per_run` in evaluation order.
4. Apply accepted orders immediately via `World::apply_contract` (`CreateRemote`,
   `Suspend`, `Resume`, `Cancel`) or `World::transfer_resource` only for
   same-site escrow funding. At a due period the planner is the deterministic
   remote dispatcher (`DispatchPeriod` with host lane evidence); the existing
   scheduler still auto-arrives shipments. A rejected call mutates nothing.
5. Emit one `planner_run` with decision children as causes. Never read wall
   time, floats, `HashMap`, files, env, UI or geometry.

Identity: `planner:{org}:{category}:{target}:{tick}`. An active commitment
suppresses duplicates; a blocked key is skipped with `Cooldown` until
`blocked_at + blocked_cooldown_ticks`; one lane cannot yield two contracts in
one tick. Rotation is deterministic and does not depend on which org was
examined last unless an order was accepted.

## 5. Cover, trigger, policy

**A. Usable stock (no other-commitment holds, no double count).**

```
usable(org, res, site, t) =
    Σ available(account at site, owner == org)                 // available only
  + Σ inbound(shipment.to ∈ org accounts at site, shipment.resource == res,
              status == InTransit, ETA ≤ t + horizon)
  - Σ committed_outflow(org, res, site, (t, t + horizon])       // due periods, payroll stock
```

`reserved` is **excluded**: it belongs to another commitment and is not usable
for this obligation. `in_transit` counts only when the destination account and
resource match; each `ShipmentId` is inserted into a `BTreeSet` before summing,
so the same arrival can never be counted twice by one or two decisions. Stock
at a provider, stock reserved for another contract, and inbound to a different
site are not cover. `committed_outflow` counts obligations already due, not the
resource the new order would add.

**B. Reorder trigger without division.** With `P = operating_period_ticks`,
`L = lane.duration`, `B = burn_per_period` (checked integers):

```
reorder  iff  usable * P  <  B * (reorder_periods * P + L)
```

Products are computed in checked `i128` (or checked `u128` after proving
non-negative); overflow yields `ArithmeticOverflow` and aborts the decision,
never a saturating or floating comparison. Strict equality is **no order**.
Worked example: `P=4`, `reorder_periods=2`, `L=1`, `B=40` (10/tick); RHS =
`40*(8+1)=360`. Cover 89 → `89*4=356 < 360` → order. Cover 90 → `90*4=360`,
not `< 360` → no order. Target quantity is `B*(reorder_periods +
target_periods) + B*L/P` rounded up with checked integer arithmetic, capped by
lane capacity and escrow affordability.

**C. Tiers.** Essentials: food for living members/employees and power/fuel for
declared essential services. Obligations: active contract periods, maintenance
inputs, payroll reserve; funding below `wage_reserve_periods` is
`WageReserveProtected`. Replenishment: create/refresh food/fuel/materials/parts
supply on existing lanes; suspend/defer/cancel only with a typed cause and
preserved arrears. Expansion: propose construction only when that org has no
blocked Essentials/Obligations decision this run, the blueprint is authorized
and reserves stay funded; the planner never authorizes its own project.
Construction completion must install service bindings and access, not only a
definition. A named worker is claimed at most once per tick across actions,
staffed services, operations and construction; the planner must not double-claim
the same person.
No hidden refill: no `inject_resource`, no account/resource/recipe creation, no
direct balance writes.

## 6. Chains, extraction authority, labor

Chains are versioned scenario data, not planner invention. The scenario owner
reconciles one finite-materials/renewable-access/fuel/parts chain catalogue;
other alternatives in this packet remain proposals. `chain_profile` is the
single active versioned choice; the planner reads it and never selects between
competing recipes. Access/`Feature` is a capability gate, not stock.
`ProductionAuthority::Fde` may mint through recipe Source rows;
`Game`-authority output is only observed and must never be counted as FDE stock
or as a second output for the same resource. Construction blueprints may declare
fuel/parts recipes that differ from production recipes: the chosen chain profile
is the only one active, so the two cannot double-produce.

| Chain | Inputs/gate | Output | Source kind | Bootstrap |
|---|---|---|---|---|
| Food | supplier stock or farm recipe (labor; access gate) | food | finite opening + renewable farm | existing 95/96 stock; no fuel |
| Materials | supplier stock or quarry/workshop (labor; access gate) | materials | finite opening + renewable extraction | seeded finite stock until extraction completes |
| Fuel extraction | labor; access gate (materials only when tooled) | fuel | renewable extraction | **must not require fuel**; labor-only start |
| Parts workshop | materials + labor; access gate | parts | renewable conversion | blocked until materials arrive; no fuel |
| Power | fuel + maintenance | power | conversion | blocked until fuel chain runs |

Finite opening stock is a real stock with a Source row and can reach zero;
renewable extraction is a recipe with declared capacity and labor, never a free
mint. A depleted, unreachable or unauthorized input is an explicit block.
Production `labor` is aggregate capacity and settles no wages; payroll remains
`ActionTemplate` payouts. Supply contracts provide **no wages** and create no
employment: `wage_per_period` only prices goods. Recruitment is missing (no
hire command); the planner keeps payroll funded or reports `NoEligibleLabor`
and never writes `employment`.

## 7. Conservation and ledger ownership

Every planner effect is an existing receipted movement: same-site same-owner
`transfer` for escrow funding; provider goods + customer-owned origin escrow
reservations on create (BucketMovement, no sink); provider `available →
in_transit` on dispatch; `in_transit → customer.available` and escrow
`reserved → provider.available` exactly once on arrival; typed
release/arrears/write-off on suspend/cancel/loss.

**Worked stranded-food redistribution** (artifact-scale integers; every cell is
`available/reserved/in_transit`; omitted buckets are zero). Initial state:
account 2 market food 0 credits 0; account 95 generator food
`921000/0/0`, credits `322000/0/0`; appended account 97 (market-owned escrow at
the generator) `0/0/0`. Only account 97 is new; 2 and 95 keep their IDs.

| Stage (tick) | 2 food | 95 food | 95 credits | 97 credits |
|---|---|---|---|---|
| Initial | 0/0/0 | 921000/0/0 | 322000/0/0 | 0/0/0 |
| Fund 100000 credits 95→97 (t4) | 0/0/0 | 921000/0/0 | 222000/0/0 | 100000/0/0 |
| Create q=200000 food, pay=100000, P=4 (t4) | 0/0/0 | 721000/200000/0 | 222000/0/0 | 0/100000/0 |
| Dispatch due period (t8) | 0/0/0 | 721000/0/200000 | 222000/0/0 | 0/100000/0 |
| Arrival at market (t9) | 200000/0/0 | 721000/0/0 | 322000/0/0 | 0/0/0 |

Totals are invariant at every stage: food `921000`, credits `322000`; account 2
credits stay 0 and it receives food only. The 100000 escrow payment returns to
95 (same owner), so the same credits can fund the next period; no value is
minted or destroyed. Route capacity ≥200000, `lane.duration=1`.

**Ledger ownership.** Each `ledger_id` has **at most one causal owner**:
planner decision (funding, create, dispatch), scheduler arrival event, or other
host command receipt. A `PlanDecision.ledger_ids` contains only rows produced by
its own command. Arrival rows belong to the scheduler's arrival event; the
planner commitment references the shipment and causal link, never re-lists those
rows. Assertions: for each resource,
`Σ(available+reserved+in_transit+inaccessible)` over all accounts equals
`Σ ledger Source − Σ ledger Sink`; no bucket negative; decision/arrival ledger
sets are pairwise disjoint; their union equals the ledger rows attributed to
those owners, and every attributed id has exactly one owner; escrow is never
double-counted.

## 8. Replay, rollback, boundedness

- `PlannerJournal` (including `rotation_cursor`, commitments, cooldowns) is in
  `Canonical` and the state hash. `load_json` replays scenario and inputs,
  re-runs the planner from the same state and requires byte-identical journal
  and hash. No non-documented ordering may influence it.
- A failed order is an audited `Blocked` decision; other orgs' valid orders
  still commit. Invariant/capacity/serialization failure discards the whole
  candidate tick, as pipeline v1 does.
- Retention: oldest terminal decisions pruned first, never active commitments;
  overflow emits `RetentionLimit` and stops ordering, never silently truncates.
- Idempotency: active-commitment check + stable per-tick input IDs prevent a
  duplicate contract or transfer on retry/replay; rotation prevents a fixed
  smallest-ID org from monopolizing the global cap.
- Planner adds `plans` to `BudgetInputs`; configured command/event/pending
  bounds stay authoritative, and over-budget work becomes `RetentionLimit`.

## 9. Test-first specifications (proposed files)

`84da46a` has no planner symbol. These tests are **proposed, not yet observed**:
the first RED at baseline is a compile failure, which is not semantic evidence.
The implementation round must write each test first and record the actual
semantic RED before implementing. Test 17 is an existing-behavior regression
guard and is expected GREEN at baseline; no RED is fabricated for it.

`crates/fde-runtime/tests/organization_planner.rs`
1. **Cadence** — Given the default profile (`period_ticks=4`); ticks 1-3 produce no `planner_run`; the first due tick 4 produces one run in fixed category/org order, identical across runs.
2. **Threshold equality** — Given `P=4`, reorder=2, `L=1`, `B=40`; cover 89 orders; cover 90 does **not**; cover 90 asserts strict equality is excluded. RED: `assert!(!reorder(90))`.
3. **Reserved excluded** — Given account 2 has `available=0` and `reserved=100000` for another commitment; Then `usable(2, food)=0` and an order is still sized from zero cover, never from another commitment's hold. RED: `assert_eq!(usable(2, food), q(0))`.
4. **Inbound dedup** — Given two planner decisions on the same inbound shipment; Then it is counted once (`BTreeSet<ShipmentId>`), and a second order is not sized from it twice. RED: `assert_eq!(counted_inbound, q(200000))`.
5. **Rotation cap** — Given three orgs each needing food, default profile and `max_orders_per_run=1`; ticks 4, 8, 12 accept orgs 1, 2, 3 in stable-ID rotation, then wrap; no org starves. RED: `assert_eq!(accepted_orgs, vec![1,2,3])`.
6. **Stranded food** — Given the exact §7 initial state; When the run reaches the stages shown; Then every bucket snapshot matches and food/credits totals stay 921000/322000. RED: `assert_eq!(market_food, q(200000))` after arrival.
7. **Unfunded** — Given escrow 0; 40 ticks give `EscrowUnfunded`, no contract/shipment/ledger row, market food still 0. RED: `assert_eq!(reason, PlanBlockedReason::EscrowUnfunded)`.
8. **Escrow identity** — Given escrow == provider; Then `EscrowEqualsProvider`, no core call, no partial reservation. RED: planner never surfaces `Economy(SameAccount)`.
9. **Lane taxonomy** — unknown, stale and temporarily-unavailable lanes give three distinct reasons, no fallback, no order. RED: `assert_ne!(unknown, stale)`.
10. **Tier/cap** — Given org 1 Essentials blocked and an authorized blueprint; Then no expansion proposal and no more than `max_orders_per_org`. RED: `assert!(expansion.is_empty())`.
11. **Cooldown/idempotency** — Given an active lane contract; ticks 8 and 12 add none; a blocked key retries only at `+4`, then exactly once. RED: `assert_eq!(contracts_on_lane, 1)`.
12. **Payroll reserve** — Funding below the site reserve is `WageReserveProtected`, transfer count unchanged, payroll still payable. RED: `assert_eq!(reason, PlanBlockedReason::WageReserveProtected)`.
13. **Ledger ownership** — Planner decision rows and scheduler arrival rows are pairwise disjoint; their union equals the attributed rows and no id has two owners. RED: `assert!(sets_are_disjoint())`.
14. **No refill** — No supplier and empty accounts over 40 ticks leave totals and ledger length unchanged except declared production/consumption. RED: `assert_eq!(total_after, total_before)`.

`crates/fde-runtime/tests/organization_planner_replay.rs`
15. **Save/replay** — Save at 240 with a rotated cursor, load, step to 480; hash equals uninterrupted. RED: `assert_eq!(restored.state_hash(), direct.state_hash())`.
16. **Tamper/rollback** — Altered planner `input_id` yields `InvalidSnapshot` with no mutation; one infeasible and one feasible order leave only the feasible receipt rows. RED: `assert_eq!(blocked.ledger_ids.len(), 0)`.

`crates/fde-core/tests/world_contract_org_scope.rs` (existing behavior guard)
17. **Same-org constraints** — One org owns customer/provider/escrow; accepted only with a distinct escrow at provider origin and non-zero both amounts; escrow==provider fails, state unchanged. Expected **GREEN at baseline**; this adds coverage, not a new contract.

`crates/fde-runtime/tests/organization_planner_characterization.rs` (`#[ignore]`)
18. **Feasible vs blocked fixtures** — Fixture A declares sufficient finite
    opening stock plus renewable extraction: no `InsufficientResources`, minima
    positive, totals conserved. Fixture B withholds fuel/parts deliberately:
    typed `InsufficientResources` blocks are expected and counted, not asserted
    away. Both report per-resource opening/closing, contracts/shipments,
    blocked-reason counts and payouts; compare only Fixture A to the 2026-10-29
    artifact baseline.

Commands once Stage 2 opens: `cargo test -p fde-runtime --test
organization_planner`, `--test organization_planner_replay`, `cargo test -p
fde-core --test world_contract_org_scope`, then the characterization with
`--release -- --ignored --nocapture`. None were run for this docs-only packet.

## 10. Dependencies and file ownership (proposed)

| Owner | Files/interface | Needed from it |
|---|---|---|
| Planner implementer | `crates/fde-runtime/src/planner.rs`, planner tests | sections 3-9 |
| Runtime orchestrator | `src/lib.rs` phase/versions, `src/scenario.rs`, `src/budget.rs` | insertion, coordinator-reserved versions |
| Coordinator | `fde-types` shared IDs/enums; schema numbers; account IDs; approve chain profile | approvals only, no contract edits this round |
| Scenario/fixture | versioned `daily_life` config: accounts, recipes, schedules; one reconciled chain catalogue | appended escrow (e.g. 97) and later; chains with finite-vs-renewable provenance |
| Host/observation | versioned lane catalogue command | capacity/risk/expiry per lane; no geometry in core |
| Travel/cargo worker | purse reserve/arrival/interruption interface | planner counts cargo only on confirmed arrival; departed cargo stays transit/inaccessible, no mid-route return-to-origin refund; no double count |
| Construction worker | blueprint/project/reservation/completion interface | org-funded baseline; independent paid workers need no membership; planner may only `Propose`; one chain profile |
| Institutions worker | recruitment/employment interface or explicit no-hire | required for "recruitment"; currently absent |
| UI worker | read-only planner diagnostics | reasons/commitments; submits no domain decisions |

Travel cargo and construction internals are not defined here; any core
contract, account-ID, `fde-types` or world-schema change goes through the
coordinator.

## 11. Coordinator decisions and known gaps

Required: (1) planner runtime-owned, world schema unchanged; (2) assign reserved
runtime schema/pipeline versions and confirm v1 replay preservation; (3) approve
the lane-catalogue command and `planner:` prefix; (4) approve appended escrow
accounts (e.g. 97) without renumbering 2/95/96; (5) name a recruitment/employment
owner; (6) approve `period_ticks`/`reorder_periods` as audited profile policy and
the scenario owner's single reconciled chain catalogue.

Known gaps: no construction API or completed-facility service binding; no
hire/membership-join command; `RouteObservation` lacks capacity/risk; no
materials resource, fuel extraction or parts recipe; 95/96 are same-owner
suppliers so escrow must be new, and market credits must come from same-site
surplus; production labor is aggregate capacity, not named workers; travel
wallet does not relocate stock; semantic REDs are still unobserved.
