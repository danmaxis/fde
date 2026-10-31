//! Validated, synchronous composition boundary for the G08 domain stores.
//!
//! The World is the sole owner of the canonical clock and of the subsystem
//! stores. Subsystem fields remain public in their own modules, but are not
//! exposed mutably through this composition boundary.

use std::collections::BTreeMap;

use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};
use serde::{Deserialize, Deserializer, Serialize};

use crate::{
    assets::AssetRegistry,
    economy::{AccountOwner, Economy},
    institutions::Institutions,
    justice::Justice,
    people::{ActionTemplateConfig, DecisionConfig, Individual},
};

mod actions;
mod assets;
mod capacity;
mod cases;
mod conflicts;
mod contracts;
mod departure;
mod finance;
mod groups;
mod legal;
mod lifecycle;
mod logistics;
mod movement;
mod native;
mod offers;
mod operations;
mod production;
mod rules;
mod runtime;
mod services;
mod social;
mod split;
use actions::PendingAction;
pub use actions::{
    ActionBinding, ActionOutcome, ActionTransition, ActorBinding, BoundActionResult,
    ProgressedAction, Provision, SettlementReceipt,
};
use capacity::CapacityStore;
pub use capacity::{CapacityPoolInput, CapacityReceipt};
pub use cases::{
    CaseCostReceipt, DepartureCaseLink, DeparturePendingFinding, OrderExecutionInput,
    WorldConfirmation,
};
pub use conflicts::{ConflictCommitment, ConflictReceipt, ResolveStrategicConflict};
use contracts::ContractStore;
pub use contracts::{ContractCommand, ContractInput, ContractReceipt};
pub use departure::{DepartureInput, DepartureOfficeOutcome, DepartureReceipt, DepartureService};
use finance::FinanceStore;
pub use finance::{
    BudgetAuthorization, BudgetCancelRequest, BudgetCancellation, BudgetCancellationId,
    BudgetCancellationPolicy, BudgetCommitRequest, BudgetCommitment, BudgetCommitmentId,
    BudgetLine, BudgetLineId, BudgetLineView, BudgetSettlementReceipt, BudgetSettlementRequest,
    FundingConsent, FundingKind, FundingObligation, FundingObligationId, FundingOutcome,
    FundingRegistration, FundingSettlementReceipt, FundingSettlementRequest,
};
pub use groups::{InternalGroupFormationRequest, InternalGroupReceipt};
use legal::StatusStore;
pub use legal::{LifeChange, StatusObservation};
pub use lifecycle::{LifecycleJournalEntry, LifecycleOperation, LifecyclePolicy, LifecycleRequest};
use logistics::LogisticsStore;
pub use logistics::{LogisticsCommand, LogisticsInput, LogisticsReceipt, RouteEvidence};
use movement::MovementStore;
pub use movement::{
    CurrentPosition, JourneyStatus, MovementAuthority, PositionEvent, PositionEventKind,
    RelocationObservation, RouteAvailability, RouteObservation, TravelCost, TravelFee,
    TravelJourney, TravelOutcome, TravelReceipt,
};
pub use native::{NativeConfirmationInput, NativeConfirmationReceipt};
pub use offers::{OfferCommand, OfferInput, OfferReceipt};
pub use operations::{
    AssetRole, Bottleneck, CapabilityObservation, CapabilityState, CapabilityStatus,
    OperationAssessment, OperationAssessmentRequest, OperationInterruption,
    OperationInterruptionRecord, OperationReceipt, OperationRequest, OperationTemplate,
    OperationalConfig,
};
pub use production::{
    ProductionAvailability, ProductionBottleneck, ProductionCommand, ProductionEvidence,
    ProductionInput, ProductionOutcome, ProductionReceipt,
};
pub use rules::RulesSnapshot;
pub use services::{
    ServiceAssessment, ServiceAvailability, ServiceBinding, ServiceCapacity, ServiceDefinition,
    ServiceId, ServiceStaffing, ServiceUnavailableReason,
};
pub use social::{SocialCommand, SocialInput, SocialReceipt, SocialState};
pub use split::{
    DowngradeGroup, FormationEvidence, OrganizationSplitRequest, SplitDenial, SplitHoldings,
    SplitOutcome, SplitReceipt,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WorldError {
    InvalidPeople,
    InvalidEconomy,
    InvalidInstitutions,
    InvalidJustice,
    InvalidConfiguration,
    MissingPerson(PersonId),
    MissingOrganization(OrganizationId),
    RetrogradeTick,
    InvalidReference,
    InvalidBinding,
    InfeasibleAction,
    Busy,
    MissingPendingAction,
    InvalidReceipt,
    InvalidReservation,
    ConfigurationLocked,
    InvalidObservation,
    InvalidCase,
    InvalidLegalOrder,
    ConflictingInput,
    Institution(String),
    Overflow,
    Economy(crate::economy::EconomyError),
    People(crate::people::PeopleError),
    InvalidMovement,
    InvalidRoute,
    InvalidRelocation,
    MissingJourney,
}

impl std::fmt::Display for WorldError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for WorldError {}

/// Serializable composed state. The contained stores are deliberately private;
/// callers inspect immutable references and mutate through validated methods.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct World {
    schema_version: u32,
    tick: Tick,
    people: BTreeMap<PersonId, Individual>,
    economy: Economy,
    institutions: Institutions,
    justice: Justice,
    assets: AssetRegistry,
    asset_bootstrap: AssetRegistry,
    actions: ActionTemplateConfig,
    decisions: DecisionConfig,
    rules_revision: u64,
    actors: BTreeMap<PersonId, ActorBinding>,
    bindings: Vec<ActionBinding>,
    pending: BTreeMap<PersonId, PendingAction>,
    receipts: Vec<SettlementReceipt>,
    /// Derived admission index; reconstructed from receipts, never serialized.
    #[serde(skip)]
    last_action_settlement: BTreeMap<PersonId, Tick>,
    #[serde(skip)]
    service_history_validated: bool,
    next_transaction: u64,
    status: StatusStore,
    cases: cases::PrivateWorldCaseState,
    movement: MovementStore,
    lifecycle_policy: LifecyclePolicy,
    lifecycle_journal: Vec<LifecycleJournalEntry>,
    rules_history: Vec<RulesSnapshot>,
    split_receipts: Vec<SplitReceipt>,
    native_confirmations: Vec<NativeConfirmationReceipt>,
    operations: OperationalConfig,
    operation_receipts: Vec<OperationReceipt>,
    capability_observations: Vec<CapabilityObservation>,
    conflict_receipts: Vec<ConflictReceipt>,
    logistics: LogisticsStore,
    contract_journal: ContractStore,
    finance: FinanceStore,
    capacity_journal: CapacityStore,
    production_journal: production::ProductionStore,
    offer_journal: offers::OfferStore,
    departure_journal: departure::DepartureStore,
    social_journal: social::SocialStore,
    #[serde(default, skip_serializing_if = "services::ServiceStore::is_empty")]
    service_store: services::ServiceStore,
}

