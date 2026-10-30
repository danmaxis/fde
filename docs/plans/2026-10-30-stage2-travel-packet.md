# Stage 2 design packet — recorded knowledge, outward/return travel, conserved purse

Status: **design only, implementation blocked.** Base `84da46a`. Stage 2 coding stays gated
after the pending v1 byte-for-byte freeze and G17. No production code, contract, manifest,
`IMPLEMENTATION.md` or `AGENTS.md` change. CURRENT = exists today; PROPOSED = needs approval.

## 1. CURRENT — verified surface (`84da46a`)

Decisive semantics, with the exact symbols a future implementation must call:

- **Travel admission** — `start_travel(actor, route_id)` `movement.rs:524`,
  `start_travel_at(actor, route_id, account)` `:535`; `start_travel_inner` `:544` refuses
  non-alive, `Detained`, active/suspended activity, pending action, active journey, native
  request, operating or claimed staff (`Busy`). Origin must be `KnownAt`; route must be `Open`,
  `route.from == origin`, `tick <= expires_at`; costs are `consume`d and fees `transfer`red from
  the selected account.
- **Native boundary** — `MovementAuthority::{FdeLogical, NativeObserved}` `:24`. A native actor
  gets `PendingNativeConfirmation` + `native_requests` **before** any account, cost or journey
  work (`:581-588`), so no purse exists for them today.
- **Journey** — `TravelJourney` `:108`, `JourneyStatus::{InTransit, Paused, Arrived,
  Interrupted}` `:100`; `progress_travel` `:691` pauses without losing `remaining` when the route
  is unusable, resumes only after a tick advance, and on completion sets `Arrived` +
  `KnownAt(to)`.
- **Route input** — `apply_route_observation` `:308`, `RouteObservation` `:54`: identical resend
  → `Ok(false)`, same `input_id` different payload → `ConflictingInput`, `observed_at == tick`,
  `duration > 0`, `from != to`, unique `path` ≥ 2, positive costs/fees; a refresh can pause
  active journeys (`:428`).
- **Interruption** — `apply_relocation` `:448` interrupts the journey, sets `Unknown`, clears the
  native request and interrupts dependent services; `apply_status` (`legal.rs:504`) on
  death/detention releases pending reservations (`actions.rs:1220`) and interrupts travel
  (`:788`). Neither path moves stock.
- **Balances** — `Account{id, owner, location, balances}` `economy.rs:222`,
  `Balance{available, reserved, in_transit, inaccessible}` `:205`; `reserve` `:2106`, `release`
  `:2164`, `settle_reservation` `:2197` move stock on **one** account.
- **Cross-location gap** — `transfer` `:1937` and private `transfer_reserved` reject
  `from.location != to.location` (`InvalidLocation`); account `location` is fixed at
  `create_account_at` `:1576`. `dispatch`/`arrive` `:3387/:3584` are the only cross-location path
  (`available → in_transit → available`), route/capacity/risk gated and endpoint-location checked
  in `world/logistics.rs:968-995`. `set_inaccessible` `:2032` covers custody.
- **Services** — `ServiceDefinition` (`services.rs:30`), `assess_service` `:344` returning
  `MissingBinding, MissingFacility, FacilityUnavailable, ActorUnavailable, WrongSite,
  UnsupportedAction, CapacityExhausted, StaffUnavailable`; `with_bootstrap_services` is
  tick-zero-only and snapshots rules.
- **Actors** — `ActorBinding{person, account, capabilities, skills, location}` `actions.rs:21`;
  `evaluate_bound_actions` marks every bound action `KnownUnavailable` when the wallet sits at
  another site and never moves it (`tests/world_travel_admission.rs`).
- **People** — `NeedValue` 0..=100 `people.rs:38`, `NeedConfig` `:201`, `Belief`/`FactValue`
  `:464`, `Relations.residence` `:119`, `LegalStatus::Detained`, `LifeState::Dead`.
