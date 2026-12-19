> Read-only inventory for node I0 of [the simul-tick plan](../plans/2026-12-19-simul-tick.md), by a Claude Sonnet 5.5 reader on 2026-12-19, at commit `e864fed`. Line numbers are of that commit. The reader says what it did not read; nothing here was re-verified line by line by the coordinator.

**Read-only inventory I0: planner, prices, travel and the frame.** Nothing was edited, built or run.

**Not read.** I did not read:
- `regime.rs` (only `admission_order` at 2820 and `note_hired` at 2837) or the allegiance modules (only the `favours::lanes` body).
- Core internals: `apply_contract` (CreateRemote, DispatchPeriod, Resume), `start_travel_inner`, `progress_actions`, `progress_travel` and `admit_bound_actions`.
- `justice::run_due`, `institutions::run_due`, `apply_command`, `seal` and `fold`.
- Any tests.

"Inferred" marks anything I did not see in code. Paths are under `crates/fde-runtime/src/` unless stated. The rule-by-rule entries run from the frame to the planner, then prices, travel and operations.

## 1. The tick's phases in order (`lib.rs`, `Runtime::step`, from 1595)

1. **Setup (1597–1637).** Clone the canonical state into a candidate, using a spare buffer (1600). Reuse the cached world view as the delta base (1621). Advance the clock with `set_tick` (1637).
2. **Commands (1639–1654).** Status commands first, then the rest, in queue order. This writes any part of the World through `apply_command` (2801, not read) and emits `command_applied` events.
3. **Scheduled work (1656–1694).**
   - 1657–1668 builds three worklists from the post-command state: due production, due local contract periods (`contracts.rs:576`), and due shipment arrivals (`contracts.rs:597`).
   - 1677 runs arrivals, then 1679 maintenance, 1681 production and 1685 local contract settlement, each on live state.
4. **Planner (1696–1702).** Gated on pipeline version and config.
5. **Prices (1703–1709).**
6. **Regime (1710–1717).** `regime::run` and `allegiance::tell`. Another family's.
7. **Frozen worklist (1719–1734).** `busy` is computed here, before any actor acts.
8. **Needs (1736–1807).** `advance_needs_batch` for all living people (1766).
9. **Decisions and admissions (1809–1928).**
   - The bound go first (1831).
   - Then `admission_order` (1833) and `favours::admit` (1834).
   - Then `note_hired` (1846).
   - Then a per-actor event loop in `actors` order (1852).
10. **Travel policy (1930–1937).** `travel::run_policy` for the `idle` actors.
11. **Prior activities (1939–2002).** `progress_actions` over the `busy` set.
12. **Prior journeys (2003–2069).** `progress_travel`, then `travel::after_arrival` (2062).
13. **Operations (2074).**
14. **Justice, then institutions (2080–2081).**
15. **Validate, hash, publish (2083–2146).** `world.validate`, delta, `seal` (2103), `fold` (2106), hash. The candidate then swaps in (2145).

Every phase reads the live `candidate`. The tick already writes N+1 on a copy and swaps once at 2145. The runtime never shows a half-written tick. Inside the tick, nothing is frozen except the lists named below.

## 2. Rules

### Scheduled work (frame)
- **Arrivals** (`lib.rs:2497`, loop at 1676). *Who:* shipments, ascending ID. *Reads:* the shipment, route loss (`route_loss` 2481), and `shipment_causes`. *Writes:* stock lands, and the shipment closes. *Contention:* none. *Chain:* landed goods feed maintenance, production, the planner's cover, and the price shelf. *Atomic:* one core `Arrive`. *Next tick:* the planner and prices would see goods one tick later, which breaks no invariant.
- **Maintenance** (`maintenance.rs:145`, `160`). *Who:* due schedules in config order, skipping razed places. *Reads:* the account's available stock. *Writes:* consumes stock and records a `maintenance_jobs` entry. *Contention:* it shares the account with production, which runs after it.
- **Production** (`lib.rs:2266`). *Who:* due schedules in `config.production` order (sortedness not checked). *Reads:* `maintenance::availability` (`maintenance.rs:100`), which reads this tick's job. *Chain:* maintenance job, then production availability, then production. If production read only N, the job result would lag by one tick.
- **Local contract settlement** (`lib.rs:2376`). *Who:* contracts by ID. *Contention:* payers with a shared budget are served first by ID (inferred from `contracts.rs:576`, which lists in map order).

