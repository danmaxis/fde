//! Validated, synchronous composition boundary for the G08 domain stores.
//!
//! The World is the sole owner of the canonical clock and of the subsystem
//! stores. Subsystem fields remain public in their own modules, but are not
//! exposed mutably through this composition boundary.

use std::collections::BTreeMap;

use fde_types::{OrganizationId, PersonId, Tick};
use serde::Serialize;

use crate::{
    assets::AssetRegistry,
    economy::Economy,
    institutions::Institutions,
    justice::Justice,
    people::{ActionTemplateConfig, DecisionConfig, Individual},
};

mod actions;
mod allegiance;
mod appointment;
mod assault;
mod assets;
mod bridge;
mod capacity;
mod cases;
mod checkpoint;
mod conflicts;
mod contracts;
mod departure;
mod deposition;
mod destination;
mod finance;
mod founding;
mod groups;
mod households;
mod integrity;
mod investigation;
mod issuer;
mod joining;
mod knowledge;
mod legal;
mod lifecycle;
mod logistics;
mod movement;
mod native;
mod obligations;
mod offers;
mod operations;
mod production;
mod robbery;
mod rules;
mod runtime;
mod services;
mod social;
mod split;
mod travel_cargo;
mod wire;
pub use crate::economy::{CargoLine, CargoStatus, CarriedCargo};
use actions::PendingAction;
pub use actions::{
    ActionBinding, ActionOutcome, ActionProposal, ActionTransition, ActorBinding,
    BoundActionResult, DeferredPayout, Frame, PlannedAction, ProgressedAction, ProposedAlternative,
    Provision, RankedAlternative, RankedAlternatives, SettlementReceipt,
};
pub use allegiance::AffiliateInput;
pub use appointment::{AppointInput, AppointReceipt};
pub use assault::{AssaultHarm, AssaultInput, AssaultReceipt};
pub use bridge::{BridgeInput, BridgeReceipt};
use capacity::CapacityStore;
pub use capacity::{CapacityPoolInput, CapacityReceipt};
pub use cases::{
    CaseCostReceipt, DepartureCaseLink, DeparturePendingFinding, OrderExecutionInput,
    WorldConfirmation,
};
pub use checkpoint::{
    ActionOpening, HistoryBases, HistoryCheckpoint, HistorySegment, PersonOpening, ServiceOpening,
};
pub use conflicts::{ConflictCommitment, ConflictReceipt, ResolveStrategicConflict};
use contracts::ContractStore;
pub use contracts::{ContractBootstrap, ContractCommand, ContractInput, ContractReceipt};
pub use departure::{DepartureInput, DepartureOfficeOutcome, DepartureReceipt, DepartureService};
pub use deposition::{DeposeInput, DeposeReceipt};
pub use destination::{DestinationDecision, DestinationReason, DestinationReceipt};
use finance::FinanceStore;
pub use finance::{
    BudgetAuthorization, BudgetCancelRequest, BudgetCancellation, BudgetCancellationId,
    BudgetCancellationPolicy, BudgetCommitRequest, BudgetCommitment, BudgetCommitmentId,
    BudgetLine, BudgetLineId, BudgetLineView, BudgetSettlementReceipt, BudgetSettlementRequest,
    FundingConsent, FundingKind, FundingObligation, FundingObligationId, FundingOutcome,
    FundingRegistration, FundingSettlementReceipt, FundingSettlementRequest,
};
pub use founding::{FoundInput, FoundOffice, FoundReceipt, OpenOfficeInput, OpenOfficeReceipt};
pub use groups::{InternalGroupFormationRequest, InternalGroupReceipt};
pub use households::Household;
pub use investigation::AssignInvestigator;
pub use issuer::{
    IssuerChannel, IssuerCommand, IssuerDeclared, IssuerInput, IssuerOpening, IssuerReceipt,
};
pub use joining::{JoinInput, JoinReceipt};
pub use knowledge::{
    OpportunityKind, OpportunityKnowledge, OpportunityRecord, RecordedAvailability,
};
use legal::StatusStore;
pub use legal::{LifeChange, StatusObservation};
pub use lifecycle::{
    DissolutionWarrant, ExecutedWarrant, LifecycleJournalEntry, LifecycleOperation,
    LifecyclePolicy, LifecycleRequest,
};
use logistics::LogisticsStore;
pub use logistics::{
    LogisticsBootstrap, LogisticsCommand, LogisticsInput, LogisticsReceipt, RouteEvidence,
};
use movement::MovementStore;
pub use movement::{
    CurrentPosition, JourneyStatus, MovementAuthority, PositionEvent, PositionEventKind,
    RelocationObservation, RouteAvailability, RouteObservation, TravelCost, TravelFee,
    TravelJourney, TravelOutcome, TravelReceipt,
};
pub use native::{NativeConfirmationInput, NativeConfirmationReceipt};
pub use obligations::{
    AllowanceUse, ArrearsTerms, Bond, ContractShortfall, Hostage, Injury, InterestRule,
    MAX_PRICE_LEVEL, Obligation, ObligationCommand, ObligationId, ObligationInput, ObligationKind,
    ObligationOpening, ObligationOutcome, ObligationOwed, ObligationReceipt, ObligationStatus,
    ObligationTerms, OffenceRecord, OfferTerms, PriceLevelInput, PriceLevelRecord, Servitude,
    WageAllowance, WageAllowanceInput, WageAllowanceRecord, WageDeferral, WageDeferralInput,
    WageDeferralRecord,
};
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
pub use robbery::{RestitutionInput, RestitutionReceipt, RobberyInput, RobberyReceipt};
pub use rules::RulesSnapshot;
pub use services::{
    ServiceAssessment, ServiceAvailability, ServiceBinding, ServiceCapacity, ServiceClaim,
    ServiceDefinition, ServiceEvent, ServiceEventKind, ServiceId, ServiceStaffing,
    ServiceUnavailableReason,
};
pub use social::{SocialCommand, SocialInput, SocialReceipt, SocialState};
pub use split::{
    DowngradeGroup, FormationEvidence, OrganizationSplitRequest, SplitDenial, SplitHoldings,
    SplitOutcome, SplitReceipt,
};
pub(crate) use travel_cargo::CargoWitness;
pub use travel_cargo::TravelCargoRequest;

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
    /// A plan made for another frame than the present one.
    StaleFrame,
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
    #[serde(default, skip_serializing_if = "knowledge::KnowledgeStore::is_empty")]
    knowledge: knowledge::KnowledgeStore,
    #[serde(
        default,
        skip_serializing_if = "destination::DestinationStore::is_empty"
    )]
    destination_decisions: destination::DestinationStore,
    #[serde(
        default,
        skip_serializing_if = "obligations::ObligationStore::is_empty"
    )]
    obligation_journal: obligations::ObligationStore,
    #[serde(default, skip_serializing_if = "issuer::IssuerStore::is_empty")]
    issuer_journal: issuer::IssuerStore,
    #[serde(default, skip_serializing_if = "joining::JoinStore::is_empty")]
    join_journal: joining::JoinStore,
    #[serde(default, skip_serializing_if = "appointment::AppointStore::is_empty")]
    appointment_journal: appointment::AppointStore,
    #[serde(default, skip_serializing_if = "deposition::DeposeStore::is_empty")]
    deposition_journal: deposition::DeposeStore,
    #[serde(default, skip_serializing_if = "founding::FoundStore::is_empty")]
    founding_journal: founding::FoundStore,
    #[serde(default, skip_serializing_if = "bridge::BridgeStore::is_empty")]
    bridge_journal: bridge::BridgeStore,
    #[serde(default, skip_serializing_if = "households::HouseholdStore::is_empty")]
    household_store: households::HouseholdStore,
    #[serde(default, skip_serializing_if = "robbery::RobberyStore::is_empty")]
    robbery_journal: robbery::RobberyStore,
    #[serde(default, skip_serializing_if = "assault::AssaultStore::is_empty")]
    assault_journal: assault::AssaultStore,
    /// ADR-0007: present from the first history checkpoint on.
    #[serde(skip_serializing_if = "Option::is_none")]
    checkpoint: Option<HistoryCheckpoint>,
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
            knowledge: knowledge::KnowledgeStore::default(),
            destination_decisions: destination::DestinationStore::default(),
            obligation_journal: obligations::ObligationStore::default(),
            issuer_journal: issuer::IssuerStore::default(),
            join_journal: joining::JoinStore::default(),
            appointment_journal: appointment::AppointStore::default(),
            deposition_journal: deposition::DeposeStore::default(),
            founding_journal: founding::FoundStore::default(),
            bridge_journal: bridge::BridgeStore::default(),
            household_store: households::HouseholdStore::default(),
            robbery_journal: robbery::RobberyStore::default(),
            assault_journal: assault::AssaultStore::default(),
            checkpoint: None,
        };
        world.refresh_resources()?;
        world.initialize_case_authority_history()?;
        world.capture_rules_snapshot()?;
        world.validate()?;
        Ok(world)
    }

    pub fn validate(&self) -> Result<(), WorldError> {
        crate::cost::record_validation();
        if self.rules_revision == 0 {
            return Err(WorldError::InvalidConfiguration);
        }
        self.validate_checkpoint()?;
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

        self.validate_people_references()?;
        self.validate_economy_references()?;
        self.validate_organization_references()?;
        self.validate_justice_references()?;
        self.validate_social()?;
        self.validate_status()?;
        self.validate_departures()?;
        self.validate_joinings()?;
        self.validate_appointments()?;
        self.validate_depositions()?;
        self.validate_foundings()?;
        self.validate_bridges()?;
        self.validate_households()?;
        self.validate_robberies()?;
        self.validate_assaults()?;
        self.validate_allegiances()?;
        self.validate_cases()?;
        self.validate_movement()?;
        self.validate_travel_cargo()?;
        self.validate_knowledge()?;
        self.validate_destination_decisions()?;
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
        self.validate_obligations()?;
        self.validate_issuer()?;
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
    /// Read-only views for runtime policy; never a mutation path.
    pub fn actor_binding_of(&self, person: PersonId) -> Option<&ActorBinding> {
        self.actors.get(&person)
    }
    /// Action bindings ordered by `(actor, action_id)`.
    pub fn action_bindings(&self) -> &[ActionBinding] {
        &self.bindings
    }
    pub fn service_definitions(&self) -> &[ServiceDefinition] {
        &self.service_store.definitions
    }
    pub fn service_bindings(&self) -> &[ServiceBinding] {
        &self.service_store.bindings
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
        // Injuries whose time has come heal as the tick arrives.
        let healing: Vec<_> = self
            .people
            .values()
            .filter(|person| person.injured_until.is_some_and(|until| until <= tick))
            .cloned()
            .collect();
        for person in self.people.values_mut() {
            person.recover(tick);
        }
        self.tick = tick;
        if let Err(error) = self.validate() {
            self.tick = previous;
            for person in healing {
                self.people.insert(person.id, person);
            }
            return Err(error);
        }
        Ok(())
    }
}