- **Observation contract** — `fde-environment-api` `Availability<T>{Known, Unknown, Unsupported,
  TemporarilyUnavailable, Stale}` + `at(now)`, `Provenance` (`OBSERVATION_SCHEMA_VERSION = 1`),
  `EnvironmentSnapshot.opportunities`. **No consumer in `fde-runtime`, `fde-server` or
  `fde-cli`.**
- **Production authority** — `resources.rs`: `ProductionAuthority::{Game,Fde}`,
  `feature_grants_stock` → `NotTransferable`, `mint_synthetic_stock` only under `Fde`;
  `NeedMapping::NativeObserved` and `MovementAuthority::NativeObserved` are the native/synthetic
  boundaries.
- **Host** — `ObservationResolver::resolve` with `WorldPolicy{source_priority,
  protected_subjects, death_authority, property_priority}`, stable order by
  `(source, source_sequence, message_id)`; precedence and protected subjects are host-owned.
- **Runtime** — `RuntimeConfig` `lib.rs:105`; tick order commands (status first) → arrivals →
  maintenance → production → local contract periods → needs → decisions; `ProductionSchedule`
  `{first_tick, every}` + `due_at` is the cadence pattern. Travel is host-commanded only
  (`:1700`); the runtime only calls `progress_travel` (`:1172`).

## 2. Verified gaps (PROPOSED additions, not existing support)

G1 no travel purse/cargo and no cross-location personal credit (transfer location guard);
G2 no autonomous destination choice (travel only via the `start_travel` command);
G3 no per-actor opportunity knowledge (`assess_service` is world-wide, zero snapshot consumers);
G4 no construction/blueprint/project state; G5 no organizational planning cadence (only
production/maintenance schedules); G6 no urgency/cooldown policy type (no such symbols in Rust).

## 3. PROPOSED contracts (additive, versioned, gated)

Coordinator constraints applied here: shared IDs that cross core/runtime/host are `fde-types`
additions requested from the coordinator (this packet names them but defines none); the schema
version number is coordinator-reserved and assigned once for all Stage 2 packets, so every
`version`/`schema_version` below is `v_next`, never a locally claimed literal; no new
`LaboratoryKind` is introduced — Stage 2 runs on the existing versioned `daily_life` profile.

### 3.1 `world/knowledge.rs` — recorded opportunities (no omniscience)

`OPPORTUNITY_SCHEMA_VERSION = v_next`; shared ids `OpportunityInputId`/`CargoId`/`BlueprintId`/
`ProjectId` are `fde-types` requests, not core-local; `RecordedKind::{Service{service_id},
Job{action_id}, Route{route_id}, Market{account}}`;
`RecordedAvailability::{Known, Unknown, Unsupported, TemporarilyUnavailable}`;
`OpportunityRecord{schema_version, input_id, observer, site, kind, availability, observed_at,
expires_at, source, proof}`; `apply_opportunity_record -> Result<bool, WorldError>`;
`known_opportunities(actor, site) -> Result<Vec<&OpportunityRecord>, WorldError>`.

Rules: `observed_at == tick`, `expires_at >= observed_at`, trimmed non-empty
`input_id`/`source`/`proof`, existing `observer` and referenced ids, idempotent by `input_id`
(identical → `Ok(false)`, different → `ConflictingInput`), output ordered by `(kind_rank, id)`.
Absence is `Unknown`, never a known zero or `Unsupported`. Core never derives a record from world
state; staleness is computed at read time and never silently refreshed.

### 3.2 `world/travel_cargo.rs` — conserved purse, outward and return

`TRAVEL_CARGO_SCHEMA_VERSION = v_next`; `CargoLine{resource, quantity}` (>0);
`TravelCargoRequest{schema_version, cargo_id, actor, journey_id, origin, destination,
origin_account, destination_account, lines}`; `CargoState::{Reserved, Credited, Released}`;
`reserve_travel_cargo`, `credit_travel_cargo_on_arrival(journey_id)`,
`release_travel_cargo(cargo_id, cause)`, each returning a `CargoReceipt`.

