use std::collections::BTreeMap;

mod stories;

use fde_core::{
    assets::{AssetDescription, AssetId, AssetRegistry},
    economy::{
        AccountId, AccountOwner, Economy, OpeningAccount, OpeningStock, RouteSummary, StockLocation,
    },
    institutions::{Eligibility, GovernancePolicy, Institutions, Office, Organization},
    justice::{AuthorityGrant, Competency, Justice, LegalProfile},
    people::{
        ActionCapability, ActionCost, ActionKind, ActionTemplate, ActionTemplateConfig,
        ActivityKind, DecisionConfig, Individual, Need, NeedConfig, NeedRelief, NeedValue,
        PaymentFlow, WealthRule,
    },
    resources::{Catalogue, ProductionAuthority, ResourceDefinition},
    world::{
        ActionBinding, ActorBinding, ArrearsTerms, AssetRole, ContractCommand, ContractInput,
        CurrentPosition, Household, InterestRule, IssuerChannel, IssuerCommand, IssuerInput,
        OperationalConfig, ProductionAvailability, Provision, RelocationObservation,
        RouteAvailability, RouteEvidence, RouteObservation, ServiceBinding, ServiceCapacity,
        ServiceDefinition, ServiceId, ServiceStaffing, World,
    },
};
use fde_types::{LocationId, OfficeId, OrganizationId, PersonId, Quantity, ResourceId, Tick};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::budget::laboratory_default_events;
use crate::{
    Band, Discipline, Employer, HostageTerms, HostageWork, HostageWorkBy, Indenture, LaneFunding,
    LaneRemittance, LaneTier, LeaderGate, LeaderTrait, Lender, MaintenanceSchedule, Market,
    Measure, OffenceRule, OpeningLane, OverLimit, PRICES_VERSION, PlannerConfig, PriceConfig,
    ProductionSchedule, REGIME_VERSION, RecoveryKind, RecoveryProfile, RecoveryStep, RegimeConfig,
    Relation, RelationTerms, Restitution, RuntimeConfig, RuntimeError, SCHEMA_VERSION, Strain,
    SupplyLane, Vacancies, WorkBound,
};

/// Stable factions and cast of the integrated FDE-15 fixture. They are fixed
/// identities, independent of the seed and of the population.
const FDE15_GENERATOR: OrganizationId = OrganizationId(1);
const FDE15_MARKET: OrganizationId = OrganizationId(2);
const FDE15_COURT: OrganizationId = OrganizationId(3);
/// Where servitude is lawful, the firm that owns the generator site's store:
/// it sells food to the market over the road and answers for what is lost.
const FDE15_SUPPLIER: OrganizationId = OrganizationId(4);
const FDE15_COMMANDER: PersonId = PersonId(1);
const FDE15_DEPUTY: PersonId = PersonId(2);
const FDE15_STEWARD: PersonId = PersonId(3);
const FDE15_JUDGE: PersonId = PersonId(4);
/// Where servitude is lawful, the blade: a resource nothing makes or uses.
pub const SERVITUDE_BLADE: ResourceId = ResourceId(6);

/// A bound on one trait of a leader's character.
fn gate(leader_trait: LeaderTrait, at_least: Option<i16>, at_most: Option<i16>) -> LeaderGate {
    LeaderGate {
        leader_trait,
        at_least,
        at_most,
    }
}

/// The first resident outside the cast: where servitude is lawful, the
/// outlaw on the court's record.
const FDE15_OUTLAW: PersonId = PersonId(5);
/// Office IDs are globally unique across organizations.
const FDE15_COMMANDER_OFFICE: OfficeId = OfficeId(1);
const FDE15_JUDGE_OFFICE: OfficeId = OfficeId(2);
const FDE15_SUPPLIER_OFFICE: OfficeId = OfficeId(3);
/// The cast needs the commander, an eligible deputy, the market steward, the
/// judge and at least one independent.
const FDE15_MIN_POPULATION: usize = 5;
const FDE15_JURISDICTION: &str = "district";
/// Stable logical sites of the connected FDE-15 form. They are canonical
/// domain identities, not tile coordinates: the addon map projects them.
const FDE15_GENERATOR_SITE: LocationId = LocationId(1);
const FDE15_MARKET_SITE: LocationId = LocationId(2);
const FDE15_COURT_SITE: LocationId = LocationId(3);
/// Finite, checked route/evidence expiry of the connected form. It covers the
/// declared 10_000-tick execution horizon and stays a JavaScript-safe integer
/// (the browser snapshot parser refuses precision-losing numbers).
const FDE15_ROUTE_EXPIRY: u64 = 100_000;
/// Absolute scarcity stock: three generator runs of fuel, one overhaul and
/// change of spare parts, and the opening power that funds the first
/// contracted period.
const FDE15_FUEL_OPENING: i64 = 3_000;
const FDE15_PARTS_OPENING: i64 = 3_000;
const FDE15_POWER_OPENING: i64 = 3_000;
/// One local power period: three absolute units, paid with eight credits,
/// settled every four ticks.
const FDE15_POWER_PER_PERIOD: i64 = 3_000;
const FDE15_POWER_WAGE: i64 = 8_000;
const FDE15_POWER_PERIOD_TICKS: u64 = 4;
/// Daily-life operating horizon: 60 generator runs and 60 overhauls over 240
/// ticks, with no replenishment or automatic dispatch beyond explicit schedules.
const DAILY_LIFE_FUEL_OPENING: i64 = 60_000;
const DAILY_LIFE_PARTS_OPENING: i64 = 120_000;
/// Planner variant: declared market food burn per person per period (scaled).
const DAILY_LIFE_PLANNER_BURN_PER_PERSON: i64 = 400;
/// The circulation kinds' fee for one use of a facility service: 0.25 credit.
const DAILY_LIFE_SERVICE_FEE: i64 = 250;
/// Scaled food the regional kind's farm yields per person and run (every
/// four ticks); measured purchases were about 0.27 per person and period.
const DAILY_LIFE_FARM_PER_PERSON: i64 = 300;
/// The regional variant's own `(site, buy action, work action)` pairs; the
/// market site keeps actions 2 and 3.
const REGIONAL_SITE_ACTIONS: [(LocationId, u64, u64); 2] =
    [(FDE15_GENERATOR_SITE, 9, 10), (FDE15_COURT_SITE, 11, 12)];

/// Canonical generation options, preserved across resets and input replay.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LaboratoryOptions {
    pub population: usize,
    /// Everyone is assigned to a household of at most this many people; the
    /// seed decides how many the first one holds and the rest fill in id
    /// order. Zero declares no households.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub household_size: u32,
}

fn is_zero_u32(value: &u32) -> bool {
    *value == 0
}

impl Default for LaboratoryOptions {
    fn default() -> Self {
        Self {
            population: 30,
            household_size: 0,
        }
    }
}

/// Host-resolved initial logical places; geometry remains outside runtime/core.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LaboratorySpace {
    pub source: String,
    pub market: Option<LocationId>,
    pub locations: BTreeMap<PersonId, LocationId>,
}

impl LaboratorySpace {
    fn validate(&self, population: usize) -> Result<(), RuntimeError> {
        let count = u64::try_from(population).map_err(|_| RuntimeError::InvalidScenario)?;
        if self.source.trim().is_empty()
            || self.market.is_some_and(|id| id.0 == 0)
            || self
                .locations
                .iter()
                .any(|(actor, location)| actor.0 == 0 || actor.0 > count || location.0 == 0)
        {
            return Err(RuntimeError::InvalidScenario);
        }
        Ok(())
    }
}

/// Which built-in laboratory fixture a scenario was generated as. The kind is
/// validated against the generated structure and decides which builder a reset,
/// reseed or resize uses, so a scarcity fixture is never silently replaced by
/// the standard laboratory. `Standard` is the default and is omitted from the
/// wire, keeping the standard laboratory and custom scenarios byte-identical.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LaboratoryKind {
    #[default]
    Standard,
    FuelShortage,
    Fde15,
    DailyLife,
    /// Daily life with the Stage 2 organization planner (pipeline v2).
    DailyLifePlanner,
    /// The planner variant plus stepped regional prices, one market per
    /// inhabited site with its own buy and work templates (pipeline v2).
    DailyLifeRegional,
    /// The regional variant under a regime table that defers unpaid wages.
    DailyLifeRegionalFlexible,
    /// The regional variant under a regime table that first rescues the
    /// market employer through a declared court issuer.
    DailyLifeRegionalResolute,
    /// The flexible regime plus wealth-sensitive decisions.
    DailyLifeCirculationFlexible,
    /// The resolute regime plus wealth-sensitive decisions.
    DailyLifeCirculationResolute,
    /// The circulation world under the resolute table with a bank at the
    /// market: moderate interest, recovery through the court.
    DailyLifeLendingBank,
    /// The same world with a loan shark at the market: high compound
    /// interest, recovery by its own collector, outside the law.
    DailyLifeLendingShark,
    /// The bank's world where the table makes servitude for a debt lawful:
    /// the court orders it, the Generator Directorate carries it out as
    /// police, and debtors may enter it on their own.
    DailyLifeLendingServitude,
    /// The flexible circulation world with a band on the run whose leader
    /// hears two lieutenants, one for striking and one for gain, and the
    /// riders who hunt it.
    DailyLifeTwoVoices,
    /// The same economy with a settled family whose leader all trust, one
    /// of his lieutenants secretly its rival's, and his search for them.
    DailyLifeOneAtTheTable,
    /// The flexible circulation world with a crew run for gain: it takes
    /// protection money, those who pay may tell the court, and a lot as
    /// large as it stands against it.
    DailyLifeForGain,
    /// The flexible circulation world where an employer that pays late, the
    /// court and a small firm each have somebody inside who is a rival's:
    /// every way an organization is lost and won back.
    DailyLifeFactions,
}

impl LaboratoryKind {
    fn is_standard(&self) -> bool {
        *self == Self::Standard
    }

    /// Number of organizations the builder always generates. A generation
    /// invariant, never tuning.
    fn organizations(self) -> usize {
        match self {
            Self::Standard | Self::FuelShortage => 1,
            Self::Fde15
            | Self::DailyLife
            | Self::DailyLifePlanner
            | Self::DailyLifeRegional
            | Self::DailyLifeRegionalFlexible
            | Self::DailyLifeRegionalResolute
            | Self::DailyLifeCirculationFlexible
            | Self::DailyLifeCirculationResolute
            | Self::DailyLifeLendingBank
            | Self::DailyLifeLendingShark => 3,
            Self::DailyLifeLendingServitude => 4,
            Self::DailyLifeTwoVoices
            | Self::DailyLifeOneAtTheTable
            | Self::DailyLifeForGain
            | Self::DailyLifeFactions => 5,
        }
    }

    /// Where `person` lives as the world opens, where the kind has the
    /// three logical sites: the commander and deputy at the generator's, the
    /// judge at the court's, whoever the kind's own story puts elsewhere
    /// there, and everybody else at the market's. A host that draws a map
    /// places each where this says.
    pub fn home_site(self, person: PersonId) -> Option<LocationId> {
        if !self.is_fde15_family() {
            return None;
        }
        Some(match person.0 {
            1 | 2 => FDE15_GENERATOR_SITE,
            // The firm that owns the generator site's store has people of
            // its own.
            6 | 7 if self.servitude() => FDE15_GENERATOR_SITE,
            4 => FDE15_COURT_SITE,
            _ if stories::away(self, person) => FDE15_COURT_SITE,
            _ => FDE15_MARKET_SITE,
        })
    }

    /// The connected FDE-15 family: the three-faction graph, stable cast and
    /// logical sites (FDE-15, daily life and its planner variant).
    pub fn is_fde15_family(self) -> bool {
        matches!(self, Self::Fde15 | Self::DailyLife | Self::DailyLifePlanner) || self.is_regional()
    }

    /// The regional-price family: the regional variant and its regime forms.
    pub fn is_regional(self) -> bool {
        matches!(
            self,
            Self::DailyLifeRegional
                | Self::DailyLifeRegionalFlexible
                | Self::DailyLifeRegionalResolute
                | Self::DailyLifeCirculationFlexible
                | Self::DailyLifeCirculationResolute
                | Self::DailyLifeLendingBank
                | Self::DailyLifeLendingShark
                | Self::DailyLifeLendingServitude
                | Self::DailyLifeTwoVoices
                | Self::DailyLifeOneAtTheTable
                | Self::DailyLifeForGain
                | Self::DailyLifeFactions
        )
    }

    /// The regime table of the kind: `Some(true)` rescues through an issuer.
    fn regime_rescues(self) -> Option<bool> {
        match self {
            Self::DailyLifeRegionalFlexible
            | Self::DailyLifeCirculationFlexible
            | Self::DailyLifeTwoVoices
            | Self::DailyLifeOneAtTheTable
            | Self::DailyLifeForGain
            | Self::DailyLifeFactions => Some(false),
            Self::DailyLifeRegionalResolute
            | Self::DailyLifeCirculationResolute
            | Self::DailyLifeLendingBank
            | Self::DailyLifeLendingShark
            | Self::DailyLifeLendingServitude => Some(true),
            _ => None,
        }
    }

    /// Whether people's decisions are wealth-sensitive.
    fn circulation(self) -> bool {
        matches!(
            self,
            Self::DailyLifeCirculationFlexible
                | Self::DailyLifeCirculationResolute
                | Self::DailyLifeLendingBank
                | Self::DailyLifeLendingShark
                | Self::DailyLifeLendingServitude
                | Self::DailyLifeTwoVoices
                | Self::DailyLifeOneAtTheTable
                | Self::DailyLifeForGain
                | Self::DailyLifeFactions
        )
    }

    /// The lending kinds: `Some(true)` is the loan shark, `Some(false)` the
    /// bank.
    fn lending(self) -> Option<bool> {
        match self {
            Self::DailyLifeLendingBank | Self::DailyLifeLendingServitude => Some(false),
            Self::DailyLifeLendingShark => Some(true),
            _ => None,
        }
    }

    /// Whether the table makes servitude for a debt lawful and declares a
    /// police apart from the court.
    fn servitude(self) -> bool {
        self == Self::DailyLifeLendingServitude
    }

    /// Whether the kind declares the scarcity catalogue (fuel, spare parts and
    /// power as resources 3..=5).
    fn scarcity(self) -> bool {
        !self.is_standard()
    }

    /// Only kinds whose builder places people and the market in a host space.
    pub fn supports_space(self) -> bool {
        true
    }
}

/// Immutable initial World plus declared tuning. Custom JSON is accepted via
/// serde then validated by Runtime::new; the library never opens file paths.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Scenario {
    pub schema_version: u32,
    pub seed: u64,
    pub world: World,
    pub config: RuntimeConfig,
    pub accounts: Vec<AccountId>,
    pub assumptions: Vec<String>,
    /// A custom scenario must set false. Only the built-in fixture is rebuilt
    /// from a changed seed; custom worlds otherwise retain their exact template.
    pub laboratory: bool,
    pub laboratory_options: Option<LaboratoryOptions>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub laboratory_space: Option<LaboratorySpace>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub actor_selection_explicit: bool,
    #[serde(default, skip_serializing_if = "LaboratoryKind::is_standard")]
    pub laboratory_kind: LaboratoryKind,
}

impl Scenario {
    fn explicit_actor_selection(&self) -> bool {
        self.actor_selection_explicit
            || !self
                .config
                .actors
                .iter()
                .copied()
                .eq(self.world.people().keys().copied())
    }

    pub(crate) fn automated_count_at(&self, population: usize) -> Result<usize, RuntimeError> {
        if !self.laboratory {
            return Err(RuntimeError::InvalidScenario);
        }
        let count = u64::try_from(population).map_err(|_| RuntimeError::InvalidScenario)?;
        Ok(if self.explicit_actor_selection() {
            self.config
                .actors
                .iter()
                .filter(|actor| actor.0 <= count)
                .count()
        } else {
            population
        })
    }
    pub(crate) fn validate(&self) -> Result<(), RuntimeError> {
        if self.schema_version != SCHEMA_VERSION
            || self.world.tick() != Tick::ZERO
            || (self.laboratory && self.laboratory_options.is_none())
            || self.laboratory_options.is_some_and(|options| {
                options.population == 0 || options.population != self.world.people().len()
            })
            || self
                .world
                .people()
                .values()
                .any(|p| p.activity.is_some() || p.suspended_activity.is_some())
            // Like activities, journeys need a runtime start event as cause.
            || self.world.people().keys().any(|person| {
                matches!(
                    self.world.current_position(*person),
                    Some(CurrentPosition::InTransit { .. })
                )
            })
            || !self.world.receipts().is_empty()
        {
            return Err(RuntimeError::InvalidScenario);
        }
        self.world.validate()?;
        self.validate_kind()?;
        if let Some(space) = &self.laboratory_space {
            if !self.laboratory {
                return Err(RuntimeError::InvalidScenario);
            }
            space.validate(self.world.people().len())?;
            for person in self.world.people().keys() {
                let expected = space
                    .locations
                    .get(person)
                    .copied()
                    .map(CurrentPosition::KnownAt)
                    .unwrap_or(CurrentPosition::Unknown);
                if self.world.current_position(*person) != Some(expected) {
                    return Err(RuntimeError::InvalidScenario);
                }
            }
            let market_account_index = if self.laboratory_kind.is_fde15_family() {
                1
            } else {
                0
            };
            let market = self
                .accounts
                .get(market_account_index)
                .and_then(|id| self.world.economy().accounts.get(id));
            if market.is_none_or(|account| {
                account.location != space.market.map(|id| StockLocation(id.0))
            }) {
                return Err(RuntimeError::InvalidScenario);
            }
        }
        self.config.validate(&self.world)
    }