#[derive(Deserialize)]
struct WorldWire {
    schema_version: u32,
    tick: Tick,
    people: BTreeMap<PersonId, Individual>,
    economy: Economy,
    institutions: Institutions,
    justice: Justice,
    assets: Option<AssetRegistry>,
    asset_bootstrap: Option<AssetRegistry>,
    actions: ActionTemplateConfig,
    decisions: DecisionConfig,
    rules_revision: u64,
    actors: BTreeMap<PersonId, ActorBinding>,
    bindings: Vec<ActionBinding>,
    pending: BTreeMap<PersonId, PendingAction>,
    receipts: Vec<SettlementReceipt>,
    next_transaction: u64,
    status: StatusStore,
    cases: cases::PrivateWorldCaseState,
    movement: MovementStore,
    lifecycle_policy: LifecyclePolicy,
    lifecycle_journal: Vec<LifecycleWitnessWire>,
    #[serde(deserialize_with = "rules::deserialize_rules_history")]
    rules_history: Vec<GroupWitnessWire<RulesSnapshot>>,
    #[serde(default)]
    split_receipts: Vec<SplitReceipt>,
    #[serde(default)]
    native_confirmations: Vec<NativeConfirmationReceipt>,
    #[serde(default)]
    operations: OperationalConfig,
    #[serde(default)]
    operation_receipts: Vec<OperationReceipt>,
    #[serde(default)]
    capability_observations: Vec<CapabilityObservation>,
    #[serde(default)]
    conflict_receipts: Vec<ConflictReceipt>,
    #[serde(default, deserialize_with = "explicit_logistics")]
    logistics: Option<LogisticsStore>,
    #[serde(default, deserialize_with = "explicit_contract_journal")]
    contract_journal: Option<ContractStore>,
    #[serde(default, deserialize_with = "explicit_finance")]
    finance: Option<FinanceStore>,
    #[serde(default, deserialize_with = "explicit_capacity_journal")]
    capacity_journal: Option<CapacityStore>,
    #[serde(default, deserialize_with = "explicit_production_journal")]
    production_journal: Option<production::ProductionStore>,
    #[serde(default, deserialize_with = "explicit_offer_journal")]
    offer_journal: Option<offers::OfferStore>,
    #[serde(default, deserialize_with = "explicit_departure_journal")]
    departure_journal: Option<departure::DepartureStore>,
    #[serde(default, deserialize_with = "explicit_social_journal")]
    social_journal: Option<social::SocialStore>,
    #[serde(default, deserialize_with = "explicit_service_store")]
    service_store: Option<services::ServiceStore>,
}

