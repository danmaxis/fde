# Stage 2 design packet — bounded organization planner

Status: **DESIGN PACKET ONLY (2026-10-30).** Stage 2 coding remains gated behind
the pending v1 freeze and G17 acceptance. Base commit `84da46a`. No production
code, contract, manifest or original documentation is modified. "Proposed" means
it does not exist yet.

Scope: a bounded deterministic organization planner every four ticks, ordered
essentials/obligations → replenishment → expansion, using real suppliers,
contracts, escrow, dispatch, transit, arrival, payment, recruitment and wages.
Host owns world-specific geometry/observation authority; core stays synchronous
and deterministic. No new laboratory kind: this extends the versioned
`daily_life` profile.

## 1. Verified current baseline (read, not assumed)

| Fact | Evidence at `84da46a` |
|---|---|
| Transfers require equal locations; no instant inter-site stock move | `economy.rs:1982`, `world/runtime.rs:107` |
| Remote contract is the inter-site stock path: provider goods reserved, customer-funded escrow reserved **at provider origin**, dispatch, pay on arrival | `economy.rs:2689-2760`, `world/contracts.rs:632-670` |
| Remote invariants: `customer != provider`; goods **and** `wage_per_period` non-zero; route starts at provider, ends at customer, `duration > 0`, `capacity >= quantity`; `escrow.owner == customer.owner`, `escrow.location == provider location` | `economy.rs:2703-2740` |
| Contract arrivals are scheduler-owned, but remote `DispatchPeriod` has no automatic dispatcher (only local periods settle automatically); remote dispatch is a host input | `runtime/lib.rs:889`, `1762`, `tests/remote_arrivals.rs` |
| Escrow cannot be the provider: arrival runs `transfer_reserved(escrow → shipment.from)`, rejecting `x.account == to` | `economy.rs:2232`, `3633` |
| Control is owner assertion, not authentication; one org may be both `customer_by` and `provider_by` | `world/logistics.rs:519-536` |
| `wage_per_period` is the contract **goods price** paid to the provider on arrival — not payroll, not employment | `economy.rs:2772-2908`, `3633` |
| Recurring production already runs every four ticks in `daily_life`; maintenance (spare parts) precedes production | `runtime/lib.rs:900`, `scenario.rs:1568-1590` |
| `RouteObservation` has duration/costs/fees/status but **no capacity or risk**; `RouteEvidence` requires both | `world/movement.rs:47-71`, `world/logistics.rs:42-47` |
| `start_travel_at` consumes costs/fees at departure; the wallet does not move and no cargo relocation API exists | `movement.rs:535-688` |
| Production `labor` is aggregate capacity with no worker identity (declared limitation) | `world/production.rs:1-14` |
| Paid work is a bound `ActionTemplate` payout from a real org account; `employment` is scenario-set; no hire command exists | `world/actions.rs:373-390`, `530-535`; `people.rs:118` |
| No construction/project API and no materials resource; facilities are declared assets | no construction module; `assets.rs:184-380` |
| `daily_life` site accounts 95/96 are owned by the **same** org as market 2, at generator/court sites | `scenario.rs:1073-1093` |
| 1,000-tick close: market 2 food 0/credits 0; 95 food 921,000; 96 food 960,000 (scale 1,000); 190/190 production/maintenance blocks `InsufficientResources` | `docs/handoffs/2026-10-29-daily-life-1000-characterization.json` |

Binding consequences: a same-org contract is legal but needs a **third**
customer-owned escrow account at the supplier site (95/96 are the providers);
market 2 has zero credits, so funding must move same-site surplus (95 has
322,000), never mint; the planner cannot synthesize lane evidence; fuel/parts
have no chain or refill.

## 2. Placement and versioning (proposed)

- Planner lives in `fde-runtime` (`src/planner.rs`), not core. It emits existing
  `ContractCommand`s and uses shared construction/travel interfaces.
- The new deterministic phase between scheduled work and needs changes tick
  semantics, so it requires the coordinator-reserved next `PIPELINE_VERSION` and
  runtime `SCHEMA_VERSION` (for `Canonical.planner` and
  `RuntimeConfig.planner`). **This packet does not claim those numbers**; v1
  stays default and its replay is untouched until the explicit freeze.
- World schema is unchanged: no new core journal or core command. Planner
  config/journal carry versions assigned by the coordinator with the other
  Stage 2 packets, not hard-coded here.
- Shared IDs/enums crossing core/runtime/host/UI (`PlanKey`, `PlanCategory`,
  `PlanBlockedReason`, lane-catalogue ID) belong in `fde-types` per AGENTS;
  additions are a coordinator-owned request, not this packet's edit.
  `BudgetInputs` gains `plans`; its estimator version bumps when it changes.

## 3. Proposed state and events