    /// A non-laboratory scenario is `Standard` by construction. A laboratory
    /// must carry the identity its kind generates (scarcity catalogue and
    /// organization set), so a relabelled world cannot be rebuilt as a
    /// different fixture. Extending a laboratory (extra recipes, accounts) stays
    /// valid; only the identity markers are checked.
    fn validate_kind(&self) -> Result<(), RuntimeError> {
        let kind = self.laboratory_kind;
        if !self.laboratory {
            return if kind.is_standard() {
                Ok(())
            } else {
                Err(RuntimeError::InvalidScenario)
            };
        }
        let catalogue = &self.world.economy().catalogue;
        let named = |id: u64, name: &str| {
            catalogue
                .resources
                .iter()
                .any(|resource| resource.id == ResourceId(id) && resource.name == name)
        };
        let has_scarcity = named(3, "fuel") && named(4, "spare parts") && named(5, "power");
        let organizations = &self.world.institutions().organizations;
        if has_scarcity != kind.scarcity()
            || organizations.len() != kind.organizations()
            || (self.laboratory_space.is_some() && !kind.supports_space())
            || (kind.is_fde15_family()
                && (self.world.people().len() < kind.least_population()
                    || ![FDE15_GENERATOR, FDE15_MARKET, FDE15_COURT]
                        .iter()
                        .all(|id| organizations.contains_key(id))))
        {
            return Err(RuntimeError::InvalidScenario);
        }
        Ok(())
    }

    /// Rebuilds the fixture of this kind from a seed and options, never the
    /// standard laboratory by default. A kind without spatial support rejects a
    /// space instead of dropping it.
    fn rebuild(
        kind: LaboratoryKind,
        seed: u64,
        options: LaboratoryOptions,
        space: Option<LaboratorySpace>,
    ) -> Result<Self, RuntimeError> {
        if space.is_some() && !kind.supports_space() {
            return Err(RuntimeError::InvalidScenario);
        }
        let mut scenario = match kind {
            LaboratoryKind::Standard => Self::build_laboratory(seed, options, space, false),
            LaboratoryKind::FuelShortage => Self::build_laboratory(seed, options, space, true),
            LaboratoryKind::Fde15 => Self::build_fde15_laboratory(seed, options, space),
            LaboratoryKind::DailyLife
            | LaboratoryKind::DailyLifePlanner
            | LaboratoryKind::DailyLifeRegional
            | LaboratoryKind::DailyLifeRegionalFlexible
            | LaboratoryKind::DailyLifeRegionalResolute
            | LaboratoryKind::DailyLifeCirculationFlexible
            | LaboratoryKind::DailyLifeCirculationResolute
            | LaboratoryKind::DailyLifeLendingBank
            | LaboratoryKind::DailyLifeLendingShark
            | LaboratoryKind::DailyLifeLendingServitude
            | LaboratoryKind::DailyLifeTwoVoices
            | LaboratoryKind::DailyLifeOneAtTheTable
            | LaboratoryKind::DailyLifeForGain
            | LaboratoryKind::DailyLifeFactions => {
                Self::build_daily_life_laboratory(seed, options, space, kind)
            }
        }?;
        scenario.assign_households(seed, options.household_size)?;
        Ok(scenario)
    }

    /// Declare the households of a generated world: the seed decides how
    /// many people the first one holds, and the rest fill in id order.
    fn assign_households(&mut self, seed: u64, size: u32) -> Result<(), RuntimeError> {
        if size == 0 {
            return Ok(());
        }
        let people: Vec<PersonId> = self.world.people().keys().copied().collect();
        let width = usize::try_from(size).map_err(|_| RuntimeError::InvalidScenario)?;
        if width < 2 || width > people.len() {
            return Err(RuntimeError::InvalidScenario);
        }
        let first = 1 + usize::try_from(seed % u64::from(size))
            .map_err(|_| RuntimeError::InvalidScenario)?;
        let (head, rest) = people.split_at(first.min(people.len()));
        let households = std::iter::once(head)
            .chain(rest.chunks(width))
            .filter(|members| !members.is_empty())
            .zip(1u32..)
            .map(|(members, id)| Household {
                id,
                members: members.to_vec(),
            })
            .collect();
        self.world
            .declare_households(households)
            .map_err(|_| RuntimeError::InvalidScenario)
    }

    pub(crate) fn reseed(&self, seed: u64) -> Result<Self, RuntimeError> {
        if self.laboratory {
            // Keep original scenario tuning, never the runtime's edited rules.
            let mut scenario = Self::rebuild(
                self.laboratory_kind,
                seed,
                self.laboratory_options
                    .ok_or(RuntimeError::InvalidScenario)?,
                self.laboratory_space.clone(),
            )?;
            scenario.config = self.config.clone();
            scenario.actor_selection_explicit = self.explicit_actor_selection();
            Ok(scenario)
        } else {
            let mut scenario = self.clone();
            scenario.seed = seed;
            Ok(scenario)
        }
    }

    pub(crate) fn resize(&self, seed: u64, population: usize) -> Result<Self, RuntimeError> {
        let count = u64::try_from(population).map_err(|_| RuntimeError::InvalidScenario)?;
        let space = self.laboratory_space.clone().map(|mut space| {
            space.locations.retain(|actor, _| actor.0 <= count);
            space
        });
        self.resize_with_space(seed, population, space)
    }

    pub(crate) fn resize_with_space(
        &self,
        seed: u64,
        population: usize,
        space: Option<LaboratorySpace>,
    ) -> Result<Self, RuntimeError> {
        if !self.laboratory {
            return Err(RuntimeError::InvalidScenario);
        }
        let options = self
            .laboratory_options
            .ok_or(RuntimeError::InvalidScenario)?;
        let mut rebuilt = Self::rebuild(
            self.laboratory_kind,
            seed,
            LaboratoryOptions {
                population,
                ..options
            },
            space,
        )?;
        let generated_actors = rebuilt.config.actors.clone();
        let generated_activity_mapping = rebuilt.config.activity_mapping.clone();
        let generated_budget = rebuilt.config.max_events;
        // The variant's lane names account ids that move with the population.
        let generated_planner = rebuilt.config.planner.clone();
        let generated_prices = rebuilt.config.prices.clone();
        let generated_regime = rebuilt.config.regime.clone();
        let generated_production = rebuilt.config.production.clone();
        let original_default_budget = laboratory_default_events(options.population)?;
        rebuilt.config = self.config.clone();
        for (kind, activity) in generated_activity_mapping {
            rebuilt
                .config
                .activity_mapping
                .entry(kind)
                .or_insert(activity);
        }
        if self.laboratory_kind == LaboratoryKind::DailyLifePlanner
            || self.laboratory_kind.is_regional()
        {
            rebuilt.config.planner = generated_planner;
        }
        // The markets name accounts and resident counts of the population.
        if self.laboratory_kind.is_regional() {
            // The table names the market accounts and the issuer.
            rebuilt.config.regime = generated_regime;
            rebuilt.config.prices = generated_prices;
            // The farm names the court store and scales with the population.
            rebuilt.config.production = generated_production;
        }
        rebuilt.actor_selection_explicit = self.explicit_actor_selection();
        rebuilt.config.actors = if rebuilt.actor_selection_explicit {
            self.config
                .actors
                .iter()
                .copied()
                .filter(|actor| rebuilt.world.people().contains_key(actor))
                .collect()
        } else {
            generated_actors
        };
        if self.config.max_events == original_default_budget {
            rebuilt.config.max_events = generated_budget;
        }
        rebuilt.validate()?;
        Ok(rebuilt)
    }

    /// Thirty real people share a finite shop/employer. Opening food is consumed
    /// once; wages transfer finite credits. No implicit production or money mint.
    /// Identity-derived SHA256(seed, person ID) selects initial needs, not RNG.
    pub fn laboratory(seed: u64) -> Result<Self, RuntimeError> {
        Self::laboratory_with_options(seed, LaboratoryOptions::default())
    }

    pub fn laboratory_with_options(
        seed: u64,
        options: LaboratoryOptions,
    ) -> Result<Self, RuntimeError> {
        Self::rebuild(LaboratoryKind::Standard, seed, options, None)
    }

    pub fn laboratory_with_space(
        seed: u64,
        options: LaboratoryOptions,
        space: LaboratorySpace,
    ) -> Result<Self, RuntimeError> {
        Self::rebuild(LaboratoryKind::Standard, seed, options, Some(space))
    }

    /// Public constructor by kind, so a host can select a fixture without
    /// duplicating the builder match. It reuses the reset/rebuild path, so a
    /// space the kind cannot carry is the runtime's typed `InvalidScenario`
    /// rather than a host pre-check; nothing is dropped silently.
    pub fn laboratory_of_kind(
        kind: LaboratoryKind,
        seed: u64,
        options: LaboratoryOptions,
        space: Option<LaboratorySpace>,
    ) -> Result<Self, RuntimeError> {
        Self::rebuild(kind, seed, options, space)
    }

    /// Opt-in scarcity fixture. It declares a generator that consumes fuel, a
    /// maintenance job that issues spare parts, and deliberately finite opening
    /// stocks for both, so a run shows fuel exhaustion, production blocked by
    /// stock, maintenance blocked and production denied by maintenance. Supplies
    /// are absolute and never scaled with population (plan §2). The default
    /// laboratory, its options and its frozen hash are untouched.
    ///
    /// Account layout: `accounts[0]` is the cooperative shop (payer and
    /// producer), `accounts[1]` is its workshop (an empty bystander account), and
    /// `accounts[2..]` are person accounts in `PersonId` order. The scenario is
    /// marked `LaboratoryKind::FuelShortage`, so reseeding and resizing rebuild
    /// this fixture, never the standard laboratory.
    pub fn fuel_shortage_laboratory(
        seed: u64,
        options: LaboratoryOptions,
    ) -> Result<Self, RuntimeError> {
        Self::build_laboratory(seed, options, None, true)
    }

    /// Opt-in integrated FDE-15 fixture (plan §3.B, "concluir o laboratório
    /// funcional"): the fuel-shortage scarcity domain inside three factions of
    /// real organizations, plus independents, a court that can issue and execute
    /// custody orders, and one recurring local supply contract whose settlement
    /// is a real economic consequence of the shortage.
    ///
    /// Stable cast, assigned by `PersonId` and never by the seed:
    /// - `PersonId(1)` commands the generator directorate and holds its
    ///   `Commander` office; `PersonId(2)` is an eligible member without a seat,
    ///   so custody of the commander can be covered temporarily;
    /// - `PersonId(3)` is the market cooperative's steward;
    /// - `PersonId(4)` is the district court's judge and holder of its `Judge`
    ///   office;
    /// - `PersonId(5..)` are independents with no faction membership.
    ///
    /// Account layout: `accounts[0]` is the directorate (fuel, spare parts,
    /// opening power), `accounts[1]` the market cooperative (finite credits and
    /// food), `accounts[2]` the court (an empty account), and `accounts[3..]`
    /// are person accounts in `PersonId` order.
    ///
    /// The local power contract sells three absolute units of power per four
    /// ticks from the directorate to the market, funded one period ahead. While
    /// the generator runs the period is settled; once the absolute fuel stock is
    /// gone the next period cannot be held, so core fails the contract in the
    /// same settlement. Scarcity supplies stay absolute (fuel and spare parts),
    /// while the market's wages and food remain the finite, population-scaled
    /// stocks of the laboratory.
    ///
    /// The default laboratory, `fuel_shortage_laboratory` and the frozen
    /// 12-tick golden hash are untouched: this is a separate constructor.
    /// It is marked `LaboratoryKind::Fde15`: reseeding and resizing rebuild the
    /// same fixture (population of at least five); the optional space supplies
    /// host-resolved logical positions while the fixture owns its stable facility
    /// locations.
    pub fn fde15_laboratory(seed: u64, options: LaboratoryOptions) -> Result<Self, RuntimeError> {
        Self::build_fde15_laboratory(seed, options, None)
    }

    pub fn fde15_laboratory_with_space(
        seed: u64,
        options: LaboratoryOptions,
        space: LaboratorySpace,
    ) -> Result<Self, RuntimeError> {
        Self::build_fde15_laboratory(seed, options, Some(space))
    }

