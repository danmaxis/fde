# Stage 2 travel — Wave 2 runtime policy contract

Status: started 2026-11-19. Base `0ef4ff4` on `g07-integration`.

## User decisions (2026-11-19)

1. **Opt-in pipeline v2 before the freeze.** Wave 2 adds runtime pipeline version 2 next
   to an untouched v1. ADR-0006 stays proposed. A scenario without a travel policy runs
   pipeline v1 and keeps its exact saves, replays and hashes, so freezing a v1 baseline
   later stays possible. Only a scenario that declares a travel policy runs v2.
2. **Emergency threshold 10 approved** as the profile default. Emergency bypasses only the
   runtime's destination cooldown, never a core invariant or host movement authority.

## Versions (coordinator reservation)

- `PIPELINE_VERSION = 1` keeps its meaning: the v1 pipeline.
- `TRAVEL_PIPELINE_VERSION = 2` is reserved for v1 plus the travel phases below. The
  canonical `pipeline_version` is 2 exactly when the scenario's `RuntimeConfig.travel` is
  present, fixed at construction and checked at load. A run never switches pipeline.
- `TravelPolicy.version = 1`. Runtime `SCHEMA_VERSION`, `RuntimeConfig.version` and the
  World schema are unchanged: every new field is optional and omitted when absent.

## Slice 5a — travel policy as audited configuration (done `e61fbb0`)

`RuntimeConfig.travel: Option<TravelPolicy>`, omitted when `None`.

```text
TravelPolicy { version: 1, urgency_threshold: 30, recovery_target: 60,
               destination_cooldown_ticks: 4, emergency_threshold: 10,
               emergency_override: true }
```

Validation (invariant of the type, not tunable): `version == 1`,
`0 < emergency_threshold < urgency_threshold < recovery_target <= 100`,
`1 <= destination_cooldown_ticks <= 64`. An invalid policy makes the scenario
`InvalidConfig`.

`CommandPayload::SetTravelPolicy { revision, policy }` mirrors `SetNeeds`: it applies in
the command phase, requires `revision == travel_revision + 1`, a valid policy, and a v2
run. Otherwise it is an audited rejection (`InvalidInput`) with no mutation. The canonical
`travel_revision` is omitted from saves and hashes while zero. The UI is a consumer only.

## Later slices (contracts to be fixed before each starts)