- Departure, in the `start_travel_at` transaction: require `origin_account.owner ==
  Person(actor) && location == origin`, `destination_account.owner == Person(actor) &&
  location == destination`, distinct accounts, journey `from/to` match, lines strictly
  increasing by resource with `quantity > 0`; then `Economy::reserve` with purpose
  `travel_cargo:{v_next}:{cargo_id}:{resource}`. Stock stays `reserved` on the origin account;
  the home wallet object never changes location.
- Arrival: only when the journey is `Arrived`, `journey.to == destination`, position is
  `KnownAt(destination)`, and inside the arrival transaction; needs the new operation in 3.3.
  Exactly once per `cargo_id`; a repeat is a no-op.
- Return leg: same contract with accounts swapped — the destination-site account becomes the
  return origin, so the home wallet is never auto-selected.
- Interruption, relocation, custody, death, explicit cancel → release each reservation back to
  the origin `available` with cause and receipt. Stock is never credited to an unreached site.

### 3.3 One new economy operation (coordinator-owned)

`Economy::settle_reserved_to_location(reservation, to, t, cause)`: decrements `reserved` at the
source, credits `available` at `to`, emits exactly one `LedgerMovement::Transfer` entry, and
requires the caller to have already proven journey/arrival evidence. Rejected unless the
reservation purpose carries the `travel_cargo:{v_next}:` prefix, `to.location` matches the
journey destination, and `t >= arrival`. This is the only cross-location exception; a general
relaxation of `transfer_reserved` is explicitly rejected.

Recorded alternative: reuse `Shipment` `dispatch`/`arrive` (already `available → in_transit →
available`). Rejected as primary because it forces a `TariffSettlement` and writes delivery
trust plus `Delivered` status, conflating commerce with personal carriage. Fallback, if the
coordinator refuses a new economy operation: a `travel_cargo` shipment with a zero-value tariff
and a dedicated purpose prefix. Decide before implementation.

### 3.4 `world/travel_policy.rs` — urgency, recovery, cooldown, emergency

`TravelPolicy{version, urgency_threshold /*30*/, recovery_target /*60*/,
destination_cooldown_ticks /*4*/, emergency_threshold /*10*/, emergency_override /*true*/}`;
`DestinationChoice{actor, site, chosen_at, reason}`;
`may_change_destination(actor, now)` = cooldown elapsed or emergency.

Validation: `version == v_next`, `0 < emergency_threshold < urgency_threshold <
recovery_target <= 100`, `1 <= destination_cooldown_ticks <= 64`. These approved values are
frozen Stage 2 semantics; changing them is an audited rules revision capturing a `RulesSnapshot`,
never a UI edit. Emergency bypasses the cooldown only — never route availability, purse
sufficiency, custody or capacity. Urgency selects travel; reaching `>= 60` ends it.

### 3.5 `world/construction.rs` — interface only (coordinator contract)

`Blueprint{version: v_next, id, kind: {Shelter, FoodProduction, MarketDepot, FuelExtraction,
PartsWorkshop}, required_inputs: Vec<CargoLine>, labor_ticks, required_role,
grants_service: Option<ServiceDefinition>, grants_recipe: Option<RecipeId>}`;
`ConstructionProject{id, organization, site, blueprint, authorization: BudgetCommitmentId,
reservations, started_at, due_at, state, history}` with `ProjectState::{Proposed, Authorized,
Reserved, UnderConstruction, Completed, Interrupted, Cancelled}`.

- Organization-funded baseline: the authorizing organization funds materials and paid labor
  through the existing `BudgetCommitment`/`FundingObligation` path. Independent workers need no
  membership — participation is paid work, not employment.
- Paid labor must not ride on a generic supply contract: `SupplyContract.wage_per_period`
  (`economy.rs` :420) is customer→provider payment reserved and transferred on settlement, so it
  pays an account, never an individual. Construction labor therefore uses the existing bound
  `ActionKind::Work` path with `SettlementReceipt.payout_accounts`, or a dedicated labor contract
  the coordinator owns.
- Materials bootstrap must distinguish finite opening stock (declared, consumable, depletable)
  from genuinely renewable extraction/input chains; a depleted or inaccessible source is an
  explicit blocked reason, never silent zero and never a refill.