    fn build_laboratory(
        seed: u64,
        options: LaboratoryOptions,
        space: Option<LaboratorySpace>,
        fuel_shortage: bool,
    ) -> Result<Self, RuntimeError> {
        if let Some(space) = &space {
            space.validate(options.population)?;
        }
        let population = u64::try_from(options.population)
            .ok()
            .filter(|n| *n > 0)
            .ok_or(RuntimeError::InvalidScenario)?;
        let opening_supply = i64::try_from(population)
            .ok()
            .and_then(|n| n.checked_mul(100_000))
            .ok_or(RuntimeError::InvalidScenario)?;
        // A finite diagnostic/audit budget, scaled for the required 240-tick
        // laboratory experiment. Exhaustion still stops explicitly.
        let max_events = laboratory_default_events(options.population)?;
        let quantity = |n| Quantity::from_scaled(n).ok_or(RuntimeError::InvalidScenario);
        let org = OrganizationId(1);
        let credits = ResourceId(1);
        let food = ResourceId(2);
        // Opt-in scarcity resources. They exist only in the fuel-shortage
        // fixture, so the default laboratory keeps its exact catalogue.
        let fuel = ResourceId(3);
        let spare_parts = ResourceId(4);
        let power = ResourceId(5);
        let mut catalogue = Catalogue::new(1);
        for (id, name) in [(credits, "credits"), (food, "food")] {
            let mut definition = ResourceDefinition::stock(id, name, name, name);
            definition.transferable = true;
            catalogue
                .insert(definition)
                .map_err(|_| RuntimeError::InvalidScenario)?;
        }
        if fuel_shortage {
            for (id, name) in [
                (fuel, "fuel"),
                (spare_parts, "spare parts"),
                (power, "power"),
            ] {
                let mut definition = ResourceDefinition::stock(id, name, name, name);
                definition.transferable = true;
                catalogue
                    .insert(definition)
                    .map_err(|_| RuntimeError::InvalidScenario)?;
            }
        }
        let mut shop_stock = vec![
            OpeningStock {
                resource: credits,
                quantity: quantity(opening_supply)?,
                cause: "finite lab employer opening funds".into(),
            },
            OpeningStock {
                resource: food,
                quantity: quantity(opening_supply)?,
                cause: "finite lab food opening stock".into(),
            },
        ];
        if fuel_shortage {
            // Absolute scarcity: three generator runs of fuel and one
            // maintenance job plus change of spare parts.
            shop_stock.push(OpeningStock {
                resource: fuel,
                quantity: quantity(3_000)?,
                cause: "finite lab fuel opening stock".into(),
            });
            shop_stock.push(OpeningStock {
                resource: spare_parts,
                quantity: quantity(3_000)?,
                cause: "finite lab spare parts opening stock".into(),
            });
        }
        let market_location = space
            .as_ref()
            .and_then(|space| space.market)
            .map(|id| StockLocation(id.0));
        let mut openings = vec![OpeningAccount {
            owner: AccountOwner::Organization(org),
            location: market_location,
            stock: shop_stock,
        }];
        if fuel_shortage {
            // Workshop account; it starts empty and maintenance consumes parts
            // from the shop, so it cannot mask a shortage in the paying account.
            openings.push(OpeningAccount {
                owner: AccountOwner::Organization(org),
                location: market_location,
                stock: vec![],
            });
        }
        let first_person_account = openings.len();
        let mut people = BTreeMap::new();
        let mut actors = Vec::new();
        for id in 1..=population {
            let actor = PersonId(id);
            let mut person = Individual::new(actor, format!("Person {id}"));
            let digest = Sha256::digest([seed.to_le_bytes(), id.to_le_bytes()].concat());
            for (i, need) in Need::ALL.into_iter().enumerate() {
                person.needs.insert(
                    need,
                    NeedValue::new(35 + u16::from(digest[i] % 30))
                        .map_err(|_| RuntimeError::InvalidScenario)?,
                );
            }
            openings.push(OpeningAccount {
                owner: AccountOwner::Person(actor),
                location: space
                    .as_ref()
                    .and_then(|space| space.locations.get(&actor))
                    .map(|id| StockLocation(id.0)),
                stock: vec![
                    OpeningStock {
                        resource: credits,
                        quantity: quantity(10_000)?,
                        cause: "finite lab personal opening funds".into(),
                    },
                    OpeningStock {
                        resource: food,
                        quantity: quantity(2_000)?,
                        cause: "finite lab personal opening food".into(),
                    },
                ],
            });
            // The declared start region is the person's residence when a host
            // space exists. No core rule reads it; the fixtures record it so a
            // local anchor can tell a resident's home from a visitor's rest.
            person.relations.residence = space
                .as_ref()
                .and_then(|space| space.locations.get(&actor))
                .copied();
            people.insert(actor, person);
            actors.push(actor);
        }
        let (mut economy, accounts) = Economy::new(catalogue)
            .with_opening_accounts(openings)
            .map_err(|_| RuntimeError::InvalidScenario)?;
        let shop = accounts[0];
        // The scarcity fixture registers its generator recipe at tick 0, before
        // the World snapshots the recipe map. It consumes fuel and yields power.
        let generator = if fuel_shortage {
            Some(
                economy
                    .register_recipe(
                        "lab_generator",
                        power,
                        quantity(5_000)?,
                        quantity(5_000)?,
                        vec![(fuel, quantity(5_000)?)],
                        ProductionAuthority::Fde,
                    )
                    .map_err(|_| RuntimeError::InvalidScenario)?,
            )
        } else {
            None
        };
        let template = |action_id, kind, relief| ActionTemplate {
            action_id,
            kind,
            relief,
            costs: vec![],
            payouts: vec![],
            duration: 1,
            economic_value: 0,
            affinity: 0,
            perceived_risk: 0,
            principle_penalty: 0,
            requires_freedom: true,
            required_capabilities: vec![],
            required_skill: None,
            belief_subject: None,
        };
        let mut eat = template(1, ActionKind::Eat, NeedRelief::one(Need::Satiety, 25));
        eat.costs.push(ActionCost {
            resource: food,
            amount: quantity(1_000)?,
        });
        let mut buy = template(
            2,
            ActionKind::PurchaseFood,
            NeedRelief::one(Need::Satiety, 25),
        );
        buy.costs.push(ActionCost {
            resource: credits,
            amount: quantity(1_000)?,
        });
        buy.required_capabilities.push(ActionCapability::Supplier);
        let mut work = template(3, ActionKind::Work, NeedRelief::one(Need::Wellbeing, 8));
        work.payouts.push(PaymentFlow {
            payer: org,
            resource: credits,
            amount: quantity(1_000)?,
        });
        work.duration = 2;
        let rest = template(4, ActionKind::Rest, NeedRelief::one(Need::Energy, 20));
        let social = template(
            5,
            ActionKind::Socialize,
            NeedRelief::one(Need::Sociability, 20),
        );
        let world = World::new(
            Tick::ZERO,
            people,
            economy,
            Institutions::new([Organization::new(
                org,
                "Lab cooperative",
                GovernancePolicy::Decentralized { local_limit: 10 },
            )
            .map_err(|_| RuntimeError::InvalidScenario)?])
            .map_err(|_| RuntimeError::InvalidScenario)?,
            Justice::new(LegalProfile::default()).map_err(|_| RuntimeError::InvalidScenario)?,
            ActionTemplateConfig {
                version: 1,
                templates: vec![eat, buy, work, rest, social],
            },
            DecisionConfig::default(),
        )?;
        let world = if let Some(space) = &space {
            world.with_initial_positions(
                space
                    .locations
                    .iter()
                    .map(|(&subject, &location)| RelocationObservation {
                        input_id: format!("lab:spawn:{}", subject.0),
                        subject,
                        observed_at: Tick::ZERO,
                        position: CurrentPosition::KnownAt(location),
                        source: space.source.clone(),
                        proof: format!("{}:initial-location:{}", space.source, location.0),
                    })
                    .collect(),
            )?
        } else {
            world
        };
        let mut actor_bindings = Vec::new();
        let mut action_bindings = Vec::new();
        for (offset, &actor) in actors.iter().enumerate() {
            actor_bindings.push(ActorBinding {
                person: actor,
                account: accounts[offset + first_person_account],
                capabilities: vec![
                    ActionCapability::Supplier,
                    ActionCapability::Employer,
                    ActionCapability::SocialContact,
                ],
                skills: BTreeMap::new(),
                location: space
                    .as_ref()
                    .and_then(|space| space.locations.get(&actor))
                    .copied(),
            });
            for action_id in 1..=5 {
                action_bindings.push(ActionBinding {
                    actor,
                    action_id,
                    cost_destinations: match action_id {
                        1 => vec![None],
                        2 => vec![Some(shop)],
                        _ => vec![],
                    },
                    provisions: if action_id == 2 {
                        vec![Provision {
                            from: shop,
                            resource: food,
                            amount: quantity(1_000)?,
                        }]
                    } else {
                        vec![]
                    },
                    payout_accounts: if action_id == 3 { vec![shop] } else { vec![] },
                });
            }
        }
        let world = world.with_bootstrap_bindings(actor_bindings, action_bindings)?;
        let (production, maintenance) = match (fuel_shortage, generator) {
            (true, Some(recipe)) => (
                vec![ProductionSchedule {
                    id: "generator".into(),
                    by: AccountOwner::Organization(org),
                    account: shop,
                    recipe,
                    quantity: quantity(1_000)?,
                    labor: quantity(1_000)?,
                    first_tick: 1,
                    every: 1,
                    access: ProductionAvailability::Granted,
                    // Covered by "overhaul": the runtime derives the state.
                    maintenance: ProductionAvailability::Granted,
                }],
                vec![MaintenanceSchedule {
                    id: "overhaul".into(),
                    by: AccountOwner::Organization(org),
                    account: shop,
                    covers: vec!["generator".into()],
                    resource: spare_parts,
                    quantity: quantity(2_000)?,
                    first_tick: 4,
                    every: 4,
                }],
            ),
            (false, None) => (vec![], vec![]),
            _ => return Err(RuntimeError::InvalidScenario),
        };
        let config = RuntimeConfig {
            version: 1,
            needs: NeedConfig::default(),
            activity_mapping: BTreeMap::from([
                (ActionKind::Eat, ActivityKind::Idle),
                (ActionKind::PurchaseFood, ActivityKind::Idle),
                (ActionKind::Work, ActivityKind::Working),
                (ActionKind::Rest, ActivityKind::Sleeping),
                (ActionKind::Socialize, ActivityKind::Socializing),
            ]),
            actors,
            max_commands: 10_000,
            max_events,
            max_pending: 128,
            max_step_n: 1_000,
            max_ticks: 10_000,
            production,
            maintenance,
            travel: None,
            travel_wallets: vec![],
            planner: None,
            prices: None,
            regime: None,
            retention: None,
            route_losses: Vec::new(),
            pipeline: crate::Pipeline::Sequential,
        };
        let assumptions = if fuel_shortage {
            vec![
                if space.is_some() {
                    format!("{population} synthetic people; host-declared logical locations; no native game")
                } else {
                    format!("{population} synthetic people; no native environment or map")
                },
                "Absolute scarce fuel and spare parts; a generator recipe consumes fuel and a scheduled overhaul issues spare parts".into(),
                "Finite opening food and employer/personal credits; failure and recovery stay auditable events".into(),
                "Seed strategy v1: SHA256 little-endian seed and person ID; initial needs 35..64".into(),
            ]
        } else {
            vec![
                if space.is_some() {
                    format!("{population} synthetic people; host-declared logical locations; no native game")
                } else {
                    format!("{population} synthetic people; no native environment or map")
                },
                "Finite opening food and employer/personal credits; no scheduled production or recurring contracts in pipeline v1".into(),
                "Purchase consumes real seller food; work reserves and transfers employer funds; rest/social have finite need relief".into(),
                "Seed strategy v1: SHA256 little-endian seed and person ID; initial needs 35..64".into(),
            ]
        };
        let scenario = Self {
            schema_version: SCHEMA_VERSION,
            seed,
            world,
            config,
            accounts,
            assumptions,
            laboratory: true,
            laboratory_options: Some(options),
            laboratory_space: space,
            actor_selection_explicit: false,
            laboratory_kind: if fuel_shortage {
                LaboratoryKind::FuelShortage
            } else {
                LaboratoryKind::Standard
            },
        };
        scenario.validate()?;
        Ok(scenario)
    }

    /// Integrated FDE-15 fixture: three factions, a court, and the same
    /// absolute scarcity domain as `fuel_shortage_laboratory`, built from
    /// scratch because a World's organizations and accounts are immutable once
    /// constructed. See `fde15_laboratory` for the stable cast, the account
    /// layout and the economic contract that ties the shortage to real events.
    fn build_fde15_laboratory(
        seed: u64,
        options: LaboratoryOptions,
        space: Option<LaboratorySpace>,
    ) -> Result<Self, RuntimeError> {
        Self::build_fde15_laboratory_kind(seed, options, space, LaboratoryKind::Fde15)
    }