fn explicit_service_store<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<services::ServiceStore>, D::Error> {
    services::ServiceStore::deserialize(deserializer).map(Some)
}

fn explicit_social_journal<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<social::SocialStore>, D::Error> {
    social::SocialStore::deserialize(deserializer).map(Some)
}

fn explicit_departure_journal<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<departure::DepartureStore>, D::Error> {
    departure::DepartureStore::deserialize(deserializer).map(Some)
}

fn explicit_offer_journal<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<offers::OfferStore>, D::Error> {
    offers::OfferStore::deserialize(deserializer).map(Some)
}

fn explicit_production_journal<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<production::ProductionStore>, D::Error> {
    production::ProductionStore::deserialize(deserializer).map(Some)
}

fn explicit_capacity_journal<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<CapacityStore>, D::Error> {
    CapacityStore::deserialize(deserializer).map(Some)
}

fn explicit_finance<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<FinanceStore>, D::Error> {
    FinanceStore::deserialize(deserializer).map(Some)
}

fn explicit_contract_journal<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<ContractStore>, D::Error> {
    ContractStore::deserialize(deserializer).map(Some)
}

fn explicit_logistics<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<LogisticsStore>, D::Error> {
    LogisticsStore::deserialize(deserializer).map(Some)
}

/// Preserve field presence only at ingress so legacy defaults cannot erase
/// witnesses required by newer World-authored group receipts.
#[derive(Deserialize)]
struct GroupWitnessWire<T> {
    #[serde(default, deserialize_with = "explicit_group_ids")]
    existing_internal_group_ids: Option<std::collections::BTreeSet<u64>>,
    #[serde(flatten)]
    state: T,
}

/// Capacity defaults are legacy only when both fields were absent, never when
/// an explicit null erased a recorded witness. Keep this typed: decoding an
/// entire World through `Value` loses numeric map-key handling in other stores.
#[derive(Deserialize)]
struct LifecycleWitnessWire {
    #[serde(default, deserialize_with = "explicit_capacity")]
    moved_capacity: Option<u64>,
    #[serde(default, deserialize_with = "explicit_capacity")]
    successor_capacity_before: Option<u64>,
    #[serde(flatten)]
    group: GroupWitnessWire<LifecycleJournalEntry>,
}

fn explicit_capacity<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<u64>, D::Error> {
    u64::deserialize(deserializer).map(Some)
}

fn explicit_group_ids<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<std::collections::BTreeSet<u64>>, D::Error> {
    std::collections::BTreeSet::deserialize(deserializer).map(Some)
}