- Only `Completed` registers a service or recipe; because `with_bootstrap_services` is
  tick-zero-only, completion needs a separate versioned registration path (coordinator decision).
  Host supplies `ProjectSiteEvidence{approved, site, source, proof, observed_at}`; core validates
  ordered canonical evidence and never terrain or tiles. Recovery cargo reuses 3.2;
  replenishment reuses `SupplyContract`/escrow/`dispatch`.

### 3.6 Runtime cadence

`RuntimeConfig.planning: Vec<PlanningSchedule{id, every, first_tick}>`, `every = 4` in the
versioned `daily_life` profile (no new `LaboratoryKind`). Runs after scheduled work and before
needs, in schedule-id order, phases: essential needs and existing obligations → replenishment →
expansion; replenish below two operating periods plus transport lead time; events carry
`rule_id: "runtime.planning.stage2"`.

## 4. Invariants

1. Per-resource conservation across all accounts' four buckets; nothing else participates. No
   `import_stock` or `mint_synthetic_stock` may fund travel.
2. No teleport: no stock exists at an unreached location; position changes only via arrival or a
   host relocation observation.
3. Home wallet immutability: the bound `ActorBinding.account` never moves and is never
   auto-selected when a purse is required.
4. The purse is finite and explicit: selected at departure, bounded by `available`, never
   inferred from "first account at origin".
5. Wrong-site spending stays refused (`KnownUnavailable`).
6. Knowledge is declared, not derived; unknown, unsupported, temporarily unavailable, stale and
   known-zero stay distinct.
7. Idempotency by `input_id`/`cargo_id`: identical resend no-ops, conflicting payload errors.
8. Determinism: `BTreeMap`/`Vec` only, ties on ascending stable ids, no wall time or floats.
9. Native-observed actors keep host-owned position; core records the request and never invents
   an arrival. Native production is never counted twice.
10. History is append-only across interruption, custody and death.
11. Only completed construction grants services, stock or production.
12. All of the above are non-configurable.

## 5. Deterministic ordered inputs in one tick

1. Host status observations (death, detention, release) — first, authoritative.
2. Route observations, ascending `input_id`.
3. Opportunity records, ascending `(observer, site, kind_rank, input_id)`.
4. Travel commands (start, resume, cancel), ascending `input_id`.
5. Cargo reserve/release/credit, ascending `(cargo_id, resource)`; credit only inside the
   arrival transaction.
6. Planning jobs, ascending `(schedule id, actor)`.
7. Needs advance, bound decisions in actor order, action progress.

Destination scoring maximises expected recovery per cost; ties break on `(site, route_id)`
ascending. Unreachable, unfunded, cooldown-locked, custody-blocked and route-blocked are distinct
recorded reasons; none is "no candidate".

## 6. Given/When/Then test specs (write first, observe RED)

RED for a new API is the exact compiler diagnostic; for changed behavior it is the assertion.

1. **Purse reserved, home wallet untouched** — `tests/world_travel_cargo.rs`. Given A at site 1,
   home account 10 (food 50), purse 11 (food 40, credits 100); When `start_travel_at(A,"r1",11)`
   plus `reserve_travel_cargo{origin 11, destination 12 at site 2, lines [(food,25)]}`; Then 11
   is `available 15 / reserved 25`, 10 is byte-identical, 12 is zero, one `reserve` ledger entry.
   RED: `E0599 no method named reserve_travel_cargo`.
2. **No credit before arrival** — same file. When `progress_travel` returns `InTransit`; Then 12
   `available == 0`, 11 `reserved == 25`, per-resource total unchanged from departure.
3. **Credit exactly at confirmed arrival, once** — same file. When the journey reaches `eta` and
   the runtime credits in the arrival transaction; Then 12 `available == 25`, 11 `reserved == 0`;
   a second credit for the same `cargo_id` changes nothing and appends no entry.