    fn build_fde15_laboratory_kind(
        seed: u64,
        options: LaboratoryOptions,
        space: Option<LaboratorySpace>,
        kind: LaboratoryKind,
    ) -> Result<Self, RuntimeError> {
        let regional = kind.is_regional();
        let daily_life = regional
            || matches!(
                kind,
                LaboratoryKind::DailyLife | LaboratoryKind::DailyLifePlanner
            );
        let planned = regional || kind == LaboratoryKind::DailyLifePlanner;
        if options.population < FDE15_MIN_POPULATION {
            return Err(RuntimeError::InvalidScenario);
        }
        if let Some(space) = &space {
            space.validate(options.population)?;
            // The connected fixture owns its three logical sites: a space that
            // moves the market away from the market site, or invents a fourth
            // place, would display facilities and identities at places the
            // runtime economy does not declare.
            if space.market != Some(FDE15_MARKET_SITE)
                || space.locations.values().any(|site| {
                    ![FDE15_GENERATOR_SITE, FDE15_MARKET_SITE, FDE15_COURT_SITE].contains(site)
                })
            {
                return Err(RuntimeError::InvalidScenario);
            }
        }
        let population =
            u64::try_from(options.population).map_err(|_| RuntimeError::InvalidScenario)?;
        let opening_supply = i64::try_from(population)
            .ok()
            .and_then(|n| n.checked_mul(100_000))
            .ok_or(RuntimeError::InvalidScenario)?;
        let max_events = laboratory_default_events(options.population)?;
        let quantity = |n| Quantity::from_scaled(n).ok_or(RuntimeError::InvalidScenario);
        let credits = ResourceId(1);
        let food = ResourceId(2);
        let fuel = ResourceId(3);
        let spare_parts = ResourceId(4);
        let power = ResourceId(5);
        let mut catalogue = Catalogue::new(1);
        for (id, name) in [
            (credits, "credits"),
            (food, "food"),
            (fuel, "fuel"),
            (spare_parts, "spare parts"),
            (power, "power"),
        ]
        .into_iter()
        // Where servitude is lawful there are blades too: nothing makes
        // or uses them, and one held in the jail is a weapon.
        .chain(kind.servitude().then_some((SERVITUDE_BLADE, "blade")))
        {
            let mut definition = ResourceDefinition::stock(id, name, name, name);
            definition.transferable = true;
            catalogue
                .insert(definition)
                .map_err(|_| RuntimeError::InvalidScenario)?;
        }
        // One account per faction: the directorate's absolute fuel, parts and
        // opening power, the market's finite population-scaled wages and food,
        // and an empty court account so the court owns custody of nothing.
        let opening_share = opening_supply / 3;
        let market_opening = if space.is_some() {
            opening_supply - opening_share * 2
        } else {
            opening_supply
        };
        let site_opening = if space.is_some() { opening_share } else { 0 };
        let mut openings = vec![
            OpeningAccount {
                owner: AccountOwner::Organization(FDE15_GENERATOR),
                location: space
                    .as_ref()
                    .map(|_| StockLocation(FDE15_GENERATOR_SITE.0)),
                stock: vec![
                    OpeningStock {
                        resource: fuel,
                        quantity: quantity(if daily_life {
                            DAILY_LIFE_FUEL_OPENING
                        } else {
                            FDE15_FUEL_OPENING
                        })?,
                        cause: "absolute lab fuel opening stock".into(),
                    },
                    OpeningStock {
                        resource: spare_parts,
                        quantity: quantity(if daily_life {
                            DAILY_LIFE_PARTS_OPENING
                        } else {
                            FDE15_PARTS_OPENING
                        })?,
                        cause: "absolute lab spare parts opening stock".into(),
                    },
                    OpeningStock {
                        resource: power,
                        quantity: quantity(FDE15_POWER_OPENING)?,
                        cause: "opening power for the first contracted period".into(),
                    },
                ],
            },
            OpeningAccount {
                owner: AccountOwner::Organization(FDE15_MARKET),
                location: space
                    .as_ref()
                    .and_then(|space| space.market)
                    .map(|location| StockLocation(location.0)),
                stock: vec![
                    OpeningStock {
                        resource: credits,
                        quantity: quantity(market_opening)?,
                        cause: "finite market opening funds".into(),
                    },
                    OpeningStock {
                        resource: food,
                        // Where servitude is lawful the shelf opens small,
                        // 2.5 food per resident, so that the market orders
                        // from the stores early and trade is seen.
                        quantity: quantity(if kind.servitude() {
                            i64::try_from(population)
                                .ok()
                                .and_then(|people| people.checked_mul(2_500))
                                .ok_or(RuntimeError::InvalidScenario)?
                        } else {
                            market_opening
                        })?,
                        cause: "finite market food opening stock".into(),
                    },
                ],
            },
            OpeningAccount {
                owner: AccountOwner::Organization(FDE15_COURT),
                location: space.as_ref().map(|_| StockLocation(FDE15_COURT_SITE.0)),
                // Where servitude is lawful the court keeps four spare
                // parts to mend its jail with: what a riot may destroy or
                // carry off.
                stock: if kind.servitude() {
                    vec![OpeningStock {
                        resource: spare_parts,
                        quantity: quantity(4_000)?,
                        cause: "what the court keeps to mend its jail".into(),
                    }]
                } else {
                    vec![]
                },
            },
        ];
        let first_person_account = openings.len();
        let mut people = BTreeMap::new();
        let mut actors = Vec::new();
        for id in 1..=population {
            let actor = PersonId(id);
            let mut person = Individual::new(actor, format!("Person {id}"));
            let digest = Sha256::digest([seed.to_le_bytes(), id.to_le_bytes()].concat());
            for (i, need) in Need::ALL.into_iter().enumerate() {
                person.needs.insert(
                    need,
                    NeedValue::new(35 + u16::from(digest[i] % 30))
                        .map_err(|_| RuntimeError::InvalidScenario)?,
                );
            }
            // Stable faction membership: the cast is assigned by person ID, not
            // by the seed. Everyone else stays independent.
            // Where servitude is lawful residents differ in character, by
            // the same identity-derived digest as their needs.
            if kind.servitude() {
                let character = |byte: u8| i16::from(byte % 201) - 100;
                person.traits.risk_aversion = character(digest[8]);
                person.traits.altruism = character(digest[9]);
                person.traits.discipline = character(digest[10]);
                person.traits.opportunism = character(digest[11]);
                // The outlaw bears no servitude: they walk out of it.
                if actor == FDE15_OUTLAW {
                    person.traits.discipline = -60;
                }
            }
            stories::character(kind, &mut person);
            person.relations.membership = match actor {
                FDE15_COMMANDER | FDE15_DEPUTY => Some(FDE15_GENERATOR),
                FDE15_STEWARD => Some(FDE15_MARKET),
                FDE15_JUDGE => Some(FDE15_COURT),
                // Whoever else lives at the generator site belongs to the
                // firm that owns its store.
                _ if kind.servitude()
                    && space.as_ref().and_then(|space| space.locations.get(&actor))
                        == Some(&FDE15_GENERATOR_SITE) =>
                {
                    Some(FDE15_SUPPLIER)
                }
                _ => stories::employed(kind, actor),
            };
            openings.push(OpeningAccount {
                owner: AccountOwner::Person(actor),
                location: space
                    .as_ref()
                    .and_then(|space| space.locations.get(&actor))
                    .map(|location| StockLocation(location.0)),
                stock: vec![
                    OpeningStock {
                        resource: credits,
                        quantity: quantity(10_000)?,
                        cause: "finite lab personal opening funds".into(),
                    },
                    OpeningStock {
                        resource: food,
                        quantity: quantity(2_000)?,
                        cause: "finite lab personal opening food".into(),
                    },
                ],
            });
            // The declared start region is the person's residence when a host
            // space exists. No core rule reads it; the fixtures record it so a
            // local anchor can tell a resident's home from a visitor's rest.
            person.relations.residence = space
                .as_ref()
                .and_then(|space| space.locations.get(&actor))
                .copied();
            people.insert(actor, person);
            actors.push(actor);
        }
        // A remote contract's customer escrow is owned by the market but must
        // be co-located with the provider at the route origin (generator site).
        // Its funds are an explicit finite opening stock, separate from the
        // market's operating account at the market facility. Nothing is minted
        // when the route is dispatched and paid.
        let escrow_index = openings.len();
        if space.is_some() {
            openings.push(OpeningAccount {
                owner: AccountOwner::Organization(FDE15_MARKET),
                location: Some(StockLocation(FDE15_GENERATOR_SITE.0)),
                stock: vec![OpeningStock {
                    resource: credits,
                    quantity: quantity(FDE15_POWER_WAGE * 2)?,
                    cause: "finite market remote-contract escrow opening funds".into(),
                }],
            });
            // Zero-stock travel wallets at the other logical sites let a person
            // start a return trip from the site they visited. The bound home
            // wallet remains the single action wallet and never moves; these
            // accounts carry no stock and mint nothing.
            if let Some(space) = &space {
                for actor in 1..=population {
                    let person = PersonId(actor);
                    let Some(home) = space.locations.get(&person).copied() else {
                        continue;
                    };
                    for site in [FDE15_GENERATOR_SITE, FDE15_MARKET_SITE, FDE15_COURT_SITE] {
                        if site != home {
                            // Where servitude is lawful everybody who lives
                            // elsewhere keeps a spare part and a credit at
                            // the court: what somebody held there may be
                            // brought.
                            // Every second resident keeps a blade there
                            // besides.
                            let blade = (actor % 2 == 0).then_some(OpeningStock {
                                resource: SERVITUDE_BLADE,
                                quantity: quantity(1_000)?,
                                cause: "what a resident keeps at the court".into(),
                            });
                            let stash = if kind.servitude() && site == FDE15_COURT_SITE {
                                blade
                                    .into_iter()
                                    .chain([
                                        OpeningStock {
                                            resource: ResourceId(4),
                                            quantity: quantity(1_000)?,
                                            cause: "what a resident keeps at the court".into(),
                                        },
                                        OpeningStock {
                                            resource: ResourceId(1),
                                            quantity: quantity(1_000)?,
                                            cause: "what a resident keeps at the court".into(),
                                        },
                                    ])
                                    .collect()
                            } else {
                                vec![]
                            };
                            openings.push(OpeningAccount {
                                owner: AccountOwner::Person(person),
                                location: Some(StockLocation(site.0)),
                                stock: stash,
                            });
                        }
                    }
                }
            }
        }
        // Spatial site employers/suppliers are appended only after all
        // legacy market, person, escrow and travel-wallet accounts. Their
        // finite balances are carved out of the original market opening total.
        let site_account_indices = if space.is_some() {
            let mut indices = BTreeMap::new();
            for site in [FDE15_GENERATOR_SITE, FDE15_COURT_SITE] {
                indices.insert(site, openings.len());
                openings.push(OpeningAccount {
                    // Where servitude is lawful the generator site's store
                    // is a firm of its own, not the market's.
                    owner: AccountOwner::Organization(
                        if kind.servitude() && site == FDE15_GENERATOR_SITE {
                            FDE15_SUPPLIER
                        } else {
                            FDE15_MARKET
                        },
                    ),
                    location: Some(StockLocation(site.0)),
                    stock: vec![
                        OpeningStock {
                            resource: ResourceId(1),
                            quantity: quantity(site_opening)?,
                            cause: "redistributed finite local site employer funds".into(),
                        },
                        OpeningStock {
                            resource: food,
                            quantity: quantity(site_opening)?,
                            cause: "redistributed finite local site food".into(),
                        },
                    ],
                });
            }
            indices
        } else {
            BTreeMap::new()
        };
        // The planner variant appends one market-owned escrow at the
        // generator site after every daily-life account (user decision 5).
        let planner_escrow_index = planned.then(|| {
            openings.push(OpeningAccount {
                owner: AccountOwner::Organization(FDE15_MARKET),
                location: Some(StockLocation(FDE15_GENERATOR_SITE.0)),
                stock: vec![],
            });
            openings.len() - 1
        });
        // The regional kind also supplies the market from the court store,
        // through a second market-owned escrow at the court site.
        let court_escrow_index = regional.then(|| {
            openings.push(OpeningAccount {
                owner: AccountOwner::Organization(FDE15_MARKET),
                location: Some(StockLocation(FDE15_COURT_SITE.0)),
                stock: vec![],
            });
            openings.len() - 1
        });
        // The resolute regime's issuer: an empty court account beside the
        // market, appended last so every other account keeps its id.
        let issuer_index = (kind.regime_rescues() == Some(true)).then(|| {
            openings.push(OpeningAccount {
                owner: AccountOwner::Organization(FDE15_COURT),
                location: Some(StockLocation(FDE15_MARKET_SITE.0)),
                stock: vec![],
            });
            openings.len() - 1
        });
        // Buying from a firm that is not its own, the market keeps a purse
        // at the generator site: its money rides the corridor there and
        // tops up the escrow the food is paid from.
        let purse_index = kind.servitude().then(|| {
            openings.push(OpeningAccount {
                owner: AccountOwner::Organization(FDE15_MARKET),
                location: Some(StockLocation(FDE15_GENERATOR_SITE.0)),
                stock: vec![],
            });
            openings.len() - 1
        });
        // What the firm owes the market in goods it ships to an account of
        // its own at the market and delivers from there.
        let landing_index = kind.servitude().then(|| {
            openings.push(OpeningAccount {
                owner: AccountOwner::Organization(FDE15_SUPPLIER),
                location: Some(StockLocation(FDE15_MARKET_SITE.0)),
                stock: vec![],
            });
            openings.len() - 1
        });
        let (mut economy, accounts) = Economy::new(catalogue)
            .with_opening_accounts(openings)
            .map_err(|_| RuntimeError::InvalidScenario)?;
        let generator_account = accounts[0];
        let market_account = accounts[1];
        let mut site_accounts = BTreeMap::from([(FDE15_MARKET_SITE, market_account)]);
        for (site, index) in site_account_indices {
            site_accounts.insert(site, accounts[index]);
        }
        // The scarcity recipe is unchanged from the fuel-shortage laboratory:
        // it consumes fuel and yields power.
        let generator = economy
            .register_recipe(
                "lab_generator",
                power,
                quantity(5_000)?,
                quantity(5_000)?,
                vec![(fuel, quantity(5_000)?)],
                ProductionAuthority::Fde,
            )
            .map_err(|_| RuntimeError::InvalidScenario)?;
        // The regional kind grows food: an abstract native producer with no
        // inputs, 0.3 food per person and run.
        let farm = if regional {
            let run = i64::try_from(population)
                .ok()
                .and_then(|n| n.checked_mul(DAILY_LIFE_FARM_PER_PERSON))
                .ok_or(RuntimeError::InvalidScenario)?;
            let recipe = economy
                .register_recipe(
                    "lab_farm",
                    food,
                    quantity(run)?,
                    quantity(run)?,
                    vec![],
                    ProductionAuthority::Fde,
                )
                .map_err(|_| RuntimeError::InvalidScenario)?;
            Some((recipe, quantity(run)?))
        } else {
            None
        };
        // Where servitude is lawful the held work a plot for the market:
        // no inputs, 0.4 food a worker and period, four workers a tick.
        let plot = if kind.servitude() {
            Some(
                economy
                    .register_recipe(
                        "lab_jail_plot",
                        food,
                        quantity(1_600)?,
                        quantity(1_600)?,
                        vec![],
                        ProductionAuthority::Fde,
                    )
                    .map_err(|_| RuntimeError::InvalidScenario)?,
            )
        } else {
            None
        };
        let jail_store = accounts[2];
        let eligibility = |person: PersonId, organization: OrganizationId| Eligibility {
            person,
            alive: true,
            in_custody: false,
            skills: vec![],
            support: 50,
            member_of: vec![organization],
        };
        let mut generator_org = Organization::new(
            FDE15_GENERATOR,
            "Generator Directorate",
            GovernancePolicy::Hierarchical {
                office: FDE15_COMMANDER_OFFICE,
            },
        )
        .map_err(|_| RuntimeError::InvalidScenario)?;
        generator_org
            .define_office(Office::new(FDE15_COMMANDER_OFFICE, "Commander", 1, vec![]))
            .map_err(|_| RuntimeError::InvalidScenario)?;
        for member in [FDE15_COMMANDER, FDE15_DEPUTY] {
            generator_org
                .add_member(member, Tick::ZERO)
                .map_err(|_| RuntimeError::InvalidScenario)?;
        }
        generator_org
            .assign(
                FDE15_COMMANDER_OFFICE,
                &eligibility(FDE15_COMMANDER, FDE15_GENERATOR),
                Tick::ZERO,
                false,
            )
            .map_err(|_| RuntimeError::InvalidScenario)?;
        stories::staff(kind, &mut generator_org)?;
        let mut market_org = Organization::new(
            FDE15_MARKET,
            "Market Cooperative",
            GovernancePolicy::Decentralized { local_limit: 10 },
        )
        .map_err(|_| RuntimeError::InvalidScenario)?;
        market_org
            .add_member(FDE15_STEWARD, Tick::ZERO)
            .map_err(|_| RuntimeError::InvalidScenario)?;
        stories::staff(kind, &mut market_org)?;
        market_org.capacities = vec![("food_supply".into(), 1)];
        let mut court = Organization::new(
            FDE15_COURT,
            "District Court",
            GovernancePolicy::Hierarchical {
                office: FDE15_JUDGE_OFFICE,
            },
        )
        .map_err(|_| RuntimeError::InvalidScenario)?;
        court.capacities = vec![("legal_staff".into(), 1)];
        court
            .define_office(Office::new(FDE15_JUDGE_OFFICE, "Judge", 1, vec![]))
            .map_err(|_| RuntimeError::InvalidScenario)?;
        court
            .add_member(FDE15_JUDGE, Tick::ZERO)
            .map_err(|_| RuntimeError::InvalidScenario)?;
        court
            .assign(
                FDE15_JUDGE_OFFICE,
                &eligibility(FDE15_JUDGE, FDE15_COURT),
                Tick::ZERO,
                false,
            )
            .map_err(|_| RuntimeError::InvalidScenario)?;
        stories::staff(kind, &mut court)?;
        // The court is the only legal authority this world declares: it may
        // investigate, prosecute, judge, hear appeals, and issue and execute
        // orders inside its own jurisdiction. The host still resolves every
        // accusation, piece of evidence, verdict and confirmation.
        let mut justice =
            Justice::new(LegalProfile::default()).map_err(|_| RuntimeError::InvalidScenario)?;
        justice
            .register_authority(AuthorityGrant {
                organization: FDE15_COURT,
                competencies: vec![
                    Competency::Investigate,
                    Competency::Prosecute,
                    Competency::Judge,
                    Competency::Appeal,
                    Competency::IssueOrder,
                    Competency::ExecuteOrder,
                ],
                jurisdictions: vec![FDE15_JURISDICTION.into()],
            })
            .map_err(|_| RuntimeError::InvalidScenario)?;
        // Where servitude is lawful the Generator Directorate is the police:
        // it executes the court's orders and decides nothing.
        if kind.servitude() {
            justice
                .register_authority(AuthorityGrant {
                    organization: FDE15_GENERATOR,
                    competencies: vec![Competency::ExecuteOrder],
                    jurisdictions: vec![FDE15_JURISDICTION.into()],
                })
                .map_err(|_| RuntimeError::InvalidScenario)?;
        }
        let template = |action_id, kind, relief| ActionTemplate {
            action_id,
            kind,
            relief,
            costs: vec![],
            payouts: vec![],
            duration: 1,
            economic_value: 0,
            affinity: 0,
            perceived_risk: 0,
            principle_penalty: 0,
            requires_freedom: true,
            required_capabilities: vec![],
            required_skill: None,
            belief_subject: None,
        };
        let mut eat = template(1, ActionKind::Eat, NeedRelief::one(Need::Satiety, 25));
        eat.costs.push(ActionCost {
            resource: food,
            amount: quantity(1_000)?,
        });
        let mut buy = template(
            2,
            ActionKind::PurchaseFood,
            NeedRelief::one(Need::Satiety, 25),
        );
        buy.costs.push(ActionCost {
            resource: credits,
            amount: quantity(1_000)?,
        });
        buy.required_capabilities.push(ActionCapability::Supplier);
        // The market cooperative is the employer: work pays from its account.
        let mut work = template(3, ActionKind::Work, NeedRelief::one(Need::Wellbeing, 8));
        if space.is_some() {
            // Connected scenarios require paid work to compete with restorative
            // services without changing core scoring or need decay.
            work.economic_value = 5_000;
        }
        work.payouts.push(PaymentFlow {
            payer: FDE15_MARKET,
            resource: credits,
            amount: quantity(1_000)?,
        });
        work.duration = 2;
        let rest = template(4, ActionKind::Rest, NeedRelief::one(Need::Energy, 20));
        let social = template(
            5,
            ActionKind::Socialize,
            NeedRelief::one(Need::Sociability, 20),
        );
        let mut templates = vec![eat, buy, work, rest, social];
        let mut service_assets = AssetRegistry::new();
        let mut service_definitions = Vec::new();
        let mut service_ids = BTreeMap::new();
        let mut operational_config = OperationalConfig::default();
        if space.is_some() {
            let population_capacity =
                u32::try_from(options.population).map_err(|_| RuntimeError::InvalidScenario)?;
            let facility_capacity = population_capacity
                .checked_mul(3)
                .ok_or(RuntimeError::InvalidScenario)?;
            let sites = [
                (
                    FDE15_GENERATOR_SITE,
                    FDE15_GENERATOR,
                    "generator-directorate",
                    "generator",
                ),
                (
                    FDE15_MARKET_SITE,
                    FDE15_MARKET,
                    "market-cooperative",
                    "market",
                ),
                (FDE15_COURT_SITE, FDE15_COURT, "district-court", "court"),
            ];
            for (site, owner, asset_name, building_kind) in sites {
                let facility =
                    AssetId::new(asset_name).map_err(|_| RuntimeError::InvalidScenario)?;
                service_assets
                    .declare_asset(
                        facility.clone(),
                        owner,
                        Some(site),
                        AssetDescription {
                            type_name: "facility".into(),
                            metadata: serde_json::json!({
                                "kind": building_kind,
                                "facility_kind": building_kind,
                                "service_areas": ["shelter", "comfort", "recreation"],
                            }),
                        },
                        Tick::ZERO,
                        "daily-life scenario facility opening",
                        0,
                    )
                    .map_err(|_| RuntimeError::InvalidScenario)?;
                operational_config.asset_roles.push((
                    facility.clone(),
                    AssetRole::Facility,
                    facility_capacity,
                ));
                for (offset, (action_id, kind)) in [
                    (6, ActionKind::SeekSafety),
                    (7, ActionKind::Comfort),
                    (8, ActionKind::Wellbeing),
                ]
                .into_iter()
                .enumerate()
                {
                    let service_id = ServiceId(
                        site.0
                            .checked_sub(1)
                            .and_then(|n| n.checked_mul(3))
                            .and_then(|n| n.checked_add(u64::try_from(offset + 1).ok()?))
                            .ok_or(RuntimeError::InvalidScenario)?,
                    );
                    service_ids.insert((site, action_id), service_id);
                    service_definitions.push(ServiceDefinition {
                        version: 1,
                        id: service_id,
                        facility: facility.clone(),
                        owner,
                        site,
                        allowed_action_ids: vec![action_id],
                        allowed_action_kinds: vec![kind],
                        capacity: ServiceCapacity {
                            concurrent: population_capacity,
                            per_tick: population_capacity,
                        },
                        staffing: ServiceStaffing {
                            minimum: 0,
                            eligible_staff: vec![],
                        },
                    });
                }
            }
            let mut safety = template(6, ActionKind::SeekSafety, NeedRelief::one(Need::Safety, 25));
            safety.required_capabilities.push(ActionCapability::Shelter);
            let mut comfort = template(7, ActionKind::Comfort, NeedRelief::one(Need::Comfort, 25));
            comfort
                .required_capabilities
                .push(ActionCapability::Shelter);
            let mut wellbeing = template(
                8,
                ActionKind::Wellbeing,
                NeedRelief::one(Need::Wellbeing, 25),
            );
            wellbeing
                .required_capabilities
                .push(ActionCapability::SocialContact);
            if kind.circulation() {
                // The cooperative that runs the site charges for its services.
                for service in [&mut safety, &mut comfort, &mut wellbeing] {
                    service.costs.push(ActionCost {
                        resource: credits,
                        amount: quantity(DAILY_LIFE_SERVICE_FEE)?,
                    });
                }
            }
            templates.extend([safety, comfort, wellbeing]);
        }
        // A template is global to its action id, so a per-site price needs a
        // per-site pair: the generator and the court get their own copies of
        // buy and work; the market site keeps actions 2 and 3.
        if regional {
            for (site, buy_id, work_id) in REGIONAL_SITE_ACTIONS {
                let mut buy = templates[1].clone();
                buy.action_id = buy_id;
                let mut work = templates[2].clone();
                work.action_id = work_id;
                // The firm that owns the generator site's store pays its
                // own workers.
                if kind.servitude() && site == FDE15_GENERATOR_SITE {
                    for payout in &mut work.payouts {
                        payout.payer = FDE15_SUPPLIER;
                    }
                }
                templates.extend([buy, work]);
            }
        }
        let mut organizations = vec![generator_org, market_org, court];
        if kind.servitude() {
            // Its people are whoever lives at its site and belongs nowhere
            // else; the first of them leads it.
            let staff: Vec<PersonId> = people
                .values()
                .filter(|person| person.relations.membership == Some(FDE15_SUPPLIER))
                .map(|person| person.id)
                .collect();
            let mut firm = Organization::new(
                FDE15_SUPPLIER,
                "Generator Supply",
                match staff.first() {
                    Some(_) => GovernancePolicy::Hierarchical {
                        office: FDE15_SUPPLIER_OFFICE,
                    },
                    None => GovernancePolicy::Decentralized { local_limit: 10 },
                },
            )
            .map_err(|_| RuntimeError::InvalidScenario)?;
            for member in &staff {
                firm.add_member(*member, Tick::ZERO)
                    .map_err(|_| RuntimeError::InvalidScenario)?;
            }
            if let Some(leader) = staff.first() {
                firm.define_office(Office::new(FDE15_SUPPLIER_OFFICE, "Manager", 1, vec![]))
                    .map_err(|_| RuntimeError::InvalidScenario)?;
                firm.assign(
                    FDE15_SUPPLIER_OFFICE,
                    &eligibility(*leader, FDE15_SUPPLIER),
                    Tick::ZERO,
                    false,
                )
                .map_err(|_| RuntimeError::InvalidScenario)?;
            }
            organizations.push(firm);
        }
        organizations.extend(stories::besides(kind)?);
        let institutions =
            Institutions::new(organizations).map_err(|_| RuntimeError::InvalidScenario)?;
        let action_config = ActionTemplateConfig {
            version: 1,
            templates,
        };
        let mut decisions = DecisionConfig::default();
        if kind.circulation() {
            // Comfortable is twice a person's opening credits.
            decisions.weights.wealth = Some(WealthRule {
                resource: credits,
                comfortable: quantity(20_000)?,
                earning_relief_percent: 100,
                cost_relief_percent: 50,
            });
        }
        let world = if space.is_some() {
            World::new_with_assets(
                Tick::ZERO,
                people,
                economy,
                institutions,
                justice,
                action_config,
                decisions,
                service_assets,
            )?
        } else {
            World::new(
                Tick::ZERO,
                people,
                economy,
                institutions,
                justice,
                action_config,
                decisions,
            )?
        };
        let world = if let Some(space) = &space {
            world.with_initial_positions(
                space
                    .locations
                    .iter()
                    .map(|(&subject, &location)| RelocationObservation {
                        input_id: format!("fde15:spawn:{}", subject.0),
                        subject,
                        observed_at: Tick::ZERO,
                        position: CurrentPosition::KnownAt(location),
                        source: space.source.clone(),
                        proof: format!("{}:initial-location:{}", space.source, location.0),
                    })
                    .collect(),
            )?
        } else {
            world
        };
        let world = match issuer_index {
            Some(index) => {
                let mut world = world;
                world.apply_issuer(IssuerInput {
                    input_id: "fde15:issuer:credits".into(),
                    observed_at: Tick::ZERO,
                    source: "scenario".into(),
                    proof: "resolute regime: the court issues credits".into(),
                    by: AccountOwner::Organization(FDE15_COURT),
                    command: IssuerCommand::Declare {
                        account: accounts[index],
                        resource: credits,
                    },
                })?;
                world
            }
            None => world,
        };
        let mut actor_bindings = Vec::new();
        let mut action_bindings = Vec::new();
        let mut service_bindings = Vec::new();
        for (offset, &actor) in actors.iter().enumerate() {
            actor_bindings.push(ActorBinding {
                person: actor,
                account: accounts[offset + first_person_account],
                capabilities: vec![
                    ActionCapability::Supplier,
                    ActionCapability::Employer,
                    ActionCapability::SocialContact,
                ],
                skills: stories::skills(kind, actor),
                location: None,
            });
            let home_site = space
                .as_ref()
                .and_then(|space| space.locations.get(&actor))
                .copied();
            if home_site.is_some() {
                actor_bindings
                    .last_mut()
                    .expect("actor binding was just added")
                    .capabilities
                    .push(ActionCapability::Shelter);
            }
            let local_market = home_site
                .and_then(|site| site_accounts.get(&site).copied())
                .unwrap_or(market_account);
            let local_employer = local_market;
            let site_pair = home_site
                .filter(|_| regional)
                .and_then(|home| {
                    REGIONAL_SITE_ACTIONS
                        .into_iter()
                        .find(|(site, _, _)| *site == home)
                })
                .map_or((2, 3), |(_, buy, work)| (buy, work));
            for action_id in 1..=if space.is_some() { 8 } else { 5 } {
                if action_id >= 6
                    && home_site.is_none_or(|site| !service_ids.contains_key(&(site, action_id)))
                {
                    continue;
                }
                action_bindings.push(ActionBinding {
                    actor,
                    action_id: match action_id {
                        2 => site_pair.0,
                        3 => site_pair.1,
                        other => other,
                    },
                    cost_destinations: match action_id {
                        1 => vec![None],
                        2 => vec![Some(local_market)],
                        6..=8 if kind.circulation() => vec![Some(local_market)],
                        _ => vec![],
                    },
                    provisions: if action_id == 2 {
                        vec![Provision {
                            from: local_market,
                            resource: food,
                            amount: quantity(1_000)?,
                        }]
                    } else {
                        vec![]
                    },
                    payout_accounts: if action_id == 3 {
                        vec![local_employer]
                    } else {
                        vec![]
                    },
                });
                if let Some(site) = home_site
                    && let Some(service_id) = service_ids.get(&(site, action_id))
                {
                    service_bindings.push(ServiceBinding {
                        version: 1,
                        actor,
                        action_id,
                        service_id: *service_id,
                    });
                }
            }
        }
        let mut world = world.with_bootstrap_bindings(actor_bindings, action_bindings)?;
        if space.is_some() {
            operational_config
                .asset_roles
                .sort_by(|left, right| left.0.cmp(&right.0));
            world.configure_operations(operational_config)?;
        }
        if !service_definitions.is_empty() {
            world = world.with_bootstrap_services(service_definitions, service_bindings)?;
        }
        if space.is_some() {
            // Canonical host observations, not geometry: the fixture declares
            // the logical corridors between its three sites so a journey can
            // start without a tile-derived path.
            for observation in fde15_routes() {
                world.apply_route_observation(observation)?;
            }
        }
        // One recurring local supply contract between the two economic factions:
        // the directorate sells power, the market pays wages. The first period is
        // held at construction, so settlement is a real core contract input.
        let power_contract_command = if space.is_some() {
            ContractCommand::CreateRemote {
                customer_by: AccountOwner::Organization(FDE15_MARKET),
                provider_by: AccountOwner::Organization(FDE15_GENERATOR),
                customer: market_account,
                provider: generator_account,
                escrow: accounts[escrow_index],
                resource: power,
                payment_resource: credits,
                quantity_per_period: quantity(FDE15_POWER_PER_PERIOD)?,
                wage_per_period: quantity(FDE15_POWER_WAGE)?,
                period_ticks: FDE15_POWER_PERIOD_TICKS,
                evidence: RouteEvidence {
                    route: RouteSummary {
                        locations: vec![
                            StockLocation(FDE15_GENERATOR_SITE.0),
                            StockLocation(FDE15_MARKET_SITE.0),
                        ],
                        duration: 1,
                        capacity: quantity(FDE15_POWER_PER_PERIOD)?,
                        risk: 0,
                        maximum_accepted_risk: 0,
                    },
                    claims: vec![],
                    availability: RouteAvailability::Open,
                    expires_at: Tick::new(FDE15_ROUTE_EXPIRY),
                },
                late: None,
            }
        } else {
            ContractCommand::CreateLocal {
                customer_by: AccountOwner::Organization(FDE15_MARKET),
                provider_by: AccountOwner::Organization(FDE15_GENERATOR),
                customer: market_account,
                provider: generator_account,
                resource: power,
                payment_resource: credits,
                quantity_per_period: quantity(FDE15_POWER_PER_PERIOD)?,
                wage_per_period: quantity(FDE15_POWER_WAGE)?,
                period_ticks: FDE15_POWER_PERIOD_TICKS,
                late: None,
            }
        };
        if !daily_life {
            world.apply_contract(ContractInput {
                input_id: "fde15:power-supply".into(),
                observed_at: Tick::ZERO,
                source: "scenario.fde15.v1".into(),
                proof: "fde15:power-supply".into(),
                command: power_contract_command,
            })?;
        }
        let mut activity_mapping = BTreeMap::from([
            (ActionKind::Eat, ActivityKind::Idle),
            (ActionKind::PurchaseFood, ActivityKind::Idle),
            (ActionKind::Work, ActivityKind::Working),
            (ActionKind::Rest, ActivityKind::Sleeping),
            (ActionKind::Socialize, ActivityKind::Socializing),
        ]);
        if space.is_some() {
            activity_mapping.insert(ActionKind::SeekSafety, ActivityKind::Sheltered);
            activity_mapping.insert(ActionKind::Comfort, ActivityKind::Sheltered);
            activity_mapping.insert(ActionKind::Wellbeing, ActivityKind::Socializing);
        }
        let config = RuntimeConfig {
            version: 1,
            needs: NeedConfig::default(),
            activity_mapping,
            actors,
            max_commands: 10_000,
            max_events,
            max_pending: 128,
            max_step_n: 1_000,
            max_ticks: 10_000,
            production: vec![ProductionSchedule {
                id: "generator".into(),
                by: AccountOwner::Organization(FDE15_GENERATOR),
                account: generator_account,
                recipe: generator,
                quantity: quantity(1_000)?,
                labor: quantity(1_000)?,
                first_tick: 1,
                every: if daily_life { 4 } else { 1 },
                access: ProductionAvailability::Granted,
                // Covered by "overhaul": the runtime derives the state.
                maintenance: ProductionAvailability::Granted,
            }],
            maintenance: vec![MaintenanceSchedule {
                id: "overhaul".into(),
                by: AccountOwner::Organization(FDE15_GENERATOR),
                account: generator_account,
                covers: vec!["generator".into()],
                resource: spare_parts,
                quantity: quantity(2_000)?,
                first_tick: 4,
                every: 4,
            }],
            travel: None,
            travel_wallets: vec![],
            planner: None,
            prices: None,
            regime: None,
            retention: None,
            route_losses: Vec::new(),
            pipeline: crate::Pipeline::Sequential,
        };
        // The connected form keeps the full automated cast. A person's bound
        // wallet is a single physical store and does not travel with them, so a
        // traveler is temporarily ineligible for autonomous action until it
        // returns to the wallet's site; every other actor keeps deciding.
        // The headless assumptions are byte-identical to the pre-connected
        // fixture; only the connected form adds its spatial notes.
        let config = match planner_escrow_index {
            Some(index) => RuntimeConfig {
                planner: Some(daily_life_planner(
                    population,
                    market_account,
                    *site_accounts
                        .get(&FDE15_GENERATOR_SITE)
                        .ok_or(RuntimeError::InvalidScenario)?,
                    accounts[index],
                    site_opening,
                )?),
                ..config
            },
            None => config,
        };
        let config = match court_escrow_index {
            Some(index) => {
                let mut config = config;
                let (recipe, run) = farm.ok_or(RuntimeError::InvalidScenario)?;
                // Schedules are declared in ascending id order.
                config.production.insert(
                    0,
                    ProductionSchedule {
                        id: "farm".into(),
                        by: AccountOwner::Organization(FDE15_MARKET),
                        account: *site_accounts
                            .get(&FDE15_COURT_SITE)
                            .ok_or(RuntimeError::InvalidScenario)?,
                        recipe,
                        quantity: run,
                        labor: run,
                        first_tick: 4,
                        every: 4,
                        access: ProductionAvailability::Granted,
                        maintenance: ProductionAvailability::Granted,
                    },
                );
                let prices = daily_life_prices(
                    population,
                    space.as_ref().ok_or(RuntimeError::InvalidScenario)?,
                    &site_accounts,
                )?;
                let mut planner = config.planner.ok_or(RuntimeError::InvalidScenario)?;
                daily_life_regional_supply(
                    &mut planner,
                    &prices,
                    *site_accounts
                        .get(&FDE15_COURT_SITE)
                        .ok_or(RuntimeError::InvalidScenario)?,
                    accounts[index],
                )?;
                // The firm's food is paid for from the market's purse at
                // its site, and the firm answers for what the road loses:
                // half a credit for each period a lost shipment carried,
                // owed at once.
                if let Some(purse) = purse_index {
                    let store = *site_accounts
                        .get(&FDE15_GENERATOR_SITE)
                        .ok_or(RuntimeError::InvalidScenario)?;
                    for lane in planner
                        .lanes
                        .iter_mut()
                        .filter(|lane| lane.provider == store)
                    {
                        lane.funding = Some(LaneFunding {
                            account: accounts[purse],
                            reserve: Quantity::ZERO,
                        });
                        lane.landing = landing_index.map(|index| accounts[index]);
                        lane.late = Some(fde_core::economy::LateTerms {
                            due_after_ticks: 0,
                            rate_ppm: 0,
                            interest_period_ticks: 0,
                            grace_ticks: 0,
                            late_fee: Quantity::ZERO,
                            compound: false,
                            missed_limit: 0,
                            penalties: Some(fde_core::economy::Penalties {
                                shortage: Quantity::ZERO,
                                deferral: Quantity::ZERO,
                                lost_shipment: quantity(500)?,
                                failure: Quantity::ZERO,
                                due: fde_core::economy::PenaltyDue::AtFault,
                            }),
                        });
                    }
                }
                let regime = match kind.regime_rescues() {
                    Some(false) => Some(daily_life_regime(&prices, None, kind.circulation())?),
                    Some(true) => Some(daily_life_regime(
                        &prices,
                        Some(accounts[issuer_index.ok_or(RuntimeError::InvalidScenario)?]),
                        kind.circulation(),
                    )?),
                    None => None,
                };
                let regime = match (regime, kind.lending()) {
                    (Some(regime), Some(shark)) => Some(daily_life_lending(
                        regime,
                        &prices,
                        shark,
                        kind.servitude().then_some((jail_store, plot)),
                    )?),
                    (regime, _) => regime,
                };
                // Where servitude is lawful trade goes wrong too: each road
                // to the market loses three in ten of what travels it. The
                // court's lane is the market's own at both ends; the
                // generator's firm owes a penalty for what it loses.
                let mut route_losses = Vec::new();
                if kind.servitude() {
                    for from in [FDE15_GENERATOR_SITE, FDE15_COURT_SITE] {
                        route_losses.push(crate::RouteLoss {
                            from: StockLocation(from.0),
                            to: StockLocation(FDE15_MARKET_SITE.0),
                            loss_ppm: 300_000,
                        });
                    }
                    route_losses.sort_by_key(|loss| (loss.from, loss.to));
                }
                RuntimeConfig {
                    planner: Some(planner),
                    prices: Some(prices),
                    regime,
                    route_losses,
                    ..config
                }
            }
            None => config,
        };
        let mut config = config;
        let story = stories::tell(kind, seed, &mut world, config.regime.as_mut())?;
        let mut assumptions = vec![
            if space.is_some() {
                format!(
                    "{population} synthetic people; three factions by stable ID and independents; logical host space: generator 1, market 2, court 3 with declared corridors; geometry is an external addon"
                )
            } else {
                format!(
                    "{population} synthetic people; three factions by stable ID and independents; no native environment or map"
                )
            },
            if daily_life {
                "Daily life redistributes finite opening credits and food among local site accounts; finite fuel and parts cover 240 ticks, with no automatic refill or remote dispatch".into()
            } else {
                "Absolute scarce fuel and spare parts; a generator recipe consumes fuel and a scheduled overhaul consumes spare parts".into()
            },
            if daily_life {
                "The daily-life fixture has no recurring power contract; remote dispatch remains host-controlled"
            } else if space.is_some() {
                "One routed remote power contract per four ticks runs from the directorate site to the market site; goods and payment move only when a host dispatches the period and the shipment arrives"
            } else {
                "One local power contract per four ticks links the directorate and the market; an unfundable next period is a real core failure"
            }
            .into(),
            if daily_life {
                "Finite opening food and credits are conserved across market, local site and personal accounts; failure remains auditable"
            } else {
                "Finite opening food and market/personal credits; failure and recovery stay auditable events"
            }.into(),
            "A district court holds every legal competency for custody orders; the host resolves authority, evidence, verdict and confirmation".into(),
            "Seed strategy v1: SHA256 little-endian seed and person ID; initial needs 35..64".into(),
        ];
        if space.is_some() {
            assumptions.insert(
                3,
                "Generator, market and court facilities provide explicit capacity-limited self-service for shelter, comfort and recreation; no staffed hours or service stocks are assumed".into(),
            );
            assumptions.insert(
                1,
                "Automated actors act only where their bound wallet is: a journey temporarily makes the traveler unavailable for autonomous action, without moving stock; every other actor keeps deciding and scheduled work continues"
                    .into(),
            );
            assumptions.insert(
                2,
                "Route and contract evidence expiries are finite (tick 100000), cover the 10000-tick execution horizon and remain JavaScript-safe snapshot numbers"
                    .into(),
            );
        }
        if planned {
            assumptions.push(
                "The planner variant appends one market escrow at the generator site; every four ticks the organization planner may supply the market from the generator store's finite food, funded from the store above a declared reserve; lane evidence is declared at tick zero like a host observation".into(),
            );
        }
        if regional {
            assumptions.push(
                "The regional variant gives each inhabited site its own buy and work actions; every four ticks a site's food price and wage step between declared scarcity bands computed from the food on that site's shelf, and no credit is created".into(),
            );
            assumptions.push(
                "The regional variant supplies the market from both site stores, the court store through a second market escrow at the court site; each store funds its lane above a declared payroll reserve of 16 periods at 0.5 credit per resident".into(),
            );
            assumptions.push(
                "The regional variant replenishes each store's funds from the market's own account, which keeps 16 periods of its payroll: credits travel as a shipment over the declared market-to-site corridor and are in no account while in transit".into(),
            );
            assumptions.push(
                "The regional variant grows food at the court store: a scheduled abstract producer without inputs yields 0.3 food per person every four ticks as receipted production runs".into(),
            );
        }
        if config.regime.is_some() {
            assumptions.push(if issuer_index.is_some() {
                "The resolute regime declares a court account beside the market as the issuer of credits: every four ticks a market employer holding less than its declared payroll of 0.5 credit per resident is rescued with newly issued credits, at most one payroll per period and 64 in total, while the judge's risk aversion is at most 50; past that, and at the other sites, unpaid wages are deferred as for the flexible regime".into()
            } else {
                "The flexible regime creates no credit: every four ticks an employer holding less than its declared payroll of 0.5 credit per resident defers the wages it cannot pay as debts due after 24 ticks at 1% simple interest per 24 ticks, up to eight payrolls owed, and repays them oldest first with what it holds above one payroll".into()
            });
        }
        match kind.lending() {
            Some(false) if kind.servitude() => assumptions.push(
                "The lending variant puts a bank at the market where servitude for a debt is lawful: a resident there holding less than 20 credits borrows 12, due after 8 ticks at 10% simple interest per 4 ticks, one loan at a time; from 4 ticks late the Generator Directorate, as police, garnishes under the court's order a tenth of what the debtor holds above 0.5 credit each period; a debtor that late whose next step is a sentence may bind themself to work for the market for 24 ticks instead, paying half of what they hold each period, while fewer than 2 volunteers serve; from 12 ticks late the court orders servitude and the police carry it out, taking each period all the servant holds above 0.5 credit; in either servitude the debt stops growing, no other step runs, the servant works for the market only and does not travel, and what is left after the 24 ticks is written off; the court also tries robbery and takings by force and orders what a convicted robber holds returned".into(),
            ),
            Some(false) => assumptions.push(
                "The lending variant puts a bank at the market: a resident there holding less than 20 credits borrows 12, due after 8 ticks at 10% simple interest per 4 ticks, one loan at a time; from 4 ticks late the court garnishes a tenth of what the debtor holds above 0.5 credit each period, and from 12 ticks late it tries the debtor and holds them for 6 ticks; the court also tries robbery and takings by force and orders what a convicted robber holds returned".into(),
            ),
            Some(true) => assumptions.push(
                "The lending variant puts a loan shark at the market: a resident there holding less than 20 credits borrows 12, due after 8 ticks at 50% compound interest per 4 ticks, one loan at a time; with no court order the market steward takes a tenth of what the debtor and their household hold above 0.5 credit each period from 4 ticks late, injures the debtor from 8 ticks late, binds them to work for the market from 12 ticks late and, where households are declared, takes one of the debtor's household hostage from 16 ticks late; a hostage held for 8 ticks offers to work the debt off for the market, for 24 ticks paying all they hold above 0.5 credit with the debt standing still and the rest written off at the end, on a volunteer's terms (half of what they hold, free to leave) where the debtor belongs to the shark's own organization, and with no terms at all (the debt keeps growing, until paid) where the debtor robbed the shark or belongs to an organization it is hostile to; each step 4 ticks earlier while the shark holds less than 100 credits; every such act is an offence the court tries, holding the collector for 6 ticks, and a steward who withholds for three periods is dismissed".into(),
            ),
            None => {}
        }
        if kind.servitude() {
            assumptions.push(
                "Where servitude is lawful the market's shelf opens with 2.5 food per resident instead of its opening funds' worth, so it orders from the site stores early; each road to the market loses three in ten of the shipments that travel it, by a draw from the seed and the shipment, and the market, which owns both ends of the court's food lane, bears that loss itself; the generator site's store belongs to a firm of its own, Generator Supply, which pays the workers there, is paid for its food from a purse the market keeps at its site and fills over the corridor, and owes the market half a credit at once for each period a shipment it lost was carrying, paid each planner period from what the firm holds into the market's escrow at its site; Persons 6 and 7 live at the generator site and are the firm's people, the first of them its manager; food the firm owes the market on the contract it ships each planner period to an account of its own at the market and delivers from there on arrival, and a shipment lost on the way leaves it owed; the court has no regard for Person 5, an outlaw on its record, for whoever robbed it, for whoever left it and for whoever escaped from its custody as often as its table lets anybody: such a debtor is not offered servitude, may still be sentenced to it from 12 ticks late, and one whose debt is 16 ticks late and who is not serving is tried and held for life, the debt staying open and no longer collected; resisting arrest is a draw (40 in a hundred, 10 less for each of the police fit to take them, twice at most, 4 ticks away each time; caught trying they are hurt, severity 20 for 4 ticks); what the held make of each of the police is a score kept in the world (10 for being taken in, 15 for being brought back or punished, 30 for being attacked, 2 less each period), a grudge from 40 on; the boldest who break out take one of the police along, who guards nobody meanwhile and is let go on their capture, after 24 ticks, or for a ransom of 5 credits asked of their organization within 12, unpaid the guard is hurt, and a captor with a grudge kills them instead; each attack on the police is tried once the attacker is held again, 12 ticks for an injury and life for a killing or a hostage; inside, whoever has an opportunism of at least -60 gets a tool after 4 ticks (20 more chance), searches every 4 ticks find 35 in a hundred (2 ticks more), a tool digs a tunnel in 4 ticks that takes two others along unless a search finds it (one in four), misconduct, a failed escape and a find mean 8 ticks of solitary, whoever is held for a term over a debt works for 0.4 credits a period paid by the market with half going to the debt unless they refuse, the jail's unrest rises by 5 for each held beyond one for each of the police, by 2 for each hungry one and by 5 for each punishment and falls by 3 a period, rioting at 40, somebody with an escape, an attempt or an attack on record is of high security and counts as two, work and the parole hearing at half the term are for every class, and only a clean record of that custody goes free early, and members of one organization back each other (10 more chance each, 20 at most) and fight members of organizations hostile to theirs every 4 ticks (severity 20, 2 ticks more); Person 5 is unruly by declaration (discipline -60) and walks out of a servitude; such a debtor who walked out of the servitude they were sentenced to is held for life when brought back, the debt still unpaid; the jail has two blocks of four places and two places of solitary and a day of 8 ticks, 4 locked in and 4 in the yard, with work at any hour: people meet in their own block or in the yard, a search takes one block at a time and digging is for locked hours; a tool is a spare part and a bribe a credit, smuggled in by a guard who is secretly of the prisoner's organization or by a free member of it who keeps one at the court, where everybody who lives elsewhere keeps one of each; a find takes the part to the court's own account and a credit given to the officer searching makes the search find nothing; work is a run of the jail's plot at the market's account, a workshop with no inputs that makes 0.4 food a worker and period for four workers a tick; a riot destroys a quarter of what the court's account keeps and wrecks a place, which counts as one person too many until mended for a spare part in 8 ticks, burns the court's records one time in five, and kills each one inside 5 in a hundred or else hurts them 30; whoever was attacked inside or is not cautious joins the organization with most members held with them, four at least, and two who belong nowhere found a gang together, against the gangs founded there before it (hostility 60); a guard taken along may slip away, fight, resent the captor and treat them harder, leave the service, or be sent back as a secret member of the captor's organization, who then looks away at searches; fellow members who come to doubt somebody (30 less for each thing that shows, from 80 down) look closer, find a secret membership out three times in five, tell after 4 ticks unless silenced, and a member of a hostile organization is expelled and held 12 ticks; a blade is a weapon, kept at the court by every second resident and smuggled in as a tool is: whoever has one hurts 20 more in a fight and kills one time in ten, gets out 10 likelier, is held 4 ticks more when a search finds it, loses it to whoever beats them and passes it to a fellow member before leaving; a third of what a riot takes from the court's account the rioters carry off, one of them at each riot in turn, until a search finds it; a member of one organization whose opportunism is at least -20 joins another held with them besides, in secret if not cautious and otherwise openly one time in two, and a member of a hostile organization approaches whoever is at most 70 loyal to their own or was attacked by one of theirs, who takes it up with an opportunism of at least 0 and otherwise reports it, is trusted 10 more, and has the recruiter beaten and isolated for 8 ticks with 20 more hostility between the two; no organization has terms of its own, so its kind says what it may do and its leader decides: a gang silences or avenges one of its own found out elsewhere and beats, marks for death or strikes the household of whoever betrayed it, any other organization drops a burned agent or takes them in and asks 3 credits within 16 ticks as a debt its own members collect; a member torn between two keeps their cover at a cost of 10 loyalty, a leader sends a loyal member into a hostile organization, retaliation adds 20 hostility between the two and 10 of it cools every 8 ticks; what happens to a member moves what they feel for their own organization (5 less each period a wage is owed them past due or they are suspended, 10 less when one beside them is expelled, 10 more for an office and 5 less for whoever was passed over, 5 less each period after 24 ticks with no word from it, word being to live where one of its office holders lives or to be paid by it); two or more without office who live at one place and each have a cause (20 loyal or less, no word, a wage past due, taken to be 20 loyal or less, expelled within 40 ticks, or trusting 70 or more somebody opportunistic) break away and found an organization 40 hostile to the one they left, or go over together to one at least 30 hostile to it where none can be founded, and merge back after 40 ticks where an altruistic office holder or leader is there, no wage is owed and nobody was expelled; somebody secretly of another organization and more loyal to it wins over a fellow member 40 loyal or less, is put into a seat nobody holds, and with one more and somebody bold to lead tries a coup that wins with half the free members, the losers tried for 12 ticks and the deposed for 8 where the court is the winners'; an organization controlled from inside (more than half of those exercising its offices are another's) for 24 ticks is merged into its controller, and until then leaks a twentieth of its credits a period to it, has its court halve the term of the controller's own for an unpaid debt or a broken parole, hold the evidence back 8 ticks and destroy the record of having served another organization, and moves its hostility 5 a period toward the controller's".into(),
            );
            assumptions.push(
                "Where servitude is lawful residents differ in character (risk aversion, altruism, discipline and opportunism between -100 and 100, from the seed and the person's id): a sentenced servant whose discipline is at most 0 flees after 4 ticks, is brought back by the police 4 ticks later and tried for the flight, 24 ticks of custody if guilty; in custody somebody whose risk aversion is at most 20 resists and is taken 4 ticks late and held 2 more, somebody whose discipline is at most -50 misbehaves every 4 ticks, twice at most, 2 ticks more each time, somebody whose opportunism is at least 40 escapes once after 4 ticks, is brought back 4 ticks later and tried for it, 6 ticks more after the first custody, and somebody whose discipline is at least 40 and who did none of these is let off a quarter of the term; somebody outside those bounds still resists or escapes when the chance they see is enough for them: 10% and 20 more for each person held per free member of the police, against 50, plus one for each tick being caught adds and up to 30 more or less by their own aversion to risk, and with three held for each free member of the police everybody held who may still escape gets out at once; an attempt succeeds by a draw from the seed at that chance, a failed one adds 2 ticks, and a breakout needs no draw; in a breakout most only run, but with four held for each of the police the crowd injures each of them (severity 30, 6 ticks, unfit to guard meanwhile), with eight it kills them, and whoever has a grudge against one of the police (their organizations are hostile, or the guard attacked them before) kills that one whatever the numbers".into(),
            );
        }
        if kind.circulation() {
            assumptions.push(
                "The circulation variant makes decisions wealth-sensitive: as a person's own credits rise from nothing to 20, the pull of paid work falls linearly to nothing and the weight of a price in credits falls to half".into(),
            );
            assumptions.push(
                "The circulation variant bounds the work each employer buys per four ticks: one position per resident, and wages totalling at most what people paid it in the previous period plus up to 0.25 credit per resident drawn from what it holds above sixteen payrolls; beyond the bound the flexible table owes the wage as a debt up to eight payrolls and the resolute table offers no work".into(),
            );
            assumptions.push(
                "The circulation variant charges 0.25 credit for each use of a facility service (shelter, comfort, recreation), paid to the cooperative account of the person's home site, the account that sells food and pays wages there; resting and socializing stay free".into(),
            );
        }
        assumptions.extend(story);
        let scenario = Self {
            schema_version: SCHEMA_VERSION,
            seed,
            world,
            config,
            accounts,
            assumptions,
            laboratory: true,
            laboratory_options: Some(options),
            laboratory_space: space,
            actor_selection_explicit: false,
            laboratory_kind: kind,
        };
        scenario.validate()?;
        Ok(scenario)
    }

