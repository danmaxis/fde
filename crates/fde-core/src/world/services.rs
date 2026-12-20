//! Facility-backed admission for individual services.
//!
//! The host declares canonical facilities and scenario bindings. This module
//! only validates already ordered identities and conserves service occupancy.
use std::collections::{BTreeMap, BTreeSet};

use fde_types::{LocationId, OrganizationId, PersonId, Tick};
use serde::{Deserialize, Serialize};

use super::{AssetRole, World, WorldError};
use crate::{assets::AssetId, people::ActionKind};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ServiceId(pub u64);

/// The service, its facility, every eligible staff member who is free now in
/// the configured order, and how many are needed.
pub(super) type ServiceClaimParts = (ServiceId, AssetId, Vec<PersonId>, u16);

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ServiceCapacity {
    pub concurrent: u32,
    pub per_tick: u32,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ServiceStaffing {
    pub minimum: u16,
    pub eligible_staff: Vec<PersonId>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ServiceDefinition {
    pub version: u32,
    pub id: ServiceId,
    pub facility: AssetId,
    pub owner: OrganizationId,
    pub site: LocationId,
    pub allowed_action_ids: Vec<u64>,
    pub allowed_action_kinds: Vec<ActionKind>,
    pub capacity: ServiceCapacity,
    pub staffing: ServiceStaffing,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ServiceBinding {
    pub version: u32,
    pub actor: PersonId,
    pub action_id: u64,
    pub service_id: ServiceId,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceUnavailableReason {
    MissingBinding,
    MissingFacility,
    FacilityUnavailable,
    ActorUnavailable,
    WrongSite,
    UnsupportedAction,
    CapacityExhausted,
    StaffUnavailable,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceAvailability {
    Available,
    Unavailable(ServiceUnavailableReason),
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ServiceAssessment {
    pub service_id: Option<ServiceId>,
    pub availability: ServiceAvailability,
}

impl ServiceAssessment {
    pub fn is_available(&self) -> bool {
        self.availability == ServiceAvailability::Available
    }
}

/// One stay at a service: admitted, possibly suspended, not yet finished.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ServiceClaim {
    pub service_id: ServiceId,
    pub action_id: u64,
    pub intent_id: crate::people::IntentId,
    pub rules_revision: u64,
    pub started_at: Tick,
    pub staff: Vec<PersonId>,
    pub active: bool,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(super) struct ServiceTickUse {
    pub service_id: ServiceId,
    pub tick: Tick,
    pub used: u32,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ServiceEvent {
    pub actor: PersonId,
    pub service_id: ServiceId,
    pub action_id: u64,
    pub intent_id: crate::people::IntentId,
    pub rules_revision: u64,
    pub tick: Tick,
    pub kind: ServiceEventKind,
    pub staff: Vec<PersonId>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceEventKind {
    Admitted,
    Suspended,
    Resumed,
    Completed,
    Cancelled,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(super) struct ServiceStore {
    pub definitions: Vec<ServiceDefinition>,
    pub bindings: Vec<ServiceBinding>,
    pub claims: BTreeMap<PersonId, ServiceClaim>,
    pub tick_use: Vec<ServiceTickUse>,
    pub events: Vec<ServiceEvent>,
}

impl ServiceStore {
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }
    fn definition(&self, id: ServiceId) -> Option<&ServiceDefinition> {
        self.definitions
            .binary_search_by_key(&id, |definition| definition.id)
            .ok()
            .map(|index| &self.definitions[index])
    }
    fn binding(&self, actor: PersonId, action_id: u64) -> Option<&ServiceBinding> {
        self.bindings
            .binary_search_by_key(&(actor, action_id), |binding| {
                (binding.actor, binding.action_id)
            })
            .ok()
            .map(|index| &self.bindings[index])
    }
}

impl World {
    pub(super) fn service_occupied_people(&self) -> BTreeSet<PersonId> {
        let mut occupied = BTreeSet::new();
        for (actor, claim) in &self.service_store.claims {
            if claim.active {
                occupied.insert(*actor);
                occupied.extend(claim.staff.iter().copied());
            }
        }
        occupied
    }

    pub(super) fn service_occupied_assets(&self) -> BTreeSet<AssetId> {
        self.service_store
            .claims
            .values()
            .filter(|claim| claim.active)
            .filter_map(|claim| self.service_store.definition(claim.service_id))
            .map(|definition| definition.facility.clone())
            .collect()
    }

    pub(super) fn interrupt_services_after_staff_status(
        &mut self,
        staff: PersonId,
    ) -> Result<(), WorldError> {
        let affected: Vec<_> = self
            .service_store
            .claims
            .iter()
            .filter(|(actor, claim)| {
                **actor != staff && claim.active && claim.staff.contains(&staff)
            })
            .map(|(actor, _)| *actor)
            .collect();
        for actor in affected {
            self.suspend_service_activity(actor)?;
        }
        Ok(())
    }

    pub(super) fn interrupt_services_after_relocation(
        &mut self,
        subject: PersonId,
    ) -> Result<(), WorldError> {
        let position = self.current_position(subject);
        let affected: Vec<_> = self
            .service_store
            .claims
            .iter()
            .filter_map(|(actor, claim)| {
                if !claim.active {
                    return None;
                }
                let definition = self.service_store.definition(claim.service_id)?;
                ((subject == *actor || claim.staff.contains(&subject))
                    && position != Some(super::CurrentPosition::KnownAt(definition.site)))
                .then_some(*actor)
            })
            .collect();
        for actor in affected {
            self.suspend_service_activity(actor)?;
        }
        Ok(())
    }

    pub(super) fn suspend_services_for_owner_change(
        &mut self,
        owner: OrganizationId,
    ) -> Result<(), WorldError> {
        let affected: Vec<_> = self
            .service_store
            .claims
            .iter()
            .filter(|(_, claim)| {
                claim.active
                    && self
                        .service_store
                        .definition(claim.service_id)
                        .is_some_and(|definition| definition.owner == owner)
            })
            .map(|(actor, _)| *actor)
            .collect();
        for actor in affected {
            self.suspend_service_activity(actor)?;
        }
        Ok(())
    }

    pub(super) fn suspend_services_for_moved_facilities(
        &mut self,
        facilities: &[AssetId],
    ) -> Result<(), WorldError> {
        let moved: BTreeSet<_> = facilities.iter().cloned().collect();
        let affected: Vec<_> = self
            .service_store
            .claims
            .iter()
            .filter(|(_, claim)| {
                claim.active
                    && self
                        .service_store
                        .definition(claim.service_id)
                        .is_some_and(|definition| moved.contains(&definition.facility))
            })
            .map(|(actor, _)| *actor)
            .collect();
        for actor in affected {
            self.suspend_service_activity(actor)?;
        }
        Ok(())
    }

    fn suspend_service_activity(&mut self, actor: PersonId) -> Result<(), WorldError> {
        let mut pending = self
            .pending
            .get(&actor)
            .ok_or(WorldError::MissingPendingAction)?
            .clone();
        if pending.suspended {
            return Err(WorldError::InvalidReservation);
        }
        let person = self
            .people
            .get_mut(&actor)
            .ok_or(WorldError::MissingPerson(actor))?;
        let activity = person
            .activity
            .as_ref()
            .ok_or(WorldError::InvalidReservation)?;
        if !activity.physical
            || activity.kind != pending.intent.kind
            || activity.started != pending.intent.intent_id.tick
            || activity.remaining != pending.remaining
        {
            return Err(WorldError::InvalidReservation);
        }
        person
            .suspend_activity_for_service(self.tick)
            .map_err(WorldError::People)?;
        for reservation in &pending.reservations {
            self.economy
                .stage_release(*reservation, self.tick)
                .map_err(WorldError::Economy)?;
        }
        pending.reservations.clear();
        pending.suspended = true;
        pending.progressed_at = self.tick;
        self.pending.insert(actor, pending);
        self.suspend_service(actor)
    }

    /// Declare versioned services before simulation begins.
    pub fn with_bootstrap_services(
        mut self,
        mut definitions: Vec<ServiceDefinition>,
        mut bindings: Vec<ServiceBinding>,
    ) -> Result<Self, WorldError> {
        definitions.sort_by_key(|definition| definition.id);
        bindings.sort_by_key(|binding| (binding.actor, binding.action_id));
        if self.service_store.definitions == definitions && self.service_store.bindings == bindings
        {
            return Ok(self);
        }
        if definitions.is_empty() && bindings.is_empty() && self.service_store.is_empty() {
            return Ok(self);
        }
        if self.tick != Tick::ZERO
            || !self.receipts.is_empty()
            || !self.pending.is_empty()
            || !self.service_store.is_empty()
            || self
                .people
                .values()
                .any(|person| !person.committed_intents.is_empty())
        {
            return Err(WorldError::ConfigurationLocked);
        }
        self.service_store = ServiceStore {
            definitions,
            bindings,
            ..ServiceStore::default()
        };
        self.validate_service_bootstrap()?;
        self.rules_revision = self
            .rules_revision
            .checked_add(1)
            .ok_or(WorldError::Overflow)?;
        self.capture_rules_snapshot()?;
        self.validate()?;
        Ok(self)
    }

    pub fn assess_service(
        &self,
        actor: PersonId,
        action_id: u64,
    ) -> Result<ServiceAssessment, WorldError> {
        self.template(action_id)?;
        let Some(binding) = self.service_store.binding(actor, action_id) else {
            return Ok(ServiceAssessment {
                service_id: None,
                availability: ServiceAvailability::Unavailable(
                    ServiceUnavailableReason::MissingBinding,
                ),
            });
        };
        let Some(definition) = self.service_store.definition(binding.service_id) else {
            return Err(WorldError::InvalidBinding);
        };
        Ok(ServiceAssessment {
            service_id: Some(definition.id),
            availability: self
                .assess_service_for(actor, action_id, definition, false)
                .map_or_else(ServiceAvailability::Unavailable, |_| {
                    ServiceAvailability::Available
                }),
        })
    }

    fn assess_service_for(
        &self,
        actor: PersonId,
        action_id: u64,
        definition: &ServiceDefinition,
        resume: bool,
    ) -> Result<Vec<PersonId>, ServiceUnavailableReason> {
        let actor_state = self
            .people
            .get(&actor)
            .ok_or(ServiceUnavailableReason::ActorUnavailable)?;
        if actor_state.life != crate::people::LifeState::Alive
            || matches!(
                actor_state.legal_status,
                crate::people::LegalStatus::Detained { .. }
            )
            || (!resume && actor_state.activity.is_some())
            || (!resume && actor_state.suspended_activity.is_some())
            || (self.pending.contains_key(&actor) && !resume)
            || self.is_operating(actor)
            || self.has_native_travel_request(actor)
            || self.movement_engages(actor)
            || self.service_store.claims.iter().any(|(owner, claim)| {
                *owner != actor && claim.active && claim.staff.contains(&actor)
            })
        {
            return Err(ServiceUnavailableReason::ActorUnavailable);
        }
        let template = self
            .template(action_id)
            .map_err(|_| ServiceUnavailableReason::UnsupportedAction)?;
        if !definition.allowed_action_ids.contains(&action_id)
            || !definition.allowed_action_kinds.contains(&template.kind)
        {
            return Err(ServiceUnavailableReason::UnsupportedAction);
        }
        let Some(asset) = self.assets.asset(&definition.facility) else {
            return Err(ServiceUnavailableReason::MissingFacility);
        };
        if asset.owner() != definition.owner
            || asset.location() != Some(definition.site)
            || asset.description().type_name != "facility"
            || asset
                .description()
                .metadata
                .get("facility_kind")
                .and_then(serde_json::Value::as_str)
                .is_none_or(|kind| kind.trim().is_empty())
            || !self.operations.asset_roles.iter().any(|(id, role, cap)| {
                id == &definition.facility && *role == AssetRole::Facility && *cap > 0
            })
        {
            return Err(ServiceUnavailableReason::FacilityUnavailable);
        }
        if self.operation_receipts.iter().any(|receipt| {
            receipt.request.tick <= self.tick
                && self.tick < receipt.effective_end()
                && receipt.request.assets.contains(&definition.facility)
        }) {
            return Err(ServiceUnavailableReason::FacilityUnavailable);
        }
        if self.current_position(actor) != Some(super::CurrentPosition::KnownAt(definition.site)) {
            return Err(ServiceUnavailableReason::WrongSite);
        }
        let active_count = self
            .service_store
            .claims
            .iter()
            .filter(|(who, claim)| {
                **who != actor && claim.service_id == definition.id && claim.active
            })
            .count();
        if active_count >= definition.capacity.concurrent as usize {
            return Err(ServiceUnavailableReason::CapacityExhausted);
        }
        let facility_capacity = self
            .operations
            .asset_roles
            .iter()
            .find(|(id, role, _)| id == &definition.facility && *role == AssetRole::Facility)
            .map(|(_, _, capacity)| *capacity)
            .ok_or(ServiceUnavailableReason::FacilityUnavailable)?;
        let facility_claims = self
            .service_store
            .claims
            .iter()
            .filter(|(who, claim)| {
                **who != actor
                    && claim.active
                    && self
                        .service_store
                        .definition(claim.service_id)
                        .is_some_and(|service| service.facility == definition.facility)
            })
            .count();
        if facility_claims >= facility_capacity as usize {
            return Err(ServiceUnavailableReason::CapacityExhausted);
        }
        let used = self
            .service_store
            .tick_use
            .binary_search_by_key(&(definition.id, self.tick), |entry| {
                (entry.service_id, entry.tick)
            })
            .ok()
            .map_or(0, |index| self.service_store.tick_use[index].used);
        if used >= definition.capacity.per_tick {
            return Err(ServiceUnavailableReason::CapacityExhausted);
        }
        if resume && active_count >= definition.capacity.concurrent as usize {
            return Err(ServiceUnavailableReason::CapacityExhausted);
        }
        if definition.staffing.minimum == 0 {
            return Ok(Vec::new());
        }
        let mut staff = Vec::new();
        for candidate in &definition.staffing.eligible_staff {
            if !self.staff_is_free_for(*candidate, actor, definition) {
                continue;
            }
            staff.push(*candidate);
            if staff.len() == usize::from(definition.staffing.minimum) {
                break;
            }
        }
        if staff.len() < usize::from(definition.staffing.minimum) {
            return Err(ServiceUnavailableReason::StaffUnavailable);
        }
        Ok(staff)
    }

    /// Whether `candidate` may serve `actor` at the service now: alive, not
    /// detained, at the site and not occupied.
    fn staff_is_free_for(
        &self,
        candidate: PersonId,
        actor: PersonId,
        definition: &ServiceDefinition,
    ) -> bool {
        candidate != actor
            && self.people.get(&candidate).is_some_and(|person| {
                person.life == crate::people::LifeState::Alive
                    && !matches!(
                        person.legal_status,
                        crate::people::LegalStatus::Detained { .. }
                    )
            })
            && self.current_position(candidate)
                == Some(super::CurrentPosition::KnownAt(definition.site))
            && !self.staff_is_occupied(candidate, actor)
    }

    /// What a service action of `actor` would take; `None` for an action
    /// that is not bound to a service.
    pub(super) fn service_claim_parts(
        &self,
        actor: PersonId,
        action_id: u64,
    ) -> Result<Option<ServiceClaimParts>, WorldError> {
        let Some(binding) = self.service_store.binding(actor, action_id) else {
            return Ok(None);
        };
        let definition = self
            .service_store
            .definition(binding.service_id)
            .ok_or(WorldError::InvalidBinding)?;
        let free = definition
            .staffing
            .eligible_staff
            .iter()
            .copied()
            .filter(|candidate| self.staff_is_free_for(*candidate, actor, definition))
            .collect();
        Ok(Some((
            definition.id,
            definition.facility.clone(),
            free,
            definition.staffing.minimum,
        )))
    }

    fn validate_service_bootstrap(&self) -> Result<(), WorldError> {
        let mut concurrent_by_facility = BTreeMap::<AssetId, u32>::new();
        for definition in &self.service_store.definitions {
            let asset = self
                .assets
                .asset(&definition.facility)
                .ok_or(WorldError::InvalidReference)?;
            let has_kind = asset
                .description()
                .metadata
                .get("facility_kind")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|kind| !kind.trim().is_empty());
            if asset.owner() != definition.owner
                || asset.location() != Some(definition.site)
                || asset.description().type_name != "facility"
                || !has_kind
                || !self
                    .operations
                    .asset_roles
                    .iter()
                    .any(|(id, role, capacity)| {
                        id == &definition.facility && *role == AssetRole::Facility && *capacity > 0
                    })
            {
                return Err(WorldError::InvalidReference);
            }
            let capacity = concurrent_by_facility
                .entry(definition.facility.clone())
                .or_default();
            *capacity = capacity
                .checked_add(definition.capacity.concurrent)
                .ok_or(WorldError::Overflow)?;
        }
        for (facility, required) in concurrent_by_facility {
            let declared = self
                .operations
                .asset_roles
                .iter()
                .find(|(asset, role, _)| asset == &facility && *role == AssetRole::Facility)
                .map(|(_, _, capacity)| *capacity)
                .ok_or(WorldError::InvalidReference)?;
            if required > declared {
                return Err(WorldError::InvalidConfiguration);
            }
        }
        Ok(())
    }

    fn staff_is_occupied(&self, staff: PersonId, exclude_actor: PersonId) -> bool {
        self.service_store.claims.iter().any(|(actor, claim)| {
            *actor != exclude_actor && claim.active && claim.staff.contains(&staff)
        }) || (staff != exclude_actor && self.pending.contains_key(&staff))
            || self.is_operating(staff)
            || self.has_native_travel_request(staff)
            || self.movement_engages(staff)
            || self
                .people
                .get(&staff)
                .is_some_and(|person| person.activity.is_some())
    }

    fn consume_service_tick_quota(&mut self, service_id: ServiceId) -> Result<(), WorldError> {
        let definition = self
            .service_store
            .definition(service_id)
            .ok_or(WorldError::InvalidBinding)?;
        let index = self
            .service_store
            .tick_use
            .binary_search_by_key(&(service_id, self.tick), |entry| {
                (entry.service_id, entry.tick)
            });
        match index {
            Ok(index) => {
                let used = self.service_store.tick_use[index].used;
                if used >= definition.capacity.per_tick {
                    return Err(WorldError::InfeasibleAction);
                }
                self.service_store.tick_use[index].used =
                    used.checked_add(1).ok_or(WorldError::Overflow)?;
            }
            Err(index) => self.service_store.tick_use.insert(
                index,
                ServiceTickUse {
                    service_id,
                    tick: self.tick,
                    used: 1,
                },
            ),
        }
        Ok(())
    }

    pub(super) fn service_assessment_for_action(
        &self,
        actor: PersonId,
        action_id: u64,
    ) -> Result<(), WorldError> {
        if self.service_store.binding(actor, action_id).is_none() {
            return Ok(());
        }
        let assessment = self.assess_service(actor, action_id)?;
        if assessment.is_available() {
            Ok(())
        } else {
            Err(WorldError::InfeasibleAction)
        }
    }

    pub(super) fn is_service_bound(&self, actor: PersonId, action_id: u64) -> bool {
        self.service_store.binding(actor, action_id).is_some()
    }

    pub(super) fn is_claimed_service_staff(&self, person: PersonId) -> bool {
        self.service_store
            .claims
            .values()
            .any(|claim| claim.active && claim.staff.contains(&person))
    }

    /// What is left of `service` in the present state: uses of this tick and
    /// concurrent places.
    pub(super) fn service_free(&self, service: ServiceId) -> Result<(u64, u64), WorldError> {
        let definition = self
            .service_store
            .definition(service)
            .ok_or(WorldError::InvalidBinding)?;
        let used = self
            .service_store
            .tick_use
            .binary_search_by_key(&(service, self.tick), |entry| {
                (entry.service_id, entry.tick)
            })
            .ok()
            .map_or(0, |index| self.service_store.tick_use[index].used);
        let active = self
            .service_store
            .claims
            .values()
            .filter(|claim| claim.service_id == service && claim.active)
            .count() as u64;
        Ok((
            u64::from(definition.capacity.per_tick).saturating_sub(u64::from(used)),
            u64::from(definition.capacity.concurrent).saturating_sub(active),
        ))
    }

    /// The places of `facility` no active service claim holds; none while
    /// an operation uses the facility.
    pub(super) fn facility_free(&self, facility: &AssetId) -> Result<u64, WorldError> {
        if self.operation_receipts.iter().any(|receipt| {
            receipt.request.tick <= self.tick
                && self.tick < receipt.effective_end()
                && receipt.request.assets.contains(facility)
        }) {
            return Ok(0);
        }
        let capacity = self
            .operations
            .asset_roles
            .iter()
            .find(|(id, role, _)| id == facility && *role == AssetRole::Facility)
            .map(|(_, _, capacity)| *capacity)
            .ok_or(WorldError::InvalidReference)?;
        let claims = self
            .service_store
            .claims
            .values()
            .filter(|claim| {
                claim.active
                    && self
                        .service_store
                        .definition(claim.service_id)
                        .is_some_and(|service| &service.facility == facility)
            })
            .count() as u64;
        Ok(u64::from(capacity).saturating_sub(claims))
    }

    /// Admit `actor` to the service of the action. With `named`, those staff
    /// serve, as a plan says; without it, the first who stand free.
    pub(super) fn admit_service(
        &mut self,
        actor: PersonId,
        intent: &crate::people::CostedIntent,
        rules_revision: u64,
        named: Option<&[PersonId]>,
    ) -> Result<(), WorldError> {
        let action_id = intent.action_id;
        let Some(binding) = self.service_store.binding(actor, action_id).cloned() else {
            // Staff named for an action no service is bound to.
            return match named {
                Some(staff) if !staff.is_empty() => Err(WorldError::InvalidBinding),
                _ => Ok(()),
            };
        };
        let definition = self
            .service_store
            .definition(binding.service_id)
            .cloned()
            .ok_or(WorldError::InvalidBinding)?;
        let staff = self
            .assess_service_for(actor, action_id, &definition, false)
            .map_err(|_| WorldError::InfeasibleAction)?;
        let staff = match named {
            None => staff,
            Some(named) => {
                // As many as the service needs, each eligible and free, named
                // in the configured order.
                let chosen: Vec<PersonId> = definition
                    .staffing
                    .eligible_staff
                    .iter()
                    .copied()
                    .filter(|candidate| {
                        named.contains(candidate)
                            && self.staff_is_free_for(*candidate, actor, &definition)
                    })
                    .collect();
                if named.len() != usize::from(definition.staffing.minimum) || chosen != named {
                    return Err(WorldError::InfeasibleAction);
                }
                chosen
            }
        };
        self.consume_service_tick_quota(definition.id)?;
        self.service_store.claims.insert(
            actor,
            ServiceClaim {
                service_id: definition.id,
                action_id,
                intent_id: intent.intent_id,
                rules_revision,
                staff: staff.clone(),
                active: true,
                started_at: intent.intent_id.tick,
            },
        );
        self.service_store.events.push(ServiceEvent {
            actor,
            service_id: definition.id,
            action_id,
            intent_id: intent.intent_id,
            rules_revision,
            tick: self.tick,
            kind: ServiceEventKind::Admitted,
            staff,
        });
        Ok(())
    }

    pub(super) fn suspend_service(&mut self, actor: PersonId) -> Result<(), WorldError> {
        self.change_service_claim(actor, false, ServiceEventKind::Suspended)
    }
    pub(super) fn resume_service(&mut self, actor: PersonId) -> Result<(), WorldError> {
        let Some(claim) = self.service_store.claims.get(&actor).cloned() else {
            return Ok(());
        };
        let definition = self
            .service_store
            .definition(claim.service_id)
            .cloned()
            .ok_or(WorldError::InvalidBinding)?;
        let action = self
            .pending
            .get(&actor)
            .ok_or(WorldError::MissingPendingAction)?
            .intent
            .action_id;
        let pending = self
            .pending
            .get(&actor)
            .ok_or(WorldError::MissingPendingAction)?;
        let intent_id = pending.intent.intent_id;
        let rules_revision = pending.rules_revision;
        let staff = self
            .assess_service_for(actor, action, &definition, true)
            .map_err(|_| WorldError::InfeasibleAction)?;
        self.consume_service_tick_quota(definition.id)?;
        let claim = self
            .service_store
            .claims
            .get_mut(&actor)
            .ok_or(WorldError::InvalidBinding)?;
        claim.staff = staff.clone();
        claim.active = true;
        self.service_store.events.push(ServiceEvent {
            actor,
            service_id: definition.id,
            action_id: action,
            intent_id,
            rules_revision,
            tick: self.tick,
            kind: ServiceEventKind::Resumed,
            staff,
        });
        Ok(())
    }
    pub(super) fn finish_service(
        &mut self,
        actor: PersonId,
        completed: bool,
    ) -> Result<(), WorldError> {
        if let Some(claim) = self.service_store.claims.remove(&actor) {
            self.service_store.events.push(ServiceEvent {
                actor,
                service_id: claim.service_id,
                action_id: claim.action_id,
                intent_id: claim.intent_id,
                rules_revision: claim.rules_revision,
                tick: self.tick,
                kind: if completed {
                    ServiceEventKind::Completed
                } else {
                    ServiceEventKind::Cancelled
                },
                staff: claim.staff,
            });
        }
        Ok(())
    }
    fn change_service_claim(
        &mut self,
        actor: PersonId,
        active: bool,
        kind: ServiceEventKind,
    ) -> Result<(), WorldError> {
        let mut event_staff = Vec::new();
        if let Some(claim) = self.service_store.claims.get_mut(&actor) {
            claim.active = active;
            if !active {
                event_staff = std::mem::take(&mut claim.staff);
            } else {
                event_staff = claim.staff.clone();
            }
        }
        if let Some(claim) = self.service_store.claims.get(&actor) {
            self.service_store.events.push(ServiceEvent {
                actor,
                service_id: claim.service_id,
                action_id: claim.action_id,
                intent_id: claim.intent_id,
                rules_revision: claim.rules_revision,
                tick: self.tick,
                kind,
                staff: event_staff,
            });
        }
        Ok(())
    }

    /// ADR-0007: move every event at or before `through` out of the store and
    /// carry the stays still in progress in `opening`.
    pub(super) fn fold_service_events(
        &mut self,
        through: Tick,
        opening: &mut super::ServiceOpening,
    ) -> Result<Vec<ServiceEvent>, WorldError> {
        let count = self
            .service_store
            .events
            .partition_point(|event| event.tick <= through);
        let events: Vec<ServiceEvent> = self.service_store.events.drain(..count).collect();
        for event in &events {
            match event.kind {
                ServiceEventKind::Admitted => {
                    opening.open.insert(
                        event.actor,
                        ServiceClaim {
                            service_id: event.service_id,
                            action_id: event.action_id,
                            intent_id: event.intent_id,
                            rules_revision: event.rules_revision,
                            started_at: event.intent_id.tick,
                            staff: event.staff.clone(),
                            active: true,
                        },
                    );
                }
                ServiceEventKind::Suspended | ServiceEventKind::Resumed => {
                    let claim = opening
                        .open
                        .get_mut(&event.actor)
                        .ok_or(WorldError::InvalidReservation)?;
                    claim.active = event.kind == ServiceEventKind::Resumed;
                    claim.staff = if claim.active {
                        event.staff.clone()
                    } else {
                        Vec::new()
                    };
                }
                ServiceEventKind::Completed | ServiceEventKind::Cancelled => {
                    opening
                        .open
                        .remove(&event.actor)
                        .ok_or(WorldError::InvalidReservation)?;
                }
            }
        }
        opening.events = u64::try_from(count)
            .ok()
            .and_then(|count| opening.events.checked_add(count))
            .ok_or(WorldError::Overflow)?;
        Ok(events)
    }

    pub(super) fn validate_services(&self) -> Result<(), WorldError> {
        let store = &self.service_store;
        if store.definitions.windows(2).any(|w| w[0].id >= w[1].id)
            || store
                .bindings
                .windows(2)
                .any(|w| (w[0].actor, w[0].action_id) >= (w[1].actor, w[1].action_id))
            || store
                .tick_use
                .windows(2)
                .any(|w| (w[0].service_id, w[0].tick) >= (w[1].service_id, w[1].tick))
            || store.definitions.iter().any(|d| {
                d.version != 1
                    || d.id.0 == 0
                    || d.capacity.concurrent == 0
                    || d.capacity.per_tick == 0
                    || d.allowed_action_ids.is_empty()
                    || d.allowed_action_ids.windows(2).any(|w| w[0] >= w[1])
                    || d.allowed_action_kinds.is_empty()
                    || d.allowed_action_kinds.windows(2).any(|w| w[0] >= w[1])
                    || d.staffing.eligible_staff.windows(2).any(|w| w[0] >= w[1])
                    || usize::from(d.staffing.minimum) > d.staffing.eligible_staff.len()
            })
        {
            return Err(WorldError::InvalidConfiguration);
        }
        for definition in &store.definitions {
            let Some(asset) = self.assets.asset(&definition.facility) else {
                return Err(WorldError::InvalidReference);
            };
            if !self
                .institutions
                .organizations
                .contains_key(&definition.owner)
                || asset.description().type_name != "facility"
                || asset
                    .description()
                    .metadata
                    .get("facility_kind")
                    .and_then(serde_json::Value::as_str)
                    .is_none_or(|kind| kind.trim().is_empty())
            {
                return Err(WorldError::InvalidReference);
            }
            if definition
                .staffing
                .eligible_staff
                .iter()
                .any(|staff| !self.people.contains_key(staff))
            {
                return Err(WorldError::InvalidReference);
            }
            for action in &definition.allowed_action_ids {
                let template = self.template(*action)?;
                if !definition.allowed_action_kinds.contains(&template.kind)
                    || !template.requires_freedom
                {
                    return Err(WorldError::InvalidConfiguration);
                }
            }
        }
        for binding in &store.bindings {
            if binding.version != 1
                || !self.people.contains_key(&binding.actor)
                || store.definition(binding.service_id).is_none()
                || !store
                    .definition(binding.service_id)
                    .is_some_and(|d| d.allowed_action_ids.contains(&binding.action_id))
                || self.template(binding.action_id).is_err()
                || !self.bindings.iter().any(|action| {
                    action.actor == binding.actor && action.action_id == binding.action_id
                })
            {
                return Err(WorldError::InvalidBinding);
            }
        }
        let mut occupied = BTreeSet::new();
        let mut active_per_service = BTreeMap::<ServiceId, u32>::new();
        let mut active_per_facility = BTreeMap::<AssetId, u32>::new();
        for (actor, claim) in &store.claims {
            let Some(pending) = self.pending.get(actor) else {
                return Err(WorldError::InvalidReservation);
            };
            let Some(definition) = store.definition(claim.service_id) else {
                return Err(WorldError::InvalidReservation);
            };
            if pending.suspended == claim.active
                || claim.action_id != pending.intent.action_id
                || claim.intent_id != pending.intent.intent_id
                || claim.rules_revision != pending.rules_revision
                || claim.started_at != claim.intent_id.tick
                || claim.intent_id.actor != *actor
                || claim.intent_id.action_id != claim.action_id
                || store
                    .binding(*actor, pending.intent.action_id)
                    .is_none_or(|binding| binding.service_id != claim.service_id)
                || (claim.active && claim.staff.len() != usize::from(definition.staffing.minimum))
                || (!claim.active && !claim.staff.is_empty())
                || (claim.active
                    && self.people.get(actor).is_none_or(|person| {
                        person.life != crate::people::LifeState::Alive
                            || matches!(
                                person.legal_status,
                                crate::people::LegalStatus::Detained { .. }
                            )
                    }))
                || (claim.active
                    && self.current_position(*actor)
                        != Some(super::CurrentPosition::KnownAt(definition.site)))
                || (claim.active
                    && self.assets.asset(&definition.facility).is_none_or(|asset| {
                        asset.owner() != definition.owner
                            || asset.location() != Some(definition.site)
                            || !self
                                .operations
                                .asset_roles
                                .iter()
                                .any(|(id, role, capacity)| {
                                    id == &definition.facility
                                        && *role == AssetRole::Facility
                                        && *capacity > 0
                                })
                    }))
                || (claim.active
                    && self.operation_receipts.iter().any(|receipt| {
                        receipt.request.tick <= self.tick
                            && self.tick < receipt.effective_end()
                            && receipt.request.assets.contains(&definition.facility)
                    }))
                || (claim.active
                    && claim.staff.iter().any(|staff| {
                        !definition.staffing.eligible_staff.contains(staff)
                            || self.current_position(*staff)
                                != Some(super::CurrentPosition::KnownAt(definition.site))
                            || !self.people.get(staff).is_some_and(|person| {
                                person.life == crate::people::LifeState::Alive
                                    && !matches!(
                                        person.legal_status,
                                        crate::people::LegalStatus::Detained { .. }
                                    )
                            })
                            || self.staff_is_occupied(*staff, *actor)
                    }))
            {
                return Err(WorldError::InvalidReservation);
            }
            for staff in &claim.staff {
                if !occupied.insert(*staff) || !self.people.contains_key(staff) || staff == actor {
                    return Err(WorldError::InvalidReservation);
                }
            }
            if claim.active {
                let count = active_per_service.entry(claim.service_id).or_default();
                *count = count.checked_add(1).ok_or(WorldError::Overflow)?;
                let facility_count = active_per_facility
                    .entry(definition.facility.clone())
                    .or_default();
                *facility_count = facility_count.checked_add(1).ok_or(WorldError::Overflow)?;
                let capacity = self
                    .operations
                    .asset_roles
                    .iter()
                    .find(|(id, role, _)| {
                        id == &definition.facility && *role == AssetRole::Facility
                    })
                    .map(|(_, _, capacity)| *capacity)
                    .ok_or(WorldError::InvalidReservation)?;
                if *facility_count > capacity {
                    return Err(WorldError::InvalidReservation);
                }
            }
        }
        for (actor, pending) in &self.pending {
            if store.binding(*actor, pending.intent.action_id).is_some()
                && !store.claims.contains_key(actor)
            {
                return Err(WorldError::InvalidReservation);
            }
        }
        if store.tick_use.iter().any(|entry| {
            entry.used == 0
                || entry.tick > self.tick
                || store
                    .definition(entry.service_id)
                    .is_none_or(|d| entry.used > d.capacity.per_tick)
        }) || active_per_service.iter().any(|(id, count)| {
            store
                .definition(*id)
                .is_none_or(|d| *count > d.capacity.concurrent)
        }) {
            return Err(WorldError::InvalidConfiguration);
        }
        // ADR-0007: stays in progress at the checkpoint boundary are carried
        // by its summary; the event replay resumes from them.
        let folded = self
            .checkpoint
            .as_ref()
            .map(|record| (&record.services, record.through_tick));
        if store.is_empty() {
            return if folded.is_none_or(|(opening, _)| opening.open.is_empty()) {
                Ok(())
            } else {
                Err(WorldError::InvalidReservation)
            };
        }
        if self.service_history_validated {
            return Ok(());
        }
        let mut event_state = BTreeMap::<
            PersonId,
            (
                ServiceId,
                u64,
                crate::people::IntentId,
                u64,
                bool,
                Vec<PersonId>,
            ),
        >::new();
        let mut historical_staff = BTreeMap::<PersonId, PersonId>::new();
        let mut active_service_count = BTreeMap::<ServiceId, u32>::new();
        let mut active_facility_count = BTreeMap::<AssetId, u32>::new();
        let mut admissions = BTreeMap::<(ServiceId, Tick), u32>::new();
        let mut admitted_intents = BTreeSet::new();
        let completed_receipts: BTreeSet<_> = self
            .receipts
            .iter()
            .map(|receipt| (receipt.intent.intent_id, receipt.rules_revision))
            .collect();
        let declaration_snapshot = self
            .rules_history
            .iter()
            .find(|snapshot| !snapshot.service_definitions.is_empty())
            .ok_or(WorldError::InvalidConfiguration)?;
        let mut facility_limits = BTreeMap::<AssetId, u32>::new();
        for definition in &declaration_snapshot.service_definitions {
            let capacity = declaration_snapshot
                .operations
                .asset_roles
                .iter()
                .find(|(asset, role, _)| {
                    asset == &definition.facility && *role == AssetRole::Facility
                })
                .map(|(_, _, capacity)| *capacity)
                .ok_or(WorldError::InvalidReference)?;
            facility_limits.insert(definition.facility.clone(), capacity);
        }
        if store.events.windows(2).any(|w| w[0].tick > w[1].tick) {
            return Err(WorldError::InvalidReservation);
        }
        if let Some((opening, through)) = folded {
            if store
                .events
                .first()
                .is_some_and(|event| event.tick <= through)
                || (opening.open.len() as u64) > opening.events
            {
                return Err(WorldError::InvalidReservation);
            }
            for (actor, claim) in &opening.open {
                let Some(definition) = store.definition(claim.service_id) else {
                    return Err(WorldError::InvalidReference);
                };
                if claim.intent_id.actor != *actor
                    || claim.intent_id.action_id != claim.action_id
                    || claim.started_at != claim.intent_id.tick
                    || claim.started_at > through
                    || !self.people.contains_key(actor)
                    || (claim.active
                        && claim.staff.len() < usize::from(definition.staffing.minimum))
                    || (!claim.active && !claim.staff.is_empty())
                    || claim.staff.windows(2).any(|w| w[0] >= w[1])
                    || claim.staff.iter().any(|staff| {
                        !definition.staffing.eligible_staff.contains(staff) || staff == actor
                    })
                    || !admitted_intents.insert(claim.intent_id)
                {
                    return Err(WorldError::InvalidReservation);
                }
                event_state.insert(
                    *actor,
                    (
                        claim.service_id,
                        claim.action_id,
                        claim.intent_id,
                        claim.rules_revision,
                        claim.active,
                        claim.staff.clone(),
                    ),
                );
                if !claim.active {
                    continue;
                }
                for staff in &claim.staff {
                    if historical_staff.insert(*staff, *actor).is_some() {
                        return Err(WorldError::InvalidReservation);
                    }
                }
                let active = active_service_count.entry(claim.service_id).or_default();
                *active = active.checked_add(1).ok_or(WorldError::Overflow)?;
                let facility_active = active_facility_count
                    .entry(definition.facility.clone())
                    .or_default();
                *facility_active = facility_active.checked_add(1).ok_or(WorldError::Overflow)?;
                if *active > definition.capacity.concurrent
                    || *facility_active
                        > *facility_limits
                            .get(&definition.facility)
                            .ok_or(WorldError::InvalidReference)?
                {
                    return Err(WorldError::InvalidReservation);
                }
            }
        }
        for event in &store.events {
            let Some(definition) = store.definition(event.service_id) else {
                return Err(WorldError::InvalidReference);
            };
            let snapshot = self.rule_snapshot(event.rules_revision)?;
            if event.action_id != event.intent_id.action_id
                || event.actor != event.intent_id.actor
                || event.intent_id.tick > event.tick
                || !snapshot.service_definitions.contains(definition)
                || !snapshot.service_bindings.iter().any(|binding| {
                    binding.actor == event.actor
                        && binding.action_id == event.action_id
                        && binding.service_id == event.service_id
                })
                || event.staff.len() < usize::from(definition.staffing.minimum)
                    && matches!(
                        event.kind,
                        ServiceEventKind::Admitted | ServiceEventKind::Resumed
                    )
                || definition.staffing.minimum == 0
                    && matches!(
                        event.kind,
                        ServiceEventKind::Admitted | ServiceEventKind::Resumed
                    )
                    && !event.staff.is_empty()
                || event.staff.iter().any(|staff| {
                    !definition.staffing.eligible_staff.contains(staff)
                        || !self.people.contains_key(staff)
                        || staff == &event.actor
                })
                || event.tick > self.tick
                || !self.people.contains_key(&event.actor)
                || event.staff.windows(2).any(|w| w[0] >= w[1])
            {
                return Err(WorldError::InvalidReference);
            }
            match event.kind {
                ServiceEventKind::Admitted => {
                    if event.tick != event.intent_id.tick
                        || !admitted_intents.insert(event.intent_id)
                    {
                        return Err(WorldError::InvalidReservation);
                    }
                    if event_state
                        .insert(
                            event.actor,
                            (
                                event.service_id,
                                event.action_id,
                                event.intent_id,
                                event.rules_revision,
                                true,
                                event.staff.clone(),
                            ),
                        )
                        .is_some()
                    {
                        return Err(WorldError::InvalidReservation);
                    }
                    let count = admissions
                        .entry((event.service_id, event.tick))
                        .or_default();
                    *count = count.checked_add(1).ok_or(WorldError::Overflow)?;
                    for staff in &event.staff {
                        if historical_staff.insert(*staff, event.actor).is_some() {
                            return Err(WorldError::InvalidReservation);
                        }
                    }
                    let active = active_service_count.entry(event.service_id).or_default();
                    *active = active.checked_add(1).ok_or(WorldError::Overflow)?;
                    if *active > definition.capacity.concurrent {
                        return Err(WorldError::InvalidReservation);
                    }
                    let facility_active = active_facility_count
                        .entry(definition.facility.clone())
                        .or_default();
                    *facility_active =
                        facility_active.checked_add(1).ok_or(WorldError::Overflow)?;
                    if *facility_active
                        > *facility_limits
                            .get(&definition.facility)
                            .ok_or(WorldError::InvalidReference)?
                    {
                        return Err(WorldError::InvalidReservation);
                    }
                }
                ServiceEventKind::Suspended => {
                    let Some(state) = event_state.get_mut(&event.actor) else {
                        return Err(WorldError::InvalidReservation);
                    };
                    if state.0 != event.service_id
                        || state.1 != event.action_id
                        || state.2 != event.intent_id
                        || state.3 != event.rules_revision
                        || !state.4
                        || state.5 != event.staff
                    {
                        return Err(WorldError::InvalidReservation);
                    }
                    for staff in &state.5 {
                        if historical_staff.remove(staff) != Some(event.actor) {
                            return Err(WorldError::InvalidReservation);
                        }
                    }
                    let count = active_service_count
                        .get_mut(&event.service_id)
                        .ok_or(WorldError::InvalidReservation)?;
                    *count = count.checked_sub(1).ok_or(WorldError::InvalidReservation)?;
                    let count = active_facility_count
                        .get_mut(&definition.facility)
                        .ok_or(WorldError::InvalidReservation)?;
                    *count = count.checked_sub(1).ok_or(WorldError::InvalidReservation)?;
                    state.4 = false;
                    state.5.clear();
                }
                ServiceEventKind::Resumed => {
                    let Some(state) = event_state.get_mut(&event.actor) else {
                        return Err(WorldError::InvalidReservation);
                    };
                    if state.0 != event.service_id
                        || state.1 != event.action_id
                        || state.2 != event.intent_id
                        || state.3 != event.rules_revision
                        || state.4
                    {
                        return Err(WorldError::InvalidReservation);
                    }
                    let count = admissions
                        .entry((event.service_id, event.tick))
                        .or_default();
                    *count = count.checked_add(1).ok_or(WorldError::Overflow)?;
                    for staff in &event.staff {
                        if historical_staff.insert(*staff, event.actor).is_some() {
                            return Err(WorldError::InvalidReservation);
                        }
                    }
                    let active = active_service_count.entry(event.service_id).or_default();
                    *active = active.checked_add(1).ok_or(WorldError::Overflow)?;
                    if *active > definition.capacity.concurrent {
                        return Err(WorldError::InvalidReservation);
                    }
                    let facility_active = active_facility_count
                        .entry(definition.facility.clone())
                        .or_default();
                    *facility_active =
                        facility_active.checked_add(1).ok_or(WorldError::Overflow)?;
                    if *facility_active
                        > *facility_limits
                            .get(&definition.facility)
                            .ok_or(WorldError::InvalidReference)?
                    {
                        return Err(WorldError::InvalidReservation);
                    }
                    state.4 = true;
                    state.5 = event.staff.clone();
                }
                ServiceEventKind::Completed | ServiceEventKind::Cancelled => {
                    let Some(state) = event_state.remove(&event.actor) else {
                        return Err(WorldError::InvalidReservation);
                    };
                    if state.0 != event.service_id
                        || state.1 != event.action_id
                        || state.2 != event.intent_id
                        || state.3 != event.rules_revision
                        || (event.kind == ServiceEventKind::Completed && !state.4)
                        || state.5 != event.staff
                    {
                        return Err(WorldError::InvalidReservation);
                    }
                    if state.4 {
                        for staff in &state.5 {
                            if historical_staff.remove(staff) != Some(event.actor) {
                                return Err(WorldError::InvalidReservation);
                            }
                        }
                        let count = active_service_count
                            .get_mut(&event.service_id)
                            .ok_or(WorldError::InvalidReservation)?;
                        *count = count.checked_sub(1).ok_or(WorldError::InvalidReservation)?;
                        let count = active_facility_count
                            .get_mut(&definition.facility)
                            .ok_or(WorldError::InvalidReservation)?;
                        *count = count.checked_sub(1).ok_or(WorldError::InvalidReservation)?;
                    }
                    if event.kind == ServiceEventKind::Completed
                        && !completed_receipts.contains(&(event.intent_id, event.rules_revision))
                    {
                        return Err(WorldError::InvalidReceipt);
                    }
                }
            }
        }
        if store.claims.iter().any(|(actor, claim)| {
            event_state.get(actor)
                != Some(&(
                    claim.service_id,
                    claim.action_id,
                    claim.intent_id,
                    claim.rules_revision,
                    claim.active,
                    claim.staff.clone(),
                ))
        }) || event_state
            .keys()
            .any(|actor| !store.claims.contains_key(actor))
        {
            return Err(WorldError::InvalidReservation);
        }
        // Admissions at or before the boundary were counted when their
        // events were folded; only the kept ticks can be recounted.
        let kept = |tick: Tick| folded.is_none_or(|(_, through)| tick > through);
        if admissions.iter().any(|((id, tick), count)| {
            store
                .tick_use
                .iter()
                .find(|entry| entry.service_id == *id && entry.tick == *tick)
                .is_none_or(|entry| entry.used != *count)
        }) || store.tick_use.iter().any(|entry| {
            kept(entry.tick) && admissions.get(&(entry.service_id, entry.tick)) != Some(&entry.used)
        }) {
            return Err(WorldError::InvalidReservation);
        }
        Ok(())
    }
}