### Planner (`planner.rs:930`, `run`)
- **Gate.** `due = tick != 0 && tick % period == 0` (941). Lines 943–944 run on every tick and the rest only on due ticks. A razed lane is dropped first (937).
- **`land_remittances`** (1159, called at 943). *Who:* journal remittances in lane-ID order. *Reads:* the shipment's arrival time. *Writes:* an `Arrive` credits the funder, and the journal entry is removed. *Chain:* it credits the funder before this tick's `remit` and the `funding` check read it.
- **`land_goods`** (1481, called at 944). *Who:* lanes by ID, then shipments from `goods_under_way` (1460). *Writes:* lands or loses owed goods. *Reads:* `route_loss` (see §3). *Chain:* goods land, and `make_good` covers owed amounts from them in the same run.
- **`remit`** (1221). *Who:* lanes in ID order. *Reads:* the funder's balance and the source's balance above `keep` (1253–1262), lane evidence, and `c.planner.remittances`. *Writes:* a Dispatch shipment, plus a journal entry and `shipment_causes`. *Contention:* two lanes sharing a source account draw on it in lane-ID order (inferred from the sorted `config.lanes`). *Chain:* it sees `land_remittances` first.
- **`settle`** (1354). *Who:* lanes by ID, then obligations oldest first (the order of `obligations()`, inferred). *Reads:* debtor `available`, `obligation_owed`. *Writes:* `Pay` moves money, and obligation status changes. *Contention:* a debtor shared by lanes or debts pays the earlier ones first (1380–1392).
- **`make_good`** (1559). *Who:* lanes by ID, then owed supply obligations. *Reads:* the landing balance, goods in transit, and provider stock. *Writes:* `Deliver` from landing, and a Dispatch for the shortfall. *Chain:* it reads what `land_goods` just landed (1481, same tick). *Atomic:* each `Deliver` is one core call.
- **Main loop** (957–1128). *Who:* lanes in the order from `agenda` (1761), frozen at the start of the run: tier, then owners rotating from `rotation_cursor`, then favoured lanes, then lane ID (1783–1792).
  - *Reads:* live state per lane, so lane B sees lane A's writes. That means `cover` (970), which counts in-transit shipments to the customer (577), and `decide` (994, from 700), which reads provider stock, escrow and funder balances, and live contract holds. Both read what the earlier loop steps wrote.
  - *Writes:* `transfer_resource` for funding (1051), then `apply_contract` for create, resume, suspend or dispatch (1073). It also writes `commitments`, `cooldowns`, `rotation_cursor` (1080) and events.
  - *Contention:* these resources are shared, and first in agenda order wins.
    - Provider stock is shared by lanes with the same provider account and resource, because create and resume reserve one period (713), and dispatch reserves every due period plus arrears (comment at ~855). `decide` checks `available`, which excludes holds (inferred).
    - The funder balance and its `reserve` are shared by lanes with the same funding account (funding, 625; `sized_order`, 666).
    - Order caps are `run_orders` (1037) and `org_orders` (1031), with `max_orders_per_run` and `max_orders_per_org`. They count new commitments only (create and resume). First in agenda order gets them.
    - `favours`: a favoured lane that is already supplying causes a rival's new order to be skipped as `passed_over` (1019–1026).
  - *Chain:*
    - A dispatch by lane A creates an in-transit shipment, and lane B with the same customer and resource counts it in `inbound` (inferred from 586–592).
    - An escrow top-up by one lane lowers the funder's `spare` for the next.
    - If B saw only N, it would double-order against the same stock, funder or cap.
  - *Atomic:* funding plus order (1048–1050 snapshot, 1109 rollback). `c.planner.commitments.retain` (about 1135) runs after the loop.
  - *Next tick:* the audit event and `commitments` bookkeeping could wait. The reservations could not, because arbitration needs them within the tick.

### Prices (`prices.rs:272`, `run`)
- *Who:* markets by ID (282). It runs only when `tick % period == 0` and `tick != 0` (278), and skips razed markets (284).
- *Reads:* `available` of `market.stock` after arrivals, production and the planner (288–296). It also reads `c.prices` and the live templates (`single_cost` at 106, `single_payout` at 119).
- *Writes:* `reprice_action` on the buy template and the work-action template (366–371), the `c.prices` journal, and an event.
- *Contention:* none. Each market has its own buy and work actions, and uniqueness is validated at 188–190.
- *Chain:* goods land, the shelf is read, the price changes, and the same tick's decisions use the new price (1831 after 1707). If prices saw only N, the shelf and the price would lag by one tick. Decisions would then read the price set from the previous N.
- *Atomic:* price and wage together (364, rollback at 399).
- *Next tick:* the price change could wait for N+1 without breaking an invariant. Decisions would then run on the previous tick's price.