    /// Daily-life shares the canonical three-faction graph and stable cast,
    /// while redistributing finite market openings to local site accounts.
    fn build_daily_life_laboratory(
        seed: u64,
        options: LaboratoryOptions,
        space: Option<LaboratorySpace>,
        kind: LaboratoryKind,
    ) -> Result<Self, RuntimeError> {
        if options.population < kind.least_population() {
            return Err(RuntimeError::InvalidScenario);
        }
        let space = match space {
            Some(space) => Some(space),
            None => {
                let population =
                    u64::try_from(options.population).map_err(|_| RuntimeError::InvalidScenario)?;
                Some(LaboratorySpace {
                    source: "scenario.daily_life.v1".into(),
                    market: Some(FDE15_MARKET_SITE),
                    locations: (1..=population)
                        .filter_map(|id| Some((PersonId(id), kind.home_site(PersonId(id))?)))
                        .collect(),
                })
            }
        };
        Self::build_fde15_laboratory_kind(seed, options, space, kind)
    }
}

/// The regional variant's markets: one per inhabited site, on that site's
/// store account, with burn at the planner's declared 0.4 food per resident
/// and period, base price and wage of one credit, and three scarcity bands.
fn daily_life_prices(
    population: u64,
    space: &LaboratorySpace,
    site_accounts: &BTreeMap<LocationId, AccountId>,
) -> Result<PriceConfig, RuntimeError> {
    let quantity = |n: i64| Quantity::from_scaled(n).ok_or(RuntimeError::InvalidScenario);
    let sites = [
        ("court", FDE15_COURT_SITE),
        ("generator", FDE15_GENERATOR_SITE),
        ("market", FDE15_MARKET_SITE),
    ];
    let mut markets = Vec::new();
    for (id, site) in sites {
        // A person the space does not place shops and works at the market.
        let residents = (1..=population)
            .filter(|id| {
                space
                    .locations
                    .get(&PersonId(*id))
                    .copied()
                    .unwrap_or(FDE15_MARKET_SITE)
                    == site
            })
            .count();
        if residents == 0 {
            continue;
        }
        let burn = i64::try_from(residents)
            .ok()
            .and_then(|n| n.checked_mul(DAILY_LIFE_PLANNER_BURN_PER_PERSON))
            .ok_or(RuntimeError::InvalidScenario)?;
        let (buy_action, work_action) = REGIONAL_SITE_ACTIONS
            .into_iter()
            .find(|(home, _, _)| *home == site)
            .map_or((2, 3), |(_, buy, work)| (buy, work));
        markets.push(Market {
            id: id.into(),
            stock: *site_accounts
                .get(&site)
                .ok_or(RuntimeError::InvalidScenario)?,
            resource: ResourceId(2),
            burn_per_period: quantity(burn)?,
            buy_action,
            base_price: quantity(Quantity::SCALE)?,
            work_action: Some(work_action),
            base_wage: Some(quantity(Quantity::SCALE)?),
            bands: [
                (2, 300),
                (4, 250),
                (8, 200),
                (16, 175),
                (32, 150),
                (48, 125),
            ]
            .into_iter()
            .map(|(below_periods, multiplier_percent)| Band {
                below_periods,
                multiplier_percent,
            })
            .collect(),
            hysteresis_periods: 1,
        });
    }
    Ok(PriceConfig {
        version: PRICES_VERSION,
        period_ticks: 4,
        markets,
    })
}

