# Stage 2 design packet — recorded knowledge, outward/return travel, conserved purse

Read with the coordinator's [execution map](2026-10-30-stage2-execution-map.md).
Rust-shaped sketches are proposals: capability visibility and the final shared
pipeline need resolution before coding, as that map records.

Status: **design only, implementation blocked.** Base `84da46a`. Stage 2 coding stays gated
after the pending v1 byte-for-byte freeze and G17. No production code, contract, manifest,
`IMPLEMENTATION.md` or `AGENTS.md` change. CURRENT = exists today; PROPOSED = needs approval.
Revision 2 applies the coordinator review: a real departure boundary, a private capability
instead of a purpose-string guard, positive destination-spending acceptance, real signatures,
and policy defaults kept configurable.

## 1. CURRENT — verified surface (`84da46a`)

- **Travel** — `start_travel`/`start_travel_at(actor, route_id, account)` `movement.rs:524/:535`;
  `start_travel_inner` `:544` refuses non-alive, `Detained`, busy, native-request, operating and
  claimed-staff actors, requires `KnownAt` origin and an `Open` route from that origin, and
  **creates the journey and departs in one transaction**. `progress_travel` `:691` pauses without
  losing `remaining`, resumes after a tick advance, and on completion sets `Arrived` +
  `KnownAt(to)`.
- **Native boundary** — `MovementAuthority::{FdeLogical, NativeObserved}` `:24`; a native actor
  gets `PendingNativeConfirmation` + `native_requests` before any account or journey work
  (`:581-588`): no journey, no departure, no purse.
- **Route input** — `apply_route_observation(RouteObservation)` `:308/:54`, idempotent by
  `input_id`; a refresh can pause journeys (`:428`) and **never** moves stock.
- **Interruption** — `apply_relocation(RelocationObservation{input_id, subject, observed_at,
  position, source, proof})` `:448/:72`; `apply_status(StatusObservation{input_id, subject,
  observed_at, change, source, proof})` `legal.rs:504/:25` with `LifeChange::{Detained, Released,
  Dead}` `:17`. Both interrupt travel and release pending-action reservations
  (`actions.rs:1220`); **neither moves stock**.
- **Balances** — `Account{id, owner, location, balances}` `economy.rs:222`,
  `Balance{available, reserved, in_transit, inaccessible}` `:205`; `reserve` `:2106`, `release`
  `:2164`, `set_inaccessible` `:2032`. `transfer` `:1937` and private `transfer_reserved` reject
  `from.location != to.location`; location is fixed at `create_account_at` `:1576`;
  `dispatch`/`arrive` `:3387/:3584` are the only cross-location path (`available → in_transit →
  available`), endpoint-checked in `world/logistics.rs:968-995`.
- **Actors** — `ActorBinding{person, account, capabilities, skills, location}` `actions.rs:21`;
  `bind_actor` `:255` is gated by `configuration_open` `:245` (`ConfigurationLocked` once any
  receipt or pending action exists) — **no runtime wallet rebind exists**.
  `evaluate_bound_actions` marks every bound action `KnownUnavailable` when the wallet is at
  another site and never moves it (`tests/world_travel_admission.rs`).
- **Services / people / authority** — `assess_service` `services.rs:344` with `MissingBinding,
  MissingFacility, FacilityUnavailable, ActorUnavailable, WrongSite, UnsupportedAction,
  CapacityExhausted, StaffUnavailable`, `with_bootstrap_services` tick-zero-only; `NeedValue`
  0..=100 `people.rs:38`, `Belief`/`FactValue` `:464`, `Relations.residence` `:119`;
  `fde-environment-api` `Availability<T>{Known, Unknown, Unsupported, TemporarilyUnavailable,
  Stale}` and `EnvironmentSnapshot.opportunities` have **no runtime/server/CLI consumer**;
  `ProductionAuthority::{Game,Fde}` mints only under `Fde`; host `ObservationResolver` owns
  precedence and tie-breaking.
- **Runtime** — `RuntimeConfig` `lib.rs:105`; verified order: commands (status first) → contract
  arrivals → maintenance → production → local contract periods → needs → decisions → prior
  activities → journeys (`progress_travel` `:1149-1172`). Travel is host-commanded only (`:1700`).

## 2. Verified gaps (PROPOSED additions, not existing support)

