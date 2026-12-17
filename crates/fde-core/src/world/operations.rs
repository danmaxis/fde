//! G08-O1a: validated operational configuration and read-only assessment.
//!
//! Spec: FDE-05 section 5, `max_operations = min_r floor(q(r)/d(a,r))`, also
//! limited by workers, vehicles, facilities, schedule and authority. Capacity
//! is an assessment, never an execution: nothing here mutates the World.
use std::collections::{BTreeMap, BTreeSet};

use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};
use serde::{Deserialize, Serialize};

use super::{LifeChange, World, WorldError};
use crate::{
    assets::AssetId,
    economy::{AccountId, AccountOwner, LedgerId, LedgerMovement},
    justice::Competency,
    people::{LegalStatus, LifeState},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetRole {
    Vehicle,
    Facility,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperationTemplate {
    pub id: u64,
    pub name: String,
    pub competency: Competency,
    pub jurisdiction: String,
    pub per_operation: Vec<(ResourceId, Quantity)>,
    pub personnel: u32,
    pub vehicles: u32,
    pub facilities: u32,
    pub duration: u32,
    /// Environment capabilities the template needs, strictly ascending by
    /// name, nonempty and trimmed. Empty means no environment is needed.
    #[serde(default)]
    pub required_capabilities: Vec<String>,
}

/// What the environment reports about one capability. Each variant is a
/// distinct fact: `Known { capacity: 0 }` is a real zero, never "unknown".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityStatus {
    Known { capacity: u32 },
    Unknown,
    Unsupported,
    TemporarilyUnavailable,
    Stale,
}

/// Canonical, versioned, `input_id`-idempotent environment input.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilityObservation {
    pub input_id: String,
    pub organization: OrganizationId,
    pub capability: String,
    pub status: CapabilityStatus,
    pub schema_version: u32,
    pub observed_at: Tick,
    pub expires_at: Tick,
    pub source: String,
    pub proof: String,
}