/// The regime table of the regional variant: one employer per market, paying
/// from the market's own account, with a declared payroll of half a base wage
/// per resident per period (the burn of 0.4 food per resident, rounded up to
/// the wage). With an issuer, the employer beside it is rescued first.
fn daily_life_regime(
    prices: &PriceConfig,
    issuer: Option<AccountId>,
    bounded: bool,
) -> Result<RegimeConfig, RuntimeError> {
    let quantity = |n: i64| Quantity::from_scaled(n).ok_or(RuntimeError::InvalidScenario);
    let mut employers = Vec::new();
    for market in &prices.markets {
        // Burn is 0.4 food per resident; the payroll is 0.5 credit per resident.
        let payroll = market
            .burn_per_period
            .scaled()
            .checked_mul(5)
            .map(|n| n / 4)
            .ok_or(RuntimeError::InvalidScenario)?;
        let times = |n: i64| {
            payroll
                .checked_mul(n)
                .ok_or(RuntimeError::InvalidScenario)
                .and_then(quantity)
        };
        let defer = Measure::DeferWages {
            max_owed: times(8)?,
            due_after_ticks: 24,
            interest: Some(InterestRule {
                rate_ppm: 10_000,
                period_ticks: 24,
            }),
            leader_gate: None,
        };
        let rescue = issuer.filter(|_| market.id == "market");
        // Circulation: one position per resident; wages from last period's
        // sales plus a quarter credit per resident drawn from what is held
        // above sixteen payrolls. Without an issuer the table is the flexible
        // one and owes the work beyond the bound; with one it refuses it.
        let work_bound = if bounded {
            Some(WorkBound {
                positions: u32::try_from(payroll / 500)
                    .map_err(|_| RuntimeError::InvalidScenario)?,
                reserve_draw_per_period: quantity(payroll / 2)?,
                reserve_floor: times(16)?,
                over_limit: if issuer.is_some() {
                    OverLimit::Refuse
                } else {
                    OverLimit::Defer {
                        max_owed: times(8)?,
                        due_after_ticks: 24,
                        interest: Some(InterestRule {
                            rate_ppm: 10_000,
                            period_ticks: 24,
                        }),
                        above_floor_only: false,
                    }
                },
                vacancies: Vacancies::StableOrder,
                retained_share_ppm: 0,
            })
        } else {
            None
        };
        let defers_by_bound = bounded && issuer.is_none();
        employers.push(Employer {
            id: market.id.clone(),
            account: market.stock,
            resource: ResourceId(1),
            payroll_per_period: times(1)?,
            leader: rescue.map(|_| FDE15_JUDGE),
            measures: match rescue {
                Some(issuer) => vec![
                    Measure::Rescue {
                        issuer,
                        channel: IssuerChannel::Discretion,
                        max_per_period: times(1)?,
                        max_total: times(64)?,
                        leader_gate: Some(LeaderGate {
                            leader_trait: LeaderTrait::RiskAversion,
                            at_least: None,
                            at_most: Some(50),
                        }),
                    },
                    defer,
                ],
                None if defers_by_bound => vec![],
                None => vec![defer],
            },
            work_bound,
        });
    }
    Ok(RegimeConfig {
        version: REGIME_VERSION,
        period_ticks: 4,
        employers,
        tax: None,
        lenders: vec![],
        recovery: vec![],
        offences: None,
        disregard: Vec::new(),
        allegiance: None,
        investigators: Vec::new(),
    })
}