G1 no travel purse/cargo and no cross-location personal credit; G2 no autonomous destination
choice; G3 no per-actor opportunity knowledge (`assess_service` is world-wide); G4 no
construction/project state; G5 no organizational planning cadence; G6 no urgency/cooldown policy
type; G7 no runtime wallet rebind (`bind_actor` locked once receipts exist).

## 3. PROPOSED contracts (additive, versioned, gated)

Shared IDs crossing core/runtime/host are `fde-types` requests (named here, defined nowhere); the
schema version is coordinator-reserved, so every `version`/`schema_version` is `v_next`; no new
`LaboratoryKind` — Stage 2 runs on the versioned `daily_life` profile.

### 3.1 `world/knowledge.rs` — recorded opportunities (no omniscience)

`OpportunityRecord{schema_version, input_id, observer, site, kind: RecordedKind::{Service,
Job, Route, Market}, availability: RecordedAvailability::{Known, Unknown, Unsupported,
TemporarilyUnavailable}, observed_at, expires_at, source, proof}`; `apply_opportunity_record ->
Result<bool, WorldError>`; `known_opportunities(actor, site)`. Validated like a route input
(`observed_at == tick`, `expires_at >= observed_at`, non-empty `input_id`/`source`/`proof`,
existing ids), idempotent by `input_id`, ordered by `(kind_rank, id)`. Absence is `Unknown`, never
a known zero; core never derives a record from world state, and staleness is computed at read time.

### 3.2 `world/travel_cargo.rs` — purse with a real departure boundary

The blocking defect was one state serving as both "earmarked at origin" and "carried away". The
purse has two physical phases, and only the first is releasable.

| State | Stock sits | Location asserted | Allowed exits |
|---|---|---|---|
| `Reserved` | `reserved` on the origin account | actor `KnownAt(origin)` | `InTransit`, `Released` |
| `InTransit` | `in_transit` on the origin account, owner retained | none (departed) | `Credited`, `Recovered`, `Inaccessible` |
| `Credited` | `available` on the destination account | `KnownAt(destination)` | terminal |
| `Recovered` | `available` on a confirmed site account | `KnownAt(site)` | terminal |
| `Inaccessible` | `inaccessible` on the origin account, owner retained | none | `Recovered` on host evidence |
| `Released` | `available` on the origin account | `KnownAt(origin)` | terminal |

`Reserved` exists only for a native pending request or an explicit prepare input, while the actor
is still at origin. For `FdeLogical` authority the reservation and departure are the same
transaction, so the purse goes straight to `InTransit` and the unsafe window never exists.

```rust
pub struct CargoLine { pub resource: ResourceId, pub quantity: Quantity } // > 0
pub struct TravelCargoRequest { pub schema_version: u32, pub cargo_id: CargoId,
    pub actor: PersonId, pub origin: LocationId, pub destination: LocationId,
    pub origin_account: AccountId, pub destination_account: AccountId,
    pub lines: Vec<CargoLine> }
pub fn prepare_travel_cargo(&mut self, r: TravelCargoRequest) -> Result<CargoReceipt, WorldError>;
pub fn bind_travel_cargo(&mut self, cargo_id: CargoId, journey_id: u64) -> Result<CargoReceipt, WorldError>;
pub fn credit_travel_cargo_on_arrival(&mut self, journey_id: u64) -> Result<Vec<CargoReceipt>, WorldError>;
pub fn cancel_travel_cargo(&mut self, cargo_id: CargoId) -> Result<CargoReceipt, WorldError>; // Reserved only
pub fn recover_travel_cargo(&mut self, cargo_id: CargoId, input_id: &str) -> Result<CargoReceipt, WorldError>;
pub fn retain_travel_cargo(&mut self, cargo_id: CargoId, cause: &str) -> Result<CargoReceipt, WorldError>;
```