```rust
// crates/fde-runtime/src/planner.rs (proposed)
pub const PLANNER_INPUT_PREFIX: &str = "planner:"; // reserved, like contract:/justice:
pub struct PlannerConfig {   // versioned config; fde-types IDs, coordinator-added
    version: u32,            // coordinator-assigned
    period_ticks: u64,       // exactly 4 (invariant)
    operating_period_ticks: u64, reorder_periods: u32, // 4 and exactly 2 (invariants)
    target_periods: u32,     // bounded [1, 8]
    max_orders_per_run: u16, max_orders_per_org: u16,
    blocked_cooldown_ticks: u64, max_decisions: u32, max_commitments: u32,
    wage_reserve_periods: u32,
    suppliers: Vec<Supplier>, blueprints: Vec<BlueprintRef>,
}
pub struct Supplier { customer, provider, escrow, site, resource, payment_resource,
                      lane_id, capacity_per_period }
pub struct PlannerJournal {  // inside Canonical, serialized
    version: u32, last_run: Option<Tick>, next_decision: u64,
    decisions: Vec<PlanDecision>, commitments: BTreeMap<PlanKey, Commitment>,
    cooldowns: BTreeMap<PlanKey, Tick>,
}
pub struct PlanDecision { id, tick, org, category, key, outcome }
pub enum PlanOutcome { Ordered{input_ids,contract,shipment}, Proposed{project},
                       Skipped, Blocked{reason} }
pub enum PlanCategory { Essentials, Obligations, Replenishment, Expansion }
pub struct PlanKey { org, category, target } // lane ID or blueprint ID
```

Events: `planner_run` (`planner.run.v1`), `planner_order`, `planner_blocked`,
`planner_commitment`, `planner_expansion_deferred`. Every decision carries the
observed cover, burn, threshold and commitment state that produced it. Typed
reasons keep unknown distinct from zero: `NoSupplier`, `LaneUnknown`,
`LaneUnsupported`, `LaneTemporarilyUnavailable`, `LaneStale`,
`LaneCapacityExhausted`, `LeadTimeExceedsCover`, `CustomerFundsUnavailable`,
`EscrowUnfunded`, `EscrowNotAtOrigin`, `EscrowEqualsProvider`,
`ProviderStockUnavailable`, `WageReserveProtected`, `NoEligibleLabor`,
`NoBlueprint`, `BlueprintUnauthorized`, `ConstructionInputsUnavailable`,
`SiteNotAuthorized`, `ExpansionDeferred`, `Cooldown`, `RetentionLimit`,
`NoDemandDeclared`.

## 4. Deterministic phase and ordering

On each tick `t` with `t % 4 == 0` and `t > 0`, after arrivals, maintenance,
production and local contract settlement, before needs and actor decisions:

1. Freeze a snapshot: tick; organizations, accounts, balances by bucket, open
   contracts/shipments/ETAs, completed facilities, commitments and cooldowns
   (all ascending).
2. For each org ascending, categories `[Essentials, Obligations,
   Replenishment, Expansion]`, candidates ascending `(resource, target,
   provider, escrow)`; process orgs round-robin by category so one org cannot
   starve another.
3. Enforce `max_orders_per_org` then `max_orders_per_run` in evaluation order;
   apply accepted orders immediately via `World::apply_contract` (`CreateRemote`,
   `Suspend`, `Resume`, `Cancel`) or `World::transfer_resource` only for
   same-site escrow funding. At a due period the planner is the deterministic
   remote dispatcher (`DispatchPeriod` with host lane evidence); the existing
   scheduler still auto-arrives shipments. A rejected call mutates nothing.
4. Emit one `planner_run` with decision children as causes. Never read wall
   time, floats, `HashMap`, files, env, UI or geometry.

Identity: `planner:{org}:{category}:{target}:{tick}`. An active commitment
suppresses duplicates for that `PlanKey`; a blocked key is skipped with
`Cooldown` until `blocked_at + 4`; one lane cannot yield two contracts in one
tick.

## 5. Policy: tiers, trigger, quantities

- `burn(resource, site)` is declared per operating period from the profile and
  observed committed schedules/services/payroll; missing declarations are
  `NoDemandDeclared`, never zero.
- `cover_ticks = (local available + same-owner reserved + inbound within
  horizon) / burn_per_period * P`. Trigger (invariant):
  `cover_ticks < 2*operating_period_ticks + lane.duration`; with `P=4` and
  corridor duration 1, cover below 9 ticks triggers. Target:
  `(2 + target_periods)*P + lane.duration`, capped by lane capacity and escrow
  affordability.
- Tier 0 Essentials: food for living members/employees and power/fuel needed by
  declared essential services.