/// What assessment derived for one required capability.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityState {
    Known { capacity: u32 },
    Missing,
    Unknown,
    Unsupported,
    TemporarilyUnavailable,
    Stale,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperationalConfig {
    pub templates: Vec<OperationTemplate>,
    pub asset_roles: Vec<(AssetId, AssetRole, u32)>,
    pub schedule_slots: Vec<(OrganizationId, u32)>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Bottleneck {
    Resource(ResourceId),
    Personnel,
    Vehicles,
    Facilities,
    Schedule,
    Capability(String),
    Authority,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperationAssessmentRequest {
    pub template: u64,
    pub organization: OrganizationId,
    pub accounts: Vec<AccountId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperationAssessment {
    pub potential: u32,
    pub limits: Vec<(Bottleneck, u32)>,
    pub binding: Vec<Bottleneck>,
    /// Derived state of each required capability, in template order.
    #[serde(default)]
    pub capabilities: Vec<(String, CapabilityState)>,
}

impl OperationalConfig {
    /// Structural invariants that do not depend on current World state.
    pub(super) fn validate_structure(&self) -> Result<(), WorldError> {
        if self
            .templates
            .windows(2)
            .any(|pair| pair[0].id >= pair[1].id)
            || self
                .asset_roles
                .windows(2)
                .any(|pair| pair[0].0 >= pair[1].0)
            || self
                .schedule_slots
                .windows(2)
                .any(|pair| pair[0].0 >= pair[1].0)
            || self
                .asset_roles
                .iter()
                .any(|(_, _, capacity)| *capacity == 0)
            || self.schedule_slots.iter().any(|(_, slots)| *slots == 0)
        {
            return Err(WorldError::InvalidConfiguration);
        }
        for template in &self.templates {
            if template.name.trim().is_empty()
                || template.jurisdiction.trim().is_empty()
                || template.duration == 0
                || template
                    .per_operation
                    .windows(2)
                    .any(|pair| pair[0].0 >= pair[1].0)
                || template
                    .per_operation
                    .iter()
                    .any(|(_, amount)| *amount == Quantity::ZERO)
                || (template.per_operation.is_empty()
                    && template.personnel == 0
                    && template.vehicles == 0
                    && template.facilities == 0)
                || template
                    .required_capabilities
                    .iter()
                    .any(|name| name.trim() != name || name.is_empty())
                || !strictly_ascending(&template.required_capabilities)
            {
                return Err(WorldError::InvalidConfiguration);
            }
        }
        Ok(())
    }
}

impl World {
    pub fn operational_config(&self) -> &OperationalConfig {
        &self.operations
    }

    /// Replace the validated operational tuning, capturing a new rules
    /// revision so the change is auditable and replayable.
    pub fn configure_operations(&mut self, config: OperationalConfig) -> Result<(), WorldError> {
        self.transaction(|candidate| {
            candidate.operations = config;
            candidate.rules_revision = candidate
                .rules_revision
                .checked_add(1)
                .ok_or(WorldError::Overflow)?;
            candidate.capture_rules_snapshot()
        })
    }

    /// State-dependent validation of the current configuration.
    pub(super) fn validate_operations(&self) -> Result<(), WorldError> {
        self.operations.validate_structure()?;
        if self
            .operations
            .asset_roles
            .iter()
            .any(|(asset, _, _)| self.assets.asset(asset).is_none())
            || self
                .operations
                .schedule_slots
                .iter()
                .any(|(org, _)| !self.institutions.organizations.contains_key(org))
            || self.operations.templates.iter().any(|template| {
                template
                    .per_operation
                    .iter()
                    .any(|(resource, _)| self.economy.catalogue.get(*resource).is_none())
            })
        {
            return Err(WorldError::InvalidConfiguration);
        }
        Ok(())
    }

    fn person_is_free(person: &crate::people::Individual) -> bool {
        person.life == LifeState::Alive
            && !matches!(person.legal_status, LegalStatus::Detained { .. })
            && person.activity.is_none()
            && person.suspended_activity.is_none()
    }

    /// No personal engagement in any store: pending actions, travel and native
    /// movement requests occupy a person as much as an activity does.
    fn person_is_idle(&self, id: PersonId) -> bool {
        !self.pending.contains_key(&id) && !self.movement_engages(id)
    }

    /// Receipts whose occupancy interval `[tick, ends_at)` contains now.
    fn active_receipts(&self) -> impl Iterator<Item = &OperationReceipt> {
        self.operation_receipts.iter().filter(|receipt| {
            receipt.request.tick <= self.tick && self.tick < receipt.effective_end()
        })
    }

    fn occupied_people(&self) -> BTreeSet<PersonId> {
        self.active_receipts()
            .flat_map(|receipt| receipt.request.personnel.iter().copied())
            .chain(self.service_occupied_people())
            .collect()
    }

    fn occupied_assets(&self) -> BTreeSet<AssetId> {
        self.active_receipts()
            .flat_map(|receipt| receipt.request.assets.iter().cloned())
            .chain(self.service_occupied_assets())
            .collect()
    }

    /// Live, idle members before anonymous legal-case reservations.
    pub(super) fn idle_personnel(&self, organization: OrganizationId) -> u64 {
        let Some(org) = self.institutions.organizations.get(&organization) else {
            return 0;
        };
        let members: BTreeSet<PersonId> = org
            .members
            .iter()
            .filter(|member| member.left.is_none() && member.joined <= self.tick)
            .map(|member| member.person)
            .collect();
        let occupied = self.occupied_people();
        members
            .iter()
            .filter(|id| !occupied.contains(id) && self.person_is_idle(**id))
            // Whoever is named to a case is at work on it, and is not among
            // the unnamed staff the others draw on.
            .filter(|id| self.justice.case_of(**id, self.tick).is_none())
            .filter_map(|id| self.people.get(id))
            .filter(|person| Self::person_is_free(person))
            .count() as u64
    }

    /// Whether `person` can be named to a case of `organization` with its
    /// unnamed staff still enough for the cases that hold them. Being at a
    /// meal or asleep takes nobody off a case of many ticks; an operation
    /// does.
    pub(super) fn can_spare(&self, organization: OrganizationId, person: PersonId) -> bool {
        let Some(org) = self.institutions.organizations.get(&organization) else {
            return false;
        };
        let occupied = self.occupied_people();
        let left: BTreeSet<PersonId> = org
            .members
            .iter()
            .filter(|member| member.left.is_none() && member.joined <= self.tick)
            .map(|member| member.person)
            .filter(|id| *id != person && !occupied.contains(id))
            .filter(|id| self.justice.case_of(*id, self.tick).is_none())
            .filter(|id| {
                self.people.get(id).is_some_and(|row| {
                    row.life == LifeState::Alive
                        && !matches!(row.legal_status, LegalStatus::Detained { .. })
                })
            })
            .collect();
        !occupied.contains(&person)
            && self.legal_slots(organization, None, None) <= left.len() as u64
    }

    fn eligible_personnel(&self, organization: OrganizationId) -> u32 {
        let free = self
            .idle_personnel(organization)
            .saturating_sub(self.legal_slots(organization, None, None));
        u32::try_from(free).unwrap_or(u32::MAX)
    }

    fn role_capacity(&self, organization: OrganizationId, wanted: AssetRole) -> u32 {
        let occupied = self.occupied_assets();
        let total: u64 = self
            .operations
            .asset_roles
            .iter()
            .filter(|(_, role, _)| *role == wanted)
            .filter(|(asset, _, _)| !occupied.contains(asset))
            .filter(|(asset, _, _)| {
                self.assets
                    .asset(asset)
                    .is_some_and(|asset| asset.owner() == organization)
            })
            .map(|(_, _, capacity)| u64::from(*capacity))
            .sum();
        u32::try_from(total).unwrap_or(u32::MAX)
    }

    pub fn capability_observations(&self) -> &[CapabilityObservation] {
        &self.capability_observations
    }

    /// Latest applied observation (application order) for the pair.
    fn effective_capability(
        &self,
        organization: OrganizationId,
        name: &str,
    ) -> Option<&CapabilityObservation> {
        self.capability_observations
            .iter()
            .rfind(|o| o.organization == organization && o.capability == name)
    }

    /// Derived state and operation limit. Expiry (tick strictly after
    /// `expires_at`) makes any status stale; only `Known` carries a limit.
    fn capability_state(&self, organization: OrganizationId, name: &str) -> (CapabilityState, u32) {
        let Some(observation) = self.effective_capability(organization, name) else {
            return (CapabilityState::Missing, 0);
        };
        if self.tick > observation.expires_at {
            return (CapabilityState::Stale, 0);
        }
        match observation.status {
            CapabilityStatus::Known { capacity } => (CapabilityState::Known { capacity }, capacity),
            CapabilityStatus::Unknown => (CapabilityState::Unknown, 0),
            CapabilityStatus::Unsupported => (CapabilityState::Unsupported, 0),
            CapabilityStatus::TemporarilyUnavailable => {
                (CapabilityState::TemporarilyUnavailable, 0)
            }
            CapabilityStatus::Stale => (CapabilityState::Stale, 0),
        }
    }

    /// Apply one environment observation. Identical replay returns
    /// `Ok(false)`; the same id with other content conflicts. Capability data
    /// never touches stock, personnel or authority.
    pub fn apply_capability_observation(
        &mut self,
        observation: CapabilityObservation,
    ) -> Result<bool, WorldError> {
        if let Some(old) = self
            .capability_observations
            .iter()
            .find(|old| old.input_id == observation.input_id)
        {
            return if old == &observation {
                Ok(false)
            } else {
                Err(WorldError::ConflictingInput)
            };
        }
        self.transaction(|world| {
            if !observation_well_formed(&observation) || observation.observed_at != world.tick {
                return Err(WorldError::InvalidObservation);
            }
            if !world
                .institutions
                .organizations
                .contains_key(&observation.organization)
            {
                return Err(WorldError::MissingOrganization(observation.organization));
            }
            world.capability_observations.push(observation);
            Ok(true)
        })
    }

    pub(super) fn validate_capability_observations(&self) -> Result<(), WorldError> {
        let mut ids = BTreeSet::new();
        let mut previous = Tick::ZERO;
        for observation in &self.capability_observations {
            if !observation_well_formed(observation)
                || !ids.insert(observation.input_id.as_str())
                || observation.observed_at > self.tick
                || observation.observed_at < previous
                || !self
                    .institutions
                    .organizations
                    .contains_key(&observation.organization)
            {
                return Err(WorldError::InvalidObservation);
            }
            previous = observation.observed_at;
        }
        Ok(())
    }

    /// Re-derive the capability evidence of one receipt. `previous` is the
    /// witness of the preceding receipt.
    fn validate_capability_inputs(
        &self,
        receipt: &OperationReceipt,
        previous: &mut u64,
    ) -> Result<(), WorldError> {
        let request = &receipt.request;
        let tick = request.tick;
        let all = &self.capability_observations;
        let required = &receipt.template.required_capabilities;
        check(
            receipt.capability_inputs.len() == required.len()
                && receipt
                    .capability_inputs
                    .iter()
                    .zip(required)
                    .all(|((name, _), wanted)| name == wanted),
        )?;
        let witness = match receipt.capability_observations_before {
            Some(w) => {
                let w = usize::try_from(w).map_err(|_| WorldError::InvalidReceipt)?;
                check(
                    w <= all.len()
                        && u64::try_from(w).is_ok_and(|w| w >= *previous)
                        && all[..w].iter().all(|o| o.observed_at <= tick)
                        && all[w..].iter().all(|o| o.observed_at >= tick),
                )?;
                *previous = u64::try_from(w).map_err(|_| WorldError::InvalidReceipt)?;
                Some(w)
            }
            None => None,
        };
        for (name, input) in &receipt.capability_inputs {
            let index = all
                .iter()
                .position(|o| &o.input_id == input)
                .ok_or(WorldError::InvalidReceipt)?;
            let chosen = &all[index];
            check(
                chosen.organization == request.organization
                    && &chosen.capability == name
                    && chosen.observed_at <= tick
                    && tick <= chosen.expires_at
                    && matches!(chosen.status,
                        CapabilityStatus::Known { capacity } if capacity >= request.count),
            )?;
            let limit = match witness {
                Some(w) => {
                    check(index < w)?;
                    w
                }
                // No witness: a same-tick choice may have followed the receipt.
                None => {
                    check(chosen.observed_at < tick)?;
                    all.len()
                }
            };
            check(!all[index + 1..limit].iter().any(|o| {
                o.organization == request.organization
                    && &o.capability == name
                    && o.observed_at <= tick
            }))?;
        }
        Ok(())
    }

    /// Pure capacity assessment: every input is derived from World state.
    pub fn assess_operation(
        &self,
        request: &OperationAssessmentRequest,
    ) -> Result<OperationAssessment, WorldError> {
        let template = self
            .operations
            .templates
            .iter()
            .find(|template| template.id == request.template)
            .ok_or(WorldError::InvalidReference)?;
        let org = self
            .institutions
            .organizations
            .get(&request.organization)
            .filter(|org| !org.dissolved)
            .ok_or(WorldError::InvalidReference)?;
        if request.accounts.windows(2).any(|pair| pair[0] >= pair[1])
            || (request.accounts.is_empty() && !template.per_operation.is_empty())
        {
            return Err(WorldError::InvalidReference);
        }
        for account in &request.accounts {
            let account = self
                .economy
                .account(*account)
                .map_err(|_| WorldError::InvalidReference)?;
            if account.owner != AccountOwner::Organization(org.id) {
                return Err(WorldError::InvalidReference);
            }
        }
        let mut limits = Vec::new();
        for (resource, per_operation) in &template.per_operation {
            let mut available = Quantity::ZERO;
            for account in &request.accounts {
                let amount = self
                    .economy
                    .try_available(*account, *resource)
                    .map_err(WorldError::Economy)?;
                available = available.checked_add(amount).ok_or(WorldError::Overflow)?;
            }
            let count = available.scaled() / per_operation.scaled();
            limits.push((
                Bottleneck::Resource(*resource),
                u32::try_from(count).unwrap_or(u32::MAX),
            ));
        }
        for (bottleneck, supply, need) in [
            (
                Bottleneck::Personnel,
                self.eligible_personnel(org.id),
                template.personnel,
            ),
            (
                Bottleneck::Vehicles,
                self.role_capacity(org.id, AssetRole::Vehicle),
                template.vehicles,
            ),
            (
                Bottleneck::Facilities,
                self.role_capacity(org.id, AssetRole::Facility),
                template.facilities,
            ),
        ] {
            // A zero requirement means "not required": no limit applies.
            if let Some(count) = supply.checked_div(need) {
                limits.push((bottleneck, count));
            }
        }
        if let Some((_, slots)) = self
            .operations
            .schedule_slots
            .iter()
            .find(|(id, _)| *id == org.id)
        {
            // Slots are consumed by the operations of still-active receipts.
            let taken: u64 = self
                .active_receipts()
                .filter(|receipt| receipt.request.organization == org.id)
                .map(|receipt| u64::from(receipt.request.count))
                .sum();
            let free = u64::from(*slots).saturating_sub(taken);
            limits.push((
                Bottleneck::Schedule,
                u32::try_from(free).unwrap_or(u32::MAX),
            ));
        }
        let mut capabilities = Vec::new();
        for name in &template.required_capabilities {
            let (state, capacity) = self.capability_state(org.id, name);
            let in_use = self
                .active_receipts()
                .filter(|receipt| {
                    receipt.request.organization == org.id
                        && receipt.template.required_capabilities.contains(name)
                })
                .try_fold(0u64, |total, receipt| {
                    total.checked_add(u64::from(receipt.request.count))
                })
                .ok_or(WorldError::Overflow)?;
            let limit = u32::try_from(u64::from(capacity).saturating_sub(in_use))
                .map_err(|_| WorldError::Overflow)?;
            limits.push((Bottleneck::Capability(name.clone()), limit));
            capabilities.push((name.clone(), state));
        }
        if !self.has_current_operational_authority(
            org.id,
            template.competency,
            &template.jurisdiction,
        ) {
            limits.push((Bottleneck::Authority, 0));
        }
        let potential = limits
            .iter()
            .map(|(_, limit)| *limit)
            .min()
            .ok_or(WorldError::InvalidConfiguration)?;
        let binding = limits
            .iter()
            .filter(|(_, limit)| *limit == potential)
            .map(|(bottleneck, _)| bottleneck.clone())
            .collect();
        Ok(OperationAssessment {
            potential,
            limits,
            binding,
            capabilities,
        })
    }
}

/// Caller request to execute `count` operations of a template. Never trusted:
/// every field is revalidated against the World at execution.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperationRequest {
    pub input_id: u64,
    pub template: u64,
    pub organization: OrganizationId,
    pub count: u32,
    pub accounts: Vec<AccountId>,
    pub personnel: Vec<PersonId>,
    pub assets: Vec<AssetId>,
    pub tick: Tick,
}

/// WORLD-authored record of an executed operation batch. Personnel and assets
/// are occupied for ticks in `[request.tick, ends_at)`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperationReceipt {
    pub sequence: u64,
    pub request: OperationRequest,
    pub template: OperationTemplate,
    pub rules_revision: u64,
    pub ends_at: Tick,
    pub costs: Vec<(AccountId, ResourceId, Quantity)>,
    pub ledger_ids: Vec<LedgerId>,
    /// Set once when an event ends the occupancy early. The original request,
    /// costs and ledger are never touched by an interruption.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interrupted: Option<OperationInterruptionRecord>,
    /// Lifecycle journal length and split receipt count when this receipt was
    /// recorded; they order same-tick transforms against the receipt. Absent
    /// in receipts that predate interruption (same-tick order is then unknown
    /// and fails closed at ingress).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lifecycle_entries_before: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub split_receipts_before: Option<u64>,
    /// Environment capability observation per required capability, by the
    /// `input_id` that was the latest applied one when the receipt was made.
    #[serde(default)]
    pub capability_inputs: Vec<(String, String)>,
    /// Number of capability observations applied when this receipt was
    /// recorded; orders same-tick observations against the receipt. Absent
    /// in legacy receipts (a same-tick choice then fails closed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capability_observations_before: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase_history_index: Option<usize>,
}

/// Why an active operation ended early.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OperationInterruption {
    ParticipantDied {
        person: PersonId,
    },
    ParticipantDetained {
        person: PersonId,
    },
    ParticipantLeft {
        person: PersonId,
        organization: OrganizationId,
    },
    /// Merge, dissolve or split touching the operating organization, or
    /// moving an occupied person or asset.
    OrganizationTransformed,
    /// Explicit trusted command (`World::cancel_operation`).
    Cancelled,
}