impl<'de> Deserialize<'de> for World {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut wire = WorldWire::deserialize(deserializer)?;
        groups::normalize_legacy_markers(&mut wire.institutions.history, &wire.split_receipts);
        for group in wire.institutions.internal_groups.values_mut() {
            groups::normalize_legacy_markers(&mut group.history, &wire.split_receipts);
        }
        let has_group_receipts = wire
            .institutions
            .history
            .iter()
            .chain(
                wire.institutions
                    .internal_groups
                    .values()
                    .flat_map(|group| &group.history),
            )
            .any(|entry| entry.starts_with("world_internal_group_created:"));
        if has_group_receipts
            && (wire
                .lifecycle_journal
                .iter()
                .any(|entry| entry.group.existing_internal_group_ids.is_none())
                || wire
                    .rules_history
                    .iter()
                    .any(|entry| entry.existing_internal_group_ids.is_none()))
        {
            return Err(serde::de::Error::custom(
                "World group receipts require explicit phase witnesses",
            ));
        }
        let bootstrap_groups: std::collections::BTreeSet<_> =
            wire.institutions.internal_groups.keys().copied().collect();
        wire.status
            .prepare_group_witnesses(&bootstrap_groups, has_group_receipts)
            .map_err(serde::de::Error::custom)?;
        let lifecycle_journal = wire
            .lifecycle_journal
            .into_iter()
            .map(|mut entry| {
                if entry.moved_capacity.is_some() && entry.successor_capacity_before.is_none() {
                    return Err(serde::de::Error::custom(
                        "explicit moved capacity requires a successor capacity witness",
                    ));
                }
                entry.group.state.moved_capacity = entry.moved_capacity.unwrap_or(0);
                entry.group.state.successor_capacity_before = entry.successor_capacity_before;
                entry.group.state.existing_internal_group_ids = entry
                    .group
                    .existing_internal_group_ids
                    .unwrap_or_else(|| bootstrap_groups.clone());
                Ok(entry.group.state)
            })
            .collect::<Result<Vec<_>, D::Error>>()?;
        let rules_history = wire
            .rules_history
            .into_iter()
            .map(|mut entry| {
                entry.state.existing_internal_group_ids = entry
                    .existing_internal_group_ids
                    .unwrap_or_else(|| bootstrap_groups.clone());
                entry.state
            })
            .collect();
        let schema_version = wire.schema_version;
        let has_assets = wire.assets.is_some();
        let has_asset_bootstrap = wire.asset_bootstrap.is_some();
        let assets = wire.assets.unwrap_or_default();
        let asset_bootstrap = wire.asset_bootstrap.unwrap_or_default();
        if schema_version >= 4 && wire.logistics.is_none() {
            return Err(serde::de::Error::custom(
                "schema 4 requires logistics bootstrap and receipts",
            ));
        }
        let logistics = wire.logistics.unwrap_or_else(|| {
            LogisticsStore::bootstrap(&wire.economy, wire.tick, wire.rules_revision)
        });
        if schema_version >= 5 && wire.contract_journal.is_none() {
            return Err(serde::de::Error::custom(
                "schema 5 requires the contract journal",
            ));
        }
        let contract_journal = wire.contract_journal.unwrap_or_else(|| {
            ContractStore::bootstrap(&wire.economy, wire.tick, wire.rules_revision)
        });
        if schema_version >= 6 && wire.finance.is_none() {
            return Err(serde::de::Error::custom(
                "schema 6 requires the finance journal",
            ));
        }
        let mut finance = wire.finance.unwrap_or_default();
        finance
            .prepare_budgets(schema_version)
            .map_err(serde::de::Error::custom)?;
        if schema_version >= 8 && wire.capacity_journal.is_none() {
            return Err(serde::de::Error::custom(
                "schema 8 requires the capacity journal",
            ));
        }
        let capacity_journal = wire
            .capacity_journal
            .unwrap_or_else(|| CapacityStore::bootstrap(&wire.economy));
        if schema_version >= 9 && wire.production_journal.is_none() {
            return Err(serde::de::Error::custom(
                "schema 9 requires the production journal",
            ));
        }
        let production_journal = wire.production_journal.unwrap_or_else(|| {
            production::ProductionStore::bootstrap(&wire.economy, wire.tick, wire.rules_revision)
        });
        if schema_version >= 10 && wire.offer_journal.is_none() {
            return Err(serde::de::Error::custom(
                "schema 10 requires the offer journal",
            ));
        }
        let offer_journal = wire.offer_journal.unwrap_or_else(|| {
            offers::OfferStore::bootstrap(&wire.economy, wire.tick, wire.rules_revision)
        });
        if schema_version >= 11 && wire.departure_journal.is_none() {
            return Err(serde::de::Error::custom(
                "schema 11 requires the departure journal",
            ));
        }
        let departure_journal = wire.departure_journal.unwrap_or_else(|| {
            departure::DepartureStore::bootstrap(
                &wire.people,
                &mut wire.institutions,
                lifecycle_journal.len(),
                wire.split_receipts.len(),
                &wire.operation_receipts,
                wire.cases.association_keys(),
                wire.tick,
            )
        });
        if schema_version >= 12 && wire.social_journal.is_none() {
            return Err(serde::de::Error::custom(
                "schema 12 requires the social journal",
            ));
        }
        let social_journal = wire.social_journal.unwrap_or_else(|| {
            social::SocialStore::bootstrap(&wire.people, wire.tick, wire.split_receipts.len())
        });
        let mut world = Self {
            schema_version,
            tick: wire.tick,
            people: wire.people,
            economy: wire.economy,
            institutions: wire.institutions,
            justice: wire.justice,
            assets,
            asset_bootstrap,
            actions: wire.actions,
            decisions: wire.decisions,
            rules_revision: wire.rules_revision,
            actors: wire.actors,
            bindings: wire.bindings,
            pending: wire.pending,
            receipts: wire.receipts,
            last_action_settlement: BTreeMap::new(),
            service_history_validated: false,
            next_transaction: wire.next_transaction,
            status: wire.status,
            cases: wire.cases,
            movement: wire.movement,
            lifecycle_policy: wire.lifecycle_policy,
            lifecycle_journal,
            rules_history,
            split_receipts: wire.split_receipts,
            native_confirmations: wire.native_confirmations,
            operations: wire.operations,
            operation_receipts: wire.operation_receipts,
            capability_observations: wire.capability_observations,
            conflict_receipts: wire.conflict_receipts,
            logistics,
            contract_journal,
            finance,
            capacity_journal,
            production_journal,
            offer_journal,
            departure_journal,
            social_journal,
            service_store: wire.service_store.unwrap_or_default(),
        };
        if world.schema_version == 1 {
            world
                .migrate_legacy_legal_history()
                .map_err(serde::de::Error::custom)?;
        }
        if world.schema_version == 1 || world.schema_version == 2 {
            if !world.assets.is_empty_registry()
                || !world.asset_bootstrap.is_empty_registry()
                || world.institutions.organizations.values().any(|org| {
                    !org.assets.is_empty()
                        || !org.contracts.is_empty()
                        || org.history.iter().any(|event| {
                            event.starts_with("asset_transferred:")
                                || event.starts_with("contract_transferred:")
                        })
                })
            {
                return Err(serde::de::Error::custom(
                    "legacy World contains asset data that cannot be migrated unambiguously",
                ));
            }
            world.assets = AssetRegistry::new();
            world.asset_bootstrap = AssetRegistry::new();
        } else if schema_version >= 3 && (!has_assets || !has_asset_bootstrap) {
            return Err(serde::de::Error::custom(
                "schema 3 and later require asset registry and bootstrap witness",
            ));
        }
        if matches!(schema_version, 1..=11) {
            world.schema_version = Self::SCHEMA_VERSION;
        }
        for receipt in &world.receipts {
            world
                .last_action_settlement
                .entry(receipt.intent.actor)
                .and_modify(|tick| *tick = (*tick).max(receipt.settled_at))
                .or_insert(receipt.settled_at);
        }
        crate::cost::record_index_rebuild();
        world.validate().map_err(serde::de::Error::custom)?;
        world.service_history_validated = true;
        Ok(world)
    }
}