- Tier 1 Obligations: active contract periods, maintenance inputs, declared
  payroll reserve. Funding that would breach `wage_reserve_periods` is
  `WageReserveProtected`.
- Tier 2 Replenishment: create/refresh remote food/fuel/materials/parts supply
  on existing lanes; suspend/defer/cancel only with a typed cause and preserved
  arrears.
- Tier 3 Expansion: propose construction only when that org has no blocked
  Tier 0-1 decision this run, the blueprint is authorized, and reserves stay
  funded. The planner never authorizes its own project.
- No hidden refill: no `inject_resource`, no account/resource/recipe creation,
  no direct balance writes.

## 6. Chains, bootstrap, suppliers, labor

Declared chains are versioned scenario data, not planner invention. Distinguish
**finite opening stock** from **genuinely renewable extraction/input chains**;
a depleted finite stock is a real zero, not an invitation to mint.

| Chain | Inputs | Output | Source kind | Bootstrap |
|---|---|---|---|---|
| Food | supplier stock or farm recipe (labor+access) | food | finite opening + renewable farm | existing 95/96 stock; no fuel |
| Materials | supplier stock or quarry/workshop (labor+access) | materials | finite opening + renewable extraction | seeded finite stock until extraction completes |
| Fuel extraction | labor+access (materials only when tooled) | fuel | renewable extraction | **must not require fuel**; labor-only start |
| Parts workshop | materials+labor+access | parts | renewable conversion | blocked until materials arrive; no fuel |
| Power | fuel + maintenance | power | conversion | blocked until fuel chain runs |

This order breaks the circular fuel dependency; depleted, unreachable or
unauthorized input is an explicit block, never a silent refill. Production
`labor` stays aggregate capacity and settles no wages. Payroll remains
`ActionTemplate` payouts from the employer account. Generic supply contracts
provide **no wages** and create no employment: `wage_per_period` only prices
goods. Recruitment is missing (no hire command); until a shared employment
interface exists the planner keeps payroll funded or reports `NoEligibleLabor`,
and never writes `employment`.

## 7. Conservation and receipts

Every planner effect is an existing receipted movement: same-site same-owner
`transfer` for escrow funding (Transfer row); provider goods and customer-owned
origin escrow reservations on create (BucketMovement, no sink); provider
`available → in_transit` on dispatch; `in_transit → customer.available` plus
escrow `reserved → provider.available` exactly once on arrival; typed
release/arrears/write-off with history on suspend/cancel/loss.

Asserted after each planner run and at every save: for each resource,
`Σ(available+reserved+in_transit+inaccessible)` over all accounts equals
`Σ ledger Source − Σ ledger Sink`; no bucket negative; every planner
`ledger_id` appears in exactly one decision; escrow is never double-counted;
same-org contracts move stock and credits between distinct accounts and mint
neither.

## 8. Replay, rollback, boundedness

- `PlannerJournal` is in `Canonical` and the state hash. `load_json` replays the
  scenario and inputs, re-runs the planner from the same state, and requires a
  byte-identical journal and hash. A failed order is an audited `Blocked`
  decision; other orgs' valid orders still commit. Invariant/capacity/
  serialization failure discards the whole candidate tick, as pipeline v1 does.
- Retention: oldest terminal decisions pruned first, never active commitments;
  overflow emits `RetentionLimit` and stops ordering, never silently truncates.
- Idempotency: active-commitment check plus stable per-tick input IDs prevent a
  duplicate contract or transfer on retry/replay. Planner adds `plans` to
  `BudgetInputs`; configured command/event/pending bounds stay authoritative,
  and over-budget work becomes `RetentionLimit`.

## 9. Test-first specifications (proposed files)

Baseline `84da46a` has no planner symbol, so the honest first RED is a compile
failure in these files. After a minimal skeleton, the listed assertion is the
first semantic failure to observe before implementing.