- **5b — destination selection phase (done `8229564`; exact contract in the ledger).**
  v2 inserts one travel-policy phase after decisions and before prior activities. An idle,
  free, living automated actor at a known site whose lowest need is below
  `urgency_threshold` (below `emergency_threshold` ignores the cooldown) and who has no admissible local action for that need gets a
  `DestinationDecision` for the best destination among the actor's *current recorded*
  opportunities. Ranked by relief (the packet's "expected recovery"), then route duration
  (its cost proxy; route costs are in different resources and are checked by funding
  instead), then `(site, route_id)` ascending. Unreachable, unfunded, cooldown-locked, custody-blocked and
  route-blocked are distinct recorded reasons.
- **5c — arrival and return (done `8310efd`; exact contract in the ledger).** After arrival the
  runtime rebinds the actor to the explicitly declared `travel_wallets` entry for that site
  (`rebind_actor_account`), and when the trip's need reaches `recovery_target` on an idle
  tick, it decides the return leg home (`DestinationReason::Return`), rebinding the home
  wallet on arrival. The home wallet never moves.
- **5d — superseded.** Travel packet test 12 is the organization planner's cadence, so it
  moves to slice 6 below. The travel packet's "after journeys" placement is overruled by
  user decision 3.

## User decisions (2026-11-19, second round)

3. **Planner placement: after scheduled work.** In pipeline v2 the planner runs after
   arrivals, maintenance, production and local contract periods, before needs, so plans
   read this tick's settled stock (recovery packet §4).
4. **One v2, per-phase opt-in.** Pipeline v2 means "Stage 2 phases": declaring a travel
   policy or a planner config selects it, and each phase runs only when its own config is
   declared. A scenario with neither stays v1, byte-identical. A run cannot adopt a phase
   it did not declare (`SetTravelPolicy` in a planner-only run is rejected).

## User decisions (2026-11-20)

5. **Appended escrow accounts approved** (recovery packet decision 4): a planner-enabled
   (v2) `daily_life` variant may append market-owned escrow accounts at the stores (97 and
   up) without renumbering 2, 95 or 96. Plain v1 `daily_life` stays byte-identical.
6. **Computed order size via an opt-in unit price.** A lane may declare `price_per_unit`;
   the planner then sizes the order and prices it (rounded up). Lanes without it keep the
   supplier's fixed period offer.

## Slice 6a — organization planner: cadence, cover and remote replenishment (done `38cf812`)

Recovery packet §3-§5 and tests 1, 2, 3, 4, 9, 14; travel packet test 12. Runtime-owned
(`crates/fde-runtime/src/planner.rs`); core is unchanged and validates every contract input.

```text
PlannerConfig { version: 1, period_ticks: 4, reorder_periods: 2, target_periods: 2,
                lanes: Vec<SupplyLane> }
SupplyLane { id, customer, provider, escrow, resource, payment_resource,
             quantity_per_period, price_per_period, burn_per_period }
```

- **Validation (InvalidConfig):** `version == 1`; `1 <= period_ticks <= 64`;
  `1 <= reorder_periods, target_periods <= 64`; lanes sorted and unique by `id`, ids
  `[a-z0-9_-]{1,32}`; accounts exist; customer and provider at different sites; escrow
  distinct from the provider, owned by the customer's owner and at the provider's site;
  both resources exist; all three quantities positive. These are the packet's
  `EscrowEqualsProvider`/`EscrowNotAtOrigin`, refused before any core call.
- **Lane evidence is host-observed:** `CommandPayload::ObserveLane { lane_id, evidence:
  RouteEvidence }` (v2 with a planner only, a declared lane, a route from the provider's
  site to the customer's, otherwise `InvalidInput`) stores the latest observation in
  canonical `planner.lanes`. The planner never synthesizes evidence. Reasons stay
  distinct: no observation or `Unknown` → `lane_unknown`; `Unsupported` →
  `lane_unsupported`; `Blocked`/`TemporarilyUnavailable` → `lane_temporarily_unavailable`;
  `Stale` or `expires_at < tick` → `lane_stale`; capacity below the period quantity →
  `lane_capacity_exhausted`.
- **Cadence:** on each tick `t > 0` with `t % period_ticks == 0`, lanes in ascending id.
- **Cover:** `usable = customer available + Σ in-transit shipments to the customer of that
  resource` (each shipment id counted once); `reserved` is excluded. With `P =
  period_ticks`, `L` = lane duration, `B = burn_per_period`, in checked `i128`:
  reorder iff `usable·P < B·(reorder_periods·P + L)`; covered iff `usable·P ≥
  B·((reorder_periods + target_periods)·P + L)`. Equality does not reorder.
- **Decisions per lane:** with no commitment and reorder → `CreateRemote` with the
  declared terms (refused before the call as `escrow_unfunded` or
  `provider_stock_unavailable`). An active commitment dispatches its due period
  (`DispatchPeriod` with the current evidence) unless covered and has no pending shipment
  → `Suspend` (cause `planner:cover_reached`). A suspended commitment resumes on reorder.
  Suspend and resume are the provider's verbs in core, so the planner asserts the
  provider's owner under the declared lane (the standing agreement). Core keeps a period
  due at suspension as arrears, delivered by the first dispatch after resuming.
  Otherwise `skipped` (`covered`, `in_transit`, `not_due`). Funding, tiers, caps,
  rotation and cooldowns are slice 6b.
- **Events (rule `runtime.planner.v1`):** `planner_order` (Applied, world diff) or
  `planner_blocked` per acting decision, then one `planner_run` caused by them whose
  inputs list every lane's decision with `usable`, `inbound`, `burn`, both thresholds and
  the config version. Input ids `planner:{lane}:{tick}:{verb}`; host contract inputs with
  the `planner:` prefix are rejected. A planner dispatch becomes the arrival's cause.
- **Canonical:** `planner: { lanes: {id → observation}, commitments: {id → ContractId} }`,
  omitted while both are empty. Budget: one `planner` phase after `scheduled_work`
  (events `1 + lanes`) in v2 with a planner only.
- **Known 6a limits:** the order quantity is the supplier's declared offer, not the
  packet's computed target; no declared committed outflow; escrow must be pre-funded.

## Slice 6b — escrow funding from same-site surplus and blocked cooldown (done `24ec956`)

Recovery packet §4 (cooldown), §7 (stranded-food redistribution) and tests 6, 7, 11, 12.

```text
PlannerConfig { ..6a, blocked_cooldown_ticks: 4 }      // 1..=MAX_PLANNER_COOLDOWN (256)
SupplyLane    { ..6a, funding: Option<LaneFunding> }   // omitted when None
LaneFunding   { account, reserve }
```

- **Validation (InvalidConfig):** the funder exists, is not the escrow, and has the
  escrow's owner and site (a same-site, same-owner transfer; it may be the provider when
  one organization owns both, as `daily_life` 95/96 do). `Quantity` is non-negative by
  type, so `reserve >= 0` needs no check.
- **Funding:** create and resume reserve one period's price (core), so they need
  `price` against the escrow's available balance; a dispatch releases the period's
  escrow hold and reserves `price × (due periods + arrears)`, so it needs that against
  available plus the held reservation. A shortfall is moved funder → escrow by
  `World::transfer_resource` immediately before the contract call, only by the
  shortfall. Distinct blocks (InsufficientResources, no transfer, no core call):
  `escrow_unfunded` (no funder declared), `customer_funds_unavailable` (funder holds
  less than the shortfall), `wage_reserve_protected` (the funder would end below its
  declared reserve; ending exactly at it is allowed). Provider stock is checked before
  funding.
- **Atomicity:** funding and the order commit together. If core refuses the order, the
  world is restored to its state before the funding transfer and the decision reports
  no `funded`.
- **Audit:** the order's decision carries `funded` and `funding_input_id`
  (`planner:{lane}:{tick}:fund`); the `planner_order` effects include the transfer.
- **Cooldown:** any blocked decision or core refusal records `cooldowns[lane] = tick`.
  While `tick < blocked_at + blocked_cooldown_ticks` the lane is `skipped: cooldown`
  with `retry_at`; the first run at or after it clears the entry and decides normally.
  The default 4 equals the default period, so it never skips (6a behavior). The map is
  canonical, omitted while empty.
- **Moved to 6c:** tiers, caps and the rotation cursor.

## Slice 6c — tiers, order caps and organization rotation (done `eef841d`)

Recovery packet §4 steps 1-3 and tests 5 and 10 (the expansion half waits for a
construction API).

```text
PlannerConfig { ..6b, max_orders_per_run: 256, max_orders_per_org: 256 }
SupplyLane    { ..6b, tier: LaneTier }            // default replenishment
LaneTier      = essentials | obligations | replenishment   (evaluation order)
```

- **Validation (InvalidConfig):** `1 <= max_orders_per_run <= MAX_PLANNER_ORDERS (256)`,
  `1 <= max_orders_per_org <= max_orders_per_run`.
- **Agenda, frozen at the start of each run:** a lane whose commitment is running (active,
  not failed) is an `obligations` lane; otherwise it plans at its declared tier. Lanes are
  sorted by tier, then by customer owner ascending starting at the successor of the
  canonical `rotation_cursor` (owners at or before it wrap to the end), then by lane id.
  Every decision records its `category`.
- **Caps count new commitments only** (`create`, `resume`). Due deliveries and suspensions
  are obligations and never capped, so a cap cannot strand a contract mid-period. A
  capped lane is `skipped: org_cap` (checked first) or `skipped: run_cap`, with no
  funding, no core call and no cooldown. Blocked decisions do not count.
- **Cursor:** each accepted new commitment sets `rotation_cursor` to its customer owner.
  Canonical, omitted while `None`; it persists when a run ends on a cap.
- **Still later:** computed target quantity (the contract's period quantity and price are
  the supplier's fixed terms, so a computed size needs a declared price per unit),
  committed outflow, an audited planner revision command, and the `daily_life`
  declaration (needs the appended escrow-account approval).

## Slice 6d — computed order size for unit-priced lanes (user decision 6) (done `1cf19f2`)

Recovery packet §5B, last paragraph.

```text
SupplyLane { ..6c, price_per_unit: Option<Quantity> }   // omitted when None
```

- **Validation (InvalidConfig):** when set, `price_per_period` must equal
  `ceil(quantity_per_period × price_per_unit)`: the declared offer is the supplier's
  ceiling and its price. A positive period price therefore excludes a zero unit price.
- **Size, at create only:** `target = ceil(covered threshold / P)` (the `covered_at` level
  already audited); `quantity = min(target − usable, quantity_per_period, lane capacity,
  affordable)`, where `affordable = floor(budget / price_per_unit)` and `budget = escrow
  available + max(0, funder available − funder reserve)`. `price = ceil(quantity ×
  price_per_unit)` at scaled precision, never rounded down. The lane check needs room
  for any quantity (capacity > 0) rather than the whole offer. Nothing affordable blocks
  with the funding reason for one scaled unit (`escrow_unfunded`,
  `customer_funds_unavailable` or `wage_reserve_protected`). The decision records
  `quantity`, `price` and `target`.
- **Later periods use the contract's terms:** resume and dispatch check provider stock,
  lane room and funding against the contract's `quantity_per_period` and
  `wage_per_period`, for fixed and unit-priced lanes alike (they are equal for a fixed
  lane).
- **Known limit:** core checks route capacity against a dispatch's whole quantity
  (`count × quantity`, arrears included), while the planner checks one period; a lane
  narrower than an arrears dispatch is refused by core as `unfunded_period`, with the
  funding rolled back.

## Slice 6e — the planner-enabled daily-life variant (user decision 5) (done `619da3f`)

Recovery packet §1 consequences and §7 on the real fixture.

- **`LaboratoryKind::DailyLifePlanner`** (wire `daily_life_planner`, server identity
  `laboratory-daily-life-planner`): built by the daily-life builder, so reseed and resize
  rebuild it. `LaboratoryKind::is_fde15_family()` replaces the `Fde15 | DailyLife`
  matches in runtime, server and CLI so the variant shares every connected-form rule.
  Host selection flags (`--laboratory-kind`) are Wave 3.
- **Accounts:** every daily-life account keeps its id and contents; one market-owned,
  empty escrow at the generator site is appended last (97 at population 30).
- **Lane `food-generator-market`:** customer market account 2, provider the generator
  store (95 at 30), escrow 97, tier essentials, burn `population × 0.4` food per period
  (declared estimate; measured about 11 food per period at 30 people), unit price one
  credit per food, ceiling four periods of burn, funded from the store above half its
  opening credits. One lane only: two lanes into one customer would not see each other's
  undispatched commitment.
- **Opening lanes:** `PlannerConfig.opening_lanes: [OpeningLane { lane_id, input_id,
  evidence }]`, omitted when empty, seed the canonical lane journal at tick zero exactly
  like a host `ObserveLane` (the fixture's corridors are declared the same way).
  Validation: sorted and unique by lane, a declared lane, a route from the provider's site
  to the customer's, a non-empty input id outside the `planner:` namespace. Route
  capacity is four ceilings, expiry the fixture's corridor expiry.
- **Resize** regenerates the variant's planner (its lane names population-dependent ids);
  other kinds keep the copied config.

## Slice 6f — audited planner revisions (done `d3eaea4`)

Mirrors slice 5a (`SetTravelPolicy`) for the planner configuration.

- **`CommandPayload::SetPlanner { revision, config }`**, valid only when the run declared
  a planner (so pipeline v2; a run without one cannot adopt one), with `revision` exactly
  one past the canonical `planner_revision` (omitted from saves and hashes while zero) and
  a config that passes the construction validation against the current world.
- **Invariants a revision cannot change:** `opening_lanes` (tick-zero history); for every
  lane whose journal commitment is live (active or suspended, not failed), the lane stays
  declared with the same customer, provider, escrow, resource and payment resource; and
  `period_ticks` while any commitment is live. Burn, tier, caps, cooldown, funding and the
  offer terms are revisable; a live contract keeps its agreed terms.
- **Journal:** observations survive only for lanes still declared whose route still runs
  provider site to customer site; commitments and cooldowns survive only for declared
  lanes; the rotation cursor (an organization) is kept.
- **Audit:** the `command_applied` result carries `revision`, `before`, `after`; effects
  name `/runtime/config/planner/...` and every dropped `/runtime/planner/<map>/<lane>`.
  Replay reapplies the logged command, so saves and resets reproduce the revision.


## Slice 6g — unpayable due periods release their holds (2026-11-23)

Closes the stuck hold found by the 2026-11-22 funding probe. Recovery packet §C allows
"suspend/defer/cancel only with a typed cause and preserved arrears".

- **Dispatch:** before dispatching a due period the planner checks what core will reserve
  for `n = due periods + arrears`: goods `quantity × n` against the provider's available
  plus the contract's goods hold, then `price × n` against the escrow's available plus its
  hold (topped up by the funder as in 6b). If either fails, the planner suspends the
  commitment (`Suspend`, cause `planner:<reason>` with `provider_stock_unavailable`,
  `escrow_unfunded`, `customer_funds_unavailable` or `wage_reserve_protected`). Core keeps
  the due periods as arrears and releases both holds. The decision is an applied
  `planner_order` with verb `suspend` and a `cause` field; a cover suspension has no
  `cause` field, as before. No cooldown is recorded.
- **Resume:** a suspended commitment resumes on reorder only when `1 + arrears` periods can
  be stocked and paid (same reasons, `planner_blocked`, cooldown as in 6b). Core still
  reserves one period, and the transfer is still that one period's shortfall.
- **Unchanged:** a dispatch blocked by its lane evidence keeps its holds (the goods are
  committed and wait for the lane); arithmetic and core refusals block as before.
- **Known limits:** arrears are never written off, so a lane whose arrears outgrow its
  funding stays suspended until a host cancels the contract or funds arrive; the planner
  does not cancel and re-order a smaller quantity.