/// Interruption fact. `at` is the World tick. `witness` orders the fact
/// against same-tick events:
/// - participant death/detention: index of the status event;
/// - lifecycle merge/dissolve: the journal `sequence` (1-based);
/// - successful split: `SPLIT_WITNESS_TAG | split receipt sequence`;
/// - cancel: 1 + the number of receipts already interrupted (a monotonic
///   ordinal, strictly increasing over time among cancels).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperationInterruptionRecord {
    pub at: Tick,
    pub cause: OperationInterruption,
    pub witness: u64,
}

/// High bit marking a split receipt sequence in `witness`.
pub const SPLIT_WITNESS_TAG: u64 = 1 << 63;

impl OperationReceipt {
    /// Last occupied tick bound (exclusive): `min(ends_at, interrupted.at)`.
    pub fn effective_end(&self) -> Tick {
        self.interrupted
            .as_ref()
            .map_or(self.ends_at, |record| record.at.min(self.ends_at))
    }
}

const CAUSE_PREFIX: &str = "operation:";
const OPERATION_PHASE: &str = "world_operation_phase:";

pub(super) fn operation_phase_marker(receipt: &OperationReceipt) -> String {
    format!(
        "{OPERATION_PHASE}{}:{}:{}:{}:{:?}:{:?}",
        receipt.sequence,
        receipt.request.input_id,
        receipt.request.organization.0,
        receipt.request.tick.get(),
        receipt.lifecycle_entries_before,
        receipt.split_receipts_before
    )
}

fn strictly_ascending<T: Ord>(items: &[T]) -> bool {
    items.windows(2).all(|pair| pair[0] < pair[1])
}

