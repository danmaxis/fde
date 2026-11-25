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

## Slice 9 — planner remittance (decision 8)

Contract to be fixed before the slice starts. Outline: a lane may declare a remittance
source (a customer-owned account at the customer's site, a balance to keep there) and the
host observes the return route; when the funder is short the planner dispatches credits
from the source to the funder by `World::apply_logistics`, counted once, audited as
`planner_order` verb `remit`. Arrears handling (decision 11) is revisited after its
characterization.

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
