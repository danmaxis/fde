//! G08-O1a: validated operational configuration and read-only assessment.
//!
//! Spec: FDE-05 section 5, `max_operations = min_r floor(q(r)/d(a,r))`, also
//! limited by workers, vehicles, facilities, schedule and authority. Capacity
//! is an assessment, never an execution: nothing here mutates the World.
use std::collections::BTreeSet;

use fde_types::{OrganizationId, PersonId, Quantity, ResourceId};
use serde::{Deserialize, Serialize};

use super::{World, WorldError};
use crate::{
    assets::AssetId,
    economy::{AccountId, AccountOwner},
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
        let count = members
            .iter()
            .filter_map(|id| self.people.get(id))
            .filter(|person| {
                person.life == LifeState::Alive
                    && !matches!(person.legal_status, LegalStatus::Detained { .. })
                    && person.activity.is_none()
                    && person.suspended_activity.is_none()
            })
            .count();
        u32::try_from(count).unwrap_or(u32::MAX)
    }

    fn role_capacity(&self, organization: OrganizationId, wanted: AssetRole) -> u32 {
        let total: u64 = self
            .operations
            .asset_roles
            .iter()
            .filter(|(_, role, _)| *role == wanted)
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
            limits.push((Bottleneck::Schedule, *slots));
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