Rules: both accounts `Person(actor)`-owned with `location == Some(origin)`/`Some(destination)`,
distinct, lines strictly increasing by resource with `quantity > 0`. `prepare` reserves each line
(purpose `travel_cargo:{v_next}:{cargo_id}:{resource}` — a ledger annotation only, never a
permission guard; §3.3). `bind` runs inside the `start_travel_at` transaction, requires the
journey with `from == origin`, `to == destination`, `started_at == tick`, and moves each
reservation to `in_transit` on the origin account. Only `cancel` (from `Reserved`, actor still at
origin) returns stock to origin `available`. Interruption, relocation, custody and death call
`retain`: stock stays `in_transit` (or `inaccessible` for custody), owned by the actor, and is
**never** returned to origin `available`. Only a confirmed arrival credits a destination, and
only a confirmed return or host recovery observation credits a site. Route `expires_at`
invalidation releases `Reserved` only, never refunds `InTransit` cargo, and an unresolved native
confirmation stays retained. The return leg is the same contract with accounts swapped; the home
wallet is never auto-selected.

### 3.3 Economy capability (private, canonical proof, no caller assertion)

A purpose-string prefix is not a conservation boundary — any caller can write one. The operation
is private to the crate and gated by an unforgeable witness only `world::travel_cargo` can build
after World has validated the receipted journey and endpoints:

```rust
// world/travel_cargo.rs — the only place the witness can exist
pub(super) struct TravelCargoProof { cargo: CargoId, journey: Option<u64>, actor: PersonId,
    origin_account: AccountId, destination_account: AccountId, transition_seq: u64 }
impl TravelCargoProof { pub(super) fn new(/* validated fields only */) -> Self }

// economy.rs — accepts the witness, cannot build it
pub(crate) enum CargoTransition { ToTransit, CreditAt, ToInaccessible, RecoverAt, ReleaseAt }
pub(crate) fn apply_cargo_transition(&mut self, proof: &TravelCargoProof,
    transition: CargoTransition, t: Tick) -> Result<(), EconomyError>
```

`TravelCargoProof` is `pub(super)` with private fields and a `pub(super)` constructor, so only
`world::travel_cargo` can create one and `economy` can merely accept it: no purpose string, no
widening `&str` cause, no public `settle_*` entry point, and no way to pass an account that the
proof does not already pin (`CreditAt`/`RecoverAt`/`ReleaseAt` take no account argument; the
destination comes from the validated proof). World validates before constructing it: journey
receipted and `Arrived` with `journey.to == destination`, position `KnownAt(destination)`, arrival
tick equals `t`, both accounts `Person(actor)`-owned with the expected locations, cargo `InTransit`
with matching `journey_id`. `RecoverAt` additionally requires a host `RelocationObservation` (or a
confirmed return journey) whose `input_id` is recorded on the receipt. Each transition writes
exactly one ledger entry, is idempotent by `(cargo, transition_seq)`, and conflicts are
`ConflictingInput`. Existing `transfer`/`transfer_reserved` stay untouched.

Recorded alternative: reuse `Shipment` `dispatch`/`arrive`, rejected as primary because it forces
a `TariffSettlement` and writes delivery trust plus `Delivered` status, conflating commerce with
personal carriage. Fallback if the coordinator refuses a new capability: a `travel_cargo` shipment
with a zero-value tariff.

### 3.4 Destination policy — runtime-owned; core validates the ordered decision

