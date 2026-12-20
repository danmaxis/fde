//! Versioned single-writer simulation orchestration over the deterministic core.
//!
//! This provisional pipeline supports explicit status/import/transfer/need-rule
//! and host-resolved spatial and contract inputs, scheduled remote shipment
//! arrivals, scheduled maintenance, scheduled production, local contract
//! settlement, needs, bound
//! actions and logical journey progress. Governance and legal findings remain
//! open G07 work before the v1 compatibility freeze.
//!
//! Pipeline v1 advances exactly one checked tick: resolved status inputs first,
//! other inputs in acceptance order, due contract shipment arrivals in shipment
//! ID order, due maintenance jobs in maintenance ID order, due production
//! schedules in schedule ID order, due local contract
//! periods in contract ID order, needs for every
//! living person, automated
//! idle decisions/admissions in PersonId order, then preexisting activities,
//! preexisting logical journeys, World validation and atomic commit. A busy actor cannot select again on its
//! completion tick. Resuming reacquires reservations; progress starts next tick.
//! Failed commands produce audit rejections without domain mutation; invariant,
//! capacity or serialization failure discards the entire candidate tick.
//!
//! Enqueue emits a root event at the base tick and reports Queued. Step results
//! contain newly resolved tick events; the retained event feed also contains
//! acceptance roots. Exact retries return the current queued/resolved outcome
//! before checking clock/version preconditions. No accepted inputs or required
//! causal history are silently evicted. Configured bounds stop explicitly.
//!
//! Saves omit pause, pacing and profiler diagnostics. Loading is deliberately
//! conservative and potentially expensive: replay all accepted input boundaries
//! from the immutable scenario, then compare the entire typed canonical state
//! and SHA256 hash. This is validation/continuation, not event-log playback.
mod budget;
mod configuration;
pub mod cost;
mod history;
mod institutions;
mod justice;
mod maintenance;
mod operations;
mod planner;
mod prices;
mod prison;
mod regime;
mod scarcity;
mod scenario;
mod simul;
pub use simul::EvaluationOrder;
mod travel;
pub mod tuning;
pub use budget::{
    BUDGET_ESTIMATOR_VERSION, BudgetError, BudgetInputs, PhaseBound, TickBudget,
    estimate_tick_budget,
};
pub use configuration::{
    CONFIGURATION_METADATA_VERSION, ConfigurationKind, ConfigurationMetadata,
    ConfigurationParameter, ConfigurationSection, describe_configuration,
};
use history::History;
pub use institutions::{InstitutionCommand, InstitutionInput};
pub use justice::{JusticeCommand, JusticeInput};
pub use maintenance::MaintenanceSchedule;
pub use operations::{OperationCommand, OperationInput};
pub use planner::{
    LaneFunding, LaneRemittance, LaneTier, MAX_PLANNER_COOLDOWN, MAX_PLANNER_COVER_PERIODS,
    MAX_PLANNER_ORDERS, MAX_PLANNER_PERIOD, OpeningLane, PLANNER_VERSION, PlannerConfig,
    SupplyLane,
};
pub use prices::{
    BASE_MULTIPLIER, Band, MAX_BAND_PERIODS, MAX_PRICE_BANDS, MAX_PRICE_MARKETS,
    MAX_PRICE_MULTIPLIER, MAX_PRICE_PERIOD, Market, PRICES_VERSION, PriceConfig,
};
pub use prison::{
    Captive, Captives, Contraband, Expulsion, Expulsions, GangForm, GangJoin, Gangs, Good, Grudges,
    GuardHostage, Harder, HostageOwn, Hurt, Inside, Insiders, Jail, Jails, Leaves, Opening,
    OwnEscape, OwnFight, Parole, ParoleRecord, Paroles, Places, PrisonWork, Ransom, Recruit,
    Repair, Reported, ResistDraw, RiotDamage, Routine, Second, Security, SecurityClass, Smuggling,
    Solitary, Tunnel, Turned, Unrest, Weapon, Workshop,
};
pub use regime::allegiance::{
    Allegiance, Allowed, Answer, Away, Bar, Barred, Bars, Beating, Bent, BentCases, BentJustice,
    BentPolice, Breakaway, Breakaways, Broke, Capture, Clique, Controlled, Cooling, Coup, Coups,
    Credit, Divided, Doubts, Ear, Enlist, Extract, Favours, Feud, Feuds, Figure, Follows, Gain,
    Heat, Held, Holds, Inner, Inquiry, Kinds, Leak, LoyaltyTest, LoyaltyTests, Mark, Marked, Marks,
    Merger, Moves, Operative, Plant, Plot, Price, Protected, Punish, Recovers, Remerge, Seats,
    Shield, Shields, Silence, Takeover, Thresholds,
};
pub use regime::court::{Investigators, MAX_REGIME_INVESTIGATORS};
pub use regime::{
    CollectorStance, CollectorState, Conduct, CustodyRecord, Discipline, Disregard, Employer,
    Escape, Flight, GoodConduct, GrudgeHarm, HostageTerms, HostageWork, HostageWorkBy, Indenture,
    LeaderGate, LeaderTrait, Lender, MAX_REGIME_DUE_TICKS, MAX_REGIME_EMPLOYERS,
    MAX_REGIME_LENDERS, MAX_REGIME_LOANS, MAX_REGIME_MEASURES, MAX_REGIME_PERIOD,
    MAX_REGIME_POSITIONS, MAX_REGIME_RECOVERY_PROFILES, MAX_REGIME_RECOVERY_STEPS,
    MAX_REGIME_REPAYMENTS, Measure, Memory, Misconduct, OffenceRule, OrderKind, OverLimit, Pursuit,
    REGIME_VERSION, Reckoning, RecordLoss, RecoveryKind, RecoveryProfile, RecoveryStep, Refusal,
    RegimeConfig, Relation, RelationTerms, Resistance, Restitution, Strain, TaxRule, TaxSpending,
    Vacancies, Violence, WorkBound,
};
pub use scarcity::{
    SCARCITY_POPULATION, employer_places_per_tick, shop_stock_per_tick, two_employers,
    two_employers_with_supply, two_shops, two_shops_with_supply,
};
pub use scenario::{LaboratoryKind, LaboratoryOptions, LaboratorySpace, Scenario};
pub use travel::{MAX_DESTINATION_COOLDOWN, TRAVEL_POLICY_VERSION, TravelPolicy, TravelWallet};
pub use tuning::{TuningError, TuningMetadata, TuningParameter};

use std::collections::{BTreeMap, BTreeSet};

/// A person's current action kind, re-exported so a host can map every core
/// action exhaustively and fail to compile when the core adds one.
pub use fde_core::people::ActionKind;
/// The committed World type is public API: [`Runtime::world`] returns it and the
/// read-only step observer receives it. Re-exporting it lets a host name the
/// type without taking its own dependency on the core crate.
pub use fde_core::world::World;
use fde_core::{
    economy::{
        AccountId, AccountOwner, ContractEventKind, ContractId, EconomyError, ProductionPlan,
        RecipeId, ShipmentId, ShipmentStatus,
    },
    people::{ActivityKind, LegalStatus, LifeState, NeedConfig, PeopleError},
    world::{
        ContractCommand, ContractInput, CurrentPosition, HistorySegment, ProductionAvailability,
        ProductionBottleneck, ProductionCommand, ProductionEvidence, ProductionInput,
        ProductionOutcome, RelocationObservation, RouteEvidence, RouteObservation,
        StatusObservation, TravelOutcome, WorldError,
    },
};
use fde_profiler::{ProfileSnapshot, Profiler, ProfilerConfig};
use fde_types::{PersonId, Quantity, ResourceId, Tick};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

/// Schema, phase order and seed derivation strategy are independently explicit.
pub const SCHEMA_VERSION: u32 = 2;
pub const PIPELINE_VERSION: u32 = 1;
/// Pipeline v1 plus the Stage 2 travel phases. A run uses it exactly when its
/// scenario declares a [`TravelPolicy`]; v1 runs keep their exact bytes.
pub const TRAVEL_PIPELINE_VERSION: u32 = 2;
/// Pipeline v2 with the rules of loyalty in their fixed order: who is beside
/// whom, and who goes first among people. A run uses it exactly when its
/// regime declares an [`Allegiance`]; the others keep their exact bytes.
pub const ALLEGIANCE_PIPELINE_VERSION: u32 = 3;
pub const SEED_STRATEGY_VERSION: u32 = 1;

/// Optional host execution ceilings. These are not domain rules and never enter
/// canonical state, events, saves or hashes. None imposes no population cap.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ExecutionLimits {
    pub max_people: Option<usize>,
    pub max_automated_actors: Option<usize>,
}

impl ExecutionLimits {
    fn check(self, people: usize, actors: usize) -> Result<(), RuntimeError> {
        if self.max_people == Some(0) || self.max_automated_actors == Some(0) {
            return Err(RuntimeError::InvalidConfig);
        }
        if self.max_people.is_some_and(|limit| people > limit)
            || self
                .max_automated_actors
                .is_some_and(|limit| actors > limit)
        {
            return Err(RuntimeError::LimitExceeded);
        }
        Ok(())
    }
}

/// Versioned scenario tuning; invariants and hard implementation ceilings are
/// not configurable. Retention exhaustion stops the candidate tick, never trims.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct RuntimeConfig {
    pub version: u32,
    pub needs: NeedConfig,
    pub activity_mapping: BTreeMap<ActionKind, ActivityKind>,
    /// Actors whose idle decisions are automated. All living World's people
    /// still advance their core-managed needs, independently of this opt-in.
    pub actors: Vec<PersonId>,
    pub max_commands: usize,
    pub max_events: usize,
    pub max_pending: usize,
    pub max_step_n: u32,
    pub max_ticks: u64,
    /// Recurring production, run after commands and before needs. Omitted when
    /// empty so configurations without schedules keep their exact wire form.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub production: Vec<ProductionSchedule>,
    /// Recurring maintenance, run before production in the same phase and
    /// omitted when empty. A covered production schedule consumes the derived
    /// availability instead of its declared one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub maintenance: Vec<MaintenanceSchedule>,
    /// Stage 2 travel policy. Declaring one selects pipeline v2 for the run;
    /// omitted when absent so v1 configurations keep their exact wire form.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub travel: Option<TravelPolicy>,
    /// Pipeline v2: explicitly selected actor-owned wallets per site, used to
    /// rebind on arrival. Sorted by `(actor, site)`; omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub travel_wallets: Vec<TravelWallet>,
    /// Pipeline v2: the organization planner. Omitted when `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub planner: Option<PlannerConfig>,
    /// Pipeline v2: regional prices. Omitted when `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prices: Option<PriceConfig>,
    /// Pipeline v2: the regime table. Omitted when `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub regime: Option<RegimeConfig>,
    /// Pipeline v2: event retention. Omitted when `None` (every event is
    /// retained).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retention: Option<Retention>,
    /// The routes that lose shipments, and how often. Sorted and unique by
    /// (`from`, `to`), at most 64. A route not named here loses nothing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub route_losses: Vec<RouteLoss>,
    /// How a tick orders and applies what its rules decide. Apart from the
    /// version of the rules. Omitted while sequential, so every configuration
    /// written before the field existed keeps its exact wire form.
    #[serde(default, skip_serializing_if = "Pipeline::is_sequential")]
    pub pipeline: Pipeline,
}

/// How a tick orders and applies what its rules decide
/// (`docs/simul-tick-contract.md`). An unknown word is an error, never
/// sequential.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pipeline {
    /// Each rule reads what the one before wrote, in the fixed order.
    #[default]
    Sequential,
    /// The sequential tick, with people taken in an order drawn each tick.
    Shuffled,
    /// Every rule decides on the tick's frame and one writer commits.
    Simul,
}

impl Pipeline {
    fn is_sequential(&self) -> bool {
        *self == Self::Sequential
    }

    /// Whether this build can run the mode. A mode that cannot be run is
    /// refused by name, never run as another.
    fn is_built(self, config: &RuntimeConfig) -> bool {
        match self {
            Self::Sequential | Self::Shuffled => true,
            // The decisions of people only, until each family of rules is
            // done (plan, waves 4 and 5).
            Self::Simul => {
                config.regime.is_none()
                    && config.planner.is_none()
                    && config.prices.is_none()
                    && config.travel.is_none()
            }
        }
    }
}

pub const MAX_ROUTE_LOSSES: usize = 64;

/// Shipments travelling from `from` to `to` are lost at this rate, in parts
/// per million. Whether one is lost is drawn from the run's seed and the
/// shipment's id when it is due to arrive, so a run replays exactly.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RouteLoss {
    pub from: fde_core::economy::StockLocation,
    pub to: fde_core::economy::StockLocation,
    pub loss_ppm: u32,
}

/// Each actor's place in the tick's drawn order (`shuffled`).
pub(crate) type DrawnPlaces = BTreeMap<PersonId, usize>;

/// The permutation of `actors` for `tick`: the indexed draw's order, domain
/// `ORDER`, round 0. It depends on the seed, the tick and who the actors are.
fn drawn_places(seed: u64, tick: Tick, actors: &[PersonId]) -> Result<DrawnPlaces, RuntimeError> {
    let ids: Vec<u64> = actors.iter().map(|actor| actor.0).collect();
    let order =
        fde_core::draw::drawn_order(seed, tick.get(), fde_core::draw::domain::ORDER, 0, &ids)
            .map_err(|_| RuntimeError::InvalidConfig)?;
    Ok(order
        .into_iter()
        .enumerate()
        .map(|(place, id)| (PersonId(id), place))
        .collect())
}

/// `people` in the tick's order: as given without a drawn order, else by
/// place in it (somebody without a place last, by id).
pub(crate) fn in_tick_order(
    places: Option<&DrawnPlaces>,
    mut people: Vec<PersonId>,
) -> Vec<PersonId> {
    if let Some(places) = places {
        people.sort_by_key(|person| (places.get(person).copied().unwrap_or(usize::MAX), *person));
    }
    people
}

/// Admit one part of the tick's deciders: ascending ids, or the drawn order.
pub(crate) fn admit_part(
    world: &mut World,
    part: &[PersonId],
    drawn: bool,
) -> Result<Vec<fde_core::world::BoundActionResult>, fde_core::world::WorldError> {
    #[cfg(test)]
    admitted_parts::note(part);
    if drawn {
        world.admit_bound_actions_in_order(part)
    } else {
        world.admit_bound_actions(part)
    }
}

/// A number in 0..1,000,000 fixed by the run's seed and the shipment
/// (SplitMix64 over both).
fn loss_draw(seed: u64, shipment: ShipmentId) -> u32 {
    let mix = |value: u64| {
        let mut z = value.wrapping_add(0x9e37_79b9_7f4a_7c15);
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    };
    // Below a million, so it fits.
    (mix(mix(seed) ^ shipment.0) % 1_000_000) as u32
}

pub const MAX_RETENTION_TICKS: u64 = 10_000;

/// Every `seal_every_ticks`, events older than `keep_ticks` leave the retained
/// history as one sealed segment handed to the host. Nothing is discarded:
/// the canonical state keeps a digest chained over every sealed segment.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Retention {
    pub seal_every_ticks: u64,
    pub keep_ticks: u64,
    /// ADR-0007: at the same cadence, also checkpoint the World: its rows
    /// older than `keep_ticks` leave as a folded segment handed to the host,
    /// and an input older than that can no longer be resent. Omitted while
    /// false; the World of such a run is never checkpointed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fold_world: bool,
}

impl Retention {
    fn is_valid(&self) -> bool {
        (1..=MAX_RETENTION_TICKS).contains(&self.seal_every_ticks)
            && (1..=MAX_RETENTION_TICKS).contains(&self.keep_ticks)
    }
}

/// What has left the retained history so far.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sealed {
    /// Events sealed so far; also the id of the first retained event.
    pub events: u64,
    pub through_tick: Tick,
    /// `seal_digest` chained over every segment, lowercase hex.
    pub digest: String,
}

/// What has been folded out of the World so far.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Folded {
    /// Segments folded so far; also the World's checkpoint sequence.
    pub segments: u64,
    pub through_tick: Tick,
    /// `fold_digest` chained over every segment, lowercase hex.
    pub digest: String,
}

/// The rows one checkpoint folded out of the World, for the host's archive.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct FoldedSegment {
    pub segment: HistorySegment,
    pub digest: String,
}

/// The digest of a folded segment: SHA-256 over the previous segment's digest
/// (none for the first) and the segment in the value-ordered JSON the state
/// hash uses.
pub fn fold_digest(
    previous: Option<&str>,
    segment: &HistorySegment,
) -> Result<String, RuntimeError> {
    let mut out = HashWriter(Sha256::new());
    out.put(previous.unwrap_or_default().as_bytes());
    serde_json::to_writer(&mut out, &serde_json::to_value(segment)?)?;
    Ok(format!("{:x}", out.0.finalize()))
}

/// One sealed run of events, in id order, for the host's archive.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SealedSegment {
    pub first_event: u64,
    pub events: Vec<CausalEvent>,
    pub through_tick: Tick,
    pub digest: String,
}

/// The digest of a segment: SHA-256 over the previous segment's digest (none
/// for the first) and the segment's events in the value-ordered JSON the state
/// hash uses, comma separated.
pub fn seal_digest(previous: Option<&str>, events: &[CausalEvent]) -> Result<String, RuntimeError> {
    let mut out = HashWriter(Sha256::new());
    out.put(previous.unwrap_or_default().as_bytes());
    for (index, event) in events.iter().enumerate() {
        if index > 0 {
            out.put(b",");
        }
        serde_json::to_writer(&mut out, &serde_json::to_value(event)?)?;
    }
    Ok(format!("{:x}", out.0.finalize()))
}

/// One recurring abstract-producer run, due at `first_tick + k * every`. Each
/// run is a real receipted core production input; blocked runs are receipted
/// too. Access is host-declared availability (unknown is not denied) and is
/// never inferred from terrain, stocks or appearance. `maintenance` is the
/// host's declaration, used as-is only while no maintenance schedule covers
/// this id or before its first job; a covered schedule consumes the runtime's
/// derived maintenance state instead.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionSchedule {
    pub id: String,
    pub by: AccountOwner,
    pub account: AccountId,
    pub recipe: RecipeId,
    pub quantity: Quantity,
    pub labor: Quantity,
    pub first_tick: u64,
    pub every: u64,
    pub access: ProductionAvailability,
    pub maintenance: ProductionAvailability,
}

impl ProductionSchedule {
    fn due_at(&self, tick: u64) -> bool {
        tick >= self.first_tick && (tick - self.first_tick).is_multiple_of(self.every)
    }

    fn validate(&self, world: &World) -> bool {
        let economy = world.economy();
        !self.id.trim().is_empty()
            && self.id.trim() == self.id
            && self.first_tick > 0
            && self.every > 0
            && self.quantity > Quantity::ZERO
            && self.labor >= Quantity::ZERO
            && economy.recipes.contains_key(&self.recipe)
            && economy
                .accounts
                .get(&self.account)
                .is_some_and(|account| account.owner == self.by)
    }
}

impl RuntimeConfig {
    /// The pipeline this configuration runs under, fixed for the whole run.
    fn pipeline_version(&self) -> u32 {
        if self
            .regime
            .as_ref()
            .is_some_and(|regime| regime.allegiance.is_some())
        {
            return ALLEGIANCE_PIPELINE_VERSION;
        }
        // Pipeline v2 is the Stage 2 phases; each runs only when declared.
        if self.travel.is_some()
            || self.planner.is_some()
            || self.prices.is_some()
            || self.regime.is_some()
            || self.retention.is_some()
        {
            TRAVEL_PIPELINE_VERSION
        } else {
            PIPELINE_VERSION
        }
    }

