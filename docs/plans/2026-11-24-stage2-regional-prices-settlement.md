# Stage 2 — regional prices, cross-site settlement and configuration editing

Follows `docs/plans/2026-11-19-stage2-travel-wave2.md`. Motivation: the 1,000-tick
`daily_life_planner` runs (ledger, 2026-11-20 to 2026-11-24) starve at the market because
wages paid exceed food bought, money accumulates in personal wallets, and the market's
revenue at site 2 cannot reach the supplier escrow at site 1.

Design sources: doc 05 §6 ("preços iniciais podem ser fixos por região com ajuste
determinístico por escassez relativa"), §7 (no instant inter-region availability), §10
("preços regionais e escassez" as metrics), acceptance item E06 (deterministic scarcity
pricing, PARTIAL). Out of scope by doc 05 §12 and the financing addendum: money issuance,
bank credit, multiple currencies. Credits are never created by a price change.

## User decisions (2026-11-24)

7. **Regional price rule: stepped scarcity bands.** Each declared market's price is
   recomputed on a cadence from that market's cover and moves between a few declared
   multipliers. All thresholds and multipliers are versioned, audited configuration.
8. **Cross-site settlement: credits ride the corridor.** Organization money crosses sites
   only as a real shipment of credits over an observed route (travel time, conservation,
   loss and blocking as for any cargo). No instant transfer, no change to the
   escrow-at-origin rule of remote contracts.
9. **Wages follow prices.** A market's wage uses the same multiplier as its price.
   Coordinator note: the wage and the price of one site then move together, so this does
   not by itself return wallet money to the market; the characterization must report it.
10. **Configuration editing: a full form** for travel policy and planner revisions (and the
    price configuration once it exists), backed by server-side bounds metadata.
11. **Arrears write-off / cancel-and-reorder: decided after funding** is characterized.

## Versions

Pipeline v2 stays "Stage 2 phases, per-phase opt-in" (decision 4): declaring a price
configuration selects v2 and runs the price phase only. A scenario without one keeps its
exact bytes. `PriceConfig.version = 1`. Core `World` schema is unchanged: repricing reuses
`rules_revision` and `RulesSnapshot`.

## Slice 8a — core: audited action repricing

`World::reprice_action(action_id, costs: &[Quantity], payouts: &[Quantity]) ->
Result<bool, WorldError>` in `crates/fde-core/src/world/actions.rs`, modelled on
`rebind_actor_account`.

- It replaces only the `amount` of each `ActionCost` and `PaymentFlow` of one existing
  template, positionally. Resources, payers, relief, duration and every other field are
  untouched. Bindings are untouched (a provision keeps its quantity).
- Refused without change: unknown action (`InvalidBinding`); a slice whose length differs
  from the template's costs or payouts, a zero amount, or an amount the resource's
  precision or transfer rule refuses (`InvalidBinding`, by the existing binding
  validation).
- Open after receipts exist and while actions are pending: a pending action and every
  receipt keep validating against the snapshot of the revision they were agreed under, so
  an action started at the old price settles at the old price.
- A change bumps `rules_revision` and captures one `RulesSnapshot` (the audit entry) and
  returns `true`. Equal amounts are a no-op returning `false` with no revision.
- Core decides nothing about *why* a price moves; the runtime owns that policy.

Tests (`crates/fde-core/tests/action_repricing.rs`): a purchase after a reprice pays the
new price and the seller receives it; an action pending across a reprice settles at its
agreed price and the world still validates; invalid requests change nothing; an equal
reprice adds no revision; save/load round-trips and totals are conserved.

## Slice 8b — runtime: price configuration and the price phase

Runtime-owned (`crates/fde-runtime/src/prices.rs`); core validates each repricing.

```text
PriceConfig { version: 1, period_ticks, markets: Vec<Market> }
Market { id, stock: AccountId, resource: ResourceId, burn_per_period: Quantity,
         buy_action: u64, base_price: Quantity,
         work_action: Option<u64>, base_wage: Option<Quantity>,
         bands: Vec<Band> }
Band { below_periods: u32, multiplier_percent: u32 }
```

- **Validation (InvalidConfig):** `version == 1`; `1 <= period_ticks <= 64`; 1 to 64
  markets, sorted and unique by `id` (`[a-z0-9_-]{1,32}`); the stock account exists and has
  a location; the resource exists; `burn_per_period > 0`; the buy action's template has
  exactly one cost and its amount equals `base_price > 0` when the run is built; `work_action` and
  `base_wage` are both present or both absent, and the work action's template has exactly
  one payout equal to `base_wage > 0`; no action id is named twice across the config; 1 to 8
  bands with `below_periods` in `1..=64` strictly rising and `multiplier_percent` in
  `101..=1000` strictly falling (less cover, higher price). At or above the last band the
  multiplier is 100.
- **Pipeline:** declaring `prices` selects pipeline v2 (decision 4) and runs only the
  price phase, after the planner and before the actors' decisions and needs, on each tick
  `t > 0` with `t % period_ticks == 0`, markets in ascending id.
- **Rule (`runtime.prices.v1`):** `available` is the stock account's available balance of
  the resource (reserved and in-transit stock is not on the shelf). The band is the first
  whose `available < burn_per_period × below_periods` in checked `i128`; none → 100 %.
  The price is `ceil(base × multiplier / 100)` to the scaled unit, for the buy action's
  cost and, with decision 9, the work action's payout. When the multiplier differs from
  the journal's, the runtime calls `World::reprice_action` and records the new multiplier.
- **Canonical:** `prices: { market id → multiplier_percent }`, an entry only while the
  multiplier is not 100, omitted while empty, so runs without a price change keep their
  bytes.
- **Events:** one `price_changed` (Applied) per change with market, available, burn, band,
  multiplier, price and wage before and after; `price_blocked` when the arithmetic
  overflows or core refuses (the market keeps its price). No event when nothing changes.
- **Budget:** one `prices` phase after `planner` with at most one event per market.
- **Not in 8b:** an audited `SetPrices` revision (slice 8d, with the editing form), the
  server snapshot field, and any laboratory kind that declares prices (slice 8c).

## Slice 8c — regional laboratory kind and characterization

`LaboratoryKind::DailyLifeRegional` (wire `daily_life_regional`): the planner variant
plus a price configuration. `daily_life` and `daily_life_planner` keep their exact bytes.

- **Per-site templates.** A template is global to its action id, so the regional kind
  appends buy/work templates for the two other sites: generator buy 9 and work 10, court
  buy 11 and work 12 (same terms as actions 2 and 3). A person is bound to the pair of
  their home site; the market site keeps 2 and 3.
- **Markets** (ids `court`, `generator`, `market`): the site's store account, food,
  `burn_per_period = residents × 0.4 food` (the planner's declared estimate), base price
  and base wage 1 credit, bands `below 4 periods → 300 %`, `below 16 → 200 %`,
  `below 48 → 150 %`, `period_ticks = 4`. A site without residents declares no market.
- **Hosts:** `--laboratory-kind daily_life_regional` on the CLI and the server, and the
  reset route's `"kind"`.
- **Characterization:** the ignored 1,000-tick test gains the regional kind and counts
  `price_changed` events per market and the closing multipliers.

## Slice 8d — audited price revisions

Mirrors `SetPlanner` (Wave 2 slice 6f).

- **`CommandPayload::SetPrices { revision, config }`**, valid only when the run declared
  prices, with `revision` exactly one past the canonical `prices_revision` (omitted from
  saves and hashes while zero) and a config that passes the structural validation.
- **Invariants a revision cannot change:** the set of markets and, per market, `id`,
  `stock`, `resource`, `buy_action`, `work_action` (so a wage that follows keeps
  following). Revisable: `period_ticks`, `burn_per_period`, `base_price`, `base_wage` and
  the bands.
- **Effect:** applied at once. Each market keeps its journal multiplier when the revised
  market still declares it, otherwise it returns to 100 %; its buy (and work) action is
  repriced to the revised base at that multiplier. The next price phase then decides
  normally.
- **Audit:** the `command_applied` result carries `revision`, `before`, `after`; effects
  name `/runtime/config/prices/...` and `/runtime/prices/<market>`. Replay reapplies the
  logged command.
- **Server:** the command route admits `set_prices`; `scenario.configuration.prices` =
  `{revision, config, multipliers}` (`config: null` = not declared).

## Slice 8e — regional supply: a court lane and payroll reserves (2026-11-25)

Evidence (ledger, slice 8c and the fixed-wage probe): the market starves while food
stays at both site stores; every planner block is `wage_reserve_protected` and the court
store has no lane. The user accepted measuring this before slice 9. Scenario
configuration of the `daily_life_regional` kind only; no rule changes, and the
`daily_life_planner` kind keeps its bytes as the comparison baseline.

- **Accounts:** the regional kind appends a second market-owned escrow at the court site
  after the generator escrow (ids 97 and 98 with the standard cast).
- **Lanes:** `food-court-market` (provider court store, escrow 98, funder court store)
  beside `food-generator-market`; same resource, unit price, burn and four-period offer
  ceiling; its opening evidence is the declared court→market corridor.
- **Reserve:** each lane's funder keeps 16 periods of its site's payroll, declared at
  0.5 credit per resident and period (8 credits per resident), instead of half its
  opening credits.
- **Acceptance:** the 1,000-tick regional characterization is rerun and recorded; no
  outcome is promised.

## User decisions of 2026-11-25

12. **Slice 9 is built as originally decided** (credits ride the corridor), although the
    characterization shows little money at the market to carry.
13. **Arrears stay as they are** (kept at suspension, never written off). Review once the
    economy slices are complete and characterized.
14. **Prices: twice as many bands, with hysteresis.**
15. **Food production** in the regional scenario, and **tick cost** is to be reduced.

## Slice 8f — finer bands, hysteresis and food production

- **Hysteresis (rule `runtime.prices.v1`, opt-in):** `Market.hysteresis_periods` (0..=64,
  omitted while zero, so existing configurations keep their bytes). The band in force
  holds until the shelf is at least that many periods above its `below_periods`; rising
  is never delayed. Validation: every band's `below_periods + hysteresis_periods` is
  strictly below the next band's `below_periods`. `price_changed` inputs carry
  `hysteresis_periods` when non-zero. Revisable through `set_prices` and listed in the
  metadata.
- **Regional kind bands:** below 2/4/8/16/32/48 periods at 300/250/200/175/150/125 %, one
  period of hysteresis.
- **Food production (regional kind only):** recipe `lab_farm` (food, no inputs, FDE
  authority) and schedule `farm` at the court store, owned by the market organization:
  0.3 food per person every four ticks from tick 4 (9 food per run at population 30;
  measured purchases were 0.27). Access and maintenance are declared granted. It is an
  abstract native producer: its output exists only through receipted production runs.

## Slice 9 — planner remittance (decisions 8 and 12)

Runtime-owned, in the planner phase (`runtime.planner.v1`). Core is unchanged: credits
travel as an ordinary `World::apply_logistics` shipment.

- **Config:** `SupplyLane.remittance: Option<LaneRemittance { source, keep, lane_id }>`
  (omitted while absent, so existing configurations keep their bytes). `source` is an
  account of the funder's owner at the customer's site; `keep` is the balance of the
  payment resource it never goes below; `lane_id` names the return route (a valid id,
  distinct from every lane id and every other return id). Requires `funding`; `source`
  differs from the funder and the escrow.
- **Return-route evidence:** observed by the host like a supply lane, under the return
  `lane_id`: `ObserveLane` and `opening_lanes` accept it, and its route must run from the
  source's site to the funder's. The planner never synthesizes it.
- **Rule, each planner period, before the lane decisions, in lane id order:** a lane
  remits when (a) no remittance of it is in transit, (b) the funder's available payment
  resource is below `reserve + price_per_period`, (c) the source holds more than `keep`,
  and (d) the return evidence is open, unexpired and has capacity for the amount. The
  amount is `min(source − keep, reserve + price_per_period − funder)`. It is dispatched
  from the source to the funder with input id `planner:<lane>:<tick>:remit`, without a
  tariff, and travels for the route's duration. Evidence that cannot carry it is the
  blocked decision `remit_lane_*` (same reasons as a supply lane), without a cooldown.
- **Arrival:** every tick the planner phase delivers each journal remittance whose
  shipment is due (`planner:<lane>:<tick>:remit-arrive`). Money in transit is in no
  account's available balance, so the funder stays short until it lands.
- **Journal:** `remittances: lane id → shipment id` (omitted while empty), cleared on
  arrival. A revision keeps a lane's remittance declaration while its shipment travels.
- **Audit:** `planner_remittance` (inputs: lane, source, funder, amount, keep, funder
  balance, level, shipment, input id) and `planner_remittance_arrived`; the dispatch
  event is a cause of the period's `planner_run`.
- **Metadata:** `/lanes/<i>/remittance/keep` is a revisable quantity.
- **Regional kind:** both lanes remit from market account 2, keeping 16 periods of the
  market site's payroll, over the declared market→court and market→generator corridors.
- Arrears handling stays as it is (decision 13).

## Slice 11 — tick cost (decision 15)

Measured on the regional scenario at tick 240 (release): a full `World::validate` takes
about 40 ms and runs about five times per tick (every core transaction validates its
candidate, plus the step's own closing validation); the whole-world JSON view takes 42
ms and is built once per tick; an uncached state hash takes 230 ms.

- **11a (done first):** `Economy::owner_at_ledger` scanned the whole ledger for every
  call and validation calls it for every receipted ledger row, so each validation was
  quadratic in history. It now searches the id-ordered ledger and falls back to the scan
  only for a miss on an out-of-order ledger, so every answer is unchanged. Regression:
  core cost counter `ledger_rows_scanned` stays zero during validation.
- **11b (user: "Do it", 2026-11-25):** the production replay re-derived each receipt's
  input stock with `ledger_available_at`, a whole-ledger pass per production receipt.
  `AvailableSweep` reads the ledger once for all receipts (their boundaries only move
  forward); a ledger out of id order or a boundary that moves back is answered by the
  per-question derivation, so every answer and error is unchanged. Regression: core cost
  counter `availability_rows_scanned` during validation is at most the ledger length.
- **Live-run measurement** (release, regional kind with the farm, ticks 241–256, 23,297
  retained events; temporary timers, not committed). After 11a a tick took 498 ms:

  | Part of a tick | ms | Grows with |
  |---|---|---|
  | `World::validate`, 5.6 per tick at 25 ms (production replay 13, economy 4.4, actions 3, assets 2.6) | 137 | receipts, ledger |
  | State hash (every retained event and the world) | 66 | events, world |
  | Clone of the canonical state at tick start | 42 | events, world |
  | Whole-world JSON view and its diff | 36 | world |
  | Publishing the tick (event JSON, result, drops) | up to 94 | events |
  | World clones inside core transactions (3.9 per tick) | 16 | world |

  After 11b: validation 15 ms, tick 457 ms; the 240-tick save is byte-identical.
  Correction of the earlier estimate: validation was about a quarter of a live tick, not
  half (the "five validations at 40 ms" figure came from a freshly loaded save).
- **Finding:** both large validation costs were accidental quadratic scans and were
  removed exactly, with no change to what a validation proves. A validated-prefix
  watermark (the originally proposed "incremental validation") would now save at most
  about 70 ms of 457 and would stop re-proving earlier rows between loads, so it is not
  built. What remains grows because the live state carries the whole history: hash,
  clone, view and publication are each proportional to retained events and receipts.
- **Next step, needs a decision — history checkpoints:** at a declared cadence, fold the
  validated history older than a retention window into a checkpoint: a digest chained
  into the state hash plus the summary state each replay needs to continue (balances,
  allocator positions, per-actor last settlement). The live World then carries only the
  tail, so every per-tick cost is bounded by the window instead of the run length. It is
  a save-schema and hash-version change: receipts and events older than the window are
  served from an archive, not from the live state. Open: what must stay queryable live,
  whether the archive travels with the save, and the window size.

## Economy direction — user answers of 2026-11-25

Asked as eight interactive questions; answers are binding direction, not yet contracts.

16. **Money supply:** an issuer is standard — every world has a monetary authority.
17. **Return flows from people to organizations:** all four — more things to buy, taxes
    and fees, savings and deposits, spending that rises with wealth.
18. **Wages:** employer policy within scenario bounds (base, floor, ceiling), adjusted by
    rule from the employer's own funds and staffing need, audited.
19. **Insolvency (user's words):** "a more set of rules that will depend on government
    type, authority and some leader personality influence: democracies have more flexible
    manners and autocracies can do more resolute measures. We can have some production
    shrinkage, some work could go unpaid but could resort to legal measures and interest,
    employer could shrink and fire people, also go bankrupt and end. Also an authocratic
    leader could have means to prevent and fix some insolvencies through inconventional
    means (government institutions and heavy related ones arent profit first in some
    governments)."
20. **Issuer rule:** a mix of all four — declared rule per regime, leader discretion,
    resource backing, bank credit.
21. **Debt:** a general obligations ledger first (who owes whom, how much, due when,
    interest rule, status); unpaid wages, loans, taxes due and contract arrears are all
    obligations, enforced through the existing justice system.
22. **Regime rules:** policy tables in configuration. Core offers a fixed menu of
    receipted measures; a versioned table per regime says which are allowed, in what
    order and within what limits; leader traits weight the choice deterministically.
23. **Success test:** regimes feel different, and shocks propagate and recover.

Coordinator reading (to be confirmed with the user before any contract is written):

- Answers 19, 20 and 22 are one pattern: a closed menu of audited primitives in core,
  selected by versioned regime tables in the host/runtime, with leader traits as
  fixed-point weights and a declared tie-break. That keeps authority and precedence out
  of core, as `AGENTS.md` requires.
- "Issuer is standard" is kept compatible with the conservation invariant by making it
  "credits change in total only through a receipted issue or retirement by a declared
  issuer". Core does not require an issuer; the standard scenarios declare one. The
  "mix" is a list of bounded channels on that issuer, of which bank credit depends on
  the obligations ledger and therefore comes last.
- Answer 19 settles the deferred arrears review in principle: arrears become
  obligations with interest and legal recovery.
- Shrinking and firing need employment to exist as state (positions held by people),
  which today is only an action template; that is a new contract.
- The chosen success tests cannot be observed while money pools in wallets (measured:
  wallets 2,297 credits, market account 3). Circulation is therefore a gate on the way,
  even though it was not chosen as a goal. Comparing regimes needs many runs, so run
  cost matters for the same reason.

## Slice 10 — configuration metadata and the editing form (decision 10)

- **10a (runtime and server):** `fde_runtime::describe_configuration(&Runtime) ->
  ConfigurationMetadata`, exposed as `scenario.configuration.metadata`.

  ```text
  ConfigurationMetadata { schema_version: 1, sections: Vec<Section> }
  Section { id: "travel" | "planner" | "prices", command, body, revision, declared,
            parameters: Vec<Parameter>, rules: Vec<String> }
  Parameter { pointer, group, type: "integer" | "quantity" | "boolean" | "choice",
              unit, min?, max?, choices?, value, default? }
  ```

  `command` and `body` name the host command and its configuration member
  (`set_travel_policy`/`policy`, `set_planner`/`config`, `set_prices`/`config`). `pointer`
  is a JSON pointer into that section's configuration as the snapshot shows it. Only
  revisable scalars are listed: identities (lane and market accounts, resources, actions,
  ids, opening lanes, versions) are not. `min`/`max` are inclusive and absolute: a value
  outside them is always rejected; `rules` state the relations between fields in words
  (threshold order, order caps, unit-price consistency, band order), which the runtime
  still decides. A quantity is a scaled integer (1/1000) with no upper bound listed.
  `default` is the value at the same pointer in the run's opening scenario. An undeclared
  section has `declared: false` and no parameters. Tests pin every bound to the runtime's
  own validation by submitting revisions one step outside it.
- **10b (UI, worker):** typed `scenario.configuration`, `set_travel_policy`/`set_planner`
  host payloads, a draft-and-diff form that queues revision N+1 and reports
  applied/rejected from audit events. The browser hard-codes no range.