### Travel
- **`run_policy`** (`travel.rs:304`, called at `lib.rs:1934`). *Who:* `idle` actors in `config.actors` order. The doc says ascending; I did not check how `actors` is sorted. `idle` holds only actors who were admitted but had no action transition (`lib.rs:1888–1891`, inference from the code).
  - *Reads:* position, `lowest_need` read after `advance_needs_batch`, `travel_episodes`, `travel_decided_at` (350), the wallet's location, opportunity knowledge and route observations (232–293). Knowledge and routes come from host commands applied at step 2.
  - *Writes:* `apply_destination_decision` (via `attempt`, 547), which starts travel and takes the purse. It also writes `travel_causes`, `travel_decided_at` (399) and `travel_episodes` (407).
  - *Contention:* I read nothing that consumes route capacity or a seat. What `start_travel_inner` does with capacity or fares was not read. The purse is each actor's bound wallet, so a shared wallet is first by ID (inferred).
  - *Chain:* needs decay happens at 1766, then travel reads it. If travel read only N, it would use needs one decay step higher. Departure is not progressed in the same tick: `progress_travel` filters `started_at < next` (2013).
  - *Atomic:* each attempt is one core transaction. The first accepted candidate wins (`attempt` 547–601).
  - *Next tick:* departures could wait. Urgent need is the reason it runs now.
- **`after_arrival`** (`travel.rs:485`, called at `lib.rs:2062`). *Who:* arriving actors, sorted by `(actor, journey)` (2020). *Writes:* rebinds the actor's wallet and closes the episode. *Chain:* it runs after this tick's decisions, so decisions already see the wallet as of N. That is the pattern the simultaneous mode wants.

### Operations (`operations.rs:178`)
- Pending items by input ID, ascending. Each is applied on a cloned world and swapped in (fire, 195). It reads the state after everything above. Two items on the same stock go by input-ID order.

## 3. Summary lists

**1. Places where ID or a fixed order decides who gets something**
- `lib.rs:1676` arrivals, ascending shipment ID.
- `lib.rs:1681` production, `config.production` order.
- `maintenance.rs:145` maintenance, schedule order.
- `contracts.rs:576` local contract settlement, ascending contract ID.
- `planner.rs:1783–1792` agenda: tier, owner rotation, favoured, lane ID.
- `planner.rs:1031` and `1037` order caps, first in agenda order.
- `planner.rs:1233`, `1360` and `1570` `remit`, `settle` and `make_good`, lane-ID order.
- `prices.rs:282` markets, ascending ID.
- `lib.rs:1831` and `1833` bound first, then the regime order; ascending ID inside each part (comment 1815–1817).
- `lib.rs:1852` decision events, in `actors` order.
- `travel.rs:315` idle actors in order.
- `travel.rs:600` first accepted candidate.
- `lib.rs:2020` journeys, sorted by `(actor, journey)`.
- `operations.rs:182` pending items, ascending input ID.

**2. Same-tick chains into other families**
- Regime (not mine): the planner's `favours::lanes` (955) and `tell` (1129) feed from and into allegiance. Regime runs at 1714, after prices.
- Planner writes obligations that employers, lenders and collection read. `settle` and `make_good` write obligation payments (1354, 1559).
- Prices change the action templates that admissions score (1831).
- `regime::admission_order` and `note_hired` use `regime_queue`, which `note_hired` rewrites at 1846.
- `after_arrival` rebinds the wallet that next tick's admission reads.
- Court and prison: `LegalStatus::Detained` filters `eligible` at 1815–1818 and `busy` at 1722–1733. `justice::run_due` writes it only at 2080, after decisions. That order already behaves like N for next tick.

**3. Order dependence other than ID**
- **Cursors:** `planner.rs:1080` `rotation_cursor`, read at 1765. `lib.rs:2837` `regime_queue`. Planner `cooldowns` (988, 1014, 1114). `travel_decided_at` (399). `maintenance_jobs`, read by `maintenance::availability` (`maintenance.rs:100`).
- **Counters:** `run_orders` and `org_orders` (planner.rs, 1078–1079).
- **New IDs:** the core allocators in `fde-core/src/economy.rs:761–767` hand out reservation, shipment, ledger, contract and shipment-event numbers in call order. They are not ascending by lane.
  - `route_loss` draws from `loss_draw(seed, shipment ID)` (`lib.rs:230`, `2481`), so loss depends on creation order.
  - Contract IDs set later settlement order (`contracts.rs:576`).
- **Event IDs:** `emit` (`lib.rs:2769`) gives dense IDs from the event count, and rejects a cause with an ID at or above the new one (2781). A cause must therefore be emitted first.
- **Cause maps:** `travel_causes`, `shipment_causes` and `action_causes` hold event IDs, so their values depend on emit order. `command_causes` (1779) is read once from the event tail, which the needs loop does not change.
- **Caches:** `spare_canonical` (1600), `world_view` (1621) and `event_json` (1606) are performance only, as I read them.
- **Idempotency:** `apply_contract` matches by `input_id` (`contracts.rs:~615`). Planner IDs use lane, tick and verb (1052), so they are order-free.