/// An operation payment is a `consume` Sink entry whose cause is exactly
/// `operation:{n}` with `n` a u64. Any other entry needs no receipt.
fn is_operation_payment(entry: &crate::economy::LedgerEntry) -> bool {
    entry.operation == "consume"
        && entry.movement == LedgerMovement::Sink
        && entry
            .cause
            .strip_prefix(CAUSE_PREFIX)
            .is_some_and(|n| n.parse::<u64>().is_ok())
}

fn observation_well_formed(o: &CapabilityObservation) -> bool {
    o.schema_version == 1
        && !o.input_id.trim().is_empty()
        && !o.capability.is_empty()
        && o.capability.trim() == o.capability
        && !o.source.trim().is_empty()
        && !o.proof.trim().is_empty()
        && o.expires_at >= o.observed_at
}

fn check(condition: bool) -> Result<(), WorldError> {
    if condition {
        Ok(())
    } else {
        Err(WorldError::InvalidReceipt)
    }
}

fn scaled_total(quantity: Quantity, count: u32) -> Result<Quantity, WorldError> {
    quantity
        .scaled()
        .checked_mul(i64::from(count))
        .and_then(Quantity::from_scaled)
        .ok_or(WorldError::Overflow)
}

impl World {
    pub fn operation_receipts(&self) -> &[OperationReceipt] {
        &self.operation_receipts
    }

    /// Execute `count` operations: revalidate everything, pay the actual
    /// costs from the selected accounts (ascending account order), occupy the
    /// selected personnel and assets and record a receipt. One World
    /// transaction; any error leaves the World unchanged. Input identity is
    /// checked first: an identical resend returns the original receipt (even
    /// after it ended), a different request with the same id conflicts.
    pub fn execute_operation(
        &mut self,
        request: OperationRequest,
    ) -> Result<OperationReceipt, WorldError> {
        if let Some(old) = self
            .operation_receipts
            .iter()
            .find(|receipt| receipt.request.input_id == request.input_id)
        {
            return if old.request == request {
                Ok(old.clone())
            } else {
                Err(WorldError::ConflictingInput)
            };
        }
        self.transaction(|world| world.apply_operation(request))
    }

    pub(super) fn apply_operation(
        &mut self,
        request: OperationRequest,
    ) -> Result<OperationReceipt, WorldError> {
        if request.tick != self.tick {
            return Err(WorldError::InvalidObservation);
        }
        if request.count == 0 {
            return Err(WorldError::InfeasibleAction);
        }
        let template = self
            .operations
            .templates
            .iter()
            .find(|template| template.id == request.template)
            .cloned()
            .ok_or(WorldError::InvalidReference)?;
        if !strictly_ascending(&request.personnel) || !strictly_ascending(&request.assets) {
            return Err(WorldError::InvalidReference);
        }
        // Shared with the read-only assessment: organization, accounts,
        // authority, occupancy-aware pools and schedule slots.
        let assessment = self.assess_operation(&OperationAssessmentRequest {
            template: request.template,
            organization: request.organization,
            accounts: request.accounts.clone(),
        })?;
        if request.count > assessment.potential {
            return Err(WorldError::InfeasibleAction);
        }
        let mut capability_inputs = Vec::new();
        for name in &template.required_capabilities {
            let input = self
                .effective_capability(request.organization, name)
                .filter(|_| {
                    matches!(
                        self.capability_state(request.organization, name).0,
                        CapabilityState::Known { capacity } if capacity >= request.count
                    )
                })
                .ok_or(WorldError::InfeasibleAction)?;
            capability_inputs.push((name.clone(), input.input_id.clone()));
        }

        let needed = u64::from(request.count)
            .checked_mul(u64::from(template.personnel))
            .ok_or(WorldError::Overflow)?;
        if u64::try_from(request.personnel.len()).ok() != Some(needed) {
            return Err(WorldError::InfeasibleAction);
        }
        let occupied_people = self.occupied_people();
        for id in &request.personnel {
            if occupied_people.contains(id) || self.justice.case_of(*id, self.tick).is_some() {
                return Err(WorldError::Busy);
            }
            let member = self
                .institutions
                .organizations
                .get(&request.organization)
                .is_some_and(|org| {
                    org.members
                        .iter()
                        .any(|member| member.person == *id && member.left.is_none())
                });
            let free =
                self.people.get(id).is_some_and(Self::person_is_free) && self.person_is_idle(*id);
            if !member || !free {
                return Err(WorldError::InvalidReference);
            }
        }

        let occupied_assets = self.occupied_assets();
        let mut vehicles = 0u64;
        let mut facilities = 0u64;
        for id in &request.assets {
            let owned = self
                .assets
                .asset(id)
                .is_some_and(|asset| asset.owner() == request.organization);
            let role = self
                .operations
                .asset_roles
                .iter()
                .find(|(asset, _, _)| asset == id);
            let (Some((_, role, capacity)), true) = (role, owned) else {
                return Err(WorldError::InvalidReference);
            };
            let (total, required) = match role {
                AssetRole::Vehicle => (&mut vehicles, template.vehicles),
                AssetRole::Facility => (&mut facilities, template.facilities),
            };
            if required == 0 {
                return Err(WorldError::InvalidReference);
            }
            if occupied_assets.contains(id) {
                return Err(WorldError::Busy);
            }
            *total = total.saturating_add(u64::from(*capacity));
        }
        for (have, need) in [
            (vehicles, template.vehicles),
            (facilities, template.facilities),
        ] {
            let need = u64::from(need)
                .checked_mul(u64::from(request.count))
                .ok_or(WorldError::Overflow)?;
            if have < need {
                return Err(WorldError::InfeasibleAction);
            }
        }

        // Deterministic cost split: resources in template order, accounts in
        // ascending order, each taking what its AVAILABLE stock allows.
        let mut plan: BTreeMap<(AccountId, ResourceId), Quantity> = BTreeMap::new();
        for (resource, per_operation) in &template.per_operation {
            let mut remaining = scaled_total(*per_operation, request.count)?;
            for account in &request.accounts {
                if remaining == Quantity::ZERO {
                    break;
                }
                let available = self
                    .economy
                    .try_available(*account, *resource)
                    .map_err(WorldError::Economy)?;
                let take = available.min(remaining);
                if take != Quantity::ZERO {
                    plan.insert((*account, *resource), take);
                    remaining = remaining.checked_sub(take).ok_or(WorldError::Overflow)?;
                }
            }
            if remaining != Quantity::ZERO {
                return Err(WorldError::Economy(
                    crate::economy::EconomyError::InsufficientAvailable,
                ));
            }
        }
        let sequence = u64::try_from(self.operation_receipts.len())
            .ok()
            .and_then(|len| len.checked_add(1))
            .ok_or(WorldError::Overflow)?;
        let cause = format!("{CAUSE_PREFIX}{sequence}");
        let first_entry = self.economy.ledger.len();
        let costs: Vec<_> = plan
            .into_iter()
            .map(|((account, resource), amount)| (account, resource, amount))
            .collect();
        for account in &request.accounts {
            let lines: Vec<_> = costs
                .iter()
                .filter(|(owner, _, _)| owner == account)
                .map(|(_, resource, amount)| (*resource, *amount))
                .collect();
            if !lines.is_empty() {
                self.economy
                    .execute_costs(*account, &lines, self.tick, &cause)
                    .map_err(WorldError::Economy)?;
            }
        }
        let ledger_ids: Vec<LedgerId> = self.economy.ledger[first_entry..]
            .iter()
            .map(|entry| entry.id)
            .collect();
        let ends_at = request
            .tick
            .checked_add(u64::from(template.duration))
            .ok_or(WorldError::Overflow)?;
        let receipt = OperationReceipt {
            sequence,
            request,
            template,
            rules_revision: self.rules_revision,
            ends_at,
            costs,
            ledger_ids,
            interrupted: None,
            lifecycle_entries_before: Some(
                u64::try_from(self.lifecycle_journal.len()).map_err(|_| WorldError::Overflow)?,
            ),
            split_receipts_before: Some(
                u64::try_from(self.split_receipts.len()).map_err(|_| WorldError::Overflow)?,
            ),
            capability_inputs,
            capability_observations_before: Some(
                u64::try_from(self.capability_observations.len())
                    .map_err(|_| WorldError::Overflow)?,
            ),
            phase_history_index: Some(self.institutions.history.len()),
        };
        self.institutions
            .history
            .push(operation_phase_marker(&receipt));
        self.operation_receipts.push(receipt.clone());
        Ok(receipt)
    }

