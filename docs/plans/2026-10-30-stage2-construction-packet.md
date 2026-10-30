# Stage 2 construction packet (design only)

Read with the coordinator's [execution map](2026-10-30-stage2-execution-map.md),
which takes precedence over API sketches here. In particular, site exclusivity
means a host-approved build allocation, not an entire town `LocationId`.

Status: **design packet, not implemented.** Stage 2 coding is gated behind the
pending v1 byte-for-byte freeze and G17
([recovery plan](2026-10-29-daily-life-recovery.md#stage-2--after-g17-before-simultaneous-ticks)).
No production code, contract, manifest or preview change accompanies this file.
Base: `84da46abb03626e76723a19ff374aa08998f42b6`. Every identifier and version
below is **proposed**; `v_next` is the coordinator-reserved next schema and
service version, assigned after the gates, and this packet claims no concrete
number for either.

Scope: five blueprints (shelter, food production, market/depot, fuel extraction,
parts workshop), org-funded materials plus real paid labor, independent
participants without membership, proposal→authorization→reservation→build→
completion/interruption/cancel, and funded project → completed asset → **actual**
canonical service or production use. Host owns geometry, observation authority,
terrain, occupancy and connectivity; core validates ordered canonical inputs and
domain invariants.

## 1. Verified current state (exists today, not proposed)

| Fact | Evidence |
|---|---|
| Facility services are **bootstrap-only**: `with_bootstrap_services` rejects unless `tick == 0`, no receipts, no pending, empty store (`ConfigurationLocked`), then bumps `rules_revision` and captures a snapshot | [services.rs:303-342](../../crates/fde-core/src/world/services.rs) |
| A stored definition must be `version == 1`, reference a real `type_name == "facility"` asset with non-empty `facility_kind` and an existing owner, and list non-empty ordered action ids; `assess_service` returns `ServiceAssessment { service_id: Option<ServiceId>, availability }` with `is_available()` | [services.rs:344-369, 794-843](../../crates/fde-core/src/world/services.rs) |
| A `ServiceBinding` is valid only with a matching `ActionBinding { actor, action_id, cost_destinations, provisions, payout_accounts }` for that actor/action | [services.rs:844-857](../../crates/fde-core/src/world/services.rs), [actions.rs:32-38](../../crates/fde-core/src/world/actions.rs) |
| Assets are **bootstrap-only**: no `World::declare_asset`; `declare_asset` runs at `Tick::ZERO`, replay starts from `asset_bootstrap`, owners are **organizations only**; `configure_operations` is the only mid-run configuration precedent | [assets.rs:339-378](../../crates/fde-core/src/assets.rs), [48](../../crates/fde-core/src/world/assets.rs), [operations.rs:169-210](../../crates/fde-core/src/world/operations.rs) |
| Recipes need **no facility**; labor is anonymous aggregate capacity per recipe/per tick; causes must avoid `shipment_`, `remote_contract_`, `operation:` | [production.rs:1-18, 41](../../crates/fde-core/src/world/production.rs) |
| Money: `reserve`, `release`, `settle_reservation`, `transfer`; `transfer` and private `transfer_reserved` require **same location**; `available` excludes reserved amounts; `settle_reservation` converts a reservation into consumption. Mutations are clone→apply→`validate`→commit; schema `12`; runtime records ordered `InputRecord`/`CausalEvent` | [economy.rs:1937, 2106, 2164, 2197, 2220](../../crates/fde-core/src/economy.rs), [world.rs:561, 970-981](../../crates/fde-core/src/world.rs), [lib.rs:394-417](../../crates/fde-runtime/src/lib.rs) |
| `LaboratoryKind` is closed; **no new kind approved**. Action ids 6/7/8 are **daily_life-local fixture examples** | [scenario.rs:116-122, 1306-1319](../../crates/fde-runtime/src/scenario.rs) |
| Offices carry `titular`/`acting` `Assignment`s (`temporary`, `suspended`) with cardinality; succession exists and callers compose co-holder/temporary cover | [institutions.rs:121-157, 761-790](../../crates/fde-core/src/institutions.rs) |
| **No construction/blueprint/project/facility-install code exists**; the builder's `ServiceDefinition`/`AssetRegistry` path cannot be reused mid-run without breaking `ConfigurationLocked` | `rg -i` over `crates/**/*.rs` |

## 2. Proposed versioned state (new, core-owned)

New module `crates/fde-core/src/world/construction.rs` and one `World` field
`construction: construction::ConstructionStore`; `SCHEMA_VERSION` → `v_next`
(coordinator-assigned after the gates; not `13` here) with a serde default plus
explicit-null witness decoding (world.rs:245-249). `ProjectId`/`BlueprintId` are
**coordinator-owned `fde-types` additions**, not module-local.

```rust
// requested in crates/fde-types/src/lib.rs
pub struct ProjectId(pub u64);  pub struct BlueprintId(pub u64);

pub struct BlueprintDefinition {
    pub version: u32, pub id: BlueprintId,   // blueprint schema, v_next
    pub name: String, pub site_kind: String, // opaque host token
    pub materials: Vec<(ResourceId, Quantity)>, pub labor_ticks: u32,
    pub minimum_workers: u16, pub wage_per_worker_tick: Quantity,
    pub wage_resource: ResourceId,           // payroll resource, not a goods price
    pub fuel_at_completion: Quantity, pub grant: FacilityGrant, // fuel: 0 allowed
}
pub struct FacilityGrant { pub type_name: String, // "facility"; non-empty kind
    pub facility_kind: String, pub area_capacity: u32,
    pub service: Option<ServiceGrant>,        // depot: None
    pub production: Option<RecipeSpec> }
pub struct ServiceGrant {                     // required when Some
    pub allowed_action_ids: Vec<u64>,         // ascending, non-empty
    pub allowed_action_kinds: Vec<ActionKind>,
    pub service_capacity: ServiceCapacity, pub staffing_minimum: u16,
}
pub struct RecipeSpec { pub source: String, pub output: ResourceId,
    pub output_capacity: Quantity, pub labor_capacity: Quantity,
    pub inputs: Vec<(ResourceId, Quantity)> }
pub enum ProjectStatus { Proposed, Authorized, MaterialsHeld, Building, Interrupted, Completed, Cancelled }

pub struct Project {
    pub id: ProjectId, pub blueprint: BlueprintId, pub funder: OrganizationId,
    pub site: LocationId, pub status: ProjectStatus, pub authority_office: OfficeId,
    pub proposed_at: Tick, pub authorized_at: Option<Tick>,
    pub started_at: Option<Tick>, pub completed_at: Option<Tick>,
    pub material_rows: Vec<MaterialRow>, pub materials_initial: Quantity,
    pub materials_remaining: Quantity, pub materials_consumed: Quantity,
    pub materials_released: Quantity,
    pub wage_rows: Vec<WageRow>, pub wage_initial: Quantity,
    pub wage_remaining: Quantity, pub wage_paid: Quantity,
    pub wage_released: Quantity, pub reserved_slots: u16,
    pub labor_ticks_done: u32, pub workers: Vec<PersonId>,
    pub replacements: Vec<Replacement>, pub contributions: Vec<Contribution>,
    pub history: Vec<ProjectEvent>, pub interruption: Option<InterruptionCause>,
}
pub struct MaterialRow { pub resource: ResourceId, pub reservation: ReservationId,
    pub initial: Quantity, pub settled: bool }
pub struct WageRow { pub tick: Tick, pub reservation: ReservationId, pub paid: bool }
pub struct FacilityService { pub version: u32 /* v_next */, pub project: ProjectId,
    pub definition: ServiceDefinition, pub bindings: Vec<ServiceBinding>, pub installed_at: Tick }
pub struct ConstructionStore {                // bootstrap: tick, rules_revision,
    pub bootstrap: ConstructionBootstrap,     // ledger_boundary, ownership_sequence
    pub blueprints: Vec<BlueprintDefinition>, pub projects: BTreeMap<ProjectId, Project>,
    pub site_claims: BTreeMap<LocationId, ProjectId>, // one live project per site
    pub facility_services: Vec<FacilityService>, pub labor_use: Vec<LaborUse>,
    pub receipts: Vec<ConstructionReceipt> }
```

`ServiceDefinition.version` stays `1` in `service_store`; dynamic grants use
`v_next` and `assess_service` resolves bootstrap then dynamic grants, with a
global `ServiceId` uniqueness check.

## 3. Commands, ordering and determinism

One `ConstructionInput { input_id, observed_at: Tick, source, proof, command }`,
as `ProductionInput` (production.rs:183-191): `observed_at == self.tick` is
mandatory, `input_id` is idempotent (different body, `ConflictingInput`), vectors
ascending, blueprints registered only at tick 0.

```rust
pub enum ConstructionCommand {
    Propose { blueprint: BlueprintId, funder: OrganizationId, site: LocationId, evidence: HostSiteEvidence },
    Authorize { project: ProjectId, by: AccountOwner, office: OfficeId },
    Reserve   { project: ProjectId },
    HireLabor { project: ProjectId, workers: Vec<PersonId> },
    Start { project: ProjectId, evidence: HostSiteEvidence },
    Work { project: ProjectId, workers: Vec<PersonId> },
    ReplaceWorker { project: ProjectId, outgoing: PersonId, incoming: PersonId },
    Interrupt { project: ProjectId, cause: InterruptionCause },
    Resume { project: ProjectId, evidence: HostSiteEvidence },
    Cancel { project: ProjectId }, Complete { project: ProjectId },
}
pub struct HostSiteEvidence { pub approved: bool, pub connected: bool,
    pub occupied: bool, pub terrain: String, pub attested_at: Tick }
```

`HostSiteEvidence` is the host boundary: core checks only `attested_at == tick`
and `approved && connected`. **Start and Resume each carry fresh evidence**; a
stale attestation is `Blocked([StaleEvidence])`. The project's own site claim
never counts as `occupied`; a second project on a claimed site is
`Blocked([SiteClaimed])`. Core computes no geometry: no connectivity is `NoRoute`.

**Exact accounting (checked every tick).** Materials:
`materials_initial == materials_remaining + materials_consumed + materials_released`.
Wages: `wage_initial == wage_remaining + wage_paid + wage_released`, with
`wage_initial = wage_per_worker_tick × labor_ticks × reserved_slots` and
`reserved_slots` frozen at `HireLabor`. Each `Work(t)` runs one atomic sequence
inside `World::transaction`: release the `WageRow` for `t`, `transfer`
`wage_per_worker_tick` to each worker account at the same site (cause
`construction:project:<id>:wage:<t>`), then mark the row paid. `available`
excludes reservations, so un-released rows cannot be spent and the released
amount is spendable only inside that candidate. Payroll uses `wage_resource`
(a payment resource) and is never derived from a goods catalogue price; material
rows stay physical resources. A cross-site worker makes
`transfer` return `InvalidLocation` → `Blocked([CrossSitePay { worker }])` with
the tick rolled back. Recommended hook: expose `Economy::transfer_reserved` so
a row moves without a transient available balance.
`Complete` uses `settle_reservation` per material row (reserved→consumed);
`Cancel` releases every unsettled material row and unpaid wage row. Paid wages
and consumed materials are irrevocable.

## 4. Transitions and invariants

| From | Command | To | Side effects |
|---|---|---|---|
| — | Propose | Proposed | history event; claims `site_claims[site]` |
| Proposed | Authorize | Authorized | records authorizing office; no money |
| Authorized | Reserve | MaterialsHeld | reserves exact materials at funder |
| MaterialsHeld | HireLabor | MaterialsHeld | reserves `labor_ticks` wage rows; pays nothing |
| MaterialsHeld | Start(evidence) | Building | fresh evidence, fuel stock, free crew |
| Building | Work | Building | pays that tick once; +1 `labor_ticks_done` |
| Building | ReplaceWorker | Building | swaps one crew member; budget unchanged |
| Building | Interrupt | Interrupted | releases crew occupancy, **keeps** reservations |
| Interrupted | Resume(evidence) | Building | fresh evidence; continuity per invariant 7 |
| Building | Complete | Completed | atomic: settle materials, declare asset, install definition **+ bindings**, register recipe |
| any unfinished | Cancel | Cancelled | releases remaining rows; pays nothing further; no benefit |

Illegal source states return `InvalidConstructionState`; `validate()` enforces:

1. **No early benefit.** Asset, recipe and stock exist only at `Completed`. A dynamic `ServiceDefinition` alone grants **no** access: availability requires the installed `ServiceBinding` for that actor **and** the matching `ActionBinding`, both created atomically at completion.
2. **One asset and one project per site.** Asset id is `built:{:016x}` of the project id; `AssetError::Duplicate` and `site_claims` make replay double-creation impossible.
3. **Material accounting.** `materials_initial == remaining + consumed + released` every tick; consumption only at completion via `settle_reservation`; blocked completion changes nothing.
4. **Wage accounting.** `wage_initial == remaining + paid + released` every tick; one row per tick, paid once, nothing for suspended ticks; a crew of a different size is `Blocked([WorkforceCountMismatch])`.
5. **Workforce replacement.** `ReplaceWorker` requires the incoming person alive, free, present at `site`, not already in the project or another project's `labor_use`; the outgoing person must not be mid-tick; remaining rows transfer, and `reserved_slots`/`wage_initial`/`wage_remaining` are unchanged.
6. **Named-actor exclusivity.** One named worker per tick, across every store: a person in `labor_use` cannot also hold a pending/suspended action (regular `Work`), be in an active `OperationReceipt` personnel list, be an active service staff claimant, or be moving. Production labor has no actor identity, so a construction-claimed facility cannot also admit `Produce` that tick, and any future named production labor joins this set.
7. **Authority continuity.** `Authorize` records `authority_office`; completion and resume require an active titular or acting holder. If the named authorizer dies but the office has an active co-holder or an eligible temporary holder (AGENTS), work continues without interruption; only a vacant office yields `Interrupted(AuthorityUnavailable)`, and resume then needs a fresh `Authorize`.
8. **Ownership history.** The asset is declared with cause `construction:project:<id>` at `completed_at`, producing one `OwnershipRecord` sequence; custody/death/transfer appends to it.
9. **No v1 mutation.** `service_store` bytes and `version == 1` are untouched; all new semantics are additive under `v_next`. Receipts carry `rules_revision`, `ledger_before`, `ownership_sequence`, `phase_history_index`.

## 5. Five blueprints and the labor bootstrap

Quantities are scaled units (`Quantity` = 1/1000). Tier 0 needs **labor plus finite material only**; only the last tier consumes fuel, so the graph is acyclic.

| Blueprint | Materials | Labor ticks | Min workers | Wage/worker/tick | Fuel at completion | Grant |
|---|---|---|---|---|---|---|
| `shelter` | 24 000 timber | 4 | 2 | 25 | 0 | facility `shelter`, fixture actions 6/7/8, capacity 30 |
| `food_production` | 18 000 timber, 6 000 tools | 6 | 2 | 25 | 0 | facility `farm`, recipe food 5/tick, labor 5 |
| `market_depot` | 30 000 timber | 8 | 2 | 25 | 0 | facility `depot`, storage 60 000, **no service grant** |
| `fuel_extraction` | 36 000 timber | 12 | 3 | 25 | 0 | facility `well`, recipe fuel 2/tick, labor 4 |
| `parts_workshop` | 24 000 timber, 6 000 tools | 8 | 2 | 25 | 6 000 (versioned choice) | facility `workshop`, recipe parts 1/tick, labor 4, inputs fuel 1/tick |

Order: `labor + materials → {shelter, food, depot, fuel}` then
`fuel → parts_workshop`; no construction needs parts, so the workshop cannot
block the fuel path. `fuel_at_completion` is a **versioned blueprint parameter**,
not an invariant: the workshop's 6 000 is a scenario choice, and the scenario
owner reconciles the single finite-materials/renewable-access/fuel/parts chain
catalogue; these numbers remain proposals.

**Materials-chain boundary (explicit gap).** Timber and tools are a **finite,
bounded** host-declared opening stock with no refill, gathering or instant
transfer; the replenishable chain is **not** designed here and belongs to the
scenario owner's single chain catalogue. Exhausted stock stays `MaterialsShort`.

## 6. Replay, rollback and save ingress

- `World::transaction` gives atomic rollback: a blocked `Complete` or `Work` leaves reservations and paid rows exactly as before, with nothing created. `validate()` replays the §3 equalities every tick, `labor_ticks_done` against paid `WageRow`s, material rows against blueprint quantities, one live project per site, unique `ServiceId`s bound to existing facility assets at the recorded site, and recipe sources prefixed `construction:` outside `RESERVED_CAUSES`.
- Save ingress uses explicit-null witnesses as `explicit_service_store` does (world.rs:225-242); `RulesSnapshot` gains `blueprints` and `facility_service_grants`, so forged historical blueprints are rejected like forged historical service config. Receipts emit a `world_construction_phase:` marker mirroring `world_production_phase:` (production.rs:43-47).

## 7. Test specs (PROPOSED RED, expected but **not observed here**)

Files: `crates/fde-core/tests/world_construction{,_accounting,_lifecycle}.rs`
and `crates/fde-runtime/tests/construction_{scenario,replay}.rs`. Actions 6/7/8
are **daily_life-local examples**; fixtures extend `daily_life` config with
**no** `LaboratoryKind`. Every RED is a prediction, not an observation.

1. **Org-funded shelter reaches real service use.** Given org 1, account 2 with 24 000 timber and 9 000 credits, persons 1-3, office 1 held by person 1, site 1 evidence approved/connected at tick 10; When Propose→Authorize(office 1)→Reserve→HireLabor→Start(10, evidence)→Work(10..13)→Complete(14); Then asset `built:0000000000000001` owned by org 1, one definition at `version == v_next` **plus** three `ServiceBinding`/`ActionBinding` pairs, `assess_service(p1, 6).is_available() == true`, one 24 000 settlement row, wages 3×4×25 = 300 paid in `wage_resource`, leaving 8 700. PROPOSED RED: compile error (`propose_project`).
2. **Definition alone grants nothing.** With `ServiceBinding` rows absent: `assess_service(p1, 6)` yields a `ServiceAssessment` with `service_id == None` and `is_available() == false`; the test asserts struct fields, never a fabricated `Unavailable(...)` on a struct that is not one.
3. **No early benefit.** At tick 12 mid-build: `is_available() == false`, asset count 0, `production_usage(recipe, 12) == (0, 0)`, no `facility_services`.
4. **Unfunded (credit, not material).** Materials present, funder credits 200: `Blocked([Unfunded { required: 300, available: 200 }])` at HireLabor; status stays `MaterialsHeld`, equalities hold, ledger length unchanged.
5. **Missing material (physical, not credit).** Funder has 10 000 timber and ample credits: `Blocked([MaterialsShort { resource: timber, needed: 24_000, available: 10_000 }])` at Reserve; `materials_initial` stays 0, no wage rows.
6. **No labor, no route, site claimed.** Detained crew → `Blocked([MissingLabor { minimum: 2, available: 0 }])`; `connected: false` at Start/Resume → `Blocked([NoRoute { site: 1 }])`; a second project on the site → `Blocked([SiteClaimed])`; own claim never counts as `occupied`.
7. **Interruption and exact partial accounting.** Start(10), Work(10,11), Interrupt(12, `ParticipantDetained`): `labor_ticks_done == 2`, `wage_paid == 150`, `wage_remaining + wage_released == 150`, materials remaining 24 000; Resume(20), Work(20,21), Complete(22): `wage_paid == 300`, `wage_remaining == 0`, history `[Proposed, Authorized, MaterialsHeld, Building(10), Interrupted(12), Building(20), Completed(22)]`.
8. **Cancel pays completed labor only.** Cancel at 12: `wage_paid == 150`, `wage_released == 150`, `materials_released == 24 000`, no asset/service/recipe at tick 30, no wage row after cancel.
9. **Cross-site pay blocks atomically.** Worker 3's account is at site 2 while the project is at site 1: `Work` → `Blocked([CrossSitePay { worker: 3 }])`, `wage_paid` unchanged, the tick's row still reserved.
10. **Officer continuity, not automatic interruption.** The authorizer dies at 12 with an active co-holder or appointed temporary holder of office 1: the project is **not** interrupted and completes; with the office vacant it becomes `Interrupted(AuthorityUnavailable)` and Resume(20) requires a fresh `Authorize`.
11. **Workforce replacement and exclusivity.** Replacing person 2 with person 4 mid-build keeps `reserved_slots`, `wage_initial` and `wage_remaining`, transfers the remaining rows, and leaves person 2's paid wages intact; a 3-person crew against `reserved_slots == 2` is `Blocked([WorkforceCountMismatch])`; a person in a pending regular `Work` or another project's `labor_use` cannot join; a replayed `Work` pays nothing twice.
12. **Runtime production and replay closure.** Food completes at 14; tick 20 `Produce` with labor 5 yields 5 food and `production_usage(recipe, 20) == (5, 5)` with no duplicate asset; save at 22, deserialize, `validate()` passes, replay to 30 yields an identical canonical JSON hash with no duplicate material or wage rows.

## 8. Dependencies and file ownership

| Area | Proposed owner |
|---|---|
| `world/construction.rs` (new), `tests/world_construction*.rs` | construction worker |
| `fde-types` `ProjectId`/`BlueprintId`; `v_next` schema/service version assignment | **coordinator** |
| `world.rs` field/module hook/schema bump, `world/rules.rs` snapshot fields | **coordinator** shared contract |
| `services.rs` dynamic grant resolution + global `ServiceId` uniqueness | **coordinator** (crosses v1 semantics) |
| `production.rs` cause list extension to `construction:`; `economy.rs` `transfer_reserved` exposure | **coordinator** |
| `scenario.rs` fixtures **inside `daily_life` versioned config** (no new kind) | runtime worker |
| CLI/server passthrough, protocol docs; read-only project panel | host and UI workers |

## 9. Coordinator decisions required before implementation

1. Assign `v_next` for the World schema and the dynamic service/blueprint version, and add `fde-types` `ProjectId`/`BlueprintId` (allocator and ordering rules).
2. Dynamic services: separate `facility_services` store (recommended; preserves v1 bytes) or widen `validate_services`; expose `Economy::transfer_reserved` or accept release-then-transfer in one candidate.
3. Whether G17 freezes `SCHEMA_VERSION`; whether `RESERVED_CAUSES` becomes shared; whether completed facilities register a `CapacityPool` (capacity.rs:79); the scenario owner reconciles the chain catalogue and the parts fuel parameter.

## 10. Not claimed

No travel purse, outward/return travel or conserved travel cargo: Stage 2 travel
is separate and construction consumes only host-attested connectivity. No
replenishable materials chain, person-funded construction, new laboratory kind or
concrete `v_next`; production labor stays anonymous outside the named crew. No UI,
CLI, preview or test run is included, no RED was observed failing, nothing merged.