impl World {
    pub const SCHEMA_VERSION: u32 = 12;

    pub fn new(
        tick: Tick,
        people: BTreeMap<PersonId, Individual>,
        economy: Economy,
        institutions: Institutions,
        justice: Justice,
        actions: ActionTemplateConfig,
        decisions: DecisionConfig,
    ) -> Result<Self, WorldError> {
        Self::new_with_assets(
            tick,
            people,
            economy,
            institutions,
            justice,
            actions,
            decisions,
            AssetRegistry::new(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new_with_assets(
        tick: Tick,
        people: BTreeMap<PersonId, Individual>,
        economy: Economy,
        mut institutions: Institutions,
        justice: Justice,
        actions: ActionTemplateConfig,
        decisions: DecisionConfig,
        assets: AssetRegistry,
    ) -> Result<Self, WorldError> {
        let asset_bootstrap = assets.clone();
        let logistics = LogisticsStore::bootstrap(&economy, tick, 1);
        let contract_journal = ContractStore::bootstrap(&economy, tick, 1);
        let capacity_journal = CapacityStore::bootstrap(&economy);
        let production_journal = production::ProductionStore::bootstrap(&economy, tick, 1);
        let offer_journal = offers::OfferStore::bootstrap(&economy, tick, 1);
        let departure_journal = departure::DepartureStore::bootstrap(
            &people,
            &mut institutions,
            0,
            0,
            &[],
            vec![],
            tick,
        );
        let social_journal = social::SocialStore::bootstrap(&people, tick, 0);
        let mut world = Self {
            schema_version: Self::SCHEMA_VERSION,
            tick,
            people,
            economy,
            institutions,
            justice,
            assets,
            asset_bootstrap,
            actions,
            decisions,
            rules_revision: 1,
            actors: BTreeMap::new(),
            bindings: Vec::new(),
            pending: BTreeMap::new(),
            receipts: Vec::new(),
            last_action_settlement: BTreeMap::new(),
            service_history_validated: true,
            next_transaction: 1,
            status: StatusStore::default(),
            cases: cases::PrivateWorldCaseState::default(),
            movement: MovementStore::default(),
            lifecycle_policy: LifecyclePolicy::default(),
            lifecycle_journal: Vec::new(),
            rules_history: Vec::new(),
            split_receipts: Vec::new(),
            native_confirmations: Vec::new(),
            operations: OperationalConfig::default(),
            operation_receipts: Vec::new(),
            capability_observations: Vec::new(),
            conflict_receipts: Vec::new(),
            logistics,
            contract_journal,
            finance: FinanceStore::default(),
            capacity_journal,
            production_journal,
            offer_journal,
            departure_journal,
            social_journal,
            service_store: services::ServiceStore::default(),
        };
        world.refresh_resources()?;
        world.initialize_case_authority_history()?;
        world.capture_rules_snapshot()?;
        world.validate()?;
        Ok(world)
    }

    pub fn validate(&self) -> Result<(), WorldError> {
        crate::cost::record_validation();
        if self.schema_version != Self::SCHEMA_VERSION || self.rules_revision == 0 {
            return Err(WorldError::InvalidConfiguration);
        }
        // The newer offer store cannot predate a newly imported contract
        // bootstrap: intervening rows have no unambiguous cross-store owner.
        // Reject that mixed-era state rather than erase history or widen trust.
        if self.offer_journal.bootstrap.ledger_boundary
            < self.contract_journal.bootstrap.ledger_boundary
        {
            return Err(WorldError::InvalidConfiguration);
        }
        self.economy
            .validate()
            .map_err(|_| WorldError::InvalidEconomy)?;
        self.institutions
            .validate()
            .map_err(|_| WorldError::InvalidInstitutions)?;
        self.justice
            .validate()
            .map_err(|_| WorldError::InvalidJustice)?;
        self.validate_asset_registry()?;
        self.validate_services()?;
        self.actions
            .validate()
            .map_err(|_| WorldError::InvalidConfiguration)?;
        self.decisions
            .validate()
            .map_err(|_| WorldError::InvalidConfiguration)?;

        for (id, person) in &self.people {
            if *id != person.id {
                return Err(WorldError::InvalidPeople);
            }
            person.validate().map_err(|_| WorldError::InvalidPeople)?;
            if person.last_event_tick.is_some_and(|at| at > self.tick) {
                return Err(WorldError::InvalidPeople);
            }
            for belief in person.beliefs.values() {
                if belief.observed_at > self.tick {
                    return Err(WorldError::InvalidPeople);
                }
                if let Some(source) = belief.source
                    && !self.people.contains_key(&source)
                {
                    return Err(WorldError::MissingPerson(source));
                }
            }
            for source in person
                .reputation_by_audience
                .values()
                .map(|record| record.source)
                .chain(
                    person
                        .social_by_audience
                        .values()
                        .map(|record| record.source),
                )
                .chain(person.reputation_history.iter().map(|event| event.source))
            {
                if !self.people.contains_key(&source) {
                    return Err(WorldError::MissingPerson(source));
                }
            }
            if (person.activity.is_some() || person.suspended_activity.is_some())
                && !self.pending.contains_key(id)
            {
                return Err(WorldError::InvalidReservation);
            }
            for organization in [
                person.relations.membership,
                person.relations.employment,
                person.relations.protection,
            ]
            .into_iter()
            .flatten()
            .chain(person.relations.supplied_by.iter().copied())
            {
                if !self.institutions.organizations.contains_key(&organization) {
                    return Err(WorldError::MissingOrganization(organization));
                }
            }
            for audience in person
                .reputation_by_audience
                .keys()
                .chain(person.social_by_audience.keys())
                .chain(
                    person
                        .reputation_history
                        .iter()
                        .map(|event| &event.audience),
                )
            {
                if !self.institutions.organizations.contains_key(audience) {
                    return Err(WorldError::MissingOrganization(*audience));
                }
            }
            let memberships: Vec<_> = self
                .institutions
                .organizations
                .values()
                .filter(|organization| {
                    organization
                        .members
                        .iter()
                        .any(|member| member.person == *id && member.left.is_none())
                })
                .map(|organization| organization.id)
                .collect();
            if memberships.as_slice() != person.relations.membership.as_slice() {
                return Err(WorldError::InvalidReference);
            }
        }
        if self
            .economy
            .ledger
            .iter()
            .any(|entry| entry.tick > self.tick)
        {
            return Err(WorldError::InvalidEconomy);
        }
        for account in self.economy.accounts.values() {
            match account.owner {
                AccountOwner::Person(id) if !self.people.contains_key(&id) => {
                    return Err(WorldError::MissingPerson(id));
                }
                AccountOwner::Organization(id)
                    if !self.institutions.organizations.contains_key(&id) =>
                {
                    return Err(WorldError::MissingOrganization(id));
                }
                _ => {}
            }
        }
        for event in self.economy.ownership_history.values().flatten() {
            if event.tick > self.tick {
                return Err(WorldError::InvalidEconomy);
            }
            for owner in [event.previous_owner, Some(event.new_owner)]
                .into_iter()
                .flatten()
            {
                match owner {
                    AccountOwner::Person(id) if !self.people.contains_key(&id) => {
                        return Err(WorldError::MissingPerson(id));
                    }
                    AccountOwner::Organization(id)
                        if !self.institutions.organizations.contains_key(&id) =>
                    {
                        return Err(WorldError::MissingOrganization(id));
                    }
                    _ => {}
                }
            }
        }
        for (id, organization) in &self.institutions.organizations {
            if *id != organization.id {
                return Err(WorldError::InvalidReference);
            }
            for member in &organization.members {
                if !self.people.contains_key(&member.person) {
                    return Err(WorldError::MissingPerson(member.person));
                }
                if member.joined > self.tick || member.left.is_some_and(|at| at > self.tick) {
                    return Err(WorldError::InvalidInstitutions);
                }
            }
            for office in &organization.offices {
                for assignment in office
                    .titular
                    .iter()
                    .chain(&office.acting)
                    .chain(&office.history)
                {
                    let person = self
                        .people
                        .get(&assignment.person)
                        .ok_or(WorldError::MissingPerson(assignment.person))?;
                    if assignment.start > self.tick
                        || assignment.end.is_some_and(|at| at > self.tick)
                        || (assignment.end.is_none()
                            && !assignment.suspended
                            && (person.life != crate::people::LifeState::Alive
                                || matches!(
                                    person.legal_status,
                                    crate::people::LegalStatus::Detained { .. }
                                )))
                    {
                        return Err(WorldError::InvalidInstitutions);
                    }
                }
            }
            if organization.resources != self.owned_resources(*id)? {
                return Err(WorldError::InvalidEconomy);
            }
        }
        for authority in &self.justice.authorities {
            if !self
                .institutions
                .organizations
                .contains_key(&authority.organization)
            {
                return Err(WorldError::MissingOrganization(authority.organization));
            }
        }
        for case in self.justice.cases.values() {
            if !self.people.contains_key(&case.subject) {
                return Err(WorldError::MissingPerson(case.subject));
            }
        }
        self.validate_social()?;
        self.validate_status()?;
        self.validate_departures()?;
        self.validate_cases()?;
        self.validate_movement()?;
        self.validate_lifecycle()?;
        self.validate_internal_groups()?;
        self.validate_splits()?;
        self.validate_native_confirmations()?;
        self.validate_rules_history()?;
        self.validate_operations()?;
        self.validate_operation_receipts()?;
        self.validate_conflict_receipts()?;
        self.validate_contracts()?;
        self.validate_logistics()?;
        self.validate_finance()?;
        self.validate_production()?;
        self.validate_offers()?;
        self.validate_actions()
    }

    pub const fn tick(&self) -> Tick {
        self.tick
    }
    pub const fn rules_revision(&self) -> u64 {
        self.rules_revision
    }
    pub fn people(&self) -> &BTreeMap<PersonId, Individual> {
        &self.people
    }
    pub fn economy(&self) -> &Economy {
        &self.economy
    }
    pub fn institutions(&self) -> &Institutions {
        &self.institutions
    }
    pub fn justice(&self) -> &Justice {
        &self.justice
    }
    pub fn assets(&self) -> &AssetRegistry {
        &self.assets
    }
    pub fn action_config(&self) -> &ActionTemplateConfig {
        &self.actions
    }
    pub fn decision_config(&self) -> &DecisionConfig {
        &self.decisions
    }
    pub fn lifecycle_policy(&self) -> &LifecyclePolicy {
        &self.lifecycle_policy
    }
    pub fn lifecycle_journal(&self) -> &[LifecycleJournalEntry] {
        &self.lifecycle_journal
    }

    fn owned_resources(
        &self,
        owner: OrganizationId,
    ) -> Result<Vec<(ResourceId, Quantity)>, WorldError> {
        let mut totals = BTreeMap::<ResourceId, Quantity>::new();
        for account in self
            .economy
            .accounts
            .values()
            .filter(|account| account.owner == AccountOwner::Organization(owner))
        {
            for (resource, balance) in &account.balances {
                for amount in [
                    balance.available,
                    balance.reserved,
                    balance.in_transit,
                    balance.inaccessible,
                ] {
                    let total = totals.entry(*resource).or_insert(Quantity::ZERO);
                    *total = total.checked_add(amount).ok_or(WorldError::Overflow)?;
                }
            }
        }
        Ok(totals
            .into_iter()
            .filter(|(_, amount)| *amount != Quantity::ZERO)
            .collect())
    }

    fn refresh_resources(&mut self) -> Result<(), WorldError> {
        let summaries = self
            .institutions
            .organizations
            .keys()
            .map(|id| Ok((*id, self.owned_resources(*id)?)))
            .collect::<Result<Vec<_>, WorldError>>()?;
        for (id, resources) in summaries {
            self.institutions
                .organizations
                .get_mut(&id)
                .expect("known organization")
                .resources = resources;
        }
        Ok(())
    }

    fn transaction<R>(
        &mut self,
        apply: impl FnOnce(&mut Self) -> Result<R, WorldError>,
    ) -> Result<R, WorldError> {
        // A World is always published in a validated state: constructors,
        // deserialization and every transactional mutation validate the
        // candidate before assignment. The input pass therefore only repeated
        // the previous boundary's full scan, so the single full validation is
        // kept on the candidate immediately before publication.
        crate::cost::record_transaction();
        crate::cost::record_world_clone();
        let mut candidate = self.clone();
        let result = apply(&mut candidate)?;
        candidate.refresh_resources()?;
        candidate.validate()?;
        *self = candidate;
        Ok(result)
    }

    /// Advance the canonical clock monotonically. Candidate validation precedes
    /// assignment so rejected operations cannot partially mutate the World.
    ///
    /// The clock is a scalar, so the rejected case restores it in place instead
    /// of cloning the whole World and its history just to change one integer.
    pub fn set_tick(&mut self, tick: Tick) -> Result<(), WorldError> {
        if tick < self.tick {
            return Err(WorldError::RetrogradeTick);
        }
        let previous = self.tick;
        self.tick = tick;
        if let Err(error) = self.validate() {
            self.tick = previous;
            return Err(error);
        }
        Ok(())
    }
}