Per the coordinator's execution map, **runtime owns destination policy** (`fde-runtime/src/
tuning.rs`) and core only validates already ordered canonical inputs and domain invariants.
`TravelPolicy{version: v_next, urgency_threshold, recovery_target, destination_cooldown_ticks,
emergency_threshold, emergency_override}` is runtime profile configuration with **defaults** 30,
60 and 4; the emergency threshold is an open proposal (10 suggested, not approved). Validation:
`0 < emergency_threshold < urgency_threshold < recovery_target <= 100`,
`1 <= destination_cooldown_ticks <= 64`. Cooldown arithmetic, destination scoring and the
emergency override live in runtime and are audited, replayable configuration, not domain
invariants: a change is a versioned profile revision replayed from the recorded configuration,
with the UI as consumer only.

Core receives the result as an ordered input, `DestinationDecision{input_id, actor, site,
chosen_at, reason}`, and validates only invariants: actor alive and not detained, no pending
action or active journey, `site` reachable through a recorded `Route` knowledge entry that is not
stale, and a purse that can fund the leg. It never scores, never re-derives the policy numbers and
never overrides the runtime's choice. Emergency bypasses the cooldown only — never route
availability, purse sufficiency, custody or capacity. Urgency selects travel; reaching the
recovery target ends it.

### 3.5 `world/actors.rs` — explicit post-travel wallet rebind (proposed, G7)

`rebind_actor_account(actor, account) -> Result<ActorBinding, WorldError>` requires
`account.owner == Person(actor)`, `account.location == Some(site)` for the actor's current
`KnownAt(site)`, no pending action and no active journey, and the account not already bound to
another actor. It rewrites only `ActorBinding.account`, appends a history entry, bumps
`rules_revision` and captures a `RulesSnapshot`. The previous (home) account keeps its location and
balances untouched, so no stock moves and no wallet relocates. This is the positive counterpart to
the existing wrong-site refusal: without a rebind, `evaluate_bound_actions` keeps returning
`KnownUnavailable` even after a confirmed arrival.

### 3.6 Construction — interface summary only (coordinator-owned contract)

Shapes are **not** redefined here; this packet links to the coordinator's construction contract
so the documents cannot drift. Constraints it depends on: organizations fund materials and paid
labor through `BudgetCommitment`/`FundingObligation`; independent workers need no membership. Paid
labor must not ride on a generic supply contract, because `SupplyContract.wage_per_period`
(`economy.rs:420`) is customer→provider payment settled to an account, never an individual — so
construction labor uses the bound `ActionKind::Work` payout path
(`SettlementReceipt.payout_accounts`). Keep the **payroll vs goods-price** distinction explicit:
labor settlement is payroll to a worker wallet, while `wage_per_period` is the goods price of a
supply contract and must never be reported or replayed as payroll.

A worker holds **one named claim per tick** across actions, service staffing, operations and
construction labor; construction admission must consult the same claim as
`is_operating`/`is_claimed_service_staff`/`pending` rather than adding a parallel one. Materials
bootstrap distinguishes finite opening stock from renewable extraction, and a depleted or
inaccessible source is an explicit blocked reason; the **scenario owner reconciles the single
finite-materials/renewable-access/fuel/parts chain catalogue**, so the alternatives sketched here
remain proposals. A completed project must **install bindings and access, not a definition alone**:
registration has to add the `ServiceDefinition`, the `ServiceBinding` rows and the
`allowed_action_ids`/`allowed_action_kinds` access needed for a real `assess_service` to return
`Available`, which needs the coordinator's versioned registration path because
`with_bootstrap_services` is tick-zero-only. Host supplies site approval evidence; core validates
ordered canonical evidence and never terrain or tiles.

### 3.7 Runtime cadence and tick-order reconciliation

`RuntimeConfig.planning: Vec<PlanningSchedule{id, every, first_tick}>`, `every = 4` in the
versioned `daily_life` profile. The **organization planner is runtime-owned** (same execution map
as destination policy); core only validates the ordered inputs it emits. The recovery/planning
phase sits inside the verified order:

1. commands — status inputs first (custody/death → `retain_travel_cargo`), then travel commands
   (`start_travel_at` → `bind_travel_cargo`; `cancel_travel_cargo` → `ReleaseAt` only while
   `Reserved`);
2. contract arrivals, maintenance, production, local contract periods (unchanged);
3. needs → 4. decisions (including destination spending) → 5. prior activities;
6. journeys — `progress_travel`, then arrival → `credit_travel_cargo_on_arrival` in the same
   transaction; a pause changes no cargo state;
7. planning jobs at the declared cadence, ascending `(schedule id, actor)`, phases: essential
   needs and obligations → replenishment → expansion, replenishing below two operating periods
   plus transport lead time, events under `rule_id: "runtime.planning.stage2"`.

## 4. Invariants (structural, non-configurable)

1. Per-resource conservation across all accounts' four buckets; nothing else participates. No
   `import_stock` or `mint_synthetic_stock` may fund travel.
2. Departure is a real physical boundary: departed stock is never `available` at origin again
   without a confirmed return or recovery observation.
3. No teleport: no stock exists at an unreached location; position changes only via confirmed
   arrival or a host relocation observation.
4. Home wallet immutability: the bound `ActorBinding.account` never changes location, and the
   purse is never inferred from "first account at origin".
5. Wrong-site spending stays refused (`KnownUnavailable`) until an explicit rebind.
6. Knowledge is declared, not derived; unknown, unsupported, temporarily unavailable, stale and
   known-zero stay distinct.
7. Idempotency by `input_id`/`cargo_id`/`transition_seq`: identical resend no-ops, conflicting
   payload errors.
8. Determinism: `BTreeMap`/`Vec` only, ties on ascending stable ids, no wall time or floats.
9. Native-observed actors keep host-owned position; core never invents an arrival, and native
   production is never counted twice.
10. History is append-only across interruption, custody and death.
11. Only completed construction grants services, stock or production, and completion installs
    bindings and access rather than a definition alone.
12. One named claim per person per tick across actions, service staffing, operations and
    construction labor; a second engagement is `Busy`, never a parallel claim.
13. Policy numbers and destination scoring are runtime configuration (§3.4); only invariants 1-12
    are non-configurable.

## 5. Deterministic ordered inputs in one tick

Ordered as in §3.7. Tie-breaks: route observations and travel commands ascending `input_id`;
opportunity records ascending `(observer, site, kind_rank, input_id)`; cargo transitions ascending
`(cargo_id, transition_seq)`; planning jobs ascending `(schedule id, actor)`; needs, decisions and
journeys ascending actor id. Destination scoring maximises expected recovery per cost with ties
on `(site, route_id)` ascending. Unreachable, unfunded, cooldown-locked, custody-blocked and
route-blocked are distinct recorded reasons; none is "no candidate".

## 6. Given/When/Then test specs (write first, observe RED)

Real signatures throughout; `rebind_actor_account` is explicitly a **proposed** helper (G7).

1. **Pre-departure reservation is safely releasable** — `tests/world_travel_cargo.rs`. Given A at
   site 1, purse 11 (food 40); When `prepare_travel_cargo{origin 1, destination 2, lines
   [(food,25)]}` then `cancel_travel_cargo(cargo_id)`; Then 11 is `available 40 / reserved 0`,
   one `release` entry, no journey. RED: `E0599 no method named
   prepare_travel_cargo`.
2. **Departed cargo is never refunded to origin, and custody/death preserve it** — same file.
   Given `prepare` then `start_travel_at(A,"r1",11)` + `bind_travel_cargo`; Then 11 is
   `available 15 / in_transit 25`; When `apply_status(StatusObservation{input_id:"s1", subject:A,
   observed_at:tick, change:LifeChange::Detained, source:"host", proof:"p"})` +
   `retain_travel_cargo`; Then the cargo is `Inaccessible`, 11 `available` stays 15,
   `inaccessible` 25, origin `available` did not rise, the journey keeps `interruption_input`,
   history is append-only, and `change: LifeChange::Dead` behaves identically with no credit.
3. **Credit only on confirmed arrival, once; duplicates no-op** — same file. When
   `progress_travel(A)` returns `Arrived{journey_id, at, location: 2}` and the runtime credits in
   that transaction; Then 12 is `available 25`, 11 `in_transit 0`; a second call for the same
   `cargo_id` changes nothing and appends no entry; the same `(cargo_id, transition_seq)` with a
   different amount is `ConflictingInput`.
4. **Blocked route pauses without touching cargo** — same file. When a refresh marks the corridor
   `Blocked` and the runtime progresses; Then `Paused` with `remaining` unchanged, cargo still
   `InTransit`, and no ledger entry.
5. **Confirmed return credits home, interruption does not; recovery needs evidence** — same file.
   Given a return leg from 12 arriving at site 1 with `KnownAt(1)`; Then 10 is credited the
   returned amount. Given instead a relocation to `Unknown` plus `retain`; Then 12 stays
   `in_transit` and 10 is unchanged; and `recover_travel_cargo` with an `input_id` lacking a
   recorded `RelocationObservation` returns `Err(WorldError::InvalidReference)` with no balance
   change.
6. **Positive destination spending, full round trip** — `tests/travel_destination_spending.rs`.
   Given home 10 (home wallet, credits 300), purse 11 at site 1 (credits 200, food 40), actor-owned
   12 at site 2 (zero); When prepare+bind `[(credits,100)]`, `progress_travel` to `Arrived` at 2,
   `rebind_actor_account(A, 12)` (proposed), one `ActionKind::Work` settlement paying 12, then a
   return leg funded from 12 and `Arrived` at 1; Then 10 never changed location, every
   `SettlementReceipt.account` is the wallet local to the actor, per-resource totals over
   10/11/12 and counterparties equal opening, and a replay produces an equal canonical hash. RED:
   `E0599 no method named rebind_actor_account`.
7. **Wrong-site negative remains** — `tests/world_travel_cargo.rs`. Without the rebind, after
   arrival at 2 with bound wallet 10 at site 1: every bound action is `KnownUnavailable`, no purse
   is created at site 2, no purchase is attempted.
8. **Capability cannot be asserted by a caller** — `tests/economy_travel_cargo.rs`. Given a
   reservation whose purpose merely contains `travel_cargo:`; When any public economy API is
   called with it; Then no cross-location credit occurs, `apply_cargo_transition` is unreachable
   outside the crate (`E0603`), and `transfer(11,12,food,25,t)` still returns `Err(InvalidLocation)`.
9. **Native expiry never refunds departed cargo** — `tests/world_travel_cargo.rs`. Given a native
   `PendingNativeConfirmation` with a `Reserved` purse; When the route `expires_at` passes with no
   confirmation; Then the `Reserved` purse is released to origin `available`. Given instead a
   host-confirmed departure and an expired route; Then the cargo stays `InTransit`, is never
   refunded, and the unresolved confirmation is retained rather than guessed.
10. **No omniscience** — `tests/world_travel_knowledge.rs`. A service at site 2 with no record for
    the actor selects no travel; a record with `expires_at = 5` read at tick 6 is stale and unused;
    another observer's record never leaks into this actor's view.
11. **Policy is runtime-owned audited configuration** — `crates/fde-runtime/tests/travel_policy.rs`
    plus `crates/fde-core/tests/world_travel_decision.rs`. Given profile defaults (30/60/4); Then
    runtime selects travel at need 29 and ends it at 60, and a revision setting cooldown 6 replays
    identically from the recorded profile. On the core side, a `DestinationDecision` for a stale
    route record or a detained actor is refused while the runtime's scoring is never re-derived;
    the emergency threshold is validated but its value is a decision, not an assertion of approval.
12. **Runtime cadence and hash equality** — `crates/fde-runtime/tests/travel_planning.rs`. Given
    `planning[0] = {every: 4, first_tick: 4}`; When `step_n(12)`; Then planning fires at 4, 8, 12
    in schedule-id order after journeys and before the next tick's needs, and two identical runs
    produce equal canonical JSON hashes.
13. **Completion installs bindings and access; one claim per tick** —
    `crates/fde-core/tests/world_construction_binding.rs`. Given a completed project whose
    registration added only a `ServiceDefinition`; Then a bound actor still gets
    `ServiceAvailability::Unavailable(MissingBinding)`; When the registration also installs the
    `ServiceBinding` and access lists, Then `assess_service` returns `Available`; and a person
    already holding an action, a service staff claim or an operation cannot also admit
    construction labor in the same tick (`Busy`).

## 7. Dependencies, ownership, order

- Core: `world/{knowledge,travel_cargo}.rs`, the ordered `DestinationDecision` input and its
  invariant validation, construction per §3.6, `world.rs` field/wire/validate wiring, and the
  tests named above.
- Runtime (coordinator): destination policy, the organization planner, §3.7 placement,
  `scenario.rs`, `tuning.rs`, `tests/{travel_policy,travel_planning}.rs`.
- Economy (coordinator): private `apply_cargo_transition` + witness and
  `tests/economy_travel_cargo.rs`. Scenario owner: the single materials/renewable/fuel/parts
  catalogue. Host/CLI/server: opportunity and route observation injection; geometry, terrain,
  occupancy and connectivity stay there. UI/viewer: consumer only, after the runtime contract.
- Order: economy capability → cargo store → knowledge store → policy/decision → rebind helper and
  positive acceptance → runtime cadence → construction → UI.

## 8. Decisions requested from the coordinator

1. Approve the private `apply_cargo_transition` capability with its unforgeable witness versus the
   `Shipment` fallback (§3.3).
2. Approve `rebind_actor_account` as the explicit validated post-travel wallet selection that keeps
   the home wallet untouched (G7), and confirm it belongs in core rather than the host.
3. Approve the versioned service-registration path for completed construction (§3.6).
4. Confirm `every = 4` as profile data for the runtime-owned planner (§3.7); the ownership split
   itself is already decided.
5. Decide the emergency threshold; 10 is a proposal, not an approved value.
6. Decide native-observed purse timing: `Reserved` at request with release on route expiry
   (proposed) versus no purse until host confirmation.
7. Stage 2 remains gated: no production code, contract change, freeze or push from this packet.