    /// Ownership of an asset at the receipt. With ledger lines the asset
    /// registry's `(tick, operation_boundary)` order is compared with the
    /// receipt's first ledger entry; without lines only the tick is known and
    /// same-tick changes are accepted in either order (documented gap).
    fn asset_owned_at_receipt(&self, id: &AssetId, receipt: &OperationReceipt) -> bool {
        let Some(history) = self.assets.history(id) else {
            return false;
        };
        let tick = receipt.request.tick;
        // Ledger ids start at 1; a forged zero id fails closed.
        let boundary = match receipt.ledger_ids.first() {
            Some(first) => match first.0.checked_sub(1) {
                Some(boundary) => Some(boundary),
                None => return false,
            },
            None => None,
        };
        let owner = receipt.request.organization;
        let before = history
            .iter()
            .rfind(|record| record.tick < tick)
            .map(|record| record.owner);
        let at_tick = history.iter().filter(|record| record.tick == tick);
        match boundary {
            Some(boundary) => history
                .iter()
                .rfind(|record| {
                    record.tick < tick
                        || (record.tick == tick && record.operation_boundary <= boundary)
                })
                .is_some_and(|record| record.owner == owner),
            None => {
                before == Some(owner) || at_tick.into_iter().any(|record| record.owner == owner)
            }
        }
    }

    /// Ingress and invariant validation of every operation receipt.
    ///
    /// Verified from stored evidence: dense sequences, unique input ids,
    /// monotonic ticks, template equality with the rules snapshot in force,
    /// cost totals, bidirectional ledger mapping, account ownership at the
    /// ledger entry, asset ownership at the receipt, membership rows at the
    /// receipt tick (a same-tick join/leave is accepted), role capacity, no
    /// overlapping occupancy and the schedule limit in force. Trusted, because
    /// no history is stored for them: that the people were alive, undetained
    /// and idle, and that the organization held operational authority, at the
    /// receipt. Execution checks both against the then-current state.
    pub(super) fn validate_operation_receipts(&self) -> Result<(), WorldError> {
        self.validate_operation_witnesses()?;
        self.validate_capability_observations()?;
        let mut capability_witness = 0u64;
        let mut cancel_witnesses = Vec::new();
        let mut ids = BTreeSet::new();
        let mut used_ledger = BTreeSet::new();
        let mut previous_tick = Tick::ZERO;
        let mut previous_revision = 0;
        for (index, receipt) in self.operation_receipts.iter().enumerate() {
            let request = &receipt.request;
            let template = &receipt.template;
            check(
                u64::try_from(index).ok().and_then(|i| i.checked_add(1)) == Some(receipt.sequence)
                    && ids.insert(request.input_id)
                    && request.tick <= self.tick
                    && request.tick >= previous_tick
                    && receipt.rules_revision >= previous_revision
                    && receipt.rules_revision <= self.rules_revision
                    && request.count >= 1
                    && request.template == template.id
                    && strictly_ascending(&request.accounts)
                    && strictly_ascending(&request.personnel)
                    && strictly_ascending(&request.assets)
                    && receipt.ends_at
                        == request
                            .tick
                            .checked_add(u64::from(template.duration))
                            .ok_or(WorldError::InvalidReceipt)?,
            )?;
            previous_tick = request.tick;
            previous_revision = receipt.rules_revision;
            self.validate_interruption(index, &mut cancel_witnesses)?;
            self.validate_capability_inputs(receipt, &mut capability_witness)?;

            let snapshot = self
                .rule_snapshot(receipt.rules_revision)
                .map_err(|_| WorldError::InvalidReceipt)?;
            let next_snapshot = receipt.rules_revision.checked_add(1).and_then(|revision| {
                self.rules_history
                    .iter()
                    .find(|candidate| candidate.revision == revision)
            });
            check(
                snapshot.captured_at <= request.tick
                    && next_snapshot.is_none_or(|next| request.tick <= next.captured_at)
                    && snapshot
                        .operations
                        .templates
                        .iter()
                        .any(|candidate| candidate == template),
            )?;
            let org = self
                .institutions
                .organizations
                .get(&request.organization)
                .ok_or(WorldError::InvalidReceipt)?;

            // Personnel: exact count, members at the receipt tick.
            check(
                u64::try_from(request.personnel.len()).ok()
                    == u64::from(request.count).checked_mul(u64::from(template.personnel)),
            )?;
            for person in &request.personnel {
                check(org.members.iter().any(|member| {
                    member.person == *person
                        && member.joined <= request.tick
                        && member.left.is_none_or(|left| left >= request.tick)
                }))?;
                if let Some(phase) = receipt.phase_history_index {
                    let lifecycle = receipt
                        .lifecycle_entries_before
                        .ok_or(WorldError::InvalidReceipt)?;
                    let splits = usize::try_from(
                        receipt
                            .split_receipts_before
                            .ok_or(WorldError::InvalidReceipt)?,
                    )
                    .map_err(|_| WorldError::InvalidReceipt)?;
                    let departures = self
                        .departure_receipts()
                        .iter()
                        .take_while(|r| r.phase_history_index < phase)
                        .count();
                    check(self.member_at_departure_phase(
                        request.organization,
                        *person,
                        request.tick,
                        lifecycle,
                        splits,
                        departures,
                    ))?;
                }
            }

            // Assets: owned then, roles from the snapshot, capacity covers.
            let mut vehicles = 0u64;
            let mut facilities = 0u64;
            for id in &request.assets {
                let (_, role, capacity) = snapshot
                    .operations
                    .asset_roles
                    .iter()
                    .find(|(asset, _, _)| asset == id)
                    .ok_or(WorldError::InvalidReceipt)?;
                check(self.asset_owned_at_receipt(id, receipt))?;
                let (total, required) = match role {
                    AssetRole::Vehicle => (&mut vehicles, template.vehicles),
                    AssetRole::Facility => (&mut facilities, template.facilities),
                };
                check(required > 0)?;
                *total = total.saturating_add(u64::from(*capacity));
            }
            for (have, need) in [
                (vehicles, template.vehicles),
                (facilities, template.facilities),
            ] {
                check(have >= u64::from(need) * u64::from(request.count))?;
            }

            // Costs: canonical, exact totals, one consume entry per line.
            check(
                receipt.costs.len() == receipt.ledger_ids.len()
                    && receipt
                        .costs
                        .windows(2)
                        .all(|pair| (pair[0].0, pair[0].1) < (pair[1].0, pair[1].1))
                    && strictly_ascending(&receipt.ledger_ids),
            )?;
            for (resource, per_operation) in &template.per_operation {
                let mut total = Quantity::ZERO;
                for (_, line, amount) in &receipt.costs {
                    if line == resource {
                        total = total
                            .checked_add(*amount)
                            .ok_or(WorldError::InvalidReceipt)?;
                    }
                }
                check(
                    total
                        == scaled_total(*per_operation, request.count)
                            .map_err(|_| WorldError::InvalidReceipt)?,
                )?;
            }
            let cause = format!("{CAUSE_PREFIX}{}", receipt.sequence);
            for ((account, resource, amount), id) in receipt.costs.iter().zip(&receipt.ledger_ids) {
                check(
                    *amount != Quantity::ZERO
                        && request.accounts.contains(account)
                        && template
                            .per_operation
                            .iter()
                            .any(|(candidate, _)| candidate == resource),
                )?;
                let entry = self
                    .economy
                    .ledger
                    .iter()
                    .find(|entry| entry.id == *id)
                    .ok_or(WorldError::InvalidReceipt)?;
                check(
                    used_ledger.insert(*id)
                        && entry.cause == cause
                        && entry.operation == "consume"
                        && entry.movement == LedgerMovement::Sink
                        && entry.tick == request.tick
                        && entry.from == Some(*account)
                        && entry.to.is_none()
                        && entry.resource == *resource
                        && entry.quantity == *amount,
                )?;
                check(
                    self.economy.owner_at_ledger(*account, *id).ok()
                        == Some(AccountOwner::Organization(request.organization)),
                )?;
            }

            // Occupancy and schedule against earlier receipts.
            let mut concurrent = u64::from(request.count);
            let mut pooled: BTreeMap<&str, u64> = template
                .required_capabilities
                .iter()
                .map(|name| (name.as_str(), u64::from(request.count)))
                .collect();
            for earlier in &self.operation_receipts[..index] {
                if self.overlaps_later_receipt(earlier, index)? {
                    check(
                        !earlier
                            .request
                            .personnel
                            .iter()
                            .any(|person| request.personnel.contains(person))
                            && !earlier
                                .request
                                .assets
                                .iter()
                                .any(|asset| request.assets.contains(asset)),
                    )?;
                    if earlier.request.organization == request.organization {
                        concurrent = concurrent.saturating_add(u64::from(earlier.request.count));
                        for name in &earlier.template.required_capabilities {
                            if let Some(total) = pooled.get_mut(name.as_str()) {
                                *total = total
                                    .checked_add(u64::from(earlier.request.count))
                                    .ok_or(WorldError::InvalidReceipt)?;
                            }
                        }
                    }
                }
            }
            if let Some((_, slots)) = snapshot
                .operations
                .schedule_slots
                .iter()
                .find(|(id, _)| *id == request.organization)
            {
                check(concurrent <= u64::from(*slots))?;
            }
            for (name, input) in &receipt.capability_inputs {
                let chosen = self
                    .capability_observations
                    .iter()
                    .find(|observation| &observation.input_id == input)
                    .ok_or(WorldError::InvalidReceipt)?;
                let used = pooled
                    .get(name.as_str())
                    .copied()
                    .ok_or(WorldError::InvalidReceipt)?;
                check(
                    matches!(chosen.status, CapabilityStatus::Known { capacity } if used <= u64::from(capacity)),
                )?;
            }
        }
        self.validate_cancel_witnesses(&cancel_witnesses)?;
        // A person occupied right now has no personal activity: starts and
        // resumes are rejected with `Busy`, and execution needs an idle person.
        for receipt in self.active_receipts() {
            for person in &receipt.request.personnel {
                let idle = self
                    .people
                    .get(person)
                    .is_some_and(|p| p.activity.is_none() && p.suspended_activity.is_none())
                    && self.person_is_idle(*person);
                check(idle)?;
            }
        }
        // Every operation-caused ledger entry belongs to exactly one receipt.
        check(
            self.economy
                .ledger
                .iter()
                .filter(|entry| is_operation_payment(entry))
                .all(|entry| used_ledger.contains(&entry.id)),
        )
    }