/// The lending kinds: one lender at the market with its recovery profile,
/// and the court trying offences and ordering restitution.
fn daily_life_lending(
    mut regime: RegimeConfig,
    prices: &PriceConfig,
    shark: bool,
    jail: Option<(AccountId, Option<fde_core::economy::RecipeId>)>,
) -> Result<RegimeConfig, RuntimeError> {
    let servitude = jail.is_some();
    let (store, plot) = jail.map_or((None, None), |(store, plot)| (Some(store), plot));
    let market = prices
        .markets
        .iter()
        .find(|market| market.id == "market")
        .ok_or(RuntimeError::InvalidScenario)?
        .stock;
    let quantity = |n: i64| Quantity::from_scaled(n).ok_or(RuntimeError::InvalidScenario);
    let step = |after_ticks, kind| RecoveryStep { after_ticks, kind };
    let take = RecoveryKind::Garnish {
        share_ppm: 100_000,
        protected: quantity(500)?,
    };
    let profile = match (shark, servitude) {
        (true, _) => "shark",
        (false, true) => "servitude",
        (false, false) => "bank",
    };
    regime.lenders = vec![Lender {
        id: "market-loans".into(),
        account: market,
        resource: ResourceId(1),
        loan: quantity(12_000)?,
        below: quantity(20_000)?,
        due_after_ticks: 8,
        interest: Some(InterestRule {
            rate_ppm: if shark { 500_000 } else { 100_000 },
            period_ticks: 4,
        }),
        arrears: shark.then(|| ArrearsTerms {
            compound: true,
            ..ArrearsTerms::default()
        }),
        index: None,
        max_open: 1,
        reserve: Quantity::ZERO,
        recovery: Some(profile.into()),
        memory: None,
        strain: shark
            .then(|| -> Result<Strain, RuntimeError> {
                Ok(Strain {
                    below: quantity(100_000)?,
                    advance_ticks: 4,
                })
            })
            .transpose()?,
    }];
    regime.recovery = vec![RecoveryProfile {
        id: profile.into(),
        issuer: if shark { FDE15_MARKET } else { FDE15_COURT },
        executor: match (shark, servitude) {
            (true, _) => FDE15_MARKET,
            (false, true) => FDE15_GENERATOR,
            (false, false) => FDE15_COURT,
        },
        jurisdiction: FDE15_JURISDICTION.into(),
        employers: vec![],
        private: shark,
        collector: shark.then_some(FDE15_STEWARD),
        discipline: shark.then_some(Discipline {
            dismiss_after_turns: 3,
        }),
        kin: shark,
        servitude_fixes_prices: false,
        refusals: vec![],
        substitutes: vec![],
        // Where servitude is lawful people act by their own character: the
        // undisciplined walk out of a sentence, are brought back and tried,
        // and those the court holds resist, misbehave, escape or earn time
        // off.
        pursuit: servitude.then_some(crate::Pursuit {
            after_ticks: 4,
            custody_ticks: Some(24),
        }),
        flight: servitude.then_some(crate::Flight {
            servant_trait: LeaderTrait::Discipline,
            at_least: None,
            at_most: Some(0),
            after_ticks: 4,
        }),
        conduct: servitude.then_some(crate::Conduct {
            resistance: Some(crate::Resistance {
                who: LeaderGate {
                    leader_trait: LeaderTrait::RiskAversion,
                    at_least: None,
                    at_most: Some(20),
                },
                delay_ticks: 4,
                added_ticks: 2,
                // Whether it works is a draw: 40 in a hundred, 10 less
                // for each of the police fit to take them, twice at most;
                // caught trying, they are hurt.
                draw: Some(crate::ResistDraw {
                    chance: 40,
                    per_officer: 10,
                    tries: 2,
                    injury: Some(crate::Hurt {
                        severity: 20,
                        heal_ticks: 4,
                    }),
                }),
            }),
            misconduct: Some(crate::Misconduct {
                who: LeaderGate {
                    leader_trait: LeaderTrait::Discipline,
                    at_least: None,
                    at_most: Some(-50),
                },
                every_ticks: 4,
                added_ticks: 2,
                at_most: 2,
            }),
            escape: Some(crate::Escape {
                who: LeaderGate {
                    leader_trait: LeaderTrait::Opportunism,
                    at_least: Some(40),
                    at_most: None,
                },
                after_ticks: 4,
                added_ticks: 0,
                at_most: 1,
                recaptured_after: Some(4),
                tried: Some(6),
            }),
            good: Some(crate::GoodConduct {
                who: LeaderGate {
                    leader_trait: LeaderTrait::Discipline,
                    at_least: Some(40),
                    at_most: None,
                },
                off_ppm: 250_000,
            }),
            // Anybody else still weighs it: the chance they see is 10% and
            // 20 more for each person held per free member of the police,
            // against 50, one more for each tick being caught adds and up
            // to 30 more or less by their own aversion to risk. With three
            // held for each of the police, all get out at once.
            reckoning: Some(crate::Reckoning {
                per_guard: 1,
                base_chance: 10,
                chance_per_step: 20,
                dare_at: 50,
                per_punishment_tick: 1,
                caution: 30,
                breakout_at: Some(3),
                // A failed attempt costs two ticks more. A crowd of four
                // for each of the police injures them, of eight kills
                // them, and whoever has a grudge against one settles it.
                failed_ticks: 2,
                violence: Some(crate::Violence {
                    severity: 30,
                    heal_ticks: 6,
                    injure_at: Some(4),
                    kill_at: Some(8),
                    grudge: Some(crate::GrudgeHarm::Kill),
                    // An attack on one of the police is tried once the
                    // attacker is held again: 12 ticks for an injury, life
                    // for a killing or for taking one along.
                    tried: Some(12),
                    // The boldest take one of the police along: let go
                    // after 24 ticks or on their capture, or for 5 credits
                    // asked by their organization within 12.
                    hostage: Some(crate::GuardHostage {
                        who: LeaderGate {
                            leader_trait: LeaderTrait::Opportunism,
                            at_least: Some(60),
                            at_most: None,
                        },
                        slows_pursuit: 4,
                        // The guard taken is somebody too: the bold may
                        // slip away (15 in a hundred, 5 more each period)
                        // or fight (40, severity 20); back, they resent
                        // the captor by 40 and treat them harder from 40
                        // on (4 ticks more, 4 of solitary); the cautious
                        // leave the service if held 12 ticks; and a
                        // captor of another organization sends the
                        // opportunistic back as its member in secret
                        // after 8.
                        own: Some(crate::HostageOwn {
                            escape: Some(crate::OwnEscape {
                                who: LeaderGate {
                                    leader_trait: LeaderTrait::RiskAversion,
                                    at_least: None,
                                    at_most: Some(0),
                                },
                                chance: 15,
                                per_period: 5,
                            }),
                            fight: Some(crate::OwnFight {
                                who: LeaderGate {
                                    leader_trait: LeaderTrait::RiskAversion,
                                    at_least: None,
                                    at_most: Some(-20),
                                },
                                chance: 40,
                                hurt: crate::Hurt {
                                    severity: 20,
                                    heal_ticks: 4,
                                },
                            }),
                            resents: 40,
                            harder: Some(crate::Harder {
                                at: 40,
                                added_ticks: 4,
                                solitary_ticks: 4,
                            }),
                            leaves: Some(crate::Leaves {
                                who: LeaderGate {
                                    leader_trait: LeaderTrait::RiskAversion,
                                    at_least: Some(40),
                                    at_most: None,
                                },
                                held_at_least: 12,
                            }),
                            turned: Some(crate::Turned {
                                who: LeaderGate {
                                    leader_trait: LeaderTrait::Opportunism,
                                    at_least: Some(20),
                                    at_most: None,
                                },
                                after_ticks: 8,
                                loyalty: 60,
                                main_cut: 30,
                            }),
                        }),
                        free_after: Some(24),
                        ransom: Some(crate::Ransom {
                            resource: ResourceId(1),
                            amount: quantity(5_000)?,
                            within_ticks: 12,
                        }),
                    }),
                }),
            }),
            // What the held make of the police: a grudge from 40 on.
            grudges: Some(crate::Grudges {
                at: 40,
                taken_in: 10,
                brought_back: 15,
                punished: 15,
                attacked: 30,
                fades: 2,
            }),
            inside: Some(crate::Inside {
                contraband: Some(crate::Contraband {
                    who: LeaderGate {
                        leader_trait: LeaderTrait::Opportunism,
                        at_least: Some(-60),
                        at_most: None,
                    },
                    after_ticks: 4,
                    chance_bonus: 20,
                    search_every: 4,
                    find_chance: 35,
                    added_ticks: 2,
                    // The tool is a spare part and the bribe a credit,
                    // brought by somebody free of their organization.
                    goods: Some(crate::Smuggling {
                        tool: Some(crate::Good {
                            resource: ResourceId(4),
                            amount: quantity(1_000)?,
                        }),
                        bribe: Some(crate::Good {
                            resource: ResourceId(1),
                            amount: quantity(1_000)?,
                        }),
                        // A blade is a weapon: 20 more harm in a
                        // fight and a killing one time in ten, 10 more
                        // chance of getting out, 4 ticks more if found.
                        weapon: Some(crate::Weapon {
                            good: crate::Good {
                                resource: SERVITUDE_BLADE,
                                amount: quantity(1_000)?,
                            },
                            harm: 20,
                            kill_chance: 10,
                            escape_bonus: 10,
                            added_ticks: 4,
                        }),
                    }),
                }),
                solitary: Some(crate::Solitary {
                    ticks: 8,
                    for_misconduct: true,
                    for_failed_escape: true,
                    for_contraband: true,
                }),
                work: Some(crate::PrisonWork {
                    employer: market,
                    wage: quantity(400)?,
                    share_ppm: 500_000,
                    refuses: Some(LeaderGate {
                        leader_trait: LeaderTrait::Discipline,
                        at_least: None,
                        at_most: Some(-60),
                    }),
                    workshop: plot
                        .map(|recipe| {
                            Ok::<_, RuntimeError>(crate::Workshop {
                                recipe,
                                quantity: quantity(400)?,
                                labor: quantity(400)?,
                            })
                        })
                        .transpose()?,
                }),
                unrest: Some(crate::Unrest {
                    per_guard: 1,
                    per_over: 5,
                    per_punishment: 5,
                    per_hungry: 2,
                    hungry_below: 30,
                    calm: 3,
                    riot_at: 40,
                    // A riot destroys a quarter of what the jail keeps and
                    // wrecks a place, mended for a spare part in 8 ticks;
                    // the records burn one time in five; each one inside
                    // is killed 5 in a hundred or else hurt 30.
                    damage: Some(crate::RiotDamage {
                        // A third of that the rioters carry off.
                        looted_ppm: 333_333,
                        goods_ppm: 250_000,
                        places: 1,
                        repair: Some(crate::Repair {
                            resource: ResourceId(4),
                            amount: quantity(1_000)?,
                            ticks: 8,
                        }),
                        records_chance: 20,
                        hurt_chance: 30,
                        kill_chance: 5,
                        hurt: Some(crate::Hurt {
                            severity: 20,
                            heal_ticks: 4,
                        }),
                    }),
                }),
                tunnel: Some(crate::Tunnel {
                    dig_ticks: 4,
                    find_chance: 25,
                    with: 2,
                }),
                // Every class works and is heard for parole; a record of
                // that custody still denies it.
                security: Some(crate::Security {
                    high_counts: 2,
                    work_up_to: crate::SecurityClass::High,
                    parole_up_to: crate::SecurityClass::High,
                }),
                parole: Some(crate::Parole { after_ppm: 500_000 }),
                // A guard who is secretly of their organization looks away
                // at searches and makes getting out 10 likelier.
                insiders: Some(crate::Insiders {
                    blind: true,
                    chance_bonus: 10,
                }),
                // Two blocks of four and two places of solitary; a day of
                // 12 ticks: yard for 4, work for 4, locked in for 4.
                places: Some(crate::Places {
                    blocks: 2,
                    block_places: 4,
                    solitary_places: 2,
                    routine: Some(crate::Routine {
                        day_ticks: 8,
                        yard: Some((4, 8)),
                        work: None,
                    }),
                }),
                gangs: Some(crate::Gangs {
                    chance_per_member: 10,
                    max_bonus: 20,
                    fight_every: Some(4),
                    fight: Some(crate::Hurt {
                        severity: 20,
                        heal_ticks: 4,
                    }),
                    added_ticks: 2,
                    // Whoever was attacked since they were taken, or is
                    // not cautious, joins the organization with most
                    // members held with them, four at least; two who belong nowhere,
                    // held together, found one.
                    joins: Some(crate::GangJoin {
                        who: LeaderGate {
                            leader_trait: LeaderTrait::RiskAversion,
                            at_least: None,
                            at_most: Some(20),
                        },
                        attacked: true,
                        at_least: 4,
                        loyalty: None,
                    }),
                    forms: Some(crate::GangForm {
                        who: LeaderGate {
                            leader_trait: LeaderTrait::RiskAversion,
                            at_least: None,
                            at_most: Some(100),
                        },
                        at_least: 2,
                        rival: 60,
                    }),
                    // A member of one organization whose opportunism is at
                    // least -20 joins another held with them besides, in secret if
                    // not cautious, or else openly one time in two (20
                    // less trust), 40 loyal to it. A member of a hostile
                    // organization approaches whoever is at most 70
                    // loyal to their own or was attacked by one of
                    // theirs: those not below 0 in opportunism take it up, the others
                    // report it and are trusted 10 more, their
                    // organization holds 20 more against the rival's,
                    // one of theirs beats the recruiter (severity 20)
                    // and the jail isolates them for 8 ticks.
                    second: Some(crate::Second {
                        who: gate(LeaderTrait::Opportunism, Some(-20), None),
                        at_least: 1,
                        secret: Some(gate(LeaderTrait::RiskAversion, None, Some(20))),
                        open_chance: 50,
                        open_cost: 20,
                        loyalty: 40,
                        recruit: Some(crate::Recruit {
                            below: 70,
                            accepts: gate(LeaderTrait::Opportunism, Some(0), None),
                            reported: Some(crate::Reported {
                                trusted: 10,
                                hostility: 20,
                                beaten: Some(crate::Hurt {
                                    severity: 20,
                                    heal_ticks: 4,
                                }),
                                solitary: Some(8),
                            }),
                        }),
                    }),
                }),
                store,
            }),
        }),
        hostage_work: if shark {
            Some(HostageWork {
                after_ticks: 8,
                employer: market,
                terms: HostageTerms::Harsh {
                    term_ticks: 24,
                    protected: quantity(500)?,
                },
                by: HostageWorkBy::Offer,
                relations: vec![
                    RelationTerms {
                        who: Relation::Robber,
                        terms: HostageTerms::Bondage {
                            protected: quantity(500)?,
                        },
                    },
                    RelationTerms {
                        who: Relation::Enemy,
                        terms: HostageTerms::Bondage {
                            protected: quantity(500)?,
                        },
                    },
                    RelationTerms {
                        who: Relation::OwnFaction,
                        terms: HostageTerms::Voluntary {
                            term_ticks: 24,
                            share_ppm: 500_000,
                        },
                    },
                ],
                unless_debtor_can_pay: false,
            })
        } else {
            None
        },
        indenture: servitude.then_some(Indenture {
            employer: market,
            term_ticks: 24,
            share_ppm: 500_000,
            places: 2,
            keeps: Quantity::ZERO,
        }),
        steps: if servitude {
            vec![
                step(4, take),
                step(
                    12,
                    RecoveryKind::Servitude {
                        employer: market,
                        term_ticks: 24,
                        protected: quantity(500)?,
                    },
                ),
                // Only for those the court has no regard for, who are not
                // sentenced to work.
                step(16, RecoveryKind::LifeCustody),
            ]
        } else if shark {
            vec![
                step(4, take),
                step(
                    8,
                    RecoveryKind::Injure {
                        severity: 40,
                        heal_ticks: 6,
                    },
                ),
                step(12, RecoveryKind::Bond { employer: market }),
                step(16, RecoveryKind::Hostage),
            ]
        } else {
            vec![
                step(4, take),
                step(12, RecoveryKind::Prosecute { term_ticks: 6 }),
            ]
        },
    }];
    regime.offences = Some(OffenceRule {
        assaults: false,
        court: FDE15_COURT,
        executor: FDE15_COURT,
        jurisdiction: FDE15_JURISDICTION.into(),
        term_ticks: 6,
        restitution: Some(Restitution {
            protected: quantity(500)?,
        }),
        conduct: None,
    });
    // Where servitude is lawful the court has no regard for the outlaw on
    // its record, for whoever robbed it, for whoever left it and for
    // whoever escaped from it as often as its table lets anybody.
    if servitude {
        regime.disregard = vec![crate::Disregard {
            faction: FDE15_COURT,
            of: vec![
                Relation::FormerMember,
                Relation::Robber,
                Relation::Person {
                    person: FDE15_OUTLAW,
                },
                Relation::Escaper,
            ],
        }];
    }
    if servitude {
        // People of several organizations: what shows of an insider costs
        // them 30 of what fellow members think; from 80 down a fellow
        // looks closer and finds out three times in five, tells after 4
        // ticks unless the bold silence them (30 in a hundred); a member
        // of a hostile organization is expelled and held 12 ticks; and
        // 30 more loyalty to another organization changes sides.
        let away = crate::Away {
            after_ticks: 24,
            by: 5,
            same_place: true,
            paid: true,
            visit: false,
            delivery: false,
        };
        regime.allegiance = Some(crate::Allegiance {
            forbidden: vec![],
            suspicion: 30,
            scrutiny_at: 80,
            find_chance: 60,
            report_ticks: 4,
            silence: Some(crate::Silence {
                who: LeaderGate {
                    leader_trait: LeaderTrait::RiskAversion,
                    at_least: None,
                    at_most: Some(-20),
                },
                chance: 30,
            }),
            expels: true,
            tried: Some(12),
            defect_margin: Some(30),
            distrust: 0,
            // No organization has terms of its own: its kind says what
            // it may do and its leader decides. A gang founded inside
            // silences one of its own found out elsewhere where its
            // leader is bold (one time in two) and otherwise avenges
            // them (severity 30); whoever betrayed it is beaten three
            // times in four (severity 30), one of their household too,
            // and marked for death where its leader is not altruistic
            // (one time in four a period). Any other organization drops
            // a burned agent where its leader is cautious and otherwise
            // takes them in, and asks 3 credits within 16 ticks of
            // whoever betrayed it, a debt at 10% each 8 ticks late.
            terms: vec![],
            punish: None,
            kinds: Some(crate::Kinds {
                crime: vec![],
                of_crime: crate::Allowed {
                    answers: vec![
                        crate::Answer {
                            who: gate(LeaderTrait::RiskAversion, None, Some(-20)),
                            does: crate::Operative::Silence { chance: 50 },
                        },
                        crate::Answer {
                            who: gate(LeaderTrait::RiskAversion, None, Some(100)),
                            does: crate::Operative::Retaliate {
                                hurt: crate::Hurt {
                                    severity: 30,
                                    heal_ticks: 6,
                                },
                            },
                        },
                    ],
                    punish: Some(crate::Punish {
                        beating: Some(crate::Beating {
                            chance: 75,
                            hurt: crate::Hurt {
                                severity: 30,
                                heal_ticks: 6,
                            },
                        }),
                        marked: Some(crate::Marked {
                            who: gate(LeaderTrait::Altruism, None, Some(0)),
                            chance: 25,
                        }),
                        price: None,
                        kin: true,
                    }),
                    punishes: None,
                    numbers: None,
                },
                of_others: crate::Allowed {
                    answers: vec![crate::Answer {
                        who: gate(LeaderTrait::RiskAversion, Some(20), None),
                        does: crate::Operative::Drop,
                    }],
                    punish: Some(crate::Punish {
                        beating: None,
                        marked: None,
                        price: Some(crate::Price {
                            resource: ResourceId(1),
                            amount: quantity(3_000)?,
                            within_ticks: 16,
                            interest: Some(InterestRule {
                                rate_ppm: 100_000,
                                period_ticks: 8,
                            }),
                            index: None,
                        }),
                        kin: false,
                    }),
                    punishes: None,
                    numbers: None,
                },
            }),
            // Somebody secretly of the other side holds back from
            // fighting its people unless they are opportunistic: then
            // they fight, and each fight costs them 10 of what they feel
            // for it.
            divided: Some(crate::Divided {
                keeps_cover: Some(gate(LeaderTrait::Opportunism, Some(40), None)),
                cover_cost: 10,
            }),
            // A leader who is not cautious sends their most loyal free
            // member, 60 loyal at least, into a hostile organization,
            // which takes them to be 70 loyal.
            plant: Some(crate::Plant {
                who: gate(LeaderTrait::RiskAversion, None, Some(20)),
                loyal_at_least: 60,
                cover: 70,
                once: false,
            }),
            // Avenging or silencing an agent costs 20 between the two
            // organizations, and what was raised cools by 10 each 8
            // ticks of quiet.
            feud: Some(crate::Feud {
                retaliation: 20,
                cools: Some(crate::Cooling { every: 8, by: 10 }),
            }),
            // What happens to a member moves what they feel for their
            // own: 5 less each period a wage is owed them past due or
            // they are suspended, 10 less when one beside them is
            // expelled, 10 more for an office, 5 less for whoever was
            // passed over; and 5 less each period after 24 ticks with no
            // word from it, word being to live where one of its office
            // holders lives or to be paid by it.
            moves: Some(crate::Moves {
                unpaid: 5,
                punished: 5,
                purged: 10,
                promoted: 10,
                passed_over: 5,
                away: Some(away),
            }),
            // Two or more without office who live at one place and each
            // have a cause (20 loyal or less, no word, a wage past due,
            // taken to be 20 loyal or less, expelled within 40 ticks, or
            // trusting 70 or more somebody opportunistic) break away and
            // found an organization 40 hostile to the one left; where
            // none can be founded they go over to one at least 30
            // hostile to it. After 40 ticks an altruistic office holder
            // or leader brings them back, unless a wage is still owed or
            // they were expelled.
            breakaway: Some(crate::Breakaway {
                at_least: 2,
                low: Some(20),
                away: Some(away),
                grievance: true,
                suspected: Some(20),
                purged: Some(40),
                figure: Some(crate::Figure {
                    who: gate(LeaderTrait::Opportunism, Some(20), None),
                    trust: 70,
                }),
                rival: 40,
                founds: true,
                defects: Some(30),
                inner: None,
                remerge: Some(crate::Remerge {
                    who: gate(LeaderTrait::Altruism, Some(20), None),
                    after_ticks: 40,
                    purged_bars: true,
                }),
            }),
            // Somebody secretly of another organization and more loyal
            // to it, if not cautious, wins over a fellow member 40 loyal
            // or less, who joins 60 loyal where opportunistic and
            // otherwise knows; one of them is put into a seat nobody
            // holds; two or more led by somebody bold try a coup and win
            // with half the free members, the losers tried for 12 ticks
            // and the deposed for 8 where the court is the winners'; an
            // organization controlled from inside for 24 ticks is merged
            // into its controller, the rest 40 loyal to it.
            takeover: Some(crate::Takeover {
                recruit: Some(crate::Enlist {
                    who: gate(LeaderTrait::RiskAversion, None, Some(20)),
                    below: 40,
                    accepts: gate(LeaderTrait::Opportunism, Some(0), None),
                    loyalty: 60,
                }),
                capture: Some(crate::Capture {
                    who: gate(LeaderTrait::RiskAversion, None, Some(100)),
                }),
                coup: Some(crate::Coup {
                    who: gate(LeaderTrait::RiskAversion, None, Some(0)),
                    at_least: 2,
                    support: 50,
                    tried: Some(12),
                    tries_deposed: Some(8),
                    amnesty: false,
                }),
                merger: Some(crate::Merger {
                    after_ticks: 24,
                    rest_loyalty: 40,
                }),
            }),
            // A controlled organization leaks a twentieth of its credits
            // a period to its controller; its court halves the term of
            // the controller's own for an unpaid debt or a broken
            // parole, holds the evidence back 8 ticks and destroys the
            // record of having served another organization; and its
            // hostility moves 5 a period toward the controller's.
            seats: None,
            credit: None,
            extract: None,
            gain: None,
            ear: None,
            clique: None,
            inquiry: None,
            recovers: None,
            own: vec![],
            protected: vec![],
            controlled: Some(crate::Controlled {
                leak: Some(crate::Leak {
                    resource: ResourceId(1),
                    share_ppm: 50_000,
                }),
                justice: Some(crate::BentJustice {
                    minor: vec!["parole_broken".into(), "unpaid_debt".into()],
                    relief_ppm: 500_000,
                    holds: Some(8),
                    destroys: vec!["served_another_organization".into()],
                }),
                relations: Some(crate::Follows { step: 5 }),
                favours: None,
                police: None,
            }),
        });
    }
    Ok(regime)
}