`crates/fde-runtime/tests/organization_planner.rs`
1. **Cadence** — Given planner enabled; When ticks 1-3; Then no `planner_run`; When tick 4; Then one run, fixed org/category order, identical across runs. RED: no `planner.run.v1` before tick 4.
2. **Stranded food** — Given market 2 food 0, provider 95 with 921,000 food (artifact scale 1,000), distinct market-owned escrow at the generator funded from 95's surplus; When to tick 40; Then one contract, one arrival, market food > 0, total food unchanged. RED: `assert_eq!(market_food, q(0))` before.
3. **Threshold** — Given burn 10/tick, P=4, lead 1; When cover 89; Then order; When cover 90; Then no order. RED: first decision is `Replenishment`.
4. **Unfunded** — Given escrow 0; When 40 ticks; Then `EscrowUnfunded`, no contract/shipment/ledger row, market food still 0. RED: `assert_eq!(reason, PlanBlockedReason::EscrowUnfunded)`.
5. **Escrow identity** — Given escrow == provider; Then `EscrowEqualsProvider`, no core call, no partial reservation. RED: planner never surfaces `Economy(SameAccount)`.
6. **Lane taxonomy** — unknown, stale and temporarily-unavailable lanes produce three distinct reasons, no fallback, no order. RED: `assert_ne!(unknown, stale)`.
7. **Tier/cap** — Given org 1 essentials blocked and an authorized blueprint; Then no expansion proposal and no more than `max_orders_per_org`. RED: `assert!(expansion.is_empty())`.
8. **Idempotency/cooldown** — Given an active lane contract; ticks 8 and 12 add none; a blocked key retries only at `+4`, then exactly once. RED: `assert_eq!(contracts_on_lane, 1)`.
9. **Payroll reserve** — funding below the site reserve is `WageReserveProtected`, transfer count unchanged, payroll still payable. RED: `assert_eq!(reason, PlanBlockedReason::WageReserveProtected)`.
10. **No refill** — no supplier and empty accounts over 40 ticks leave totals and ledger length unchanged, except declared production/consumption. RED: `assert_eq!(total_after, total_before)`.

`crates/fde-runtime/tests/organization_planner_replay.rs`
11. **Save/replay** — save at 240, load, step to 480; hash equals uninterrupted. RED: `assert_eq!(restored.state_hash(), direct.state_hash())`.
12. **Tamper/rollback** — altered planner `input_id` yields `InvalidSnapshot` with no mutation; one infeasible and one feasible order leave the feasible receipt rows only. RED: `assert_eq!(blocked.ledger_ids.len(), 0)`.

`crates/fde-core/tests/world_contract_org_scope.rs` (core owner)
13. **Same-org constraints** — one org owns customer/provider/escrow; accepted only with distinct escrow at provider origin and non-zero both amounts; escrow==provider fails, state unchanged. RED on a relaxed contract version.

`crates/fde-runtime/tests/organization_planner_characterization.rs` (`#[ignore]`)
14. **1,000 ticks** — daily_life plus chains: per-resource opening/closing, contracts/shipments, blocked-reason counts, payouts; no negative bucket; no `InsufficientResources` after bootstrap, compared with the 2026-10-29 artifact. RED: fuel/parts still 0 and 190/190 blocks.

Suggested commands once Stage 2 opens: `cargo test -p fde-runtime --test organization_planner`, `--test organization_planner_replay`, `cargo test -p fde-core --test world_contract_org_scope`, then the characterization with `--release -- --ignored --nocapture`. None were run for this docs-only packet.

## 10. Dependencies and file ownership (proposed)

| Owner | Files/interface | Needed from it |
|---|---|---|
| Planner implementer | `crates/fde-runtime/src/planner.rs`, planner tests | sections 3-9 |
| Runtime orchestrator | `src/lib.rs` phase/versions, `src/scenario.rs`, `src/budget.rs` | insertion, coordinator-reserved versions |
| Coordinator | `fde-types` shared IDs/enums; schema numbers; account IDs | approvals only, no contract edits this round |
| Scenario/fixture | versioned `daily_life` config extension (version coordinator-assigned): accounts, recipes, schedules | distinct per-lane escrow accounts (IDs appended, never renumbered); chains with finite-vs-renewable provenance |
| Host/observation | versioned lane catalogue command | capacity/risk/expiry per lane; no geometry in core |
| Travel/cargo worker | purse reserve/arrival/interruption interface | planner counts cargo only on confirmed arrival; no double count |
| Construction worker | blueprint/project/reservation/completion interface | org-funded baseline; independent paid workers need no membership; planner may only `Propose` |
| Institutions worker | recruitment/employment interface or explicit no-hire | required for "recruitment"; currently absent |
| UI worker | read-only planner diagnostics | reasons/commitments; submits no domain decisions |

Travel cargo and construction internals are not defined here; any core
contract, account-ID, `fde-types` or world-schema change goes through the
coordinator.

## 11. Coordinator decisions and known gaps

Required: (1) planner runtime-owned, world schema unchanged; (2) assign the reserved runtime schema/pipeline versions and confirm v1 replay preservation; (3) approve the lane-catalogue command and `planner:` prefix; (4) approve appended per-lane escrow accounts without renumbering 2/95/96; (5) name a recruitment/employment owner; (6) confirm `2P+lead` and the four-tick cadence are invariants, with only target periods, caps and cooldown tunable.

Known gaps: no construction API or completed-facility service binding; no
hire/membership-join command; `RouteObservation` lacks capacity/risk; no
materials resource, fuel extraction or parts recipe; 95/96 are same-owner
suppliers so escrow must be new, and market credits must come from same-site
surplus; production labor is aggregate capacity, not named workers; the travel
wallet does not relocate stock.