    /// True while a person is held by an active (not interrupted, not ended)
    /// operation at the current tick.
    pub(super) fn is_operating(&self, person: PersonId) -> bool {
        self.active_receipts()
            .any(|receipt| receipt.request.personnel.contains(&person))
    }

    /// Trusted explicit command: end the active operation `sequence` at the
    /// current tick. No refund, no ledger movement; a second cancel, a cancel
    /// of an interrupted/ended/future operation or a stale tick is an error and
    /// leaves the World unchanged.
    pub fn cancel_operation(
        &mut self,
        sequence: u64,
        tick: Tick,
    ) -> Result<OperationReceipt, WorldError> {
        self.transaction(|world| {
            if tick != world.tick {
                return Err(WorldError::InvalidObservation);
            }
            let index = usize::try_from(sequence)
                .ok()
                .and_then(|n| n.checked_sub(1))
                .filter(|index| *index < world.operation_receipts.len())
                .ok_or(WorldError::InvalidReference)?;
            let receipt = &world.operation_receipts[index];
            if receipt.interrupted.is_some()
                || receipt.request.tick > tick
                || tick >= receipt.ends_at
            {
                return Err(WorldError::InfeasibleAction);
            }
            let ordinal = world
                .operation_receipts
                .iter()
                .filter(|receipt| receipt.interrupted.is_some())
                .count()
                .checked_add(1)
                .and_then(|n| u64::try_from(n).ok())
                .ok_or(WorldError::Overflow)?;
            let receipt = &mut world.operation_receipts[index];
            receipt.interrupted = Some(OperationInterruptionRecord {
                at: tick,
                cause: OperationInterruption::Cancelled,
                witness: ordinal,
            });
            Ok(receipt.clone())
        })
    }

    /// Interrupt every still-active, not yet interrupted receipt for which
    /// `cause` yields a reason. First cause wins; never refunds.
    fn interrupt_operations(
        &mut self,
        witness: u64,
        cause: impl Fn(&OperationReceipt) -> Option<OperationInterruption>,
    ) {
        let now = self.tick;
        for receipt in &mut self.operation_receipts {
            if receipt.interrupted.is_none()
                && receipt.request.tick <= now
                && now < receipt.ends_at
                && let Some(cause) = cause(receipt)
            {
                receipt.interrupted = Some(OperationInterruptionRecord {
                    at: now,
                    cause,
                    witness,
                });
            }
        }
    }

    /// Called after a status event with `changed == true` was recorded.
    pub(super) fn interrupt_operations_after_status(
        &mut self,
        person: PersonId,
        change: LifeChange,
        event_index: u64,
    ) {
        self.interrupt_operations(event_index, |receipt| {
            if !receipt.request.personnel.contains(&person) {
                return None;
            }
            match change {
                LifeChange::Dead => Some(OperationInterruption::ParticipantDied { person }),
                LifeChange::Detained => Some(OperationInterruption::ParticipantDetained { person }),
                LifeChange::Released => None,
            }
        });
    }

    pub(super) fn interrupt_operations_after_departure(
        &mut self,
        departure: &super::DepartureReceipt,
    ) -> Vec<u64> {
        let before: BTreeSet<_> = self
            .operation_receipts
            .iter()
            .filter(|r| r.interrupted.is_some())
            .map(|r| r.sequence)
            .collect();
        let person = departure.input.subject;
        let organization = departure.input.organization;
        self.interrupt_operations(departure.sequence, |receipt| {
            (receipt.request.organization == organization
                && receipt.request.personnel.contains(&person))
            .then_some(OperationInterruption::ParticipantLeft {
                person,
                organization,
            })
        });
        self.operation_receipts
            .iter()
            .filter(|r| r.interrupted.is_some() && !before.contains(&r.sequence))
            .map(|r| r.sequence)
            .collect()
    }

