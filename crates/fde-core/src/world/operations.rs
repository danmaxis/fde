//! G08-O1a: validated operational configuration and read-only assessment.
//!
//! Spec: FDE-05 section 5, `max_operations = min_r floor(q(r)/d(a,r))`, also
//! limited by workers, vehicles, facilities, schedule and authority. Capacity
//! is an assessment, never an execution: nothing here mutates the World.
use std::collections::{BTreeMap, BTreeSet};

use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};
use serde::{Deserialize, Serialize};

use super::{World, WorldError};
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
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperationalConfig {
    pub templates: Vec<OperationTemplate>,
    pub asset_roles: Vec<(AssetId, AssetRole, u32)>,
    pub schedule_slots: Vec<(OrganizationId, u32)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Bottleneck {
    Resource(ResourceId),
    Personnel,
    Vehicles,
    Facilities,
    Schedule,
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

    /// Receipts whose occupancy interval `[tick, ends_at)` contains now.
    fn active_receipts(&self) -> impl Iterator<Item = &OperationReceipt> {
        self.operation_receipts
            .iter()
            .filter(|receipt| receipt.request.tick <= self.tick && self.tick < receipt.ends_at)
    }

    fn occupied_people(&self) -> BTreeSet<PersonId> {
        self.active_receipts()
            .flat_map(|receipt| receipt.request.personnel.iter().copied())
            .collect()
    }

    fn occupied_assets(&self) -> BTreeSet<AssetId> {
        self.active_receipts()
            .flat_map(|receipt| receipt.request.assets.iter().cloned())
            .collect()
    }

    fn eligible_personnel(&self, organization: OrganizationId) -> u32 {
        let Some(org) = self.institutions.organizations.get(&organization) else {
            return 0;
        };
        let members: BTreeSet<PersonId> = org
            .members
            .iter()
            .filter(|member| member.left.is_none())
            .map(|member| member.person)
            .collect();
        let occupied = self.occupied_people();
        let count = members
            .iter()
            .filter(|id| !occupied.contains(id))
            .filter_map(|id| self.people.get(id))
            .filter(|person| Self::person_is_free(person))
            .count();
        u32::try_from(count).unwrap_or(u32::MAX)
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
            .map(|(bottleneck, _)| *bottleneck)
            .collect();
        Ok(OperationAssessment {
            potential,
            limits,
            binding,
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
}

const CAUSE_PREFIX: &str = "operation:";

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

    fn apply_operation(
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

        let needed = u64::from(request.count)
            .checked_mul(u64::from(template.personnel))
            .ok_or(WorldError::Overflow)?;
        if u64::try_from(request.personnel.len()).ok() != Some(needed) {
            return Err(WorldError::InfeasibleAction);
        }
        let occupied_people = self.occupied_people();
        for id in &request.personnel {
            if occupied_people.contains(id) {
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
            let free = self.people.get(id).is_some_and(Self::person_is_free);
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
        };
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
            for earlier in &self.operation_receipts[..index] {
                if earlier.ends_at > request.tick {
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
}