    fn validate(&self, world: &World) -> Result<(), RuntimeError> {
        if self.version != 1
            || self.travel.is_some_and(|policy| !policy.is_valid())
            || !travel::wallets_are_valid(&self.travel_wallets, self.travel, &self.actors, world)
            || self
                .planner
                .as_ref()
                .is_some_and(|planner| !planner.is_valid(world))
            || self
                .prices
                .as_ref()
                .is_some_and(|prices| !prices.is_valid(world))
            || self
                .regime
                .as_ref()
                .is_some_and(|regime| !regime.is_valid(world))
            || self
                .retention
                .is_some_and(|retention| !retention.is_valid())
            || self.route_losses.len() > MAX_ROUTE_LOSSES
            || self
                .route_losses
                .windows(2)
                .any(|pair| (pair[0].from, pair[0].to) >= (pair[1].from, pair[1].to))
            || self
                .route_losses
                .iter()
                .any(|route| route.from == route.to || !(1..=1_000_000).contains(&route.loss_ppm))
            || self.actors.windows(2).any(|pair| pair[0] >= pair[1])
            || self
                .actors
                .iter()
                .any(|id| !world.people().contains_key(id))
            || self.max_commands == 0
            || self.max_commands > 10_000
            || self.max_events == 0
            || self.max_pending == 0
            || self.max_pending > 1_000
            || self.max_step_n == 0
            || self.max_step_n > 10_000
            || self.max_ticks == 0
            || self.max_ticks > 10_000
            || self
                .production
                .windows(2)
                .any(|pair| pair[0].id >= pair[1].id)
            || self.production.iter().any(|s| !s.validate(world))
            || self
                .maintenance
                .windows(2)
                .any(|pair| pair[0].id >= pair[1].id)
            || self
                .maintenance
                .iter()
                .any(|s| !s.validate(world, &self.production))
            || {
                // Each production schedule has at most one maintenance authority.
                let mut covered = BTreeSet::new();
                self.maintenance
                    .iter()
                    .flat_map(|schedule| schedule.covers.iter())
                    .any(|id| !covered.insert(id))
            }
            || world
                .action_config()
                .templates
                .iter()
                .any(|t| !self.activity_mapping.contains_key(&t.kind))
        {
            return Err(RuntimeError::InvalidConfig);
        }
        self.needs
            .validate()
            .map_err(|_| RuntimeError::InvalidConfig)?;
        // Preflight: retention must hold at least one declared tick.
        budget::check_retention(world, self)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RuntimeError {
    InvalidConfig,
    InvalidScenario,
    InvalidCommand,
    VersionConflict,
    CommandIdConflict,
    LimitExceeded,
    /// The explicit event budget cannot hold one tick of the scenario's
    /// versioned bound; it is refused, never enlarged.
    BudgetTooSmall {
        required: usize,
        available: usize,
    },
    Overflow,
    InvalidSnapshot,
    /// The configuration asks for a tick mode this build cannot run.
    UnsupportedPipeline(Pipeline),
    Serialization(String),
    World(WorldError),
}
impl std::fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for RuntimeError {}
impl From<WorldError> for RuntimeError {
    fn from(error: WorldError) -> Self {
        Self::World(error)
    }
}
impl From<serde_json::Error> for RuntimeError {
    fn from(error: serde_json::Error) -> Self {
        Self::Serialization(error.to_string())
    }
}

/// Host-resolved inputs. Status timestamps must target the next tick exactly.
/// Suspended service resumes only through an explicit ResumeAction input.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CommandPayload {
    Route {
        observation: RouteObservation,
    },
    StartTravel {
        actor: PersonId,
        route_id: String,
    },
    /// Host-authorized logical location fact, already resolved for authority
    /// and precedence outside the core. Never generated by the renderer.
    Relocation {
        observation: RelocationObservation,
    },
    Status {
        observation: StatusObservation,
    },
    Inject {
        account: AccountId,
        resource: ResourceId,
        amount: Quantity,
        cause: String,
    },
    Transfer {
        from: AccountId,
        to: AccountId,
        resource: ResourceId,
        amount: Quantity,
    },
    /// The acting collector of a private recovery profile carries out its
    /// steps, delays them or refuses.
    CollectorStance {
        profile: String,
        collector: PersonId,
        stance: CollectorStance,
    },
    /// The lender `lender` of the regime table loses its credit records:
    /// burnt books, a destroyed datacenter. It then knows only the loans its
    /// declared keepers remember, and the ones it makes from here on.
    LoseRecords {
        lender: String,
    },
    /// The court `court` of the regime table loses its records: the archive
    /// burns, the city it sat in is gone. A sentence of its that still
    /// waited to be carried out then lives only in the creditor's books and
    /// in the living members of the court; with neither it is gone too.
    LoseCourtRecords {
        court: fde_types::OrganizationId,
    },
    /// `person` belongs to `organization` besides their own from now on,
    /// in secret or openly, this loyal to it: an agent planted by the host.
    PlantAgent {
        person: PersonId,
        organization: fde_types::OrganizationId,
        secret: bool,
        loyalty: u8,
    },
    /// The place `location` is destroyed. Everybody known to be there dies,
    /// and so does anybody of unknown whereabouts who lives there; people
    /// elsewhere or on the road are spared. Every court and lender of the
    /// regime table whose members all lived there loses its records.
    DestroyLocation {
        location: fde_types::LocationId,
    },
    /// `person` leaves the servitude they entered on their own for the debt
    /// `obligation`. The debt grows again from here. Nobody leaves a
    /// servitude a court ordered.
    LeaveServitude {
        person: PersonId,
        obligation: u64,
    },
    /// `person` flees the servitude a court ordered them into for the debt
    /// `obligation`. They are out of reach and the debt grows again until
    /// they are brought back.
    FleeServitude {
        person: PersonId,
        obligation: u64,
    },
    /// A person takes up to `amount` from an account that is not theirs into
    /// one that is. Core records it as a robbery with a victim.
    Rob {
        robber: PersonId,
        from: AccountId,
        to: AccountId,
        resource: ResourceId,
        amount: Quantity,
    },
    SetNeeds {
        revision: u64,
        config: NeedConfig,
    },
    /// Audited travel-policy revision. Valid only in a pipeline v2 run, with
    /// `revision` exactly one past the current travel revision.
    SetTravelPolicy {
        revision: u64,
        policy: TravelPolicy,
    },
    /// Audited planner revision. Valid only in a pipeline v2 run that declared
    /// a planner, with `revision` exactly one past the current planner
    /// revision. Opening lanes are tick-zero history and may not change; a
    /// lane with a live contract keeps its contract identity, and the period
    /// is fixed while any contract is live.
    SetPlanner {
        revision: u64,
        config: PlannerConfig,
    },
    /// Audited price revision. Valid only in a run that declared prices, with
    /// `revision` exactly one past the current price revision. Markets keep
    /// their identity; bases, burn, bands and the period are revisable, and
    /// every market is repriced at once.
    SetPrices {
        revision: u64,
        config: PriceConfig,
    },
    /// Audited regime revision. Valid only in a run that declared a regime,
    /// with `revision` exactly one past the current regime revision.
    /// Employers keep their identity (id, account, resource); the period,
    /// payrolls, leaders, measures and work bounds are revisable and govern
    /// from each employer's next turn.
    SetRegime {
        revision: u64,
        /// Boxed: a whole table is far bigger than any other payload.
        config: Box<RegimeConfig>,
    },
    ResumeAction {
        actor: PersonId,
    },
    /// Host lane evidence for a declared planner supply lane (pipeline v2 with
    /// a planner). The latest observation replaces the previous one; the
    /// planner never synthesizes evidence.
    ObserveLane {
        lane_id: String,
        evidence: RouteEvidence,
    },
    /// Host-resolved contract input (creation, lifecycle, dispatch with route
    /// evidence, interruption). `observed_at` must be the tick it applies at.
    /// `SettleLocalPeriod` and `Arrive`, and their reserved input-ID prefixes,
    /// belong to the scheduler and are invalid here, so each has one authority.
    Contract {
        input: ContractInput,
    },
    /// Host-resolved justice input (case, evidence, transition, finding, order,
    /// office association), applied now or scheduled with `due`. The runtime
    /// resolves no verdict, accusation or authority; the core validates domain
    /// rules. The `justice:` input-ID prefix is reserved for the scheduler.
    Justice {
        input: JusticeInput,
    },
    /// Host-resolved aggregate operation (execute or cancel), applied now or
    /// scheduled with `due` into step 7. The runtime resolves no template,
    /// staffing or authority; the core validates domain rules. The
    /// `operation:` input-ID prefix is reserved for the scheduler.
    Operation {
        input: OperationInput,
    },
    /// Host-resolved governance, succession or institutional lifecycle change
    /// (formation, split, merge, dissolution, departure), applied now or
    /// scheduled with `due` into step 8, after due justice work. The runtime
    /// resolves no authorization or vote; the core validates domain rules. The
    /// `institution:` input-ID prefix is reserved for the scheduler.
    Institution {
        input: InstitutionInput,
    },
}

/// Acceptance order is assigned by enqueue, never by a caller or wall clock.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Command {
    pub schema_version: u32,
    pub command_id: String,
    pub expected_tick: Tick,
    pub expected_state_version: u64,
    pub epoch: u64,
    pub origin: String,
    pub payload: CommandPayload,
}
impl Command {
    pub fn new(id: &str, runtime: &Runtime, payload: CommandPayload) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            command_id: id.into(),
            expected_tick: runtime.world().tick(),
            expected_state_version: runtime.state_version(),
            epoch: runtime.canonical.epoch,
            origin: "host".into(),
            payload,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandStatus {
    Queued,
    Applied,
    Rejected,
}

/// Stable canonical reason classes. Debug World errors are secondary human
/// diagnostics, not the sole machine-readable reason for a rejected command.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReasonCode {
    Accepted,
    Applied,
    InvalidInput,
    DomainRejected,
    InsufficientResources,
    UnknownReference,
    ResourcePolicy,
    ArithmeticOverflow,
    ConflictingInput,
    Ineligible,
    Busy,
    NoCandidate,
    Selected,
    Progressed,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CommandOutcome {
    pub sequence: u64,
    pub status: CommandStatus,
    pub applied_tick: Option<Tick>,
    pub reason: ReasonCode,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct InputRecord {
    pub command: Command,
    pub accepted_at: Tick,
    pub outcome: CommandOutcome,
    pub root_event: u64,
}

/// JSON pointer to an exact changed leaf (including indexed array leaves). These
/// are read-only representations, never a mutation path into World.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StateChange {
    pub path: String,
    pub before: Value,
    pub after: Value,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CausalEvent {
    pub id: u64,
    pub tick: Tick,
    pub kind: String,
    pub actor: Option<PersonId>,
    pub caused_by: Vec<u64>,
    pub rule_id: String,
    pub inputs: Value,
    pub effects: Vec<StateChange>,
    pub reason_code: ReasonCode,
    pub message: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StepResult {
    pub tick: Tick,
    pub state_version: u64,
    pub events: Vec<CausalEvent>,
    pub changes: Vec<StateChange>,
    pub state_hash: String,
    /// The events this tick sealed out of the retained history, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sealed: Option<SealedSegment>,
    /// The rows this tick folded out of the World, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folded: Option<FoldedSegment>,
}

/// What one tick of an atomic batch sealed and folded. A host that writes
/// both archives appends `sealed` and then `folded` before the next tick's,
/// as it did with the full tick results.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TickArchives {
    pub sealed: Option<SealedSegment>,
    pub folded: Option<FoldedSegment>,
}

/// What an atomic batch sealed and folded, for a caller that keeps only the
/// archives ([`Runtime::step_n_atomic_archived`]): one entry, in tick order,
/// for each tick that archived something.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct BatchArchives {
    pub ticks: Vec<TickArchives>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct Canonical {
    schema_version: u32,
    pipeline_version: u32,
    seed_strategy_version: u32,
    seed: u64,
    epoch: u64,
    state_version: u64,
    needs_revision: u64,
    /// Applied `SetTravelPolicy` revisions; omitted while zero.
    #[serde(default, skip_serializing_if = "is_zero")]
    travel_revision: u64,
    /// Applied `SetPlanner` revisions; omitted while zero.
    #[serde(default, skip_serializing_if = "is_zero")]
    planner_revision: u64,
    /// Applied `SetPrices` revisions; omitted while zero.
    #[serde(default, skip_serializing_if = "is_zero")]
    prices_revision: u64,
    /// Applied `SetRegime` revisions; omitted while zero.
    #[serde(default, skip_serializing_if = "is_zero")]
    regime_revision: u64,
    world: World,
    config: RuntimeConfig,
    inputs: Vec<InputRecord>,
    pending: Vec<usize>,
    events: History<CausalEvent>,
    /// Actual admission event for every ongoing/suspended action.
    action_causes: BTreeMap<PersonId, u64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    travel_causes: BTreeMap<PersonId, u64>,
    /// Pipeline v2: tick of each actor's latest runtime destination decision,
    /// the base of the voluntary cooldown. Omitted when empty.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    travel_decided_at: BTreeMap<PersonId, Tick>,
    /// Pipeline v2: open trips away from home. Omitted when empty.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    travel_episodes: BTreeMap<PersonId, travel::TravelEpisode>,
    /// Pipeline v2: the planner's lane observations and commitments.
    #[serde(default, skip_serializing_if = "planner::PlannerState::is_empty")]
    planner: planner::PlannerState,
    /// Pipeline v2: each market's price multiplier while not the base.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    prices: prices::PriceState,
    /// Pipeline v2: what each employer has been rescued with so far.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    regime: regime::RegimeState,
    /// Pipeline v2: per bounded employer, the ledger row its revenue was
    /// counted through.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    regime_marks: regime::RegimeMarks,
    /// Pipeline v2: per employer with a declared queue, the worker hired last.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    regime_queue: regime::RegimeQueue,
    /// Who holds each private recovery profile's collector role, where a
    /// stance was taken. Omitted when empty.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    collectors: regime::CollectorStates,
    /// Lenders whose credit records were lost, and what is remembered.
    /// Omitted when empty.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    lost_records: regime::LostRecords,
    /// Courts whose records were lost, and when. Omitted when empty.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    court_records_lost: regime::CourtLosses,
    /// What each custody under way has been through. Omitted when empty.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    custody: regime::Custodies,
    /// Who has escaped custody as often as a table allowed. Omitted when
    /// empty.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    escapers: regime::Escapers,
    /// What each jail has been through. Omitted when empty.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    jails: prison::Jails,
    /// Guards held by people who broke out. Omitted when empty.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    captives: prison::Captives,
    /// Who an organization has a score with: a price owed or a mark.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    death_marks: regime::allegiance::Marks,
    /// Whom a leader is trying with an order only they know of.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    loyalty_tests: regime::allegiance::LoyaltyTests,
    /// What the world bars about somebody and was tried.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    bars: regime::allegiance::Bars,
    /// When something last showed of somebody taken for less loyal.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    doubts: regime::allegiance::Doubts,
    /// What organizations hold against each other that may cool.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    feuds: regime::allegiance::Feuds,
    /// The organizations founded by those who broke away, and from what.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    breakaways: regime::allegiance::Breakaways,
    /// The organizations out of which none may be founded, and since when
    /// that is on record.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    breakaway_denials: BTreeMap<fde_types::OrganizationId, Tick>,
    /// The coups tried, by the organization they were tried in.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    coups: regime::allegiance::Coups,
    /// The organizations controlled from inside, by whom and since when.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    holds: regime::allegiance::Holds,
    /// The cases a court's controller bent, and how.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    bent: regime::allegiance::BentCases,
    /// The cases a controlled police kept from the court or did not carry
    /// out, and for whom.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    shields: regime::allegiance::Shields,
    /// Who was expelled for another allegiance and awaits trial.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    expelled: prison::Expulsions,
    /// The protection money somebody told the court of.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    squeezes: prison::Squeezes,
    /// Who is out on parole. Omitted when empty.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    paroles: prison::Paroles,
    /// Places a host destroyed: whatever is seated there has stopped for
    /// good. Omitted when empty.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    razed: BTreeSet<fde_types::LocationId>,
    /// Pipeline v2: what retention has sealed out of `events`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sealed: Option<Sealed>,
    /// Pipeline v2: what `fold_world` has folded out of `world`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    folded: Option<Folded>,
    /// The runtime event that dispatched each pending contract shipment. Omitted
    /// when empty so scenarios without contracts keep their exact wire form.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    shipment_causes: BTreeMap<ShipmentId, u64>,
    /// Host-resolved justice items awaiting their due tick, each with the event
    /// that scheduled it. Omitted when empty, like the other cause cursors.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    justice_pending: BTreeMap<String, justice::PendingJustice>,
    /// Host-resolved operation items awaiting their due tick (step 7), each with
    /// the event that scheduled it. Omitted when empty.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    operation_pending: BTreeMap<String, operations::PendingOperation>,
    /// Host-resolved institutional items awaiting their due tick (step 8), each
    /// with the event that scheduled it. Omitted when empty.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    institution_pending: BTreeMap<String, institutions::PendingInstitution>,
    /// Latest scheduled maintenance job per maintenance schedule id. Omitted
    /// when empty so scenarios without maintenance keep their exact wire form.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    maintenance_jobs: BTreeMap<String, maintenance::MaintenanceJob>,
}

#[derive(Serialize, Deserialize)]
struct Save {
    scenario: Scenario,
    canonical: Canonical,
    state_hash: String,
}

/// Single writer. Deserialize is intentionally NOT implemented: restore checks
/// the complete canonical state by replaying the immutable scenario and inputs.
pub struct Runtime {
    original: Scenario,
    canonical: Canonical,
    running: bool,
    speed: u32,
    profiler: Profiler,
    limits: ExecutionLimits,
    /// Noncanonical operational state buffers. `spare_canonical` is the second
    /// buffer: a step clones the committed state into it, works there and swaps
    /// on success, so rollback keeps the committed state untouched while the
    /// copy reuses the previous tick's allocations. `world_view` is the World
    /// JSON of the committed state (the next tick's delta base and hash input),
    /// and `event_json` is the value-ordered JSON of every retained event, so
    /// neither the delta nor the hash re-serializes escaped history. None of
    /// these ever enter canonical state, saves, hashes or input logs.
    spare_canonical: Option<Canonical>,
    world_view: Option<Value>,
    event_json: Vec<u8>,
    event_json_count: usize,
    /// Diagnosis under `simul`, off unless asked: the hash of the World after
    /// each phase of the last tick. Never canonical.
    phase_hashes_on: bool,
    phase_hashes: Vec<(&'static str, String)>,
    /// Diagnosis under `simul`, off unless asked: the order in which the
    /// decisions phase asks people for their proposals. Never saved, never
    /// part of the scenario, never hashed.
    evaluation_order: EvaluationOrder,
}

impl Runtime {
    /// Ask for the hash of the World after each phase of a `simul` tick
    /// (diagnosis; it costs one rendering of the World a phase).
    pub fn set_phase_hashes(&mut self, on: bool) {
        self.phase_hashes_on = on;
        self.phase_hashes.clear();
    }

    /// Choose the order in which a `simul` tick asks people for their
    /// proposals (diagnosis; off by default, not saved, not part of the
    /// scenario, and ignored outside `simul`). Only the order of asking
    /// changes: the arbitration, the order of the tick, the events and the
    /// commit stay as they are.
    pub fn set_evaluation_order(&mut self, order: EvaluationOrder) {
        self.evaluation_order = order;
    }

    /// The hashes of the last `simul` tick, if asked for: after the frame was
    /// built, after the commit, after needs advanced, and after activities
    /// and journeys progressed.
    pub fn phase_hashes(&self) -> &[(&'static str, String)] {
        &self.phase_hashes
    }

    fn note_phase(
        &self,
        told: &mut Vec<(&'static str, String)>,
        phase: &'static str,
        candidate: &Canonical,
    ) -> Result<(), RuntimeError> {
        if self.phase_hashes_on && candidate.config.pipeline == Pipeline::Simul {
            let mut out = HashWriter(Sha256::new());
            serde_json::to_writer(&mut out, &candidate.world)?;
            told.push((phase, format!("{:x}", out.0.finalize())));
        }
        Ok(())
    }

    pub fn new(scenario: Scenario) -> Result<Self, RuntimeError> {
        Self::new_epoch(scenario, 0)
    }

    pub fn new_with_limits(
        scenario: Scenario,
        limits: ExecutionLimits,
    ) -> Result<Self, RuntimeError> {
        limits.check(scenario.world.people().len(), scenario.config.actors.len())?;
        let mut runtime = Self::new(scenario)?;
        runtime.limits = limits;
        Ok(runtime)
    }

    pub fn configure_execution_limits(
        &mut self,
        limits: ExecutionLimits,
    ) -> Result<(), RuntimeError> {
        limits.check(self.world().people().len(), self.config().actors.len())?;
        self.limits = limits;
        Ok(())
    }

    /// Check host limits before generating a potentially large laboratory.
    pub fn laboratory(
        seed: u64,
        options: LaboratoryOptions,
        limits: ExecutionLimits,
    ) -> Result<Self, RuntimeError> {
        limits.check(options.population, options.population)?;
        Self::new_with_limits(Scenario::laboratory_with_options(seed, options)?, limits)
    }

    pub fn spatial_laboratory(
        seed: u64,
        options: LaboratoryOptions,
        limits: ExecutionLimits,
    ) -> Result<Self, RuntimeError> {
        limits.check(options.population, options.population)?;
        let count = u64::try_from(options.population).map_err(|_| RuntimeError::InvalidScenario)?;
        i64::try_from(count)
            .ok()
            .and_then(|count| count.checked_mul(100_000))
            .filter(|_| count > 0)
            .ok_or(RuntimeError::InvalidScenario)?;
        let space = LaboratorySpace {
            source: "generated.v1".into(),
            market: Some(fde_types::LocationId(1)),
            locations: (1..=count)
                .map(|id| (PersonId(id), fde_types::LocationId(1)))
                .collect(),
        };
        Self::new_with_limits(
            Scenario::laboratory_with_space(seed, options, space)?,
            limits,
        )
    }

    fn new_epoch(scenario: Scenario, epoch: u64) -> Result<Self, RuntimeError> {
        if !scenario.config.pipeline.is_built(&scenario.config) {
            return Err(RuntimeError::UnsupportedPipeline(scenario.config.pipeline));
        }
        scenario.validate()?;
        Ok(Self {
            canonical: Canonical {
                schema_version: SCHEMA_VERSION,
                pipeline_version: scenario.config.pipeline_version(),
                seed_strategy_version: SEED_STRATEGY_VERSION,
                seed: scenario.seed,
                epoch,
                state_version: 0,
                needs_revision: 0,
                travel_revision: 0,
                planner_revision: 0,
                prices_revision: 0,
                regime_revision: 0,
                world: scenario.world.clone(),
                config: scenario.config.clone(),
                inputs: vec![],
                pending: vec![],
                events: History::default(),
                action_causes: BTreeMap::new(),
                travel_causes: BTreeMap::new(),
                travel_decided_at: BTreeMap::new(),
                travel_episodes: BTreeMap::new(),
                planner: planner::PlannerState::opening(scenario.config.planner.as_ref()),
                prices: prices::PriceState::new(),
                regime: regime::RegimeState::new(),
                regime_marks: regime::RegimeMarks::new(),
                regime_queue: regime::RegimeQueue::new(),
                collectors: regime::CollectorStates::new(),
                lost_records: regime::LostRecords::new(),
                court_records_lost: regime::CourtLosses::new(),
                custody: regime::Custodies::new(),
                escapers: regime::Escapers::new(),
                jails: prison::Jails::new(),
                captives: prison::Captives::new(),
                death_marks: regime::allegiance::Marks::new(),
                loyalty_tests: regime::allegiance::LoyaltyTests::new(),
                bars: regime::allegiance::Bars::new(),
                doubts: regime::allegiance::Doubts::new(),
                feuds: regime::allegiance::Feuds::new(),
                breakaways: regime::allegiance::Breakaways::new(),
                breakaway_denials: BTreeMap::new(),
                coups: regime::allegiance::Coups::new(),
                holds: regime::allegiance::Holds::new(),
                bent: regime::allegiance::BentCases::new(),
                shields: regime::allegiance::Shields::new(),
                expelled: prison::Expulsions::new(),
                squeezes: prison::Squeezes::new(),
                paroles: prison::Paroles::new(),
                razed: BTreeSet::new(),
                sealed: None,
                folded: None,
                shipment_causes: BTreeMap::new(),
                justice_pending: BTreeMap::new(),
                operation_pending: BTreeMap::new(),
                institution_pending: BTreeMap::new(),
                maintenance_jobs: BTreeMap::new(),
            },
            original: scenario,
            limits: ExecutionLimits::default(),
            running: false,
            speed: 1,
            profiler: Profiler::new(ProfilerConfig::default())
                .map_err(|_| RuntimeError::InvalidConfig)?,
            spare_canonical: None,
            world_view: None,
            event_json: Vec::new(),
            event_json_count: 0,
            phase_hashes_on: false,
            phase_hashes: Vec::new(),
            evaluation_order: EvaluationOrder::Normal,
        })
    }

    pub fn world(&self) -> &World {
        &self.canonical.world
    }
    /// Lenders whose credit records were lost, and what is remembered.
    pub fn lost_records(&self) -> &regime::LostRecords {
        &self.canonical.lost_records
    }
    /// What each custody under way has been through, by case id.
    pub fn custody(&self) -> &regime::Custodies {
        &self.canonical.custody
    }
    /// The places a host destroyed.
    pub fn razed(&self) -> &BTreeSet<fde_types::LocationId> {
        &self.canonical.razed
    }
    /// How closely `person` is held, by the record of their custodies.
    pub fn security_class(&self, person: PersonId) -> prison::SecurityClass {
        regime::class_of(&self.canonical, person)
    }
    /// What each jail has been through.
    pub fn jails(&self) -> &prison::Jails {
        &self.canonical.jails
    }
    /// Guards held by people who broke out.
    /// Who an organization has a score with: a price owed or a mark.
    pub fn death_marks(&self) -> &regime::allegiance::Marks {
        &self.canonical.death_marks
    }
    /// Whom a leader is trying with an order only they know of, by the
    /// organization he leads.
    pub fn loyalty_tests(&self) -> &regime::allegiance::LoyaltyTests {
        &self.canonical.loyalty_tests
    }
    /// What the world bars about somebody and was tried, by person.
    pub fn bars(&self) -> &regime::allegiance::Bars {
        &self.canonical.bars
    }
    /// When something last showed of somebody taken for less loyal, by who
    /// is taken for it and by whom.
    pub fn doubts(&self) -> &regime::allegiance::Doubts {
        &self.canonical.doubts
    }
    /// What organizations hold against each other that may cool.
    pub fn feuds(&self) -> &regime::allegiance::Feuds {
        &self.canonical.feuds
    }
    /// The organizations founded by those who broke away, and from what.
    pub fn breakaways(&self) -> &regime::allegiance::Breakaways {
        &self.canonical.breakaways
    }
    /// The organizations that denied a founding out of them, and the tick
    /// it was first recorded.
    pub fn breakaway_denials(&self) -> &BTreeMap<fde_types::OrganizationId, Tick> {
        &self.canonical.breakaway_denials
    }

    /// The coups tried, by the organization they were tried in.
    pub fn coups(&self) -> &regime::allegiance::Coups {
        &self.canonical.coups
    }
    /// The organizations controlled from inside, by whom and since when.
    pub fn holds(&self) -> &regime::allegiance::Holds {
        &self.canonical.holds
    }
    /// The cases a court's controller bent, and how.
    pub fn bent(&self) -> &regime::allegiance::BentCases {
        &self.canonical.bent
    }

    /// The cases a controlled police kept from the court or did not carry
    /// out, and for whom.
    pub fn shields(&self) -> &regime::allegiance::Shields {
        &self.canonical.shields
    }

    /// Who was expelled for another allegiance and awaits trial.
    pub fn expelled(&self) -> &prison::Expulsions {
        &self.canonical.expelled
    }
    pub fn captives(&self) -> &prison::Captives {
        &self.canonical.captives
    }
    /// Who is out on parole.
    pub fn paroles(&self) -> &prison::Paroles {
        &self.canonical.paroles
    }
    /// Who has escaped custody as often as a table allowed.
    pub fn escapers(&self) -> &regime::Escapers {
        &self.canonical.escapers
    }
    /// Courts whose records were lost, and the tick of the loss.
    pub fn court_records_lost(&self) -> &regime::CourtLosses {
        &self.canonical.court_records_lost
    }
    pub fn scenario(&self) -> &Scenario {
        &self.original
    }
    pub fn state_version(&self) -> u64 {
        self.canonical.state_version
    }
    /// Current save/reset identity for optimistic command envelopes.
    pub fn epoch(&self) -> u64 {
        self.canonical.epoch
    }
    /// Current audited configuration, not the original scenario's template.
    pub fn config(&self) -> &RuntimeConfig {
        &self.canonical.config
    }
    pub fn pipeline_version(&self) -> u32 {
        self.canonical.pipeline_version
    }
    /// How this run's ticks order and apply what their rules decide.
    pub fn pipeline(&self) -> Pipeline {
        self.canonical.config.pipeline
    }
    pub fn travel_revision(&self) -> u64 {
        self.canonical.travel_revision
    }
    pub fn planner_revision(&self) -> u64 {
        self.canonical.planner_revision
    }
    pub fn prices_revision(&self) -> u64 {
        self.canonical.prices_revision
    }
    pub fn regime_revision(&self) -> u64 {
        self.canonical.regime_revision
    }
    /// Each market's current price multiplier in percent; a market at its
    /// base price has no entry.
    pub fn price_multipliers(&self) -> &BTreeMap<String, u32> {
        &self.canonical.prices
    }
    pub fn needs_revision(&self) -> u64 {
        self.canonical.needs_revision
    }
    /// What retention has sealed so far; `None` before the first segment.
    pub fn sealed(&self) -> Option<&Sealed> {
        self.canonical.sealed.as_ref()
    }
    /// What `fold_world` has folded out of the World so far; `None` before
    /// the first segment.
    pub fn folded(&self) -> Option<&Folded> {
        self.canonical.folded.as_ref()
    }
    /// The retained events: all of them, or the window after the sealed ones.
    pub fn events(&self) -> &[CausalEvent] {
        self.canonical.events.as_slice()
    }
    /// Versioned upper bound for one tick of the current world and config.
    pub fn tick_budget(&self) -> Result<TickBudget, RuntimeError> {
        Ok(estimate_tick_budget(
            &self.canonical.world,
            &self.canonical.config,
        )?)
    }
    /// The retained events in order, read in place. Unlike
    /// [`Runtime::events`] it never builds a contiguous copy of the history.
    pub fn events_iter(&self) -> impl DoubleEndedIterator<Item = &CausalEvent> + '_ {
        self.canonical.events.iter()
    }
    pub fn input_log(&self) -> &[InputRecord] {
        &self.canonical.inputs
    }
    pub fn pause(&mut self) {
        self.running = false;
    }
    pub fn resume(&mut self) {
        self.running = true;
    }
    pub fn is_running(&self) -> bool {
        self.running
    }
    pub fn speed(&self) -> u32 {
        self.speed
    }
    /// Integer pacing hint only; callers arrange real-time invocation.
    pub fn set_speed(&mut self, ticks_per_second: u32) -> Result<(), RuntimeError> {
        if !(1..=1_000).contains(&ticks_per_second) {
            return Err(RuntimeError::InvalidConfig);
        }
        self.speed = ticks_per_second;
        Ok(())
    }
    pub fn set_profiler_enabled(&mut self, enabled: bool) {
        self.profiler.set_enabled(enabled);
    }
    /// Replace diagnostic configuration and clear its buffers, validating the
    /// replacement before touching the current profiler. Canonical state,
    /// running and pacing controls are unchanged, including on invalid input.
    /// Process sampling is opt-in and occurs after `whole_tick` is finished:
    /// that label excludes OS sampling overhead. Profiler-crate overhead
    /// characterization is not runtime acceptance evidence.
    pub fn configure_profiler(&mut self, config: ProfilerConfig) -> Result<(), RuntimeError> {
        let profiler = Profiler::new(config).map_err(|_| RuntimeError::InvalidConfig)?;
        self.profiler = profiler;
        Ok(())
    }
    pub fn reset_profiler(&mut self) {
        self.profiler.reset();
    }
    pub fn profile_snapshot(&self) -> ProfileSnapshot {
        self.profiler.snapshot()
    }

    pub fn reset(&mut self, seed: u64) -> Result<(), RuntimeError> {
        let scenario = self.original.reseed(seed)?;
        self.reset_scenario(scenario)
    }

    /// Population changes create a new laboratory epoch, never edit a live World.
    pub fn reset_laboratory(&mut self, seed: u64, population: usize) -> Result<(), RuntimeError> {
        self.validate_laboratory_population(population)?;
        let scenario = self.original.resize(seed, population)?;
        self.reset_scenario(scenario)
    }

    pub fn reset_laboratory_with_space(
        &mut self,
        seed: u64,
        population: usize,
        space: LaboratorySpace,
    ) -> Result<(), RuntimeError> {
        self.validate_laboratory_population(population)?;
        let scenario = self
            .original
            .resize_with_space(seed, population, Some(space))?;
        self.reset_scenario(scenario)
    }

    /// Validated kind reset: rebuilds the named built-in fixture at `population`
    /// through the same reset path as a same-kind reset, so the epoch advances
    /// exactly once, the profiler window and configuration are carried over and
    /// the execution limits are kept. A kind cannot silently replace a custom
    /// scenario, and a space it cannot carry is the runtime's typed
    /// `InvalidScenario`. The new fixture is built completely before the live
    /// runtime is touched, so a rejection leaves the runtime byte-identical.
    ///
    /// The same kind keeps this scenario's declared tuning, like
    /// `reset_laboratory`; another kind takes that fixture's own declared tuning,
    /// because the old rules describe a different world.
    pub fn reset_laboratory_kind(
        &mut self,
        kind: LaboratoryKind,
        seed: u64,
        population: usize,
        space: Option<LaboratorySpace>,
    ) -> Result<(), RuntimeError> {
        if !self.original.laboratory {
            return Err(RuntimeError::InvalidScenario);
        }
        self.validate_laboratory_population(population)?;
        let scenario = if kind == self.original.laboratory_kind {
            match space {
                Some(space) => self
                    .original
                    .resize_with_space(seed, population, Some(space))?,
                // A same-kind reset keeps the host space it already declares.
                None => self.original.resize(seed, population)?,
            }
        } else {
            // Event retention is a host setting, not part of a kind: it
            // survives the swap as it survives a reseed or a resize.
            let mut scenario = Scenario::laboratory_of_kind(
                kind,
                seed,
                LaboratoryOptions {
                    population,
                    // The household rule belongs to the host, not the kind.
                    household_size: self
                        .original
                        .laboratory_options
                        .map_or(0, |options| options.household_size),
                },
                space,
            )?;
            scenario.config.retention = self.original.config.retention;
            scenario
        };
        self.reset_scenario(scenario)
    }

    pub fn validate_laboratory_population(&self, population: usize) -> Result<(), RuntimeError> {
        if population == 0 {
            return Err(RuntimeError::InvalidScenario);
        }
        self.limits
            .check(population, self.original.automated_count_at(population)?)
    }

    fn reset_scenario(&mut self, mut scenario: Scenario) -> Result<(), RuntimeError> {
        // Applied tuning becomes the immutable starting configuration of the
        // next epoch. A different fixture kind supplies its own tuning rules.
        // Unapplied commands remain in the old epoch and are never carried over.
        if scenario.laboratory_kind == self.original.laboratory_kind {
            scenario.config.needs = self.canonical.config.needs.clone();
        }
        self.limits
            .check(scenario.world.people().len(), scenario.config.actors.len())?;
        let epoch = self
            .canonical
            .epoch
            .checked_add(1)
            .ok_or(RuntimeError::Overflow)?;
        let mut next = Self::new_epoch(scenario, epoch)?;
        next.limits = self.limits;
        std::mem::swap(&mut next.profiler, &mut self.profiler);
        *self = next;
        Ok(())
    }

    /// Exact retry lookup precedes all optimistic/epoch checks. The current
    /// outcome is returned (queued until resolved, then the immutable result).
    pub fn enqueue(&mut self, command: Command) -> Result<CommandOutcome, RuntimeError> {
        if let Some(record) = self
            .canonical
            .inputs
            .iter()
            .find(|r| r.command.command_id == command.command_id)
        {
            return if record.command == command {
                Ok(record.outcome.clone())
            } else {
                Err(RuntimeError::CommandIdConflict)
            };
        }
        if command.schema_version != SCHEMA_VERSION
            || command.command_id.trim().is_empty()
            || command.command_id.len() > 128
            || command.origin.trim().is_empty()
            || command.origin.len() > 128
        {
            return Err(RuntimeError::InvalidCommand);
        }
        if command.expected_tick != self.world().tick()
            || command.expected_state_version != self.state_version()
            || command.epoch != self.canonical.epoch
        {
            return Err(RuntimeError::VersionConflict);
        }
        if self.canonical.inputs.len() >= self.canonical.config.max_commands
            || self.canonical.pending.len() >= self.canonical.config.max_pending
        {
            return Err(RuntimeError::LimitExceeded);
        }
        let mut candidate = self.canonical.clone();
        let sequence = u64::try_from(candidate.inputs.len()).map_err(|_| RuntimeError::Overflow)?;
        let root_event = emit(
            &mut candidate,
            EventSpec {
                kind: "command_accepted",
                actor: None,
                causes: vec![],
                rule: "runtime.command.accept.v1",
                inputs: serde_json::to_value(&command)?,
                effects: vec![],
                reason: ReasonCode::Accepted,
                message: "Queued, not yet applied".into(),
            },
        )?;
        let outcome = CommandOutcome {
            sequence,
            status: CommandStatus::Queued,
            applied_tick: None,
            reason: ReasonCode::Accepted,
        };
        candidate.pending.push(candidate.inputs.len());
        candidate.inputs.push(InputRecord {
            command,
            accepted_at: candidate.world.tick(),
            outcome: outcome.clone(),
            root_event,
        });
        self.canonical = candidate;
        // The acceptance root is a retained event like any other: keep the
        // noncanonical hash cache aligned so a later tick never re-renders it.
        self.refresh_event_json()?;
        Ok(outcome)
    }

    /// Re-align the event JSON cache with the committed canonical history.
    fn refresh_event_json(&mut self) -> Result<(), RuntimeError> {
        let missing = self
            .canonical
            .events
            .suffix(self.event_json_count)
            .ok_or(RuntimeError::InvalidSnapshot)?;
        self.append_event_json(&missing)
    }

    /// Render `new_events` — exactly the events missing from the cache — into
    /// the cached value-ordered JSON.
    fn append_event_json(&mut self, new_events: &[CausalEvent]) -> Result<(), RuntimeError> {
        let mut appended = Vec::new();
        for event in new_events {
            if !self.event_json.is_empty() || !appended.is_empty() {
                appended.push(b',');
            }
            cost::record_event_view();
            serde_json::to_writer(&mut appended, &serde_json::to_value(event)?)?;
        }
        self.event_json.extend_from_slice(&appended);
        self.event_json_count = self.event_json_count.saturating_add(new_events.len());
        Ok(())
    }

    pub fn pump_tick(&mut self) -> Result<Option<StepResult>, RuntimeError> {
        self.pump_tick_observed(&mut |_| {})
    }

    /// Same one-tick cadence advance as [`Runtime::pump_tick`], plus the
    /// read-only observer: exactly one sample when a tick commits, none while
    /// paused or when the tick is refused. The observer is never canonical state
    /// and never mutates.
    pub fn pump_tick_observed(
        &mut self,
        observer: &mut impl FnMut(&World),
    ) -> Result<Option<StepResult>, RuntimeError> {
        if !self.running {
            return Ok(None);
        }
        // `step` swaps the validated candidate into canonical only on success,
        // so this sample is the committed post-tick World. A refusal returns
        // before the observer runs.
        let result = self.step()?;
        observer(&self.canonical.world);
        Ok(Some(result))
    }

    /// Explicit stepping works even when paused. Each tick is atomic; a batch
    /// commits prior successful ticks if a later tick exhausts retention.
    pub fn step_n(&mut self, count: u32) -> Result<Vec<StepResult>, RuntimeError> {
        if count == 0 || count > self.canonical.config.max_step_n {
            return Err(RuntimeError::LimitExceeded);
        }
        (0..count).map(|_| self.step()).collect()
    }

    /// All-or-nothing control batch, unlike the intentionally partial `step_n`.
    /// On error restore the owned typed canonical state, including pending
    /// inputs, outcomes, events and causal links. Diagnostics may retain actual
    /// attempted work. Running and speed controls are never changed.
    pub fn step_n_atomic(&mut self, count: u32) -> Result<Vec<StepResult>, RuntimeError> {
        self.step_n_atomic_sampled(count, |_| ())
            .map(|(results, _)| results)
    }

    /// [`Runtime::step_n_atomic`] plus a read-only per-tick sample. `sample` is
    /// called once per tick with the post-tick `World`, in ascending tick order,
    /// and its values are returned only when the whole batch commits: a rollback
    /// returns the error and drops every value, so the caller never keeps a
    /// sample of discarded state. Only the small sampled value is buffered, never
    /// a copy of the World. Samples never enter canonical state, saves, events,
    /// the input log or the hash.
    pub fn step_n_atomic_sampled<T>(
        &mut self,
        count: u32,
        mut sample: impl FnMut(&World) -> T,
    ) -> Result<(Vec<StepResult>, Vec<T>), RuntimeError> {
        self.check_batch_count(count)?;
        let mut samples = Vec::with_capacity(count as usize);
        let mut results = Vec::with_capacity(count as usize);
        self.step_n_atomic_each(count, |result, world| {
            samples.push(sample(world));
            results.push(result);
        })?;
        let results = results.into_iter().map(cost::Held::into_inner).collect();
        Ok((results, samples))
    }

    fn check_batch_count(&self, count: u32) -> Result<(), RuntimeError> {
        if count == 0 || count > self.canonical.config.max_step_n {
            return Err(RuntimeError::LimitExceeded);
        }
        Ok(())
    }

    /// The atomic batch loop: `each` receives every committed tick's result
    /// and post-tick `World` in ascending tick order, and decides what to
    /// keep. On error the canonical state is restored; the caller must drop
    /// whatever `each` gathered.
    fn step_n_atomic_each(
        &mut self,
        count: u32,
        mut each: impl FnMut(cost::Held<StepResult>, &World),
    ) -> Result<(), RuntimeError> {
        self.check_batch_count(count)?;
        let before = self.canonical.clone();
        for _ in 0..count {
            match self.step() {
                Ok(result) => each(cost::Held::new(result), &self.canonical.world),
                Err(error) => {
                    self.canonical = before;
                    // Restored history can predate the noncanonical views: drop
                    // them so the next tick rebuilds its delta base and event
                    // JSON from the restored canonical state.
                    self.world_view = None;
                    self.event_json.clear();
                    self.event_json_count = 0;
                    return Err(error);
                }
            }
        }
        Ok(())
    }

    /// [`Runtime::step_n_atomic_sampled`] for a caller that keeps only what
    /// retention sealed and folded, plus the samples. Each tick's events and
    /// changes are dropped as soon as its segments are taken, so the batch
    /// holds one tick's result at a time instead of all of them. Commit,
    /// rollback, limits and samples are those of the full-result batch: on
    /// error nothing gathered is returned.
    pub fn step_n_atomic_archived<T>(
        &mut self,
        count: u32,
        mut sample: impl FnMut(&World) -> T,
    ) -> Result<(BatchArchives, Vec<T>), RuntimeError> {
        self.check_batch_count(count)?;
        let mut archives = BatchArchives::default();
        let mut samples = Vec::with_capacity(count as usize);
        self.step_n_atomic_each(count, |result, world| {
            samples.push(sample(world));
            let StepResult { sealed, folded, .. } = result.into_inner();
            if sealed.is_some() || folded.is_some() {
                archives.ticks.push(TickArchives { sealed, folded });
            }
        })?;
        Ok((archives, samples))
    }

    /// [`Runtime::step_n_atomic`] plus a read-only per-tick observer, called
    /// only after the whole batch has committed. It buffers a World copy per
    /// tick; a host that needs only aggregates should prefer
    /// [`Runtime::step_n_atomic_sampled`].
    pub fn step_n_atomic_observed(
        &mut self,
        count: u32,
        observer: &mut impl FnMut(&World),
    ) -> Result<Vec<StepResult>, RuntimeError> {
        let (results, worlds) = self.step_n_atomic_sampled(count, World::clone)?;
        for world in &worlds {
            observer(world);
        }
        Ok(results)
    }

    pub fn step(&mut self) -> Result<StepResult, RuntimeError> {
        let whole = self.profiler.start();
        // Two operational buffers: work on the spare, keep the committed state
        // untouched for rollback, and swap only after the candidate validates.
        cost::record_canonical_clone();
        let mut candidate = match self.spare_canonical.take() {
            Some(mut spare) => {
                spare.clone_from(&self.canonical);
                spare
            }
            None => self.canonical.clone(),
        };
        let event_start = candidate.events.len();
        if self.event_json_count != event_start {
            // A restored or rewound history (atomic-batch rollback, reset or a
            // resumed runtime) invalidated the cached prefix. Rebuild it from
            // the committed history before this step appends its events;
            // otherwise the streaming hash would emit only the new tail and
            // then duplicate it at the end.
            self.event_json.clear();
            self.event_json_count = 0;
            let prefix = self.canonical.events.as_slice().to_vec();
            self.append_event_json(&prefix)?;
        }
        // The committed World view is the delta base and the hash input; reuse
        // the one built at the end of the previous step instead of rebuilding.
        let before = match self.world_view.take() {
            Some(view) => view,
            None => {
                cost::record_world_view();
                serde_json::to_value(&candidate.world)?
            }
        };
        let config_before = serde_json::to_value(&candidate.config)?;
        let next = candidate
            .world
            .tick()
            .checked_add(1)
            .ok_or(RuntimeError::Overflow)?;
        if next.get() > candidate.config.max_ticks {
            return Err(RuntimeError::LimitExceeded);
        }
        candidate.world.set_tick(next)?;
        let commands = std::mem::take(&mut candidate.pending);
        let start = self.profiler.start();
        // Stable partition: host-resolved custody/life is authoritative before
        // resource inputs, explicit resumption, needs and decisions.
        for status_phase in [true, false] {
            for &index in &commands {
                if matches!(
                    candidate.inputs[index].command.payload,
                    CommandPayload::Status { .. }
                ) == status_phase
                {
                    apply_command(&mut candidate, index)?;
                }
            }
        }
        self.profiler
            .finish("commands", next.get(), start, commands.len() as u64);

        let start = self.profiler.start();
        let due: Vec<_> = candidate
            .config
            .production
            .iter()
            .filter(|schedule| schedule.due_at(next.get()))
            .filter(|schedule| !is_razed(&candidate, schedule.account))
            .cloned()
            .collect();
        let contracts = candidate.world.due_local_contract_periods();
        // Deliveries precede maintenance, which precedes production: plan order
        // is arrivals, production/maintenance and then contract periods.
        let arrivals = candidate.world.due_contract_arrivals();
        let maintenance_jobs = candidate
            .config
            .maintenance
            .iter()
            .filter(|schedule| schedule.due_at(next.get()))
            .count();
        let scheduled = arrivals.len() + maintenance_jobs + due.len() + contracts.len();
        for shipment in arrivals {
            arrive_shipment(&mut candidate, shipment, next)?;
        }
        maintenance::run_due(&mut candidate, next)?;
        for schedule in due {
            let (maintenance, causes) = maintenance::availability(&candidate, &schedule, next);
            run_production(&mut candidate, &schedule, next, maintenance, causes)?;
        }
        for contract in contracts {
            settle_local_contract(&mut candidate, contract, next)?;
        }
        self.profiler.finish(
            "scheduled_work",
            next.get(),
            start,
            scheduled as u64
                + justice::due_count(&candidate, next)
                + operations::due_count(&candidate, next)
                + institutions::due_count(&candidate, next),
        );
        if candidate.pipeline_version >= TRAVEL_PIPELINE_VERSION
            && candidate.config.planner.is_some()
        {
            let start = self.profiler.start();
            let examined = planner::run(&mut candidate, next)?;
            self.profiler.finish("planner", next.get(), start, examined);
        }
        if candidate.pipeline_version >= TRAVEL_PIPELINE_VERSION
            && candidate.config.prices.is_some()
        {
            let start = self.profiler.start();
            let examined = prices::run(&mut candidate, next)?;
            self.profiler.finish("prices", next.get(), start, examined);
        }
        if candidate.pipeline_version >= TRAVEL_PIPELINE_VERSION
            && candidate.config.regime.is_some()
        {
            let start = self.profiler.start();
            let examined = regime::run(&mut candidate, next)?;
            regime::allegiance::tell(&mut candidate, next)?;
            self.profiler.finish("regime", next.get(), start, examined);
        }

        let simul = candidate.config.pipeline == Pipeline::Simul;
        if simul {
            // The due work of authority comes before the frame (contract K1,
            // decision 1): operations, then justice, then institutions.
            let start = self.profiler.start();
            operations::run_due(&mut candidate, next)?;
            justice::run_due(&mut candidate, next)?;
            institutions::run_due(&mut candidate, next)?;
            self.profiler.extend("scheduled_work", next.get(), start, 0);
        }
        let mut phases = Vec::new();
        self.note_phase(&mut phases, "frame", &candidate)?;
        let actors = candidate.config.actors.clone();
        // `shuffled`: one permutation of the configured actors each tick; the
        // decision phase and idle travel follow it inside each group.
        let places = match candidate.config.pipeline {
            Pipeline::Shuffled => Some(drawn_places(candidate.seed, next, &actors)?),
            Pipeline::Sequential | Pipeline::Simul => None,
        };
        let places = places.as_ref();
        // Freeze the preexisting busy worklist; completed duration-one actions
        // and prior activities cannot select a second action this tick.
        let busy: BTreeSet<_> = actors
            .iter()
            .copied()
            .filter(|id| {
                let p = &candidate.world.people()[id];
                p.activity.is_some()
                    || p.suspended_activity.is_some()
                    || matches!(
                        candidate.world.current_position(*id),
                        Some(CurrentPosition::InTransit { .. })
                    )
                    || p.committed_intents.iter().any(|i| i.id.tick == next)
            })
            .collect();
        // What each person is at, for the needs of this tick. Under `simul`
        // it is read here, on the frame, and applied after the commit.
        let start = self.profiler.start();
        let needs_work = needs_work(&candidate)?;
        let mut need_causes = if simul {
            BTreeMap::new()
        } else {
            advance_needs(&mut candidate, next, &needs_work)?
        };
        if !simul {
            self.profiler
                .finish("needs", next.get(), start, need_causes.len() as u64);
        }

        let start = self.profiler.start();
        let mut decisions_processed = 0;
        let mut idle = Vec::new();
        if simul {
            decisions_processed =
                simul::decide(&mut candidate, next, &actors, &busy, self.evaluation_order)?;
        } else {
            let eligible: Vec<_> = actors
                .iter()
                .copied()
                .filter(|actor| {
                    let person = &candidate.world.people()[actor];
                    person.life == LifeState::Alive
                        && !matches!(person.legal_status, LegalStatus::Detained { .. })
                        && !busy.contains(actor)
                })
                .collect();
            // A declared hiring queue asks the workers who waited longest first;
            // each part is still admitted in the tick's order (ascending id, or
            // the drawn order) against the earlier actors' actual writes.
            // The bound are offered work before anyone else.
            let (bonded, eligible): (Vec<_>, Vec<_>) = eligible
                .into_iter()
                .partition(|actor| candidate.world.bound_employer(*actor).is_some());
            let (bonded, eligible) = (
                in_tick_order(places, bonded),
                in_tick_order(places, eligible),
            );
            let mut admitted = if bonded.is_empty() {
                Vec::new()
            } else {
                admit_part(&mut candidate.world, &bonded, places.is_some())?
            };
            let (first, after) = regime::admission_order(&candidate, &eligible, places);
            admitted.extend(regime::allegiance::favours::admit(
                &mut candidate,
                next,
                [first, after],
                places,
            )?);
            let hired: Vec<_> = admitted
                .iter()
                .filter(|record| record.transition.is_some())
                .filter_map(|record| record.decision.selected.as_ref())
                .filter(|intent| intent.kind == fde_core::people::ActionKind::Work)
                .map(|intent| (intent.actor, intent.action_id))
                .collect();
            regime::note_hired(&mut candidate, &hired);
            let admissions: BTreeMap<_, _> = admitted
                .into_iter()
                .map(|record| (record.actor, record))
                .collect();
            for &actor in &actors {
                let p = &candidate.world.people()[&actor];
                if p.life != LifeState::Alive
                    || matches!(p.legal_status, LegalStatus::Detained { .. })
                    || busy.contains(&actor)
                {
                    emit(
                        &mut candidate,
                        EventSpec {
                            kind: "decision_skipped",
                            actor: Some(actor),
                            causes: need_causes.get(&actor).copied().into_iter().collect(),
                            rule: "runtime.eligibility.v1",
                            inputs: Value::Null,
                            effects: vec![],
                            reason: if busy.contains(&actor) {
                                ReasonCode::Busy
                            } else {
                                ReasonCode::Ineligible
                            },
                            message: "Actor unavailable or already engaged this tick".into(),
                        },
                    )?;
                    continue;
                }
                let record = admissions
                    .get(&actor)
                    .ok_or(RuntimeError::InvalidSnapshot)?;
                let decision = &record.decision;
                decisions_processed += 1;
                let selected = decision.selected.as_ref().map(|i| i.action_id);
                let id = emit(
                    &mut candidate,
                    EventSpec {
                        kind: "decision",
                        actor: Some(actor),
                        causes: vec![need_causes[&actor]],
                        rule: "people.bound_decision.v1",
                        inputs: serde_json::to_value(decision)?,
                        effects: vec![],
                        reason: if selected.is_some() {
                            ReasonCode::Selected
                        } else {
                            ReasonCode::NoCandidate
                        },
                        message: "Core scored all bound candidates".into(),
                    },
                )?;
                if record.transition.is_none() {
                    idle.push(actor);
                }
                if let Some(transition) = &record.transition {
                    let outcome = &transition.outcome;
                    let mut effects = changes(
                        &format!("/people/{}", actor.0),
                        &serde_json::to_value(&transition.person_before)?,
                        &serde_json::to_value(&transition.person_after)?,
                    );
                    effects.extend(changes(
                        "/economy/accounts",
                        &serde_json::to_value(&transition.accounts_before)?,
                        &serde_json::to_value(&transition.accounts_after)?,
                    ));
                    let facts = serde_json::json!({"outcome":outcome,"ledger":transition.ledger});
                    let admission = emit(&mut candidate, EventSpec { kind: if outcome.completed { "action_settled" } else { "action_started" }, actor: Some(actor), causes: vec![id],
                    rule: "world.action.v1", inputs: facts, effects, reason: ReasonCode::Applied,
                    message: "Actual World admission/settlement result; receipts identify real ledger movements".into() })?;
                    if !outcome.completed {
                        candidate.action_causes.insert(actor, admission);
                    }
                }
            }
        }
        self.profiler.finish(
            "decisions_and_admissions",
            next.get(),
            start,
            decisions_processed,
        );
        if simul {
            self.note_phase(&mut phases, "commit", &candidate)?;
            // Needs advance after the commit, by what each was at on the frame.
            let start = self.profiler.start();
            need_causes = advance_needs(&mut candidate, next, &needs_work)?;
            self.profiler
                .finish("needs", next.get(), start, need_causes.len() as u64);
            self.note_phase(&mut phases, "needs", &candidate)?;
        }
        // Travel asks the idle in the order given and emits as it goes.
        let idle = in_tick_order(places, idle);
        if candidate.pipeline_version >= TRAVEL_PIPELINE_VERSION
            && candidate.config.travel.is_some()
        {
            let start = self.profiler.start();
            let considered = travel::run_policy(&mut candidate, &idle, &need_causes)?;
            self.profiler
                .finish("travel_policy", next.get(), start, considered);
        }

        let start = self.profiler.start();
        let mut progressed = 0;
        // Freeze the worklist before mutating: the same ordered actors, the same
        // per-actor preconditions and the same cause cursor checks as repeated
        // single-actor progress, but one core transaction instead of one per
        // actor. Emitted events keep this exact order.
        let mut work: Vec<(PersonId, u64)> = Vec::new();
        for actor in busy {
            let p = &candidate.world.people()[&actor];
            // Never auto-resume suspended actions. Core resumption reacquires
            // reservations and forbids duration progress until the next tick.
            let resumed = commands.iter().any(|&i| matches!(candidate.inputs[i].command.payload, CommandPayload::ResumeAction { actor: id } if id == actor)
                && candidate.inputs[i].outcome.status == CommandStatus::Applied);
            if p.life != LifeState::Alive || p.activity.is_none() || resumed {
                continue;
            }
            let cause = *candidate
                .action_causes
                .get(&actor)
                .ok_or(RuntimeError::InvalidSnapshot)?;
            work.push((actor, cause));
        }
        let actors_work: Vec<PersonId> = work.iter().map(|(actor, _)| *actor).collect();
        if !actors_work.is_empty() {
            cost::record_progress_transaction();
        }
        let records = candidate.world.progress_actions(&actors_work)?;
        for ((actor, cause), record) in work.into_iter().zip(records) {
            let outcome = record.outcome;
            progressed += 1;
            let mut effects = changes(
                &format!("/people/{}", actor.0),
                &serde_json::to_value(&record.person_before)?,
                &serde_json::to_value(&record.person_after)?,
            );
            effects.extend(changes(
                "/economy/accounts",
                &serde_json::to_value(&record.accounts_before)?,
                &serde_json::to_value(&record.accounts_after)?,
            ));
            let facts = serde_json::json!({"outcome":outcome,"ledger":record.ledger});
            emit(
                &mut candidate,
                EventSpec {
                    kind: if outcome.completed {
                        "action_settled"
                    } else {
                        "action_progressed"
                    },
                    actor: Some(actor),
                    causes: vec![cause],
                    rule: "world.action.v1",
                    inputs: facts,
                    effects,
                    reason: ReasonCode::Progressed,
                    message: "Progressed preexisting activity once".into(),
                },
            )?;
            if outcome.completed {
                candidate.action_causes.remove(&actor);
            }
        }
        self.profiler
            .finish("prior_activities", next.get(), start, progressed);
        let start = self.profiler.start();
        let mut journeys: Vec<_> = candidate
            .world
            .journeys()
            .values()
            .filter(|journey| {
                journey.started_at < next
                    && candidate.world.current_position(journey.actor)
                        == Some(CurrentPosition::InTransit {
                            journey_id: journey.id,
                        })
            })
            .map(|journey| (journey.actor, journey.id))
            .collect();
        journeys.sort_unstable();
        let journey_count = journeys.len();
        for (actor, journey_id) in journeys {
            let cause = *candidate
                .travel_causes
                .get(&actor)
                .ok_or(RuntimeError::InvalidSnapshot)?;
            let before = serde_json::to_value(&candidate.world)?;
            let outcome = candidate.world.progress_travel(actor)?;
            let effects = changes("", &before, &serde_json::to_value(&candidate.world)?);
            let arrived = matches!(outcome, TravelOutcome::Arrived { .. });
            let mut causes = vec![cause];
            causes.extend(
                candidate
                    .events
                    .iter()
                    .rev()
                    .take_while(|event| event.tick == next)
                    .filter(|event| event.kind == "command_applied")
                    .map(|event| event.id),
            );
            causes.sort_unstable();
            causes.dedup();
            let id = emit(
                &mut candidate,
                EventSpec {
                    kind: if arrived {
                        "journey_arrived"
                    } else {
                        "journey_progressed"
                    },
                    actor: Some(actor),
                    causes,
                    rule: "world.travel.v1",
                    inputs: serde_json::json!({"journey_id":journey_id,"outcome":outcome}),
                    effects,
                    reason: ReasonCode::Progressed,
                    message: "Progressed preexisting logical journey once".into(),
                },
            )?;
            if arrived {
                candidate.travel_causes.remove(&actor);
                if candidate.pipeline_version >= TRAVEL_PIPELINE_VERSION
                    && let TravelOutcome::Arrived { location, .. } = outcome
                {
                    travel::after_arrival(&mut candidate, actor, location, id)?;
                }
            } else {
                candidate.travel_causes.insert(actor, id);
            }
        }
        self.profiler
            .finish("prior_journeys", next.get(), start, journey_count as u64);
        // Step 7: due operations, after activities and journeys progressed. Like
        // step 8, the count is in the `scheduled_work` sample closed above and
        // the wall time extends it, so the window keeps one sample per phase.
        self.note_phase(&mut phases, "progress", &candidate)?;
        if !simul {
            let start = self.profiler.start();
            operations::run_due(&mut candidate, next)?;
            self.profiler.extend("scheduled_work", next.get(), start, 0);
            // Step 8: due justice work, then due institutional work (formation,
            // split, merge, dissolution, departure and its succession), so legal
            // facts such as suspension or removal precede structural change.
            let start = self.profiler.start();
            justice::run_due(&mut candidate, next)?;
            institutions::run_due(&mut candidate, next)?;
            self.profiler.extend("scheduled_work", next.get(), start, 0);
        }
        let start = self.profiler.start();
        candidate.world.validate()?;
        candidate.state_version = candidate
            .state_version
            .checked_add(1)
            .ok_or(RuntimeError::Overflow)?;
        // One World JSON view per tick serves both the delta and the hash.
        cost::record_world_view();
        let mut after_world = serde_json::to_value(&candidate.world)?;
        let mut delta = changes("", &before, &after_world);
        rebase(&mut delta, &candidate.world);
        delta.extend(changes(
            "/runtime/config",
            &config_before,
            &serde_json::to_value(&candidate.config)?,
        ));
        let tick_events = candidate
            .events
            .suffix(event_start)
            .ok_or(RuntimeError::InvalidSnapshot)?;
        let sealed = seal(&mut candidate, next)?;
        // The fold is no change of the tick: it happens after the delta, and
        // the next tick's delta starts from the folded view.
        let folded = fold(&mut candidate, next)?;
        if folded.is_some() {
            cost::record_world_view();
            after_world = serde_json::to_value(&candidate.world)?;
        }
        let state_hash = hash(
            &self.original,
            &candidate,
            &after_world,
            // A sealing tick re-renders the shortened window.
            sealed
                .is_none()
                .then_some((&self.event_json[..], self.event_json_count)),
        )?;
        let result = StepResult {
            tick: next,
            state_version: candidate.state_version,
            events: tick_events,
            changes: delta,
            state_hash,
            sealed,
            folded,
        };
        self.profiler.finish(
            "validation_hash_diff",
            next.get(),
            start,
            result.events.len() as u64,
        );
        // Commit: publish the validated candidate, then refresh the
        // noncanonical views from it. The previous canonical state becomes the
        // reusable spare buffer, so the next tick reuses these allocations.
        if result.sealed.is_some() {
            self.event_json.clear();
            self.event_json_count = 0;
            let window: Vec<_> = candidate.events.iter().cloned().collect();
            self.append_event_json(&window)?;
        } else {
            self.append_event_json(&result.events)?;
        }
        let previous = std::mem::replace(&mut self.canonical, candidate);
        self.spare_canonical = Some(previous);
        self.world_view = Some(after_world);
        self.phase_hashes = phases;
        self.profiler
            .finish("whole_tick", next.get(), whole, actors.len() as u64);
        self.profiler.sample_process();
        Ok(result)
    }

    /// Full input replay from the original typed scenario. Not event playback.
    /// Accepted-at boundaries also reproduce commands that remain queued.
    pub fn replay(
        scenario: Scenario,
        epoch: u64,
        inputs: &[InputRecord],
        tick: Tick,
    ) -> Result<Self, RuntimeError> {
        let mut runtime = Self::new_epoch(scenario, epoch)?;
        if tick.get() > runtime.canonical.config.max_ticks
            || inputs.len() > runtime.canonical.config.max_commands
        {
            return Err(RuntimeError::LimitExceeded);
        }
        let mut cursor = 0;
        loop {
            while cursor < inputs.len() && inputs[cursor].accepted_at == runtime.world().tick() {
                let outcome = runtime.enqueue(inputs[cursor].command.clone())?;
                if outcome.sequence != cursor as u64 {
                    return Err(RuntimeError::InvalidSnapshot);
                }
                cursor += 1;
            }
            if runtime.world().tick() == tick {
                break;
            }
            runtime.step()?;
        }
        if cursor != inputs.len() {
            return Err(RuntimeError::InvalidSnapshot);
        }
        Ok(runtime)
    }

    pub fn state_hash(&self) -> Result<String, RuntimeError> {
        cost::record_world_view();
        let world = serde_json::to_value(&self.canonical.world)?;
        #[cfg(test)]
        world_trees::count();
        hash(&self.original, &self.canonical, &world, None)
    }
    pub fn save_json(&self) -> Result<String, RuntimeError> {
        Ok(serde_json::to_string(&Save {
            scenario: self.original.clone(),
            canonical: self.canonical.clone(),
            state_hash: self.state_hash()?,
        })?)
    }
    /// Bounded, validated continuation: replay checks counters, duplicate IDs,
    /// all input outcomes, causal closure, domain state and versioned config.
    pub fn load_json(json: &str) -> Result<Self, RuntimeError> {
        if json.len() > 128 * 1024 * 1024 {
            return Err(RuntimeError::LimitExceeded);
        }
        let save: Save = serde_json::from_str(json)?;
        if save.canonical.schema_version != SCHEMA_VERSION
            || save.canonical.pipeline_version != save.scenario.config.pipeline_version()
            || save.canonical.seed_strategy_version != SEED_STRATEGY_VERSION
        {
            return Err(RuntimeError::InvalidSnapshot);
        }
        let replay = Self::replay(
            save.scenario,
            save.canonical.epoch,
            &save.canonical.inputs,
            save.canonical.world.tick(),
        )?;
        if replay.canonical != save.canonical || replay.state_hash()? != save.state_hash {
            return Err(RuntimeError::InvalidSnapshot);
        }
        Ok(replay)
    }

    /// Transitive causal ancestry, in stable event-ID order. Roots legitimately
    /// have no causes; every non-root reference points strictly backward.
    pub fn causes(&self, id: u64) -> Result<Vec<&CausalEvent>, RuntimeError> {
        // Sealed ancestors are the archive's to answer; the walk stops there.
        let first = self.canonical.sealed.as_ref().map_or(0, |s| s.events);
        let at = |id: u64| {
            id.checked_sub(first)
                .and_then(|index| usize::try_from(index).ok())
                .and_then(|index| self.canonical.events.get(index))
                .filter(|e| e.id == id)
                .ok_or(RuntimeError::InvalidSnapshot)
        };
        let mut stack = vec![id];
        let mut seen = BTreeSet::new();
        while let Some(current) = stack.pop() {
            for &cause in &at(current)?.caused_by {
                if cause >= current {
                    return Err(RuntimeError::InvalidSnapshot);
                }
                if cause >= first && seen.insert(cause) {
                    stack.push(cause);
                }
            }
        }
        seen.into_iter().map(at).collect()
    }
}

/// Whether `account` is kept at a place a host destroyed.
/// What each living person is at now, for the needs of the tick.
fn needs_work(c: &Canonical) -> Result<Vec<(PersonId, ActivityKind)>, RuntimeError> {
    let mut work = Vec::new();
    for (&actor, p) in c.world.people() {
        if matches!(p.life, LifeState::Dead { .. }) {
            continue;
        }
        let activity = match p.activity.as_ref() {
            Some(a) => *c
                .config
                .activity_mapping
                .get(&a.kind)
                .ok_or(RuntimeError::InvalidConfig)?,
            None if matches!(
                c.world.current_position(actor),
                Some(CurrentPosition::InTransit { .. })
            ) =>
            {
                ActivityKind::Traveling
            }
            None => ActivityKind::Idle,
        };
        work.push((actor, activity));
    }
    Ok(work)
}

/// Advance the needs of everybody in `work` once and tell it, one event a
/// person. Gives the event of each.
fn advance_needs(
    c: &mut Canonical,
    next: Tick,
    work: &[(PersonId, ActivityKind)],
) -> Result<BTreeMap<PersonId, u64>, RuntimeError> {
    let mut need_causes = BTreeMap::new();
    let mut needs_before = BTreeMap::new();
    for (actor, _) in work {
        needs_before.insert(*actor, serde_json::to_value(&c.world.people()[actor])?);
    }
    c.world.advance_needs_batch(work, &c.config.needs)?;
    // This tick's events are the tail of the history, and the events this
    // loop emits are not command applications, so one read serves everyone.
    let mut command_causes: Vec<u64> = c
        .events
        .iter()
        .rev()
        .take_while(|e| e.tick == next)
        .filter(|e| e.rule_id == "runtime.command.apply.v1")
        .map(|e| e.id)
        .collect();
    command_causes.reverse();
    for &(actor, activity) in work {
        let before = &needs_before[&actor];
        let effects = changes(
            &format!("/people/{}", actor.0),
            before,
            &serde_json::to_value(&c.world.people()[&actor])?,
        );
        let mut causes = command_causes.clone();
        if activity == ActivityKind::Traveling {
            causes.extend(c.travel_causes.get(&actor).copied());
            causes.sort_unstable();
            causes.dedup();
        }
        let id = emit(
            c,
            EventSpec {
                kind: "needs_advanced",
                actor: Some(actor),
                causes,
                rule: "people.needs.v1",
                inputs: serde_json::json!({"activity":activity}),
                effects,
                reason: ReasonCode::Applied,
                message: "Advanced core-managed needs once".into(),
            },
        )?;
        need_causes.insert(actor, id);
    }
    Ok(need_causes)
}

pub(crate) fn is_razed(c: &Canonical, account: fde_core::economy::AccountId) -> bool {
    !c.razed.is_empty()
        && c.world
            .economy()
            .accounts
            .get(&account)
            .and_then(|account| account.location)
            .is_some_and(|at| c.razed.contains(&fde_types::LocationId(at.0)))
}

/// Issue one due schedule as a core production input and record its receipt.
fn run_production(
    c: &mut Canonical,
    schedule: &ProductionSchedule,
    tick: Tick,
    maintenance: ProductionAvailability,
    maintenance_causes: Vec<u64>,
) -> Result<(), RuntimeError> {
    let input_id = format!("schedule:{}:{}", schedule.id, tick.get());
    // A schedule follows its account: once the organization it names is
    // dissolved, whoever the account passed to runs it.
    let by = match schedule.by {
        AccountOwner::Organization(id)
            if c.world
                .institutions()
                .organizations
                .get(&id)
                .is_some_and(|organization| organization.dissolved) =>
        {
            c.world
                .economy()
                .accounts
                .get(&schedule.account)
                .map_or(schedule.by, |account| account.owner)
        }
        by => by,
    };
    let input = ProductionInput {
        input_id: input_id.clone(),
        observed_at: tick,
        source: "runtime.schedule.v1".into(),
        proof: format!("config.v{}", c.config.version),
        command: ProductionCommand::Produce {
            by,
            plan: ProductionPlan {
                account: schedule.account,
                recipe: schedule.recipe,
                quantity: schedule.quantity,
                labor: schedule.labor,
                access_granted: schedule.access == ProductionAvailability::Granted,
                maintenance_current: maintenance == ProductionAvailability::Granted,
            },
            evidence: ProductionEvidence {
                access: schedule.access,
                maintenance,
                expires_at: tick,
            },
        },
    };
    let before = serde_json::to_value(&c.world)?;
    let receipt = c.world.apply_production(input)?;
    let effects = changes("", &before, &serde_json::to_value(&c.world)?);
    let mut causes = same_tick_command_causes(c, tick);
    causes.extend(maintenance_causes);
    let (kind, reason) = match &receipt.outcome {
        ProductionOutcome::Completed => ("production_completed", ReasonCode::Applied),
        ProductionOutcome::Blocked(bottlenecks)
            if bottlenecks
                .iter()
                .any(|b| matches!(b, ProductionBottleneck::InputShortage { .. })) =>
        {
            ("production_blocked", ReasonCode::InsufficientResources)
        }
        ProductionOutcome::Blocked(_) => ("production_blocked", ReasonCode::Ineligible),
        ProductionOutcome::Registered(_) => return Err(RuntimeError::InvalidSnapshot),
    };
    emit(
        c,
        EventSpec {
            kind,
            actor: None,
            causes,
            rule: "world.production.v1",
            inputs: serde_json::json!({
                "schedule_id": schedule.id,
                "input_id": input_id,
                "receipt_sequence": receipt.sequence,
                "outcome": receipt.outcome,
            }),
            effects,
            reason,
            message: format!("Scheduled production {}", schedule.id),
        },
    )?;
    Ok(())
}

/// Same-tick applied commands (an inject funding inputs, a death) precede and
/// may explain scheduled work. Ascending, deduplicated event IDs.
fn same_tick_command_causes(c: &Canonical, tick: Tick) -> Vec<u64> {
    c.events
        .iter()
        .rev()
        .take_while(|event| event.tick == tick)
        .filter(|event| event.kind == "command_applied")
        .map(|event| event.id)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// Core input-ID prefixes the contract scheduler derives its inputs from. They
/// share the core contract journal with host inputs, so a host input may not
/// claim them and pre-empt the scheduled work.
const SETTLE_INPUT_PREFIX: &str = "contract:settle:";
const ARRIVE_INPUT_PREFIX: &str = "contract:arrive:";
const LOSE_INPUT_PREFIX: &str = "contract:lose:";

/// Settle one due local contract period through the core contract input. A
/// domain refusal (for example a party that no longer controls its account)
/// is audited without mutation; the core transaction already rolled back.
fn settle_local_contract(
    c: &mut Canonical,
    contract: ContractId,
    tick: Tick,
) -> Result<(), RuntimeError> {
    let input_id = format!("{SETTLE_INPUT_PREFIX}{}:{}", contract.0, tick.get());
    let input = ContractInput {
        input_id: input_id.clone(),
        observed_at: tick,
        source: "runtime.contracts.v1".into(),
        proof: format!("pipeline.v{PIPELINE_VERSION}"),
        command: ContractCommand::SettleLocalPeriod { contract },
    };
    let event_start = c.world.economy().contract_events.len();
    let before = serde_json::to_value(&c.world)?;
    let (kind, reason, effects, detail) = match c.world.apply_contract(input) {
        Ok(receipt) => {
            let arrears = c.world.economy().contract_events[event_start..]
                .iter()
                .any(|event| event.kind == ContractEventKind::Arrears);
            let effects = changes("", &before, &serde_json::to_value(&c.world)?);
            let detail = serde_json::json!({"receipt_sequence": receipt.sequence});
            if arrears {
                (
                    "contract_period_arrears",
                    ReasonCode::InsufficientResources,
                    effects,
                    detail,
                )
            } else {
                (
                    "contract_period_settled",
                    ReasonCode::Applied,
                    effects,
                    detail,
                )
            }
        }
        Err(error) if is_fatal_scheduled(&error) => return Err(RuntimeError::World(error)),
        Err(error) => {
            let error = RuntimeError::World(error);
            let detail = serde_json::json!({"error": format!("{error:?}")});
            (
                "contract_period_rejected",
                command_reason(&error),
                vec![],
                detail,
            )
        }
    };
    let causes = same_tick_command_causes(c, tick);
    let id = emit(
        c,
        EventSpec {
            kind,
            actor: None,
            causes,
            rule: "world.contracts.v1",
            inputs: serde_json::json!({
                "contract": contract.0,
                "input_id": input_id,
                "result": detail,
            }),
            effects,
            reason,
            message: format!("Scheduled local contract {} period", contract.0),
        },
    )?;
    // A settlement whose next period cannot be held ends the contract in the
    // same core call. Surface that as its own consequence of the settlement;
    // its state changes are already part of the settlement's effects.
    let failures: Vec<_> = c
        .world
        .economy()
        .contract_events
        .get(event_start..)
        .unwrap_or_default()
        .iter()
        .filter(|event| event.contract == contract && event.kind == ContractEventKind::Failed)
        .map(|event| (event.period, event.cause.clone()))
        .collect();
    for (period, cause) in failures {
        emit(
            c,
            EventSpec {
                kind: "contract_failed",
                actor: None,
                causes: vec![id],
                rule: "world.contracts.v1",
                inputs: serde_json::json!({
                    "contract": contract.0,
                    "period": period,
                    "cause": cause,
                }),
                effects: vec![],
                reason: ReasonCode::InsufficientResources,
                message: format!("Local contract {} failed: {cause}", contract.0),
            },
        )?;
    }
    Ok(())
}

/// On a route declared to lose shipments the seed decides this one's fate:
/// the declared rate and the draw, when the draw loses it.
pub(crate) fn route_loss(c: &Canonical, shipment: ShipmentId) -> Option<(u32, u32)> {
    let ship = c.world.economy().shipments.get(&shipment)?;
    let ends = (*ship.route.first()?, *ship.route.last()?);
    c.config
        .route_losses
        .iter()
        .find(|route| (route.from, route.to) == ends)
        .map(|route| (route.loss_ppm, loss_draw(c.seed, shipment)))
        .filter(|(loss_ppm, draw)| draw < loss_ppm)
}

/// Deliver one due contract shipment through the core `Arrive` input. The
/// dispatch event recorded in the cause cursor, plus same-tick applied
/// commands, explain the arrival. Core `Arrive` asserts no owner control, so
/// a party's death or custody does not stop delivery. Any domain refusal is
/// audited without mutation and the shipment stays due, like a rejected period.
fn arrive_shipment(
    c: &mut Canonical,
    shipment: ShipmentId,
    tick: Tick,
) -> Result<(), RuntimeError> {
    let ship = c.world.economy().shipments.get(&shipment);
    let contract = ship.and_then(|ship| ship.contract);
    let lost = route_loss(c, shipment);
    let (prefix, command, done, refused) = match lost {
        Some(_) => (
            LOSE_INPUT_PREFIX,
            ContractCommand::Lose {
                shipment,
                cause: "lost_on_route".into(),
            },
            "contract_shipment_lost",
            "contract_loss_rejected",
        ),
        None => (
            ARRIVE_INPUT_PREFIX,
            ContractCommand::Arrive { shipment },
            "contract_shipment_arrived",
            "contract_arrival_rejected",
        ),
    };
    let input_id = format!("{prefix}{}:{}", shipment.0, tick.get());
    let input = ContractInput {
        input_id: input_id.clone(),
        observed_at: tick,
        source: "runtime.contracts.v1".into(),
        proof: format!("pipeline.v{PIPELINE_VERSION}"),
        command,
    };
    let before = serde_json::to_value(&c.world)?;
    let (kind, reason, effects, detail) = match c.world.apply_contract(input) {
        Ok(receipt) => (
            done,
            ReasonCode::Applied,
            changes("", &before, &serde_json::to_value(&c.world)?),
            serde_json::json!({"receipt_sequence": receipt.sequence}),
        ),
        Err(error) if is_fatal_scheduled(&error) => return Err(RuntimeError::World(error)),
        Err(error) => {
            let error = RuntimeError::World(error);
            (
                refused,
                command_reason(&error),
                vec![],
                serde_json::json!({"error": format!("{error:?}")}),
            )
        }
    };
    let mut causes = same_tick_command_causes(c, tick);
    causes.extend(c.shipment_causes.get(&shipment).copied());
    let mut inputs = serde_json::json!({
        "shipment": shipment.0,
        "contract": contract.map(|id| id.0),
        "input_id": input_id,
        "result": detail,
    });
    if let Some((loss_ppm, draw)) = lost {
        inputs["loss_ppm"] = loss_ppm.into();
        inputs["draw"] = draw.into();
    }
    emit(
        c,
        EventSpec {
            kind,
            actor: None,
            causes,
            rule: "world.contracts.v1",
            inputs,
            effects,
            reason,
            message: format!("Scheduled contract shipment {} arrival", shipment.0),
        },
    )?;
    if kind == done {
        c.shipment_causes.remove(&shipment);
    }
    Ok(())
}

struct EventSpec<'a> {
    kind: &'a str,
    actor: Option<PersonId>,
    causes: Vec<u64>,
    rule: &'a str,
    inputs: Value,
    effects: Vec<StateChange>,
    reason: ReasonCode,
    message: String,
}
/// Seal the events older than the retention window, if this tick is due.
fn seal(c: &mut Canonical, tick: Tick) -> Result<Option<SealedSegment>, RuntimeError> {
    let Some(retention) = c.config.retention else {
        return Ok(None);
    };
    let Some(through) = tick.get().checked_sub(retention.keep_ticks) else {
        return Ok(None);
    };
    if !tick.get().is_multiple_of(retention.seal_every_ticks) {
        return Ok(None);
    }
    let count = c
        .events
        .iter()
        .take_while(|event| event.tick.get() <= through)
        .count();
    if count == 0 {
        return Ok(None);
    }
    let events = c.events.drain_front(count);
    let first_event = c.sealed.as_ref().map_or(0, |sealed| sealed.events);
    let digest = seal_digest(
        c.sealed.as_ref().map(|sealed| sealed.digest.as_str()),
        &events,
    )?;
    let through_tick = Tick::new(through);
    c.sealed = Some(Sealed {
        events: u64::try_from(count)
            .ok()
            .and_then(|count| first_event.checked_add(count))
            .ok_or(RuntimeError::Overflow)?,
        through_tick,
        digest: digest.clone(),
    });
    Ok(Some(SealedSegment {
        first_event,
        events,
        through_tick,
        digest,
    }))
}

/// Checkpoint the World behind the retention window, if this tick is due and
/// the run declared `fold_world`. A World that cannot fold yet is left whole.
fn fold(c: &mut Canonical, tick: Tick) -> Result<Option<FoldedSegment>, RuntimeError> {
    let Some(retention) = c.config.retention.filter(|retention| retention.fold_world) else {
        return Ok(None);
    };
    let Some(mut through) = tick.get().checked_sub(retention.keep_ticks) else {
        return Ok(None);
    };
    if !tick.get().is_multiple_of(retention.seal_every_ticks) {
        return Ok(None);
    }
    // A bounded employer's revenue is counted from the ledger rows after its
    // mark, so those rows stay until its next turn has read them.
    if let Some(mark) = c.config.regime.as_ref().and_then(|regime| {
        regime
            .employers
            .iter()
            .filter(|employer| employer.work_bound.is_some())
            .map(|employer| employer.id.as_str())
            // The tax turn reads wages from the rows after its own mark.
            .chain(regime.tax.as_ref().map(|_| regime::TAX_MARK))
            .map(|id| c.regime_marks.get(id).copied().unwrap_or(0))
            .min()
    }) && let Some(row) = c.world.economy().ledger.iter().find(|row| row.id.0 > mark)
    {
        let Some(before) = row.tick.get().checked_sub(1) else {
            return Ok(None);
        };
        through = through.min(before);
    }
    if c.world
        .history_checkpoint()
        .is_some_and(|taken| through <= taken.through_tick.get())
    {
        return Ok(None);
    }
    let segment = match c.world.checkpoint(Tick::new(through)) {
        Ok(segment) => segment,
        Err(WorldError::ConfigurationLocked) => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let digest = fold_digest(
        c.folded.as_ref().map(|folded| folded.digest.as_str()),
        &segment,
    )?;
    c.folded = Some(Folded {
        segments: segment.sequence,
        through_tick: segment.through_tick,
        digest: digest.clone(),
    });
    Ok(Some(FoldedSegment { segment, digest }))
}

/// Folded stores are arrays that lost their oldest rows, so an index into
/// what is kept is not the row's position in the history. Published paths
/// name that position: a run that folds publishes what one that does not.
fn rebase(changes: &mut Vec<StateChange>, world: &World) {
    let Some(bases) = world.history_bases() else {
        return;
    };
    let people = &world
        .history_checkpoint()
        .expect("bases come from the checkpoint")
        .people;
    let base_of = |path: &str| -> Option<(usize, u64)> {
        for (store, base) in [
            ("/economy/ledger", bases.ledger),
            ("/receipts", bases.receipts),
            ("/service_store/events", bases.service_events),
            ("/production_journal/receipts", bases.production_receipts),
            ("/obligation_journal/receipts", bases.obligation_receipts),
            ("/issuer_journal", bases.issuer_receipts),
            ("/contract_journal/receipts", bases.contract_receipts),
            ("/logistics/receipts", bases.logistics_receipts),
        ] {
            if path
                .strip_prefix(store)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
            {
                return Some((store.len(), base));
            }
        }
        let rest = path.strip_prefix("/people/")?;
        let (person, rest) = rest.split_once('/')?;
        let folded = people.get(&PersonId(person.parse().ok()?))?;
        for (field, base) in [
            ("committed_intents", folded.intents),
            ("activity_history", folded.activity),
        ] {
            if rest
                .strip_prefix(field)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
            {
                return Some(("/people/".len() + person.len() + 1 + field.len(), base));
            }
        }
        None
    };
    let mut rebased = Vec::with_capacity(changes.len());
    for mut change in changes.drain(..) {
        let Some((store, base)) = base_of(&change.path).filter(|(_, base)| *base > 0) else {
            rebased.push(change);
            continue;
        };
        if change.path.len() == store {
            // A store whose every row was folded serializes as absent, so
            // its next rows arrive as one new array.
            match (&change.before, change.after) {
                (Value::Null, Value::Array(rows)) => {
                    for (index, row) in rows.into_iter().enumerate() {
                        rebased.push(StateChange {
                            path: format!("{}/{}", change.path, base + index as u64),
                            before: Value::Null,
                            after: row,
                        });
                    }
                }
                (_, after) => {
                    change.after = after;
                    rebased.push(change);
                }
            }
            continue;
        }
        let rest = &change.path[store + 1..];
        let (index, tail) = rest.split_once('/').map_or((rest, ""), |(index, tail)| {
            (index, &rest[index.len()..][..tail.len() + 1])
        });
        if let Ok(index) = index.parse::<u64>() {
            change.path = format!("{}/{}{}", &change.path[..store], base + index, tail);
        }
        rebased.push(change);
    }
    *changes = rebased;
}

fn emit(c: &mut Canonical, mut e: EventSpec<'_>) -> Result<u64, RuntimeError> {
    rebase(&mut e.effects, &c.world);
    // Event ids are dense over the whole run, sealed events included.
    let id = u64::try_from(c.events.len())
        .ok()
        .and_then(|live| live.checked_add(c.sealed.as_ref().map_or(0, |s| s.events)))
        .ok_or(RuntimeError::Overflow)?;
    if usize::try_from(id).map_or(true, |total| total >= c.config.max_events) {
        return Err(RuntimeError::LimitExceeded);
    }
    e.causes.sort_unstable();
    e.causes.dedup();
    if e.causes.iter().any(|&cause| cause >= id) {
        return Err(RuntimeError::InvalidSnapshot);
    }
    c.events
        .push(CausalEvent {
            id,
            tick: c.world.tick(),
            kind: e.kind.into(),
            actor: e.actor,
            caused_by: e.causes,
            rule_id: e.rule.into(),
            inputs: e.inputs,
            effects: e.effects,
            reason_code: e.reason,
            message: e.message,
        })
        .map_err(|_| RuntimeError::Overflow)?;
    Ok(id)
}

fn apply_command(c: &mut Canonical, index: usize) -> Result<(), RuntimeError> {
    let record = c.inputs[index].clone();
    let actor = match &record.command.payload {
        CommandPayload::Status { observation } => Some(observation.subject),
        CommandPayload::Relocation { observation } => Some(observation.subject),
        CommandPayload::StartTravel { actor, .. } => Some(*actor),
        CommandPayload::ResumeAction { actor } => Some(*actor),
        CommandPayload::Justice { input } => input.command.custody_target(),
        _ => None,
    };
    // Retain the actual pre-command activity and its runtime admission chain,
    // before a terminal status can remove the pending service altogether.
    let prior_cause = actor.and_then(|actor| c.action_causes.get(&actor).copied());
    let prior_travel_cause = actor.and_then(|actor| c.travel_causes.get(&actor).copied());
    let prior_position = actor.and_then(|actor| c.world.current_position(actor));
    let prior_person = actor
        .and_then(|actor| c.world.people().get(&actor))
        .map(|p| {
            (
                p.life,
                p.legal_status,
                p.activity.clone(),
                p.suspended_activity.clone(),
            )
        });
    let before = serde_json::to_value(&c.world)?;
    let mut world = c.world.clone();
    let mut config = c.config.clone();
    let mut needs_revision = c.needs_revision;
    let mut travel_revision = c.travel_revision;
    let mut planner_revision = c.planner_revision;
    let mut prices_revision = c.prices_revision;
    let mut regime_revision = c.regime_revision;
    let mut collector = None;
    let mut records = None;
    let mut court_loss = None;
    // A destroyed place: who died with the cause of what they were doing,
    // and the records lost with it.
    let mut razed: Vec<(PersonId, Option<u64>)> = Vec::new();
    let mut razed_records = Vec::new();
    let mut razed_courts = Vec::new();
    let mut razed_place = None;
    let mut journal = None;
    let mut price_journal = None;
    let mut dispatched = None;
    let mut lane = None;
    let mut justice_due = None;
    let mut operation_due = None;
    let mut institution_due = None;
    let result: Result<Value, RuntimeError> = (|| {
        Ok(match &record.command.payload {
            CommandPayload::Route { observation } => {
                if observation.observed_at != world.tick() {
                    return Err(RuntimeError::InvalidCommand);
                }
                serde_json::to_value(world.apply_route_observation(observation.clone())?)?
            }
            CommandPayload::StartTravel { actor, route_id } => {
                serde_json::to_value(world.start_travel(*actor, route_id)?)?
            }
            CommandPayload::Relocation { observation } => {
                if observation.observed_at != world.tick() {
                    return Err(RuntimeError::InvalidCommand);
                }
                serde_json::to_value(world.apply_relocation(observation.clone())?)?
            }
            CommandPayload::Status { observation } => {
                if observation.observed_at != world.tick() {
                    return Err(RuntimeError::InvalidCommand);
                }
                serde_json::to_value(world.apply_status(observation.clone())?)?
            }
            CommandPayload::Inject {
                account,
                resource,
                amount,
                cause,
            } => {
                if cause.trim().is_empty() || cause.len() > 512 {
                    return Err(RuntimeError::InvalidCommand);
                }
                serde_json::to_value(world.inject_resource(*account, *resource, *amount, cause)?)?
            }
            CommandPayload::Transfer {
                from,
                to,
                resource,
                amount,
            } => serde_json::to_value(world.transfer_resource(*from, *to, *resource, *amount)?)?,
            CommandPayload::CollectorStance {
                profile,
                collector: person,
                stance,
            } => {
                let state = regime::set_stance(
                    &c.collectors,
                    config.regime.as_ref(),
                    world.tick(),
                    profile,
                    *person,
                    *stance,
                )?;
                let result = serde_json::to_value(&state)?;
                collector = Some((profile.clone(), state));
                result
            }
            CommandPayload::LoseRecords { lender } => {
                let loss =
                    regime::lose_records(&world, config.regime.as_ref(), &c.lost_records, lender)?;
                let result = serde_json::to_value(&loss)?;
                records = Some((lender.clone(), loss));
                result
            }
            CommandPayload::LoseCourtRecords { court } => {
                if !regime::is_court(config.regime.as_ref(), *court) {
                    return Err(RuntimeError::InvalidCommand);
                }
                court_loss = Some((*court, world.tick()));
                serde_json::json!({ "court": court, "at": world.tick() })
            }
            CommandPayload::PlantAgent {
                person,
                organization,
                secret,
                loyalty,
            } => {
                world
                    .affiliate(fde_core::world::AffiliateInput {
                        subject: *person,
                        organization: *organization,
                        secret: *secret,
                        loyalty: *loyalty,
                    })
                    .map_err(|_| RuntimeError::InvalidCommand)?;
                serde_json::json!({
                    "person": person, "organization": organization, "secret": secret,
                    "loyalty": loyalty, "at": world.tick(),
                })
            }
            CommandPayload::DestroyLocation { location } => {
                // A place is destroyed once.
                if c.razed.contains(location) {
                    return Err(RuntimeError::InvalidCommand);
                }
                let tick = world.tick();
                let there = |world: &World, account: fde_core::economy::AccountId| {
                    world
                        .economy()
                        .accounts
                        .get(&account)
                        .and_then(|account| account.location)
                        .is_some_and(|at| at.0 == location.0)
                };
                let lives_there = |world: &World, person: PersonId| {
                    world
                        .people()
                        .get(&person)
                        .and_then(|person| person.relations.residence)
                        == Some(*location)
                };
                // Known to be there, or of unknown whereabouts and living
                // there. Somebody on the road is spared.
                let victims: Vec<PersonId> = world
                    .people()
                    .values()
                    .filter(|person| person.life == LifeState::Alive)
                    .filter(|person| match world.current_position(person.id) {
                        Some(CurrentPosition::KnownAt(at)) => at == *location,
                        Some(CurrentPosition::InTransit { .. }) => false,
                        Some(CurrentPosition::Unknown) | None => {
                            person.relations.residence == Some(*location)
                        }
                    })
                    .map(|person| person.id)
                    .collect();
                // Seated there: every current member lived there.
                let seated = |world: &World, owner: fde_core::economy::AccountOwner| match owner {
                    fde_core::economy::AccountOwner::Person(person) => lives_there(world, person),
                    fde_core::economy::AccountOwner::Organization(id) => world
                        .institutions()
                        .organizations
                        .get(&id)
                        .is_some_and(|organization| {
                            let mut current = organization
                                .members
                                .iter()
                                .filter(|row| row.left.is_none())
                                .peekable();
                            current.peek().is_some()
                                && current.all(|row| lives_there(world, row.person))
                        }),
                };
                let courts: Vec<fde_types::OrganizationId> = world
                    .institutions()
                    .organizations
                    .keys()
                    .copied()
                    .filter(|id| {
                        regime::is_court(config.regime.as_ref(), *id)
                            && seated(&world, fde_core::economy::AccountOwner::Organization(*id))
                    })
                    .collect();
                let lenders: Vec<String> = config
                    .regime
                    .iter()
                    .flat_map(|table| table.lenders.iter())
                    .filter(|lender| {
                        world
                            .economy()
                            .accounts
                            .get(&lender.account)
                            .is_some_and(|account| seated(&world, account.owner))
                    })
                    .map(|lender| lender.id.clone())
                    .collect();
                // What is stored there, and the roads through it still open.
                let goods: Vec<(
                    fde_core::economy::AccountId,
                    fde_types::ResourceId,
                    fde_types::Quantity,
                )> = world
                    .economy()
                    .accounts
                    .values()
                    .filter(|account| account.location.map(|at| at.0) == Some(location.0))
                    .flat_map(|account| {
                        account
                            .balances
                            .iter()
                            .filter(|(_, balance)| balance.available > fde_types::Quantity::ZERO)
                            .map(|(resource, balance)| (account.id, *resource, balance.available))
                    })
                    .collect();
                let roads: Vec<fde_core::world::RouteObservation> = world
                    .route_observations()
                    .filter(|route| {
                        route.status != fde_core::world::RouteAvailability::Blocked
                            && route.path.contains(location)
                    })
                    .cloned()
                    .collect();
                // The businesses kept there: they stop for good.
                let mut closed = std::collections::BTreeMap::<&str, Vec<String>>::new();
                closed.insert(
                    "production",
                    config
                        .production
                        .iter()
                        .filter(|schedule| there(&world, schedule.account))
                        .map(|schedule| schedule.id.clone())
                        .collect(),
                );
                closed.insert(
                    "maintenance",
                    config
                        .maintenance
                        .iter()
                        .filter(|schedule| there(&world, schedule.account))
                        .map(|schedule| schedule.id.clone())
                        .collect(),
                );
                closed.insert(
                    "markets",
                    config
                        .prices
                        .iter()
                        .flat_map(|prices| prices.markets.iter())
                        .filter(|market| there(&world, market.stock))
                        .map(|market| market.id.clone())
                        .collect(),
                );
                closed.insert(
                    "lanes",
                    config
                        .planner
                        .iter()
                        .flat_map(|planner| planner.lanes.iter())
                        .filter(|lane| lane.accounts().any(|account| there(&world, account)))
                        .map(|lane| lane.id.clone())
                        .collect(),
                );
                closed.insert(
                    "employers",
                    config
                        .regime
                        .iter()
                        .flat_map(|table| table.employers.iter())
                        .filter(|employer| there(&world, employer.account))
                        .map(|employer| employer.id.clone())
                        .collect(),
                );
                closed.insert(
                    "lenders",
                    config
                        .regime
                        .iter()
                        .flat_map(|table| table.lenders.iter())
                        .filter(|lender| there(&world, lender.account))
                        .map(|lender| lender.id.clone())
                        .collect(),
                );
                closed.retain(|_, ids| !ids.is_empty());
                // What is on its way there never arrives.
                let coming: Vec<(fde_core::economy::ShipmentId, bool)> = world
                    .economy()
                    .shipments
                    .values()
                    .filter(|shipment| {
                        matches!(
                            shipment.status,
                            fde_core::economy::ShipmentStatus::InTransit
                                | fde_core::economy::ShipmentStatus::Blocked
                                | fde_core::economy::ShipmentStatus::Diverted
                        ) && there(&world, shipment.to)
                    })
                    .map(|shipment| (shipment.id, shipment.contract.is_some()))
                    .collect();
                // The supply contracts with an end there, running or
                // suspended, with the owners of both ends: the provider's
                // owner ends a contract over a road, either side a local one.
                let contracts: Vec<(
                    fde_core::economy::ContractId,
                    bool,
                    [fde_core::economy::AccountOwner; 2],
                )> = world
                    .economy()
                    .contracts
                    .values()
                    .filter(|contract| (contract.active || contract.suspended) && !contract.failed)
                    .filter(|contract| {
                        [contract.provider, contract.customer]
                            .into_iter()
                            .any(|account| there(&world, account))
                    })
                    .filter_map(|contract| {
                        let owner =
                            |account| world.economy().accounts.get(&account).map(|a| a.owner);
                        Some((
                            contract.id,
                            contract.route.is_some(),
                            [owner(contract.provider)?, owner(contract.customer)?],
                        ))
                    })
                    .collect();
                if victims.is_empty()
                    && courts.is_empty()
                    && lenders.is_empty()
                    && goods.is_empty()
                    && roads.is_empty()
                    && closed.is_empty()
                    && coming.is_empty()
                {
                    return Err(RuntimeError::InvalidCommand);
                }
                let command_id = &record.command.command_id;
                let mut shipments_lost = Vec::new();
                for (shipment, contracted) in &coming {
                    let input_id = format!("command:{command_id}:shipment:{}", shipment.0);
                    let cause = "location_destroyed".to_string();
                    if *contracted {
                        world.apply_contract(fde_core::world::ContractInput {
                            input_id,
                            observed_at: tick,
                            source: "host".into(),
                            proof: command_id.clone(),
                            command: fde_core::world::ContractCommand::Lose {
                                shipment: *shipment,
                                cause,
                            },
                        })?;
                    } else {
                        world.apply_logistics(fde_core::world::LogisticsInput {
                            input_id,
                            observed_at: tick,
                            source: "host".into(),
                            proof: command_id.clone(),
                            command: fde_core::world::LogisticsCommand::Lose {
                                shipment: *shipment,
                                cause,
                            },
                        })?;
                    }
                    shipments_lost.push(shipment.0);
                }
                // Each is ended by whoever core lets end it. One nobody is
                // left to end stays as it is, named in the record.
                let mut contracts_ended = Vec::new();
                let mut contracts_left = Vec::new();
                for (contract, remote, owners) in &contracts {
                    let mut ended = false;
                    for (index, by) in owners.iter().enumerate() {
                        let command = if *remote {
                            fde_core::world::ContractCommand::Fail {
                                by: *by,
                                contract: *contract,
                                cause: "location_destroyed".into(),
                            }
                        } else {
                            fde_core::world::ContractCommand::CancelLocal {
                                by: *by,
                                contract: *contract,
                            }
                        };
                        let applied = world.apply_contract(fde_core::world::ContractInput {
                            input_id: format!(
                                "command:{command_id}:contract:{}:{index}",
                                contract.0
                            ),
                            observed_at: tick,
                            source: "host".into(),
                            proof: command_id.clone(),
                            command,
                        });
                        match applied {
                            Ok(_) => {
                                ended = true;
                                break;
                            }
                            Err(error) if is_fatal_scheduled(&error) => {
                                return Err(RuntimeError::World(error));
                            }
                            Err(_) => {}
                        }
                    }
                    if ended {
                        contracts_ended.push(contract.0);
                    } else {
                        contracts_left.push(contract.0);
                    }
                }
                for road in &roads {
                    world.apply_route_observation(fde_core::world::RouteObservation {
                        input_id: format!(
                            "command:{}:road:{}",
                            record.command.command_id, road.route_id
                        ),
                        status: fde_core::world::RouteAvailability::Blocked,
                        observed_at: tick,
                        expires_at: road.expires_at.max(tick),
                        source: "host".into(),
                        proof: record.command.command_id.clone(),
                        ..road.clone()
                    })?;
                }
                for person in &victims {
                    let busy = c.world.people().get(person).is_some_and(|person| {
                        person.activity.is_some() || person.suspended_activity.is_some()
                    });
                    razed.push((
                        *person,
                        c.action_causes.get(person).copied().filter(|_| busy),
                    ));
                    world.apply_status(fde_core::world::StatusObservation {
                        input_id: format!("command:{}:{}", record.command.command_id, person.0),
                        subject: *person,
                        observed_at: tick,
                        change: fde_core::world::LifeChange::Dead,
                        source: "host".into(),
                        proof: record.command.command_id.clone(),
                    })?;
                }
                // What is held there now, with what the dead and the ended
                // contracts let go of.
                let goods: Vec<(
                    fde_core::economy::AccountId,
                    fde_types::ResourceId,
                    fde_types::Quantity,
                )> = world
                    .economy()
                    .accounts
                    .values()
                    .filter(|account| account.location.map(|at| at.0) == Some(location.0))
                    .flat_map(|account| {
                        account
                            .balances
                            .iter()
                            .filter(|(_, balance)| balance.available > fde_types::Quantity::ZERO)
                            .map(|(resource, balance)| (account.id, *resource, balance.available))
                    })
                    .collect();
                for (account, resource, amount) in &goods {
                    world.destroy_stock(*account, *resource, *amount, "location_destroyed")?;
                }
                razed_place = Some(*location);
                // What a keeper who just died remembered went with them.
                for lender in &lenders {
                    let loss = regime::lose_records(
                        &world,
                        config.regime.as_ref(),
                        &c.lost_records,
                        lender,
                    )?;
                    razed_records.push((lender.clone(), loss));
                }
                razed_courts.extend(courts.iter().map(|court| (*court, tick)));
                serde_json::json!({
                    "dead": victims,
                    "courts": courts,
                    "lenders": lenders,
                    "destroyed": goods
                        .iter()
                        .map(|(account, resource, amount)| serde_json::json!({
                            "account": account, "resource": resource, "amount": amount,
                        }))
                        .collect::<Vec<_>>(),
                    "roads_closed": roads.iter().map(|road| &road.route_id).collect::<Vec<_>>(),
                    "closed": closed,
                    "shipments_lost": shipments_lost,
                    "contracts_ended": contracts_ended,
                    "contracts_left": contracts_left,
                })
            }
            CommandPayload::LeaveServitude { person, obligation } => {
                serde_json::to_value(world.apply_obligation(fde_core::world::ObligationInput {
                    input_id: format!("command:{}", record.command.command_id),
                    observed_at: world.tick(),
                    source: "host".into(),
                    proof: record.command.command_id.clone(),
                    command: fde_core::world::ObligationCommand::Leave {
                        by: fde_core::economy::AccountOwner::Person(*person),
                        obligation: fde_core::world::ObligationId(*obligation),
                    },
                })?)?
            }
            CommandPayload::FleeServitude { person, obligation } => {
                serde_json::to_value(world.apply_obligation(fde_core::world::ObligationInput {
                    input_id: format!("command:{}", record.command.command_id),
                    observed_at: world.tick(),
                    source: "host".into(),
                    proof: record.command.command_id.clone(),
                    command: fde_core::world::ObligationCommand::Flee {
                        by: fde_core::economy::AccountOwner::Person(*person),
                        obligation: fde_core::world::ObligationId(*obligation),
                    },
                })?)?
            }
            CommandPayload::Rob {
                robber,
                from,
                to,
                resource,
                amount,
            } => serde_json::to_value(world.rob(fde_core::world::RobberyInput {
                input_id: format!("command:{}", record.command.command_id),
                observed_at: world.tick(),
                source: "host".into(),
                proof: record.command.command_id.clone(),
                robber: *robber,
                from: *from,
                to: *to,
                resource: *resource,
                amount: *amount,
            })?)?,
            CommandPayload::SetNeeds {
                revision,
                config: needs,
            } => {
                if *revision
                    != needs_revision
                        .checked_add(1)
                        .ok_or(RuntimeError::Overflow)?
                {
                    return Err(RuntimeError::InvalidCommand);
                }
                needs.validate().map_err(|_| RuntimeError::InvalidCommand)?;
                config.needs = needs.clone();
                needs_revision = *revision;
                serde_json::json!({"revision":revision,"before":c.config.needs,"after":needs})
            }
            CommandPayload::SetTravelPolicy { revision, policy } => {
                if c.pipeline_version < TRAVEL_PIPELINE_VERSION
                    || config.travel.is_none()
                    || *revision
                        != travel_revision
                            .checked_add(1)
                            .ok_or(RuntimeError::Overflow)?
                    || !policy.is_valid()
                {
                    return Err(RuntimeError::InvalidCommand);
                }
                let before = config.travel.replace(*policy);
                travel_revision = *revision;
                serde_json::json!({"revision":revision,"before":before,"after":policy})
            }
            CommandPayload::SetPlanner {
                revision,
                config: planner,
            } => {
                if *revision
                    != planner_revision
                        .checked_add(1)
                        .ok_or(RuntimeError::Overflow)?
                {
                    return Err(RuntimeError::InvalidCommand);
                }
                journal = Some(planner::revise(c, &world, planner)?);
                let before = config.planner.replace(planner.clone());
                planner_revision = *revision;
                serde_json::json!({"revision":revision,"before":before,"after":planner})
            }
            CommandPayload::SetPrices {
                revision,
                config: prices,
            } => {
                if *revision
                    != prices_revision
                        .checked_add(1)
                        .ok_or(RuntimeError::Overflow)?
                {
                    return Err(RuntimeError::InvalidCommand);
                }
                price_journal = Some(prices::revise(c, &mut world, prices)?);
                let before = config.prices.replace(prices.clone());
                prices_revision = *revision;
                serde_json::json!({"revision":revision,"before":before,"after":prices})
            }
            CommandPayload::SetRegime {
                revision,
                config: table,
            } => {
                if *revision
                    != regime_revision
                        .checked_add(1)
                        .ok_or(RuntimeError::Overflow)?
                {
                    return Err(RuntimeError::InvalidCommand);
                }
                regime::revise(c, &world, table)?;
                let before = config.regime.replace((**table).clone());
                regime_revision = *revision;
                serde_json::json!({"revision":revision,"before":before,"after":table})
            }
            CommandPayload::ResumeAction { actor } => {
                serde_json::to_value(world.resume_action(*actor)?)?
            }
            CommandPayload::ObserveLane { lane_id, evidence } => {
                let observed =
                    planner::observation(c, &world, &record.command.command_id, lane_id, evidence)?;
                let result = serde_json::to_value(&observed)?;
                lane = Some((lane_id.clone(), observed));
                result
            }
            CommandPayload::Contract { input } => {
                if input.observed_at != world.tick()
                    || input.input_id.starts_with(planner::PLANNER_INPUT_PREFIX)
                    || input.input_id.starts_with(SETTLE_INPUT_PREFIX)
                    || input.input_id.starts_with(ARRIVE_INPUT_PREFIX)
                    || input.input_id.starts_with(LOSE_INPUT_PREFIX)
                    || matches!(
                        input.command,
                        ContractCommand::SettleLocalPeriod { .. } | ContractCommand::Arrive { .. }
                    )
                {
                    return Err(RuntimeError::InvalidCommand);
                }
                let receipt = world.apply_contract(input.clone())?;
                if matches!(input.command, ContractCommand::DispatchPeriod { .. }) {
                    dispatched = receipt.shipment;
                }
                serde_json::to_value(receipt)?
            }
            CommandPayload::Justice { input } => {
                let (receipt, due) = justice::apply_host(&mut world, c, index, input)?;
                justice_due = due;
                receipt
            }
            CommandPayload::Operation { input } => {
                let (receipt, due) = operations::apply_host(&mut world, c, index, input)?;
                operation_due = due;
                receipt
            }
            CommandPayload::Institution { input } => {
                let (receipt, due) = institutions::apply_host(&mut world, c, index, input)?;
                institution_due = due;
                receipt
            }
        })
    })();
    let (status, reason, result, message, effects) = match result {
        Ok(result) => {
            world.validate()?;
            let mut effects = changes("", &before, &serde_json::to_value(&world)?);
            effects.extend(changes(
                "/runtime/config/needs",
                &serde_json::to_value(&c.config.needs)?,
                &serde_json::to_value(&config.needs)?,
            ));
            effects.extend(changes(
                "/runtime/config/travel",
                &serde_json::to_value(c.config.travel)?,
                &serde_json::to_value(config.travel)?,
            ));
            effects.extend(changes(
                "/runtime/config/planner",
                &serde_json::to_value(&c.config.planner)?,
                &serde_json::to_value(&config.planner)?,
            ));
            effects.extend(changes(
                "/runtime/config/prices",
                &serde_json::to_value(&c.config.prices)?,
                &serde_json::to_value(&config.prices)?,
            ));
            effects.extend(changes(
                "/runtime/config/regime",
                &serde_json::to_value(&c.config.regime)?,
                &serde_json::to_value(&config.regime)?,
            ));
            if let Some(journal) = price_journal {
                effects.extend(changes(
                    "/runtime/prices",
                    &serde_json::to_value(&c.prices)?,
                    &serde_json::to_value(&journal)?,
                ));
                c.prices = journal;
            }
            if let Some(journal) = journal {
                effects.extend(changes(
                    "/runtime/planner",
                    &planner::journal_value(&c.planner)?,
                    &planner::journal_value(&journal)?,
                ));
                c.planner = journal;
            }
            if let Some((id, observed)) = lane {
                let before = serde_json::to_value(c.planner.lanes.get(&id))?;
                effects.extend(changes(
                    &format!("/runtime/planner/lanes/{id}"),
                    &before,
                    &serde_json::to_value(&observed)?,
                ));
                c.planner.lanes.insert(id, observed);
            }
            c.world = world;
            c.config = config;
            c.needs_revision = needs_revision;
            c.travel_revision = travel_revision;
            c.planner_revision = planner_revision;
            c.prices_revision = prices_revision;
            c.regime_revision = regime_revision;
            if let Some((profile, state)) = collector {
                c.collectors.insert(profile, state);
            }
            if let Some((lender, loss)) = records {
                c.lost_records.insert(lender, loss);
            }
            if let Some((court, at)) = court_loss {
                c.court_records_lost.insert(court, at);
            }
            c.lost_records.extend(razed_records);
            c.court_records_lost.extend(razed_courts);
            c.razed.extend(razed_place);
            (
                CommandStatus::Applied,
                ReasonCode::Applied,
                result,
                "Applied typed input".into(),
                effects,
            )
        }
        Err(
            error @ RuntimeError::World(
                WorldError::InvalidPeople
                | WorldError::InvalidEconomy
                | WorldError::InvalidInstitutions
                | WorldError::InvalidJustice
                | WorldError::InvalidReceipt
                | WorldError::InvalidReservation,
            ),
        ) => return Err(error),
        Err(error @ (RuntimeError::Serialization(_) | RuntimeError::Overflow)) => {
            return Err(error);
        }
        Err(error) => (
            CommandStatus::Rejected,
            command_reason(&error),
            Value::Null,
            format!("Rejected without domain mutation: {error}"),
            vec![],
        ),
    };
    c.inputs[index].outcome.status = status;
    c.inputs[index].outcome.applied_tick = Some(c.world.tick());
    c.inputs[index].outcome.reason = reason;
    // Only an applied transition of this actor's already admitted activity can
    // advance its cause cursor. A release may leave the suspended activity
    // structurally unchanged, but its changed custody state is the actual core
    // precondition permitting explicit resumption. No-op statuses and rejected
    // resumes are audits only; they cannot become causes of later settlement.
    let activity_transition = status == CommandStatus::Applied
        && prior_cause.is_some()
        && actor
            .zip(prior_person.as_ref())
            .is_some_and(|(actor, before)| {
                let after = &c.world.people()[&actor];
                let had_activity = before.2.is_some() || before.3.is_some();
                let changed = before.0 != after.life
                    || before.1 != after.legal_status
                    || before.2 != after.activity
                    || before.3 != after.suspended_activity;
                match &record.command.payload {
                    CommandPayload::Status { .. } => {
                        had_activity && changed && result == Value::Bool(true)
                    }
                    CommandPayload::ResumeAction { .. } => {
                        before.3.is_some() && after.activity.is_some() && changed
                    }
                    // Executed custody changes the target exactly like a status.
                    CommandPayload::Justice { .. } => had_activity && changed,
                    _ => false,
                }
            });
    let mut causes = vec![record.root_event];
    if status == CommandStatus::Applied
        && matches!(prior_position, Some(CurrentPosition::InTransit { .. }))
        && actor.is_some_and(|actor| c.world.current_position(actor) != prior_position)
    {
        causes.extend(prior_travel_cause);
    }
    if status == CommandStatus::Applied
        && matches!(record.command.payload, CommandPayload::StartTravel { .. })
    {
        causes.extend(
            c.events
                .iter()
                .rev()
                .take_while(|event| event.tick == c.world.tick())
                .filter(|event| event.kind == "command_applied")
                .map(|event| event.id),
        );
        causes.sort_unstable();
        causes.dedup();
    }
    if activity_transition {
        causes.extend(prior_cause);
    }
    // Each death in a destroyed place ends what that person was doing.
    if status == CommandStatus::Applied && !razed.is_empty() {
        causes.extend(razed.iter().filter_map(|(_, cause)| *cause));
        causes.sort_unstable();
        causes.dedup();
    }
    let id = emit(
        c,
        EventSpec {
            kind: if status == CommandStatus::Applied {
                "command_applied"
            } else {
                "command_rejected"
            },
            actor,
            causes,
            rule: "runtime.command.apply.v1",
            inputs: serde_json::json!({"sequence":record.outcome.sequence,"result":result}),
            effects,
            reason,
            message,
        },
    )?;
    if status == CommandStatus::Applied
        && matches!(record.command.payload, CommandPayload::Contract { .. })
    {
        // An exact replay returns the original receipt; never re-point the
        // cursor at a later event. Settled, lost or cancelled shipments leave it.
        if let Some(shipment) = dispatched {
            c.shipment_causes.entry(shipment).or_insert(id);
        }
        let shipments = &c.world.economy().shipments;
        c.shipment_causes.retain(|shipment, _| {
            shipments.get(shipment).is_some_and(|ship| {
                matches!(
                    ship.status,
                    ShipmentStatus::InTransit | ShipmentStatus::Blocked
                )
            })
        });
    }
    if status == CommandStatus::Applied
        && let Some(due) = justice_due
    {
        justice::track(c, &record.command.payload, due, id);
    }
    if status == CommandStatus::Applied
        && let Some(due) = operation_due
    {
        operations::track(c, &record.command.payload, due, id);
    }
    if status == CommandStatus::Applied
        && let Some(due) = institution_due
    {
        institutions::track(c, &record.command.payload, due, id);
    }
    if status == CommandStatus::Applied
        && let Some(actor) = actor
    {
        if matches!(
            c.world.current_position(actor),
            Some(CurrentPosition::InTransit { .. })
        ) {
            if matches!(record.command.payload, CommandPayload::StartTravel { .. }) {
                c.travel_causes.insert(actor, id);
            }
        } else {
            c.travel_causes.remove(&actor);
        }
        let p = &c.world.people()[&actor];
        if p.activity.is_none() && p.suspended_activity.is_none() {
            c.action_causes.remove(&actor);
        } else if activity_transition {
            c.action_causes.insert(actor, id);
        }
    }
    if status == CommandStatus::Applied {
        for (person, _) in razed {
            c.travel_causes.remove(&person);
            let idle = c
                .world
                .people()
                .get(&person)
                .is_none_or(|p| p.activity.is_none() && p.suspended_activity.is_none());
            if idle {
                c.action_causes.remove(&person);
            }
        }
    }
    Ok(())
}

/// Integrity or arithmetic failure inside scheduled work. Scheduled work has no
/// external input to blame, so such a failure discards the whole candidate tick
/// instead of being audited as a domain refusal. Host commands keep their own
/// classification: an input whose values overflow is rejected without effects.
pub(crate) fn is_fatal_scheduled(error: &WorldError) -> bool {
    matches!(
        error,
        WorldError::InvalidPeople
            | WorldError::InvalidEconomy
            | WorldError::InvalidInstitutions
            | WorldError::InvalidJustice
            | WorldError::InvalidReceipt
            | WorldError::InvalidReservation
            | WorldError::RetrogradeTick
            | WorldError::Overflow
            | WorldError::Economy(EconomyError::Overflow | EconomyError::InvalidLedger)
            | WorldError::People(PeopleError::ArithmeticOverflow | PeopleError::TickOverflow)
    )
}

/// `is_fatal_scheduled` for a runtime error: integrity, arithmetic and
/// serialization failures discard the tick; anything else is a domain refusal
/// of one scheduled input.
pub(crate) fn is_fatal_runtime(error: &RuntimeError) -> bool {
    match error {
        RuntimeError::World(error) => is_fatal_scheduled(error),
        RuntimeError::Serialization(_) | RuntimeError::Overflow => true,
        _ => false,
    }
}

fn command_reason(error: &RuntimeError) -> ReasonCode {
    match error {
        RuntimeError::InvalidCommand => ReasonCode::InvalidInput,
        RuntimeError::World(WorldError::Economy(
            EconomyError::InsufficientAvailable | EconomyError::NoSupply,
        )) => ReasonCode::InsufficientResources,
        RuntimeError::World(
            WorldError::Economy(EconomyError::UnknownAccount | EconomyError::UnknownResource)
            | WorldError::MissingPerson(_)
            | WorldError::MissingOrganization(_),
        ) => ReasonCode::UnknownReference,
        RuntimeError::World(WorldError::Economy(
            EconomyError::NotTransferable | EconomyError::NativeAuthority,
        )) => ReasonCode::ResourcePolicy,
        RuntimeError::World(WorldError::Overflow | WorldError::Economy(EconomyError::Overflow)) => {
            ReasonCode::ArithmeticOverflow
        }
        RuntimeError::World(WorldError::Busy) => ReasonCode::Busy,
        RuntimeError::World(WorldError::ConflictingInput) => ReasonCode::ConflictingInput,
        RuntimeError::World(
            WorldError::InvalidObservation
            | WorldError::Economy(
                EconomyError::SameAccount
                | EconomyError::InvalidReason
                | EconomyError::InvalidQuantity,
            ),
        ) => ReasonCode::InvalidInput,
        _ => ReasonCode::DomainRejected,
    }
}

fn is_zero(value: &u64) -> bool {
    *value == 0
}

/// In-memory sink that feeds every written byte to the SHA-256 hasher.
struct HashWriter(Sha256);

impl std::io::Write for HashWriter {
    fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
        Digest::update(&mut self.0, buffer);
        Ok(buffer.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl HashWriter {
    fn put(&mut self, bytes: &[u8]) {
        use std::io::Write;
        self.write_all(bytes)
            .expect("hashing an in-memory buffer cannot fail");
    }
}

/// Canonical state digest.
///
/// The digest is the SHA-256 of the same byte stream the previous
/// `serde_json::to_vec(serde_json::to_value(HashView))` produced: one JSON
/// object whose keys are ordered like `serde_json`'s ordered map, with each
/// value rendered in the same value-ordered form. Streaming into the hasher
/// keeps that exact stream while deleting the intermediate `Value` tree for
/// the already rendered `world` view and the per-tick serialization of escaped
/// event history.
fn hash(
    scenario: &Scenario,
    canonical: &Canonical,
    world: &Value,
    cached_events: Option<(&[u8], usize)>,
) -> Result<String, RuntimeError> {
    let mut out = HashWriter(Sha256::new());
    out.put(b"{");
    let mut empty = true;

    macro_rules! field {
        ($name:literal, $value:expr) => {{
            if !empty {
                out.put(b",");
            }
            empty = false;
            out.put(concat!("\"", $name, "\":").as_bytes());
            serde_json::to_writer(&mut out, &serde_json::to_value($value)?)?;
        }};
    }
    // For a value that already is a `Value`: write it as it is. `to_value` of
    // a `Value` is a deep copy with the same bytes, so none is made.
    macro_rules! field_value {
        ($name:literal, $value:expr) => {{
            let value: &Value = $value;
            if !empty {
                out.put(b",");
            }
            empty = false;
            out.put(concat!("\"", $name, "\":").as_bytes());
            serde_json::to_writer(&mut out, value)?;
        }};
    }

    field!("action_causes", &canonical.action_causes);
    if !canonical.bars.is_empty() {
        field!("bars", &canonical.bars);
    }
    if !canonical.breakaways.is_empty() {
        field!("breakaways", &canonical.breakaways);
    }
    if !canonical.breakaway_denials.is_empty() {
        field!("breakaway_denials", &canonical.breakaway_denials);
    }
    if !canonical.coups.is_empty() {
        field!("coups", &canonical.coups);
    }
    if !canonical.holds.is_empty() {
        field!("holds", &canonical.holds);
    }
    if !canonical.bent.is_empty() {
        field!("bent", &canonical.bent);
    }
    if !canonical.shields.is_empty() {
        field!("shields", &canonical.shields);
    }
    if !canonical.captives.is_empty() {
        field!("captives", &canonical.captives);
    }
    if !canonical.collectors.is_empty() {
        field!("collectors", &canonical.collectors);
    }
    field!("config", &canonical.config);
    if !canonical.court_records_lost.is_empty() {
        field!("court_records_lost", &canonical.court_records_lost);
    }
    if !canonical.custody.is_empty() {
        field!("custody", &canonical.custody);
    }
    if !canonical.death_marks.is_empty() {
        field!("death_marks", &canonical.death_marks);
    }
    if !canonical.doubts.is_empty() {
        field!("doubts", &canonical.doubts);
    }
    if !canonical.escapers.is_empty() {
        field!("escapers", &canonical.escapers);
    }
    if !canonical.feuds.is_empty() {
        field!("feuds", &canonical.feuds);
    }
    // Events come from the value-ordered JSON cache. Only events appended since
    // the cache was filled are rendered here.
    if !empty {
        out.put(b",");
    }
    empty = false;
    out.put(b"\"events\":[");
    let retained = canonical.events.len();
    let mut rendered = 0;
    if let Some((bytes, count)) = cached_events
        && count > 0
        && count <= retained
        && !bytes.is_empty()
    {
        out.put(bytes);
        rendered = count;
    }
    for (offset, event) in canonical.events.iter().skip(rendered).enumerate() {
        if rendered + offset > 0 {
            out.put(b",");
        }
        serde_json::to_writer(&mut out, &serde_json::to_value(event)?)?;
    }
    out.put(b"]");
    if !canonical.expelled.is_empty() {
        field!("expelled", &canonical.expelled);
    }
    if let Some(folded) = &canonical.folded {
        field!("folded", folded);
    }
    field!("inputs", &canonical.inputs);
    if !canonical.institution_pending.is_empty() {
        field!("institution_pending", &canonical.institution_pending);
    }
    if !canonical.jails.is_empty() {
        field!("jails", &canonical.jails);
    }
    if !canonical.justice_pending.is_empty() {
        field!("justice_pending", &canonical.justice_pending);
    }
    if !canonical.lost_records.is_empty() {
        field!("lost_records", &canonical.lost_records);
    }
    if !canonical.loyalty_tests.is_empty() {
        field!("loyalty_tests", &canonical.loyalty_tests);
    }
    if !canonical.maintenance_jobs.is_empty() {
        field!("maintenance_jobs", &canonical.maintenance_jobs);
    }
    field!("needs_revision", canonical.needs_revision);
    if !canonical.operation_pending.is_empty() {
        field!("operation_pending", &canonical.operation_pending);
    }
    if !canonical.paroles.is_empty() {
        field!("paroles", &canonical.paroles);
    }
    field!("pending", &canonical.pending);
    field!("pipeline_version", canonical.pipeline_version);
    if !canonical.planner.is_empty() {
        field!("planner", &canonical.planner);
    }
    if canonical.planner_revision != 0 {
        field!("planner_revision", canonical.planner_revision);
    }
    if !canonical.prices.is_empty() {
        field!("prices", &canonical.prices);
    }
    if canonical.prices_revision != 0 {
        field!("prices_revision", canonical.prices_revision);
    }
    if !canonical.razed.is_empty() {
        field!("razed", &canonical.razed);
    }
    if !canonical.regime.is_empty() {
        field!("regime", &canonical.regime);
    }
    if !canonical.regime_marks.is_empty() {
        field!("regime_marks", &canonical.regime_marks);
    }
    if !canonical.regime_queue.is_empty() {
        field!("regime_queue", &canonical.regime_queue);
    }
    if canonical.regime_revision != 0 {
        field!("regime_revision", canonical.regime_revision);
    }
    field!("scenario", scenario);
    field!("schema_version", canonical.schema_version);
    if let Some(sealed) = &canonical.sealed {
        field!("sealed", sealed);
    }
    field!("seed", canonical.seed);
    field!("seed_strategy_version", canonical.seed_strategy_version);
    if !canonical.shipment_causes.is_empty() {
        field!("shipment_causes", &canonical.shipment_causes);
    }
    if !canonical.squeezes.is_empty() {
        field!("squeezes", &canonical.squeezes);
    }
    field!("state_version", canonical.state_version);
    if !canonical.travel_causes.is_empty() {
        field!("travel_causes", &canonical.travel_causes);
    }
    if !canonical.travel_decided_at.is_empty() {
        field!("travel_decided_at", &canonical.travel_decided_at);
    }
    if !canonical.travel_episodes.is_empty() {
        field!("travel_episodes", &canonical.travel_episodes);
    }
    if canonical.travel_revision != 0 {
        field!("travel_revision", canonical.travel_revision);
    }
    field_value!("world", world);
    debug_assert!(!empty);
    out.put(b"}");
    Ok(format!("{:x}", out.0.finalize()))
}

fn changes(path: &str, before: &Value, after: &Value) -> Vec<StateChange> {
    if before == after {
        return vec![];
    }
    if let (Value::Object(a), Value::Object(b)) = (before, after) {
        let keys: BTreeSet<_> = a.keys().chain(b.keys()).collect();
        keys.into_iter()
            .flat_map(|key| {
                changes(
                    &format!("{path}/{}", key.replace('~', "~0").replace('/', "~1")),
                    a.get(key).unwrap_or(&Value::Null),
                    b.get(key).unwrap_or(&Value::Null),
                )
            })
            .collect()
    } else if let (Value::Array(a), Value::Array(b)) = (before, after) {
        (0..a.len().max(b.len()))
            .flat_map(|i| {
                changes(
                    &format!("{path}/{i}"),
                    a.get(i).unwrap_or(&Value::Null),
                    b.get(i).unwrap_or(&Value::Null),
                )
            })
            .collect()
    } else {
        vec![StateChange {
            path: path.into(),
            before: before.clone(),
            after: after.clone(),
        }]
    }
}

/// Test-only count of whole-World JSON trees built on the hashing path.
#[cfg(test)]
mod world_trees {
    use std::cell::Cell;

    thread_local! {
        static BUILT: Cell<u64> = const { Cell::new(0) };
    }

    pub(super) fn count() {
        BUILT.with(|built| built.set(built.get() + 1));
    }

    pub(super) fn take() -> u64 {
        BUILT.with(|built| built.replace(0))
    }
}

#[cfg(test)]
mod hash_view_tests {
    use super::*;

    /// One `state_hash()` builds the World tree once (the view it must hash);
    /// writing it into the hash view must not build a second.
    #[test]
    fn state_hash_builds_the_world_tree_once() {
        let mut runtime = Runtime::new(Scenario::laboratory(42).unwrap()).unwrap();
        runtime.step_n(3).unwrap();
        world_trees::take();
        runtime.state_hash().unwrap();
        assert_eq!(world_trees::take(), 1, "World trees built by state_hash()");
    }
}

#[cfg(test)]
mod seal_tests {
    use super::*;

    /// Sealed events are no longer in the hashed window, so the hash must
    /// cover their digest instead.
    #[test]
    fn the_state_hash_covers_the_sealed_digest() {
        let mut scenario = Scenario::laboratory(7).unwrap();
        scenario.config.retention = Some(Retention {
            seal_every_ticks: 2,
            keep_ticks: 1,
            fold_world: false,
        });
        let mut runtime = Runtime::new(scenario).unwrap();
        runtime.step_n(4).unwrap();
        let before = runtime.state_hash().unwrap();
        let sealed = runtime.canonical.sealed.as_mut().expect("sealed by tick 4");
        sealed.digest = "0".repeat(64);
        assert_ne!(runtime.state_hash().unwrap(), before);
    }

    /// Who holds a collector's role and what a lender has lost of its
    /// records are canonical state, so the hash must cover them.
    #[test]
    fn the_state_hash_covers_collectors_and_lost_records() {
        let mut runtime = Runtime::new(Scenario::laboratory(7).unwrap()).unwrap();
        let before = runtime.state_hash().unwrap();
        runtime.canonical.collectors.insert(
            "shark".into(),
            regime::CollectorState {
                acting: fde_types::PersonId(1),
                stance: regime::CollectorStance::Refuse,
                withheld_turns: 0,
                dismissed: vec![],
            },
        );
        let held = runtime.state_hash().unwrap();
        assert_ne!(held, before);
        runtime.canonical.lost_records.insert(
            "bank".into(),
            regime::RecordLoss {
                at: Tick::new(0),
                remembered: BTreeMap::new(),
            },
        );
        assert_ne!(runtime.state_hash().unwrap(), held);
    }

    fn folding(kind: LaboratoryKind) -> Runtime {
        let mut scenario = Scenario::laboratory_of_kind(
            kind,
            7,
            LaboratoryOptions {
                population: 6,
                household_size: 0,
            },
            None,
        )
        .unwrap();
        scenario.config.retention = Some(Retention {
            seal_every_ticks: 2,
            keep_ticks: 1,
            fold_world: true,
        });
        let mut runtime = Runtime::new(scenario).unwrap();
        runtime.step_n(8).unwrap();
        runtime
    }

    /// Folded rows are no longer in the hashed World, so the hash must cover
    /// their digest instead.
    #[test]
    fn the_state_hash_covers_the_folded_digest() {
        let mut runtime = folding(LaboratoryKind::DailyLifeRegional);
        let before = runtime.state_hash().unwrap();
        let folded = runtime.canonical.folded.as_mut().expect("folded by tick 8");
        folded.digest = "0".repeat(64);
        assert_ne!(runtime.state_hash().unwrap(), before);
    }

    /// A store whose every row was folded serializes as absent; its next
    /// rows are published at their place in the whole history.
    #[test]
    fn rows_after_a_wholly_folded_store_keep_their_place() {
        let runtime = folding(LaboratoryKind::DailyLifeCirculationResolute);
        let world = runtime.world();
        let bases = world.history_bases().expect("folded by tick 8");
        assert!(bases.issuer_receipts > 0 && world.issuer_receipts().is_empty());
        let change = |path: &str, after: Value| StateChange {
            path: path.into(),
            before: Value::Null,
            after,
        };
        let mut changes = vec![
            change("/issuer_journal", serde_json::json!(["a", "b"])),
            change("/issuer_journal_other", serde_json::json!(["c"])),
            change("/economy/ledger/3/tick", serde_json::json!(9)),
            change("/economy/ledgers/3", serde_json::json!(9)),
            change("/tick", serde_json::json!(9)),
        ];
        rebase(&mut changes, world);
        let first = bases.issuer_receipts;
        assert_eq!(
            changes,
            vec![
                change(&format!("/issuer_journal/{first}"), "a".into()),
                change(&format!("/issuer_journal/{}", first + 1), "b".into()),
                change("/issuer_journal_other", serde_json::json!(["c"])),
                change(
                    &format!("/economy/ledger/{}/tick", bases.ledger + 3),
                    serde_json::json!(9)
                ),
                change("/economy/ledgers/3", serde_json::json!(9)),
                change("/tick", serde_json::json!(9)),
            ]
        );
    }
}

/// Test-only record of each part of deciders handed to core, in order.
#[cfg(test)]
mod admitted_parts {
    use super::PersonId;
    use std::cell::RefCell;

    thread_local! {
        static PARTS: RefCell<Vec<Vec<PersonId>>> = const { RefCell::new(Vec::new()) };
    }

    pub(super) fn note(part: &[PersonId]) {
        PARTS.with(|parts| parts.borrow_mut().push(part.to_vec()));
    }

    pub(super) fn take() -> Vec<Vec<PersonId>> {
        PARTS.with(|parts| std::mem::take(&mut *parts.borrow_mut()))
    }
}

#[cfg(test)]
mod shuffled_tests {
    use super::*;

    fn worlds() -> Vec<(&'static str, Scenario)> {
        let options = LaboratoryOptions {
            population: 30,
            household_size: 0,
        };
        let plain = Scenario::laboratory_with_options(42, options).unwrap();
        let mut travel = plain.clone();
        travel.config.travel = Some(TravelPolicy::default());
        let mut all = vec![("plain", plain), ("travel", travel)];
        for (name, kind) in [
            ("servitude", LaboratoryKind::DailyLifeLendingServitude),
            ("factions", LaboratoryKind::DailyLifeFactions),
        ] {
            let scenario =
                Scenario::laboratory_of_kind(kind, 42, LaboratoryOptions::default(), None).unwrap();
            all.push((name, scenario));
        }
        all
    }

    /// Runs `ticks` and returns, for each tick, the parts handed to core and
    /// that tick's drawn places.
    fn parts_by_tick(
        mut scenario: Scenario,
        pipeline: Pipeline,
        ticks: u64,
    ) -> Vec<(Vec<Vec<PersonId>>, DrawnPlaces)> {
        scenario.config.pipeline = pipeline;
        let mut runtime = Runtime::new(scenario).unwrap();
        let mut seen = Vec::new();
        for _ in 0..ticks {
            admitted_parts::take();
            let result = runtime.step().unwrap();
            let c = &runtime.canonical;
            let places = drawn_places(c.seed, result.tick, &c.config.actors).unwrap();
            seen.push((admitted_parts::take(), places));
        }
        seen
    }

    /// Under `shuffled` every part of deciders reaches core in the tick's
    /// drawn order, in each kind of world; and that order is not ascending.
    #[test]
    fn every_part_reaches_core_in_the_drawn_order() {
        for (name, scenario) in worlds() {
            let mut out_of_id_order = 0;
            let mut people = 0;
            for (tick, (parts, places)) in parts_by_tick(scenario, Pipeline::Shuffled, 48)
                .into_iter()
                .enumerate()
            {
                for part in parts {
                    people += part.len();
                    for pair in part.windows(2) {
                        assert!(
                            places[&pair[0]] < places[&pair[1]],
                            "{name}, step {tick}: {pair:?} against the drawn order"
                        );
                        out_of_id_order += usize::from(pair[0] > pair[1]);
                    }
                }
            }
            assert!(people > 0, "{name}: nobody decided");
            assert!(out_of_id_order > 0, "{name}: the order was ascending");
        }
    }

    /// `sequential` hands every part in ascending id, as before.
    #[test]
    fn sequential_parts_stay_ascending() {
        for (name, scenario) in worlds() {
            let mut people = 0;
            for (parts, _) in parts_by_tick(scenario, Pipeline::Sequential, 24) {
                for part in parts {
                    people += part.len();
                    assert!(part.windows(2).all(|pair| pair[0] < pair[1]), "{name}");
                }
            }
            assert!(people > 0, "{name}: nothing was seen");
        }
    }

    /// In the plain world there are no tiers: each tick core gets one part,
    /// and it is exactly the tick's deciders in the order core's own draw
    /// gives (computed here from `fde_core::draw`, not with the runtime's
    /// helper), for the run's seed and that tick.
    #[test]
    fn the_plain_world_hands_core_exactly_the_drawn_order() {
        let mut scenario = worlds().remove(0).1;
        scenario.config.pipeline = Pipeline::Shuffled;
        let seed = scenario.seed;
        let ids: Vec<u64> = scenario.config.actors.iter().map(|actor| actor.0).collect();
        let mut runtime = Runtime::new(scenario).unwrap();
        for _ in 0..24 {
            admitted_parts::take();
            let result = runtime.step().unwrap();
            let deciders: BTreeSet<PersonId> = result
                .events
                .iter()
                .filter(|event| event.kind == "decision")
                .filter_map(|event| event.actor)
                .collect();
            let expected: Vec<PersonId> = fde_core::draw::drawn_order(
                seed,
                result.tick.get(),
                fde_core::draw::domain::ORDER,
                0,
                &ids,
            )
            .unwrap()
            .into_iter()
            .map(PersonId)
            .filter(|person| deciders.contains(person))
            .collect();
            assert!(expected.len() > 1);
            assert_eq!(admitted_parts::take(), vec![expected], "{:?}", result.tick);
        }
    }

    /// The bound are asked before everybody else whatever the draw: the
    /// first part of a tick with bound deciders holds only bound people, the
    /// parts after it none, and some bound person drawn later than a free
    /// one is still asked first.
    #[test]
    fn the_bound_are_asked_first_whatever_the_draw() {
        let mut scenario = Scenario::laboratory_of_kind(
            LaboratoryKind::DailyLifeLendingServitude,
            42,
            LaboratoryOptions::default(),
            None,
        )
        .unwrap();
        scenario.config.pipeline = Pipeline::Shuffled;
        let mut runtime = Runtime::new(scenario).unwrap();
        let mut ahead_of_an_earlier_draw = 0;
        for _ in 0..240 {
            let bound_before: BTreeSet<PersonId> = runtime
                .canonical
                .config
                .actors
                .iter()
                .copied()
                .filter(|actor| runtime.world().bound_employer(*actor).is_some())
                .collect();
            admitted_parts::take();
            let result = runtime.step().unwrap();
            let parts = admitted_parts::take();
            let c = &runtime.canonical;
            let places = drawn_places(c.seed, result.tick, &c.config.actors).unwrap();
            // The regime binds and frees before the decisions of the same
            // tick: who is bound after the tick was bound when it decided
            // (the first part); who was bound before and after was so too.
            let after = |person: &PersonId| c.world.bound_employer(*person).is_some();
            let bound = |person: &PersonId| bound_before.contains(person) && after(person);
            let Some(first) = parts.first().filter(|part| part.iter().any(&bound)) else {
                continue;
            };
            assert!(first.iter().all(&after), "{:?}: {first:?}", result.tick);
            for part in &parts[1..] {
                assert!(!part.iter().any(&bound), "{:?}: {part:?}", result.tick);
                ahead_of_an_earlier_draw += first
                    .iter()
                    .filter(|held| part.iter().any(|free| places[free] < places[*held]))
                    .count();
            }
            if ahead_of_an_earlier_draw > 0 && result.tick.get() >= 48 {
                break;
            }
        }
        assert!(
            ahead_of_an_earlier_draw > 0,
            "no bound person was asked before a free one drawn earlier"
        );
    }

    /// The hiring queue under a drawn order: those after the last hired in
    /// the draw are asked first, then the rest, each part in the draw; the
    /// last hired keeps a place when not deciding; one with no place puts
    /// everybody first. By id the split would be another.
    #[test]
    fn the_queue_splits_after_the_last_hired_in_the_draw() {
        let mut scenario = Scenario::laboratory_of_kind(
            LaboratoryKind::DailyLifeRegional,
            1517,
            LaboratoryOptions {
                population: 8,
                household_size: 0,
            },
            None,
        )
        .unwrap();
        let market = scenario
            .config
            .prices
            .as_ref()
            .unwrap()
            .markets
            .iter()
            .find(|market| market.id == "market")
            .unwrap()
            .stock;
        let q = |scaled| Quantity::from_scaled(scaled).unwrap();
        scenario.config.regime = Some(RegimeConfig {
            version: 1,
            period_ticks: 4,
            employers: vec![Employer {
                id: "market".into(),
                account: market,
                resource: ResourceId(1),
                payroll_per_period: q(2_000),
                leader: None,
                measures: vec![],
                work_bound: Some(WorkBound {
                    positions: 1,
                    reserve_draw_per_period: q(50_000),
                    reserve_floor: q(0),
                    over_limit: OverLimit::Refuse,
                    vacancies: Vacancies::LongestWaiting,
                    retained_share_ppm: 0,
                }),
            }],
            tax: None,
            lenders: vec![],
            recovery: vec![],
            offences: None,
            disregard: Vec::new(),
            allegiance: None,
            investigators: vec![],
        });
        let mut c = Runtime::new(scenario).unwrap().canonical;
        let actors = c.config.actors.clone();
        // Who is in the market's queue: by id, with a last hired above all,
        // exactly they are asked after.
        c.regime_queue.insert("market".into(), PersonId(u64::MAX));
        let (outside, members) = regime::admission_order(&c, &actors, None);
        assert!(members.len() >= 4, "{members:?}");

        // A draw that is the ids reversed; the last hired is in the middle
        // of the members and is not deciding this tick.
        let places: DrawnPlaces = actors
            .iter()
            .rev()
            .enumerate()
            .map(|(place, actor)| (*actor, place))
            .collect();
        let last = members[members.len() / 2];
        c.regime_queue.insert("market".into(), last);
        let deciding: Vec<PersonId> = in_tick_order(
            Some(&places),
            actors
                .iter()
                .copied()
                .filter(|actor| *actor != last)
                .collect(),
        );
        let (first, after) = regime::admission_order(&c, &deciding, Some(&places));
        // In a reversed draw "after the last hired" are the lower ids.
        let expected_first: Vec<PersonId> = deciding
            .iter()
            .copied()
            .filter(|actor| outside.contains(actor) || *actor < last)
            .collect();
        let expected_after: Vec<PersonId> = deciding
            .iter()
            .copied()
            .filter(|actor| members.contains(actor) && *actor > last)
            .collect();
        assert!(!expected_after.is_empty() && expected_first.iter().any(|a| members.contains(a)));
        assert_eq!((first, after), (expected_first, expected_after.clone()));
        // By id the same people split the other way round.
        let (_, after_by_id) = regime::admission_order(&c, &deciding, None);
        assert!(after_by_id.iter().all(|actor| *actor < last));
        assert_ne!(after_by_id, expected_after);

        // A last hired with no place in the draw: everybody is asked first.
        c.regime_queue.insert("market".into(), PersonId(99));
        let (first, after) = regime::admission_order(&c, &deciding, Some(&places));
        assert_eq!((first, after), (deciding, Vec::new()));
    }

    /// The permutation covers every actor once and changes from tick to tick.
    #[test]
    fn the_drawn_order_is_a_permutation_that_changes_each_tick() {
        let actors: Vec<PersonId> = (1..=30).map(PersonId).collect();
        let at = |tick: u64| drawn_places(7, Tick::new(tick), &actors).unwrap();
        let (one, two) = (at(1), at(2));
        for places in [&one, &two] {
            let mut seen: Vec<usize> = places.values().copied().collect();
            seen.sort_unstable();
            assert_eq!(seen, (0..30).collect::<Vec<_>>());
        }
        assert_ne!(one, two);
        assert_eq!(one, at(1));
        assert_ne!(one, drawn_places(8, Tick::new(1), &actors).unwrap());
        // Somebody without a place goes last; without places nothing moves.
        let given = vec![PersonId(99), PersonId(3), PersonId(1)];
        assert_eq!(in_tick_order(None, given.clone()), given);
        assert_eq!(
            *in_tick_order(Some(&one), given).last().unwrap(),
            PersonId(99)
        );
    }
}