    /// Called after a merge/dissolve journal entry `sequence` was recorded.
    pub(super) fn interrupt_operations_after_transform(
        &mut self,
        source: OrganizationId,
        successor: OrganizationId,
        sequence: u64,
    ) {
        self.interrupt_operations(sequence, |receipt| {
            (receipt.request.organization == source || receipt.request.organization == successor)
                .then_some(OperationInterruption::OrganizationTransformed)
        });
    }

    /// Called after a split receipt was recorded; only a performed split
    /// moves anything.
    pub(super) fn interrupt_operations_after_split(&mut self, split: &super::SplitReceipt) {
        if split.outcome != super::SplitOutcome::Split {
            return;
        }
        self.interrupt_operations(SPLIT_WITNESS_TAG | split.sequence, |receipt| {
            split_touches(receipt, split).then_some(OperationInterruption::OrganizationTransformed)
        });
    }

    /// Chronologically earliest event that must have interrupted receipt
    /// `index`, rebuilt from stored evidence. Same-tick order uses witnesses
    /// and fails closed when one is missing.
    fn first_forcing_event(&self, index: usize) -> Result<Option<Forcing>, WorldError> {
        let receipt = &self.operation_receipts[index];
        let request = &receipt.request;
        let in_window = |at: Tick| request.tick <= at && at < receipt.ends_at;
        // `after`: the fact came after the receipt was recorded.
        let after = |at: Tick, witness: Option<bool>| -> Result<bool, WorldError> {
            if at > request.tick {
                Ok(true)
            } else {
                witness.ok_or(WorldError::InvalidReceipt)
            }
        };
        let mut found: Vec<Forcing> = Vec::new();
        for fact in self.status_facts()? {
            if fact.changed
                && matches!(fact.change, LifeChange::Dead | LifeChange::Detained)
                && request.personnel.contains(&fact.person)
                && in_window(fact.at)
                // Participants are alive when selected, so a death inside the
                // window always follows the receipt; no witness is trusted.
                && (fact.change == LifeChange::Dead
                    || after(fact.at, fact.receipts_before.map(|n| n > index))?)
            {
                found.push(Forcing {
                    at: fact.at,
                    place: Place::Status(fact.index),
                    cause: if fact.change == LifeChange::Dead {
                        OperationInterruption::ParticipantDied {
                            person: fact.person,
                        }
                    } else {
                        OperationInterruption::ParticipantDetained {
                            person: fact.person,
                        }
                    },
                    witness: u64::try_from(fact.index).map_err(|_| WorldError::Overflow)?,
                    lifecycle_before: fact.lifecycle_before,
                    splits_before: fact.splits_before,
                });
            }
        }
        for (j, entry) in self.lifecycle_journal.iter().enumerate() {
            let later = receipt
                .lifecycle_entries_before
                .map(|n| u64::try_from(j).is_ok_and(|j| j >= n));
            if in_window(entry.tick)
                && (request.organization == entry.source || request.organization == entry.successor)
                && after(entry.tick, later)?
            {
                found.push(Forcing {
                    at: entry.tick,
                    place: Place::Life(j),
                    cause: OperationInterruption::OrganizationTransformed,
                    witness: entry.sequence,
                    lifecycle_before: None,
                    splits_before: 0,
                });
            }
        }
        for (d, departure) in self.departure_receipts().iter().enumerate() {
            if departure.input.organization == request.organization
                && request.personnel.contains(&departure.input.subject)
                && in_window(departure.input.observed_at)
                && index < departure.operation_receipts_before
            {
                found.push(Forcing {
                    at: departure.input.observed_at,
                    place: Place::Departure(d),
                    cause: OperationInterruption::ParticipantLeft {
                        person: departure.input.subject,
                        organization: departure.input.organization,
                    },
                    witness: departure.sequence,
                    lifecycle_before: None,
                    splits_before: 0,
                });
            }
        }
        for (k, split) in self.split_receipts.iter().enumerate() {
            let later = receipt
                .split_receipts_before
                .map(|n| u64::try_from(k).is_ok_and(|k| k >= n));
            if split.outcome == super::SplitOutcome::Split
                && in_window(split.request.tick)
                && split_touches(receipt, split)
                && after(split.request.tick, later)?
            {
                found.push(Forcing {
                    at: split.request.tick,
                    place: Place::Split(k),
                    cause: OperationInterruption::OrganizationTransformed,
                    witness: SPLIT_WITNESS_TAG | split.sequence,
                    lifecycle_before: None,
                    splits_before: 0,
                });
            }
        }
        let mut best: Option<Forcing> = None;
        for candidate in found {
            best = Some(match best {
                Some(current) if !self.forcing_before(&candidate, &current)? => current,
                _ => candidate,
            });
        }
        Ok(best)
    }

    /// Does `a` strictly precede `b`? Different ticks compare by tick; within
    /// a tick the witnesses recorded on status events and split receipts
    /// place them against lifecycle entries and splits.
    fn forcing_before(&self, a: &Forcing, b: &Forcing) -> Result<bool, WorldError> {
        if a.at != b.at {
            return Ok(a.at < b.at);
        }
        if matches!(a.place, Place::Departure(_)) || matches!(b.place, Place::Departure(_)) {
            return Ok(self.forcing_history_index(a.place)? < self.forcing_history_index(b.place)?);
        }
        let life_seq = |j: usize| u64::try_from(j).ok().and_then(|j| j.checked_add(1));
        let status_before_life = |status: &Forcing, j: usize| -> Result<bool, WorldError> {
            let before = status.lifecycle_before.ok_or(WorldError::InvalidReceipt)?;
            Ok(u64::try_from(before).ok() < life_seq(j))
        };
        let life_before_split = |j: usize, k: usize| -> Result<bool, WorldError> {
            let split = self
                .split_receipts
                .get(k)
                .ok_or(WorldError::InvalidReceipt)?;
            Ok(Some(split.lifecycle_sequence) >= life_seq(j))
        };
        Ok(match (a.place, b.place) {
            (Place::Status(i), Place::Status(j))
            | (Place::Life(i), Place::Life(j))
            | (Place::Split(i), Place::Split(j)) => i < j,
            (Place::Status(_), Place::Life(j)) => status_before_life(a, j)?,
            (Place::Life(j), Place::Status(_)) => !status_before_life(b, j)?,
            (Place::Status(_), Place::Split(k)) => a.splits_before <= k,
            (Place::Split(k), Place::Status(_)) => b.splits_before > k,
            (Place::Life(j), Place::Split(k)) => life_before_split(j, k)?,
            (Place::Split(k), Place::Life(j)) => !life_before_split(j, k)?,
            (Place::Departure(_), _) | (_, Place::Departure(_)) => {
                unreachable!("departure phases compared above")
            }
        })
    }

    fn forcing_history_index(&self, place: Place) -> Result<usize, WorldError> {
        match place {
            Place::Departure(index) => self
                .departure_receipts()
                .get(index)
                .map(|r| r.phase_history_index)
                .ok_or(WorldError::InvalidReceipt),
            Place::Life(index) => self.lifecycle_history_index(index),
            Place::Split(index) => self
                .split_history_index(index)?
                .ok_or(WorldError::InvalidReceipt),
            Place::Status(index) => self
                .status_history_indices()?
                .get(&index)
                .copied()
                .ok_or(WorldError::InvalidReceipt),
        }
    }