/// The planner variant's single essentials lane: the generator store's
/// finite food to the market, one credit per food, funded from the store
/// above half its opening credits. Burn is a declared estimate of market
/// sales (0.4 food per person per period, measured at about 11 food per
/// period for 30 people); the offer ceiling is four periods of it.
fn daily_life_planner(
    population: u64,
    market: AccountId,
    store: AccountId,
    escrow: AccountId,
    store_opening: i64,
) -> Result<PlannerConfig, RuntimeError> {
    let quantity = |n: i64| Quantity::from_scaled(n).ok_or(RuntimeError::InvalidScenario);
    let burn = i64::try_from(population)
        .ok()
        .and_then(|n| n.checked_mul(DAILY_LIFE_PLANNER_BURN_PER_PERSON))
        .ok_or(RuntimeError::InvalidScenario)?;
    let ceiling = burn.checked_mul(4).ok_or(RuntimeError::InvalidScenario)?;
    let lane_id = "food-generator-market";
    let evidence = RouteEvidence {
        route: RouteSummary {
            locations: vec![
                StockLocation(FDE15_GENERATOR_SITE.0),
                StockLocation(FDE15_MARKET_SITE.0),
            ],
            duration: 1,
            capacity: quantity(
                ceiling
                    .checked_mul(4)
                    .ok_or(RuntimeError::InvalidScenario)?,
            )?,
            risk: 0,
            maximum_accepted_risk: 0,
        },
        claims: vec![],
        availability: RouteAvailability::Open,
        expires_at: Tick::new(FDE15_ROUTE_EXPIRY),
    };
    Ok(PlannerConfig {
        lanes: vec![SupplyLane {
            id: lane_id.into(),
            customer: market,
            provider: store,
            escrow,
            resource: ResourceId(2),
            payment_resource: ResourceId(1),
            quantity_per_period: quantity(ceiling)?,
            // One credit per food: the ceiling's price is its quantity.
            price_per_period: quantity(ceiling)?,
            burn_per_period: quantity(burn)?,
            tier: LaneTier::Essentials,
            price_per_unit: Some(quantity(Quantity::SCALE)?),
            funding: Some(LaneFunding {
                account: store,
                reserve: quantity(store_opening / 2)?,
            }),
            remittance: None,
            late: None,
            landing: None,
        }],
        opening_lanes: vec![OpeningLane {
            lane_id: lane_id.into(),
            input_id: format!("scenario.daily_life.lane:{lane_id}"),
            evidence,
        }],
        ..PlannerConfig::default()
    })
}

/// Payroll reserve of a regional site store: 16 periods at a declared 0.5
/// credit per resident and period. A site market's burn is 0.4 food per
/// resident and period, so the reserve is 20 times its scaled burn.
const DAILY_LIFE_PAYROLL_RESERVE_PER_BURN: i64 = 20;

/// The regional kind's supply: a second lane from the court store beside the
/// planner variant's generator lane, and for each lane a funder reserve that
/// follows its site's payroll instead of half the store's opening credits.
fn daily_life_regional_supply(
    planner: &mut PlannerConfig,
    prices: &PriceConfig,
    court_store: AccountId,
    court_escrow: AccountId,
) -> Result<(), RuntimeError> {
    let generator = planner
        .lanes
        .first()
        .cloned()
        .ok_or(RuntimeError::InvalidScenario)?;
    let mut evidence = planner
        .opening_lanes
        .first()
        .map(|opening| opening.evidence.clone())
        .ok_or(RuntimeError::InvalidScenario)?;
    evidence.route.locations = vec![
        StockLocation(FDE15_COURT_SITE.0),
        StockLocation(FDE15_MARKET_SITE.0),
    ];
    let lane_id = "food-court-market";
    planner.lanes.insert(
        0,
        SupplyLane {
            id: lane_id.into(),
            provider: court_store,
            escrow: court_escrow,
            funding: Some(LaneFunding {
                account: court_store,
                reserve: Quantity::ZERO,
            }),
            ..generator
        },
    );
    planner.opening_lanes.insert(
        0,
        OpeningLane {
            lane_id: lane_id.into(),
            input_id: format!("scenario.daily_life.lane:{lane_id}"),
            evidence,
        },
    );
    let payroll = |account: AccountId| {
        prices
            .markets
            .iter()
            .find(|market| market.stock == account)
            .and_then(|market| {
                market
                    .burn_per_period
                    .scaled()
                    .checked_mul(DAILY_LIFE_PAYROLL_RESERVE_PER_BURN)
            })
            .and_then(Quantity::from_scaled)
            .ok_or(RuntimeError::InvalidScenario)
    };
    // Credits ride the corridor back: each store is replenished from the
    // market's own account, which keeps its site's payroll reserve, over the
    // declared market-to-site corridor.
    let mut returns = Vec::new();
    for lane in &mut planner.lanes {
        let funding = lane.funding.as_mut().ok_or(RuntimeError::InvalidScenario)?;
        funding.reserve = payroll(funding.account)?;
        let site = if funding.account == court_store {
            ("court", FDE15_COURT_SITE)
        } else {
            ("generator", FDE15_GENERATOR_SITE)
        };
        let lane_id = format!("credits-market-{}", site.0);
        lane.remittance = Some(LaneRemittance {
            source: lane.customer,
            keep: payroll(lane.customer)?,
            lane_id: lane_id.clone(),
        });
        let mut evidence = planner
            .opening_lanes
            .first()
            .map(|opening| opening.evidence.clone())
            .ok_or(RuntimeError::InvalidScenario)?;
        evidence.route.locations =
            vec![StockLocation(FDE15_MARKET_SITE.0), StockLocation(site.1.0)];
        returns.push(OpeningLane {
            input_id: format!("scenario.daily_life.lane:{lane_id}"),
            lane_id,
            evidence,
        });
    }
    // Opening lanes are declared in ascending id order.
    returns.append(&mut planner.opening_lanes);
    planner.opening_lanes = returns;
    Ok(())
}

/// Fixture-declared logical corridors of the connected FDE-15 form. Each is an
/// ordered canonical `RouteObservation` at tick zero, exactly like a host
/// observation: core only sees places, a duration, open status and provenance,
/// never tiles or a rendered map. A host may refresh or block a corridor later.
fn fde15_routes() -> Vec<RouteObservation> {
    let corridors = [
        ("generator-market", FDE15_GENERATOR_SITE, FDE15_MARKET_SITE),
        ("market-generator", FDE15_MARKET_SITE, FDE15_GENERATOR_SITE),
        ("market-court", FDE15_MARKET_SITE, FDE15_COURT_SITE),
        ("court-market", FDE15_COURT_SITE, FDE15_MARKET_SITE),
    ];
    corridors
        .into_iter()
        .map(|(name, from, to)| RouteObservation {
            input_id: format!("fde15:route:{name}"),
            route_id: format!("fde15:corridor:{name}"),
            from,
            to,
            path: vec![from, to],
            duration: 1,
            costs: vec![],
            fees: vec![],
            status: RouteAvailability::Open,
            schema_version: 1,
            observed_at: Tick::ZERO,
            expires_at: Tick::new(FDE15_ROUTE_EXPIRY),
            source: "scenario.fde15.routes.v1".into(),
            proof: format!("scenario.fde15.routes.v1:{name}"),
        })
        .collect()
}
