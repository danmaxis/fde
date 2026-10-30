# Stage 2 construction packet (design only)

Status: **design packet, not implemented.** Stage 2 coding is gated behind the
pending v1 byte-for-byte freeze and G17
([recovery plan](2026-10-29-daily-life-recovery.md#stage-2--after-g17-before-simultaneous-ticks)).
No production code, contract, manifest or preview change accompanies this file.
Base: `84da46abb03626e76723a19ff374aa08998f42b6`.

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
| A stored definition must be `version == 1` with a real `type_name == "facility"` asset, non-empty `facility_kind`, an existing owner, and **non-empty** ordered action ids whose template has `requires_freedom`; `assess_service` returns `ServiceAssessment { service_id: Option<ServiceId>, availability }` with `is_available()` | [services.rs:344-369, 794-843](../../crates/fde-core/src/world/services.rs) |
| Assets are **bootstrap-only**: no `World::declare_asset`; `declare_asset` is used at `Tick::ZERO`, replay starts from `asset_bootstrap`, owners are **organizations only**. The only mid-run configuration precedent is `configure_operations` (validated replace + revision bump + snapshot) | [assets.rs:339-378](../../crates/fde-core/src/assets.rs), [48](../../crates/fde-core/src/world/assets.rs), [operations.rs:169-210](../../crates/fde-core/src/world/operations.rs) |
| Recipes need **no facility**; labor is aggregate per-recipe/per-tick; causes must avoid `shipment_`, `remote_contract_`, `operation:` | [production.rs:1-18, 41](../../crates/fde-core/src/world/production.rs) |
| Money primitives: `reserve`, `release`, `consume`, `transfer`; contracts are **goods-for-wage** period agreements requiring same location. All mutations are clone→apply→`validate`→commit; schema `12`; runtime records ordered `InputRecord`/`CausalEvent` | [economy.rs:1937, 2000, 2106, 2164, 2526](../../crates/fde-core/src/economy.rs), [world.rs:561, 970-981](../../crates/fde-core/src/world.rs), [lib.rs:394-417](../../crates/fde-runtime/src/lib.rs) |
| `LaboratoryKind` is a closed enum (`Standard`, `FuelShortage`, `Fde15`, `DailyLife`); **no new kind is approved**. Action ids 6/7/8 are **daily_life-local**; templates at 1341-1345 | [scenario.rs:116-122, 1306-1319](../../crates/fde-runtime/src/scenario.rs) |
| **No construction/blueprint/project/facility-install code exists** | `rg -i` over `crates/**/*.rs` |

The scenario builder's `ServiceDefinition` + `AssetRegistry` registration
therefore **cannot** be reused mid-run; that would break `ConfigurationLocked`
and the v1 snapshot meaning.

## 2. Proposed versioned state (new, core-owned)

New module `crates/fde-core/src/world/construction.rs`, one `World` field
`construction: construction::ConstructionStore`, `SCHEMA_VERSION` 12 → 13 with a
serde default plus explicit-null witness decoding (world.rs:245-249).
`ProjectId` and `BlueprintId` cross core/runtime/host, so they are **requested
as coordinator-owned `fde-types` additions** (AGENTS: shared IDs live in
`fde-types`), not module-local.

```rust
// requested in crates/fde-types/src/lib.rs
pub struct ProjectId(pub u64);  pub struct BlueprintId(pub u64);

pub struct BlueprintDefinition {
    pub version: u32, pub id: BlueprintId,   // version 1 in this packet
    pub name: String, pub site_kind: String, // opaque host token; no geometry
    pub materials: Vec<(ResourceId, Quantity)>, // ascending by ResourceId
    pub labor_ticks: u32, pub minimum_workers: u16, // both > 0
    pub wage_per_worker_tick: Quantity,      // paid per worked tick, per worker
    pub fuel_at_completion: Quantity,        // may be zero: bootstrap tier
    pub grant: FacilityGrant,
}
pub struct FacilityGrant {                    // physical facts only, no actions
    pub type_name: String, pub facility_kind: String, // "facility"; non-empty
    pub area_capacity: u32,                   // OperationalConfig asset role
    pub service: Option<ServiceGrant>,        // depot: None
    pub production: Option<RecipeSpec>,
}
pub struct ServiceGrant {                     // required when Some
    pub allowed_action_ids: Vec<u64>,         // ascending, non-empty
    pub allowed_action_kinds: Vec<ActionKind>,
    pub service_capacity: ServiceCapacity, pub staffing_minimum: u16,
}
pub struct RecipeSpec {                       // registered on completion
    pub source: String, pub output: ResourceId,
    pub output_capacity: Quantity, pub labor_capacity: Quantity,
    pub inputs: Vec<(ResourceId, Quantity)>,
}
pub enum ProjectStatus { Proposed, Authorized, MaterialsHeld, Building, Interrupted, Completed, Cancelled }

pub struct Project {
    pub id: ProjectId, pub blueprint: BlueprintId, pub funder: OrganizationId,
    pub site: LocationId, pub status: ProjectStatus,   // org-funded baseline
    pub proposed_at: Tick, pub authorized_at: Option<Tick>,
    pub started_at: Option<Tick>, pub completed_at: Option<Tick>,
    pub material_reservations: Vec<ReservationId>,     // exact, sorted
    pub wage_reservation: Option<ReservationId>,       // one per project
    pub wage_paid_to_date: Quantity, pub labor_ticks_done: u32,
    pub workers: Vec<PersonId>,                        // ascending, occupied
    pub contributions: Vec<Contribution>,              // no membership needed
    pub history: Vec<ProjectEvent>, pub interruption: Option<InterruptionCause>,
}
pub struct FacilityService { pub version: u32 /* 2 */, pub project: ProjectId,
    pub definition: ServiceDefinition, pub installed_at: Tick }
pub struct ConstructionStore {              // bootstrap: tick, rules_revision,
    pub bootstrap: ConstructionBootstrap,   // ledger_boundary, ownership_sequence,
    pub blueprints: Vec<BlueprintDefinition>,     // ascending
    pub projects: BTreeMap<ProjectId, Project>,
    pub facility_services: Vec<FacilityService>,  // globally unique ServiceId
    pub labor_use: Vec<LaborUse>,                 // (project, tick, worker)
    pub receipts: Vec<ConstructionReceipt>,       // append-only
}
```

`ServiceDefinition.version` stays `1` in `service_store` (frozen v1 bytes);
dynamic grants are `version: 2` in `construction.facility_services`.
`assess_service` resolves bootstrap first, then dynamic grants, with a global `ServiceId` uniqueness check (coordinator-owned, §8).

## 3. Commands, ordering and determinism

One `ConstructionInput { input_id, observed_at: Tick, source, proof, command }`,
mirroring `ProductionInput` (production.rs:183-191): `observed_at == self.tick`
is mandatory, `input_id` is idempotent (identical replay returns the stored
receipt; a different body under the same id is `ConflictingInput`), vectors are
ascending. `RegisterBlueprint` runs only via `with_bootstrap_blueprints` at tick
0 (same lock as `with_bootstrap_services`).

```rust
pub enum ConstructionCommand {
    Propose   { blueprint: BlueprintId, funder: OrganizationId, site: LocationId,
                evidence: HostSiteEvidence },
    Authorize { project: ProjectId, by: AccountOwner },
    Reserve   { project: ProjectId },
    HireLabor { project: ProjectId, workers: Vec<PersonId> },
    Start     { project: ProjectId }, Work { project: ProjectId, workers: Vec<PersonId> },
    Interrupt { project: ProjectId, cause: InterruptionCause },
    Resume    { project: ProjectId }, Cancel { project: ProjectId },
    Complete  { project: ProjectId },
}
pub struct HostSiteEvidence { pub approved: bool, pub connected: bool,
    pub occupied: bool, pub terrain: String, pub attested_at: Tick }
```

`HostSiteEvidence` is the host boundary: core checks only `attested_at == tick`
and `approved && connected && !occupied`; terrain strings are opaque. Core never
computes geometry, distance or route feasibility — missing connectivity is
`NoRoute`, never an estimate.

**Wage semantics (explicit).** `HireLabor` reserves `wage_per_worker_tick ×
labor_ticks × workers.len()` from the funder account in one reservation. Each
`Work` settles `wage_per_worker_tick × workers.len()` via one `transfer` row per
worker, cause `construction:project:<id>:wage:<tick>`, releasing that amount.
Paid ticks are irrevocable: `Cancel` after *k* worked ticks has paid *k* ticks and
releases only the remainder (`reserved == paid + released`). Generic
`create_contract` is **not** used: its goods-for-wage period and same-location
provider accounts cannot model per-worked-tick labor or interruption.

## 4. Transitions and invariants

| From | Command | To | Side effects |
|---|---|---|---|
| — | Propose | Proposed | history event only |
| Proposed | Authorize | Authorized | records authorizer; no money |
| Authorized | Reserve | MaterialsHeld | reserves exact materials at funder |
| MaterialsHeld | HireLabor | MaterialsHeld | reserves full wage budget; pays nothing |
| MaterialsHeld | Start | Building | site evidence, fuel stock, workers free |
| Building | Work | Building | +1 `labor_ticks_done`; pays that tick once |
| Building | Interrupt | Interrupted | releases worker occupancy, **keeps** reservations |
| Interrupted | Resume | Building | requires fresh site evidence |
| Building | Complete | Completed | atomic: consume materials/fuel, create asset, install service, register recipe |
| any unfinished | Cancel | Cancelled | releases remaining reservations; pays nothing further; no benefit |

Illegal source states return `InvalidConstructionState`, never a silent no-op;
invariants are enforced in `validate()` so saves and replays are checked:

1. **No early benefit.** Service, asset, recipe or stock exist only at `Completed`, which requires `labor_ticks_done == labor_ticks` and same-transaction material consumption.
2. **One asset per project.** Id is `built:{:016x}` of the project id; `AssetError::Duplicate` makes replay double-creation impossible.
3. **Material conservation.** `reserved + released + consumed == declared`; consumption happens once, at completion; blocked completion consumes nothing.
4. **Wage conservation.** `reserved == paid + released`; paid only for worked ticks, one row per worker per tick; interruption pays nothing; cancel pays completed labor only.
5. **Labor is consumed ticks, not stock.** Monotone, capped; `Work` requires `workers.len() >= minimum_workers`, all alive, free, present at `site`, unique per `(tick, person)`.
6. **Ownership history.** The asset is declared with cause `construction:project:<id>` at `completed_at`, producing one `OwnershipRecord` sequence; later custody/death/transfer appends to it.
7. **Custody/death.** A worker dying/detained/moving while `Building` yields `Interrupted` (history kept, reservations held). Loss of the authorizing officer yields `Interrupted` until an eligible officer re-authorizes.
8. **Independent participation.** Workers/contributors are `Person` accounts; no membership is required and they are paid per worked tick. Person-funded construction is a future extension, not this baseline.
9. **Determinism.** No wall time; integer `Tick`; `BTreeMap`; sorted vectors; receipts carry `rules_revision`, `ledger_before`, `ownership_sequence`, `phase_history_index`.
10. **No v1 mutation.** `service_store` bytes and `version == 1` are untouched; new semantics are additive and version 2.

## 5. Five blueprints and the labor bootstrap

Quantities are scaled units (`Quantity` = 1/1000). Tier 0 needs **labor plus finite material only**; only the last tier consumes fuel, so the graph is acyclic.

| Blueprint | Materials | Labor ticks | Min workers | Wage/worker/tick | Fuel at completion | Grant |
|---|---|---|---|---|---|---|
| `shelter` | 24 000 timber | 4 | 2 | 25 | 0 | facility `shelter`, service actions 6/7/8, capacity 30 |
| `food_production` | 18 000 timber, 6 000 tools | 6 | 2 | 25 | 0 | facility `farm`, recipe food 5/tick, labor 5 |
| `market_depot` | 30 000 timber | 8 | 2 | 25 | 0 | facility `depot`, storage 60 000, **no service grant** |
| `fuel_extraction` | 36 000 timber | 12 | 3 | 25 | 0 | facility `well`, recipe fuel 2/tick, labor 4 |
| `parts_workshop` | 24 000 timber, 6 000 tools | 8 | 2 | 25 | 6 000 | facility `workshop`, recipe parts 1/tick, labor 4, inputs fuel 1/tick |

Order: `labor + materials → {shelter, food, depot, fuel}` then
`fuel → parts_workshop`. No blueprint's own construction needs parts, so the
workshop cannot block the fuel path. Opening fuel is 0 by design;
`fuel_extraction` makes the first fuel with manual labor and `parts_workshop` is
its first consumer. `fuel_at_completion` is one-time, conserved, never per-tick.

**Materials-chain boundary (explicit gap).** Timber and tools are a **finite,
bounded** host-declared opening stock: no refill, gathering system or instant
transfer. Construction does not claim indefinite supply; the replenishable chain
(gathering/logging/recycling) is **not** designed here and is an open interface
owned by the recovery worker. Exhausted stock stays visibly `MaterialsShort`.

## 6. Replay, rollback and save ingress

- `World::transaction` gives atomic rollback: a blocked `Complete` leaves materials and wages reserved, labor ticks unchanged and no asset/service/recipe created — the shape of Stage 1's failed-authorization rollback.
- `validate()` replays reservations against blueprint quantities, one-time consumption, `labor_ticks_done` against `Work` records, wage rows against reservation releases, unique `ServiceId`s bound to existing facility assets at the recorded site, and recipe sources prefixed `construction:` outside `RESERVED_CAUSES`.
- Save ingress uses explicit-null witnesses (absent field = legacy default; explicit `null` = error), matching `explicit_service_store` (world.rs:225-242). `RulesSnapshot` gains `blueprints` and `facility_service_grants`, so earlier revisions are judged against the blueprints that existed then; forged historical blueprints are rejected like forged historical service config (Stage 1 precedent).
- Receipts emit a `world_construction_phase:` marker mirroring `world_production_phase:` (production.rs:43-47), keeping branch markers byte-stable.

## 7. Test specs (RED first, exact numbers)

Files: `crates/fde-core/tests/world_construction.rs`,
`world_construction_accounting.rs`, `world_construction_lifecycle.rs`,
`crates/fde-runtime/tests/construction_scenario.rs`, `construction_replay.rs`.
Fixture note: actions 6/7/8 are **daily_life-local**; fixtures extend the
versioned `daily_life` config, adding **no** `LaboratoryKind`.

1. **Org-funded shelter reaches real service use.** Given org 1, account 2 with 24 000 timber, 9 000 credits, persons 1-3, site 1 approved/connected at tick 10; When Propose→Authorize→Reserve→HireLabor→Start(10)→Work(10..13)→Complete(14); Then asset `built:0000000000000001` owned by org 1 at site 1, one version-2 service covering actions 6/7/8, `assess_service(p1, 6).is_available()`, one 24 000 material row, wage rows 3×4×25 = 300, credits 8 700. RED: compile error (`propose_project`).
2. **No early benefit.** At tick 12: `assess_service(p1, 6)` is `Unavailable(MissingBinding)`, asset count 0, `production_usage(recipe, 12)` is `(0, 0)`, no `facility_services`.
3. **Unfunded (credit, not material).** Materials present, funder credits 200: `Blocked([Unfunded { required: 300, available: 200 }])` at HireLabor; status stays `MaterialsHeld`, ledger length unchanged.
4. **Missing material (physical, not credit).** Funder has 10 000 timber and ample credits: `Blocked([MaterialsShort { resource: timber, needed: 24_000, available: 10_000 }])` at Reserve; no partial reservation, no wage reservation.
5. **No labor.** All persons `Detained`: `Blocked([MissingLabor { minimum: 2, available: 0 }])`; site not occupied; no asset, no wage reservation.
6. **No route / unapproved site.** `connected: false` at tick 10 yields `Blocked([NoRoute { site: 1 }])`; `approved: false` adds `SiteNotApproved { site: 1 }`; the attestation tick is recorded and no distance is computed.
7. **Interruption preserves reservations, pays worked ticks.** Start(10), Work(10,11), Interrupt(12, `ParticipantDetained`): `labor_ticks_done == 2`, both reservations held, workers released, wages 3×2×25 = 150; Resume(20), Work(20,21), Complete(22): wages total 300, none at 12-19, history `[Proposed, Authorized, MaterialsHeld, Building(10), Interrupted(12), Building(20), Completed(22)]`.
8. **Cancel pays completed labor only.** Cancel at 12 after two worked ticks: 150 paid, 150 released, 24 000 timber released, no asset/service/recipe at tick 30, no wage row after cancel.
9. **Custody/death.** The only authorizing officer dies at 12: project becomes `Interrupted` (`AuthorityUnavailable`), reservations kept; an already completed project's asset history is unchanged and no second asset appears.
10. **Idempotent input.** Replayed identical `Work` returns the same receipt sequence with no second labor tick or wage row; same `input_id`, different body returns `ConflictingInput`.
11. **Runtime: completion then real production.** Food blueprint completes at 14; tick 20 `Produce` with labor 5 yields 5 food, `production_usage(recipe, 20) == (5, 5)`, no duplicate asset or service.
12. **Replay closure.** Save at 22, deserialize, `validate()` passes; replay to 30 yields an identical canonical JSON hash, no duplicate material or wage rows.

Every spec begins with the observed RED (compile error or failing assertion), then the implementation; no assertion may be weakened to pass.

## 8. Dependencies and file ownership

| Area | Proposed owner |
|---|---|
| `world/construction.rs` (new), `tests/world_construction*.rs` | construction worker |
| `fde-types` `ProjectId`/`BlueprintId` additions | **coordinator** (shared IDs) |
| `world.rs` field/module hook/schema 13, `world/rules.rs` snapshot fields | **coordinator** shared contract |
| `services.rs` dynamic grant resolution + global `ServiceId` uniqueness | **coordinator** (crosses v1 semantics) |
| `production.rs` reserved-cause list extension to `construction:` | **coordinator** |
| `scenario.rs` fixtures **inside `daily_life` versioned config** (no new kind) | runtime worker |
| CLI/server passthrough, protocol docs; read-only project panel | host and UI workers, UI after core acceptance |

## 9. Coordinator decisions required before implementation

1. `fde-types` additions for `ProjectId`/`BlueprintId` (allocator and ordering rules).
2. Dynamic services: separate `facility_services` store (recommended; preserves v1 bytes) or widen `validate_services` to accept version 2 in place.
3. Whether G17 freezes `SCHEMA_VERSION`, forcing the construction bump into a post-G17 additive contract.
4. Whether `RESERVED_CAUSES` becomes shared or is extended by construction; whether completed facilities register a `CapacityPool` (capacity.rs:79); who owns the replenishable materials-chain interface (§5 gap).

## 10. Not claimed

No travel purse, outward/return journey execution or conserved travel cargo:
Stage 2 travel is a separate gate and construction consumes only host-attested
connectivity. Aggregate per-tick labor capacity inherits the production.rs
limitation outside construction's named-worker `labor_use`. No replenishable
materials chain, person-funded construction or new laboratory kind. No UI, CLI,
preview, implementation or test run is part of this packet; nothing is frozen,
pushed or merged, and Stage 2 remains blocked on the pending v1 freeze and G17.