    pub(super) fn status_history_indices(&self) -> Result<BTreeMap<usize, usize>, WorldError> {
        let changed: Vec<_> = self
            .status_facts()?
            .into_iter()
            .filter(|f| f.changed)
            .collect();
        let markers: Vec<_> = self
            .institutions
            .history
            .iter()
            .enumerate()
            .filter(|(_, e)| e.starts_with(super::legal::STATUS_PHASE_PREFIX))
            .collect();
        let skip = changed
            .len()
            .checked_sub(markers.len())
            .ok_or(WorldError::InvalidReceipt)?;
        let mut result = BTreeMap::new();
        for (fact, (phase, marker)) in changed.iter().skip(skip).zip(markers) {
            let value: serde_json::Value = serde_json::from_str(
                marker
                    .strip_prefix(super::legal::STATUS_PHASE_PREFIX)
                    .expect("filtered marker"),
            )
            .map_err(|_| WorldError::InvalidReceipt)?;
            check(
                value["subject"] == serde_json::json!(fact.person)
                    && value["change"] == serde_json::json!(fact.change)
                    && value["at"] == serde_json::json!(fact.at),
            )?;
            result.insert(fact.index, phase);
        }
        Ok(result)
    }

    /// Witness plausibility against the stored ticks, so a forged same-tick
    /// order cannot contradict a different-tick fact.
    fn validate_operation_witnesses(&self) -> Result<(), WorldError> {
        fn fits(count: u64, ticks: &[Tick], at: Tick) -> bool {
            usize::try_from(count).is_ok_and(|count| {
                count <= ticks.len()
                    && ticks.iter().enumerate().all(|(i, tick)| {
                        if *tick < at {
                            i < count
                        } else if *tick > at {
                            i >= count
                        } else {
                            true
                        }
                    })
            })
        }
        let life_ticks: Vec<Tick> = self.lifecycle_journal.iter().map(|e| e.tick).collect();
        let split_ticks: Vec<Tick> = self.split_receipts.iter().map(|s| s.request.tick).collect();
        let receipt_ticks: Vec<Tick> = self
            .operation_receipts
            .iter()
            .map(|r| r.request.tick)
            .collect();
        let (mut life, mut splits) = (0, 0);
        for receipt in &self.operation_receipts {
            let at = receipt.request.tick;
            if let Some(n) = receipt.lifecycle_entries_before {
                check(n >= life && fits(n, &life_ticks, at))?;
                life = n;
            }
            if let Some(n) = receipt.split_receipts_before {
                check(n >= splits && fits(n, &split_ticks, at))?;
                splits = n;
            }
        }
        let (mut receipts, mut life) = (0, 0);
        for fact in self.status_facts()? {
            if let Some(n) = fact.receipts_before {
                let n = u64::try_from(n).map_err(|_| WorldError::InvalidReceipt)?;
                check(n >= receipts && fits(n, &receipt_ticks, fact.at))?;
                receipts = n;
            }
            if let Some(n) = fact.lifecycle_before {
                let n = u64::try_from(n).map_err(|_| WorldError::InvalidReceipt)?;
                check(n >= life && fits(n, &life_ticks, fact.at))?;
                life = n;
            }
        }
        Ok(())
    }

    /// Both directions of the interruption contract for receipt `index`.
    ///
    /// Trusted: the `Cancelled` command (only its interval, its monotonic
    /// ordinal and that no earlier-tick event should have won are checked; its
    /// order against a same-tick event is not knowable) and that the host's
    /// status events are authentic. Everything else is rebuilt from stored
    /// status events, lifecycle entries and split receipts.
    fn validate_interruption(
        &self,
        index: usize,
        cancels: &mut Vec<(Tick, u64)>,
    ) -> Result<(), WorldError> {
        let receipt = &self.operation_receipts[index];
        let first = self.first_forcing_event(index)?;
        let Some(record) = &receipt.interrupted else {
            return check(first.is_none());
        };
        check(
            receipt.request.tick <= record.at
                && record.at < receipt.ends_at
                && record.at <= self.tick,
        )?;
        if record.cause == OperationInterruption::Cancelled {
            check(first.is_none_or(|first| first.at >= record.at))?;
            cancels.push((record.at, record.witness));
            return Ok(());
        }
        let first = first.ok_or(WorldError::InvalidReceipt)?;
        check(
            first.at == record.at && first.cause == record.cause && first.witness == record.witness,
        )
    }

    fn validate_cancel_witnesses(&self, cancels: &[(Tick, u64)]) -> Result<(), WorldError> {
        let interrupted = self
            .operation_receipts
            .iter()
            .filter(|receipt| receipt.interrupted.is_some())
            .count();
        for (i, (at, witness)) in cancels.iter().enumerate() {
            check(usize::try_from(*witness).is_ok_and(|w| (1..=interrupted).contains(&w)))?;
            for (other_at, other) in &cancels[i + 1..] {
                check(
                    witness != other && ((at < other_at) == (witness < other) || at == other_at),
                )?;
            }
        }
        Ok(())
    }

    /// Does `earlier` still occupy its resources when receipt `later_index`
    /// was recorded? An interruption on the same tick counts only when it is
    /// proven to precede the later receipt (a cancel is trusted).
    fn overlaps_later_receipt(
        &self,
        earlier: &OperationReceipt,
        later_index: usize,
    ) -> Result<bool, WorldError> {
        let later = &self.operation_receipts[later_index];
        let end = earlier.effective_end();
        if end != later.request.tick {
            return Ok(end > later.request.tick);
        }
        let Some(record) = earlier.interrupted.as_ref().filter(|r| r.at == end) else {
            return Ok(false);
        };
        let proven = match record.cause {
            OperationInterruption::Cancelled => true,
            OperationInterruption::ParticipantLeft { .. } => self
                .departure_receipts()
                .iter()
                .find(|r| r.sequence == record.witness)
                .is_some_and(|r| r.operation_receipts_before <= later_index),
            OperationInterruption::ParticipantDied { .. }
            | OperationInterruption::ParticipantDetained { .. } => usize::try_from(record.witness)
                .ok()
                .and_then(|i| self.status_facts().ok()?.get(i)?.receipts_before)
                .is_some_and(|n| n <= later_index),
            OperationInterruption::OrganizationTransformed
                if record.witness & SPLIT_WITNESS_TAG != 0 =>
            {
                let sequence = record.witness & !SPLIT_WITNESS_TAG;
                later.split_receipts_before.is_some_and(|n| sequence <= n)
            }
            OperationInterruption::OrganizationTransformed => later
                .lifecycle_entries_before
                .is_some_and(|n| record.witness <= n),
        };
        Ok(!proven)
    }
}

#[derive(Clone, Copy, Debug)]
enum Place {
    Status(usize),
    Life(usize),
    Split(usize),
    Departure(usize),
}

#[derive(Clone, Debug)]
struct Forcing {
    at: Tick,
    place: Place,
    cause: OperationInterruption,
    witness: u64,
    /// Status events only: lifecycle entries / splits recorded before it.
    lifecycle_before: Option<usize>,
    splits_before: usize,
}

/// A performed split touches a receipt if it splits off the operating
/// organization, targets it, or moves an occupied person or asset.
fn split_touches(receipt: &OperationReceipt, split: &super::SplitReceipt) -> bool {
    let request = &receipt.request;
    split.request.source == request.organization
        || split.request.target == request.organization
        || split
            .moved_assets
            .iter()
            .any(|asset| request.assets.contains(asset))
        || split
            .request
            .members
            .iter()
            .any(|person| request.personnel.contains(person))
}