4. **Cross-location transfer still refused** — `tests/economy_travel_cargo.rs`. Given accounts at
   sites 1 and 2; When `transfer(11,12,food,25,t)`; Then `Err(InvalidLocation)` — the boundary the
   new operation narrows, which must still hold for every reservation not carrying the
   `travel_cargo:` purpose prefix.
5. **Blocked route pauses, interruption releases** — `world_travel_cargo.rs`. When the host
   refreshes the route `Blocked` and the runtime progresses; Then `Paused` with `remaining`
   unchanged and the reservation held; When `apply_relocation(A, KnownAt(1), input_id)`; Then
   `Interrupted`, position `KnownAt(1)`, purse back to `available 40` with a `release` entry.
6. **Custody and death preserve stock and history** — same file. When `LifeChange::Detained` is
   applied; Then `Interrupted`, position `Unknown`, reservation released to origin, destination
   untouched. When `LifeChange::Dead`; Then the reservation is released, the origin total is
   conserved, `interruption_input` is retained and history stays append-only.
7. **Duplicate and conflicting cargo input** — same file. Identical resend → no-op; same
   `cargo_id` with a different quantity → `ConflictingInput` and no balance change.
8. **Cooldown four ticks with emergency override** — `tests/world_travel_policy.rs`. Given
   `chosen_at = 10`; changes at 11, 12, 13 refused with `Cooldown`, allowed at 14; any need
   `<= 10` at 11 allows the change, but a blocked route still refuses.
9. **Urgency 30 / recovery 60, honest blocked reasons** — same file. Need 29 with a reachable
   known service → travel selected; unreachable route, unaffordable purse, or missing record →
   `Unreachable`, `Unfunded`, `Unknown` respectively, never collapsed.
10. **No omniscience** — `tests/world_travel_knowledge.rs`. A service at site 2 with no record for
    the actor selects no travel; a record with `expires_at = 5` read at tick 6 is stale and
    unused; another observer's record never leaks into this actor's view.
11. **Wrong-site spending after travel** — `world_travel_cargo.rs`. On arrival at site 2 with the
    bound wallet still at site 1: every bound action is `KnownUnavailable`, no purse account is
    created at site 2, no purchase attempted.
12. **Replay and rollback** — same file. A save claiming `Credited` without ledger coverage fails
    deserialization (`InvalidReceipt`); a departure whose second line exceeds `available` rolls
    back leaving no reservation, ledger entry or receipt.
13. **Runtime cadence and hash equality** — `crates/fde-runtime/tests/travel_planning.rs`. Given
    `planning[0] = {every: 4, first_tick: 4}`; When `step_n(12)`; Then planning fires at 4, 8, 12
    in schedule-id order with phases needs → replenishment → expansion, and two identical runs
    produce equal canonical JSON hashes.

## 7. Dependencies, ownership, order

- Core: `world/{knowledge,travel_cargo,travel_policy,construction}.rs` plus `world.rs`
  field/wire/validate wiring; tests as named above.
- Economy (coordinator): `settle_reserved_to_location` + `tests/economy_travel_cargo.rs`.
- Runtime (coordinator, after core): `lib.rs` step order, `scenario.rs` declarations, `tuning.rs`
  policy, `tests/travel_planning.rs`.
- Host/CLI/server (coordinator): opportunity and route observation injection; geometry, terrain,
  occupancy and connectivity authority stay there.
- UI/viewer: consumer only, after the runtime contract is frozen.
- Order: economy operation → cargo store → knowledge store → policy/decision → runtime cadence →
  construction (after the coordinator interface decision) → UI.

## 8. Decisions requested from the coordinator

1. Approve or reject `settle_reserved_to_location` versus the `Shipment` fallback in 3.3.
2. Approve a versioned service-registration path for completed construction.
3. Confirm the four-tick cadence belongs in `RuntimeConfig` and `every = 4` is profile data.
4. Confirm `emergency_threshold = 10` and that emergency bypasses only the cooldown.
5. Decide whether native-observed travelers reserve at request time (proposed) or only after
   host relocation confirmation; the proposed release deadline is the route `expires_at`.
6. Stage 2 remains gated: no production code, contract change, freeze or push from this packet.
