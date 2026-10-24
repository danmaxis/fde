//! Already resolved, confirmed host observations and their institutional effects.
//! Authentication and source authority belong to the host; provenance here is
//! an audit requirement, not cryptographic verification.
use std::collections::{BTreeMap, BTreeSet};

use fde_types::{OfficeId, PersonId, Tick};
use serde::{Deserialize, Serialize};

use super::{World, WorldError};
use crate::{
    institutions::{Assignment, AssignmentEndReason, Eligibility, Organization},
    people::{LegalStatus, LifeState},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LifeChange {
    Detained,
    Released,
    Dead,
}

/// Input supplied only after the host has resolved authority and confirmation.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StatusObservation {
    pub input_id: String,
    pub subject: PersonId,
    pub observed_at: Tick,
    pub change: LifeChange,
    pub source: String,
    pub proof: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct StatusEvent {
    input_id: String,
    changed: bool,
    #[serde(default, deserialize_with = "super::explicit_group_ids")]
    existing_internal_group_ids: Option<BTreeSet<u64>>,
    /// World split receipts already recorded before this observation. Absent
    /// in legacy snapshots, which predate splits and therefore read as zero.
    #[serde(default)]
    existing_split_receipts: Option<usize>,
    /// Operation receipts and lifecycle journal entries already recorded
    /// before this observation. Absent in snapshots that predate operation
    /// interruption; such events cannot order same-tick operation facts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    existing_operation_receipts: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    existing_lifecycle_entries: Option<usize>,
}

/// Read-only view of one status event for operation interruption ordering.
pub(super) struct StatusFact {
    pub index: usize,
    pub changed: bool,
    pub person: PersonId,
    pub change: LifeChange,
    pub at: Tick,
    pub receipts_before: Option<usize>,
    pub lifecycle_before: Option<usize>,
    pub splits_before: usize,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(super) struct StatusStore {
    observations: BTreeMap<String, StatusObservation>,
    events: Vec<StatusEvent>,
}

impl StatusStore {
    pub(super) fn prepare_group_witnesses(
        &mut self,
        bootstrap: &BTreeSet<u64>,
        tracked_groups: bool,
    ) -> Result<(), WorldError> {
        for event in &mut self.events {
            if event.existing_internal_group_ids.is_none() {
                if tracked_groups {
                    return Err(WorldError::InvalidObservation);
                }
                event.existing_internal_group_ids = Some(bootstrap.clone());
            }
        }
        Ok(())
    }
}

impl World {
    pub(super) fn group_id_matches_status_history(&self, id: u64, created_at: Tick) -> bool {
        self.status.events.iter().all(|event| {
            let Some(groups) = &event.existing_internal_group_ids else {
                return false;
            };
            let Some(input) = self.status.observations.get(&event.input_id) else {
                return false;
            };
            if groups.contains(&id) {
                created_at <= input.observed_at
            } else {
                input.observed_at <= created_at
            }
        })
    }

    pub(super) fn group_person_availability(
        &self,
        person: PersonId,
        group: u64,
        created_at: Tick,
    ) -> Option<(bool, bool)> {
        let current = self.people.get(&person)?;
        let mut alive = current.life == LifeState::Alive;
        let mut detained = matches!(current.legal_status, LegalStatus::Detained { .. });
        for event in self
            .status
            .events
            .iter()
            .rev()
            .filter(|event| event.changed)
        {
            let input = self.status.observations.get(&event.input_id)?;
            if input.subject == person {
                match input.change {
                    LifeChange::Dead => alive = true,
                    LifeChange::Detained => detained = false,
                    LifeChange::Released => detained = true,
                }
            }
        }
        for event in self.status.events.iter().filter(|event| event.changed) {
            let input = self.status.observations.get(&event.input_id)?;
            let groups = event.existing_internal_group_ids.as_ref()?;
            let before_creation = input.observed_at < created_at
                || (input.observed_at == created_at && !groups.contains(&group));
            if input.subject == person && before_creation {
                match input.change {
                    LifeChange::Dead => alive = false,
                    LifeChange::Detained => detained = true,
                    LifeChange::Released => detained = false,
                }
            }
        }
        Some((alive, detained))
    }

    /// Observation ticks with their split-receipt witnesses, in event order.
    pub(super) fn status_split_witnesses(&self) -> Vec<(Tick, Option<usize>)> {
        self.status
            .events
            .iter()
            .filter_map(|event| {
                let input = self.status.observations.get(&event.input_id)?;
                Some((input.observed_at, event.existing_split_receipts))
            })
            .collect()
    }

    /// Life/custody of `person` just before split receipt `index` (at `tick`),
    /// rebuilt from status history like `group_person_availability`. An
    /// observation at the split tick precedes the split iff the receipt did
    /// not yet exist when it was recorded.
    pub(super) fn split_person_availability(
        &self,
        person: PersonId,
        index: usize,
        tick: Tick,
    ) -> Option<(bool, bool)> {
        let current = self.people.get(&person)?;
        let mut alive = current.life == LifeState::Alive;
        let mut detained = matches!(current.legal_status, LegalStatus::Detained { .. });
        for event in self
            .status
            .events
            .iter()
            .rev()
            .filter(|event| event.changed)
        {
            let input = self.status.observations.get(&event.input_id)?;
            if input.subject == person {
                match input.change {
                    LifeChange::Dead => alive = true,
                    LifeChange::Detained => detained = false,
                    LifeChange::Released => detained = true,
                }
            }
        }
        for event in self.status.events.iter().filter(|event| event.changed) {
            let input = self.status.observations.get(&event.input_id)?;
            let before_split = input.observed_at < tick
                || (input.observed_at == tick
                    && index >= event.existing_split_receipts.unwrap_or(0));
            if input.subject == person && before_split {
                match input.change {
                    LifeChange::Dead => alive = false,
                    LifeChange::Detained => detained = true,
                    LifeChange::Released => detained = false,
                }
            }
        }
        Some((alive, detained))
    }

    pub(super) fn status_facts(&self) -> Result<Vec<StatusFact>, WorldError> {
        self.status
            .events
            .iter()
            .enumerate()
            .map(|(index, event)| {
                let input = self
                    .status
                    .observations
                    .get(&event.input_id)
                    .ok_or(WorldError::InvalidObservation)?;
                Ok(StatusFact {
                    index,
                    changed: event.changed,
                    person: input.subject,
                    change: input.change,
                    at: input.observed_at,
                    receipts_before: event.existing_operation_receipts,
                    lifecycle_before: event.existing_lifecycle_entries,
                    splits_before: event.existing_split_receipts.unwrap_or(0),
                })
            })
            .collect()
    }

    pub(super) fn status_observation(&self, input_id: &str) -> Option<&StatusObservation> {
        self.status.observations.get(input_id)
    }

    pub(super) fn status_was_detained_at(&self, subject: PersonId, at: Tick) -> bool {
        self.status
            .events
            .iter()
            .filter_map(|event| {
                let observation = self.status.observations.get(&event.input_id)?;
                (observation.subject == subject && observation.observed_at <= at)
                    .then_some(observation)
            })
            .next_back()
            .is_some_and(|observation| observation.change == LifeChange::Detained)
    }

    pub(super) fn eligibility(&self) -> Vec<Eligibility> {
        self.people
            .values()
            .map(|person| Eligibility {
                person: person.id,
                alive: person.life == LifeState::Alive,
                in_custody: matches!(person.legal_status, LegalStatus::Detained { .. }),
                skills: self
                    .actors
                    .get(&person.id)
                    .map(|binding| {
                        binding
                            .skills
                            .iter()
                            .filter(|(_, level)| **level > 0)
                            .map(|(skill, _)| skill.clone())
                            .collect()
                    })
                    .unwrap_or_default(),
                support: person
                    .relations
                    .membership
                    .map(|organization| (i32::from(person.reputation(organization)) + 100) / 2)
                    .unwrap_or(0),
                member_of: person.relations.membership.into_iter().collect(),
            })
            .collect()
    }

    pub(super) fn validate_status(&self) -> Result<(), WorldError> {
        let mut seen = BTreeSet::new();
        let mut latest = BTreeMap::<PersonId, &StatusObservation>::new();
        let mut last_tick = Tick::ZERO;
        let final_groups: BTreeSet<_> = self.institutions.internal_groups.keys().copied().collect();
        let mut prior_groups = BTreeSet::new();
        for event in &self.status.events {
            let groups = event
                .existing_internal_group_ids
                .as_ref()
                .ok_or(WorldError::InvalidObservation)?;
            if !prior_groups.is_subset(groups) || !groups.is_subset(&final_groups) {
                return Err(WorldError::InvalidObservation);
            }
            prior_groups = groups.clone();
            let input = self
                .status
                .observations
                .get(&event.input_id)
                .ok_or(WorldError::InvalidObservation)?;
            if !seen.insert(&event.input_id)
                || input.input_id != event.input_id
                || input.input_id.trim().is_empty()
                || input.source.trim().is_empty()
                || input.proof.trim().is_empty()
                || input.observed_at > self.tick
                || input.observed_at < last_tick
                || !self.people.contains_key(&input.subject)
            {
                return Err(WorldError::InvalidObservation);
            }
            if let Some(previous) = latest.insert(input.subject, input) {
                if previous.change == LifeChange::Dead && input.change != LifeChange::Dead {
                    return Err(WorldError::InvalidObservation);
                }
                if input.change == previous.change && event.changed {
                    return Err(WorldError::InvalidObservation);
                }
            }
            last_tick = input.observed_at;
        }
        if seen.len() != self.status.observations.len() {
            return Err(WorldError::InvalidObservation);
        }
        for (id, observation) in latest {
            let person = &self.people[&id];
            let valid = match observation.change {
                LifeChange::Dead => {
                    matches!(person.life, LifeState::Dead { at } if at <= observation.observed_at)
                }
                LifeChange::Detained => {
                    person.life == LifeState::Alive
                        && matches!(person.legal_status, LegalStatus::Detained { since } if since <= observation.observed_at)
                }
                LifeChange::Released => {
                    person.life == LifeState::Alive
                        && !matches!(person.legal_status, LegalStatus::Detained { .. })
                }
            };
            if !valid {
                return Err(WorldError::InvalidObservation);
            }
        }
        Ok(())
    }

    /// Returns false for exact replay or an already true life/custody fact.
    /// New observations must belong to the current canonical World tick.
    pub fn apply_status(&mut self, observation: StatusObservation) -> Result<bool, WorldError> {
        if let Some(previous) = self.status.observations.get(&observation.input_id) {
            return if *previous == observation {
                Ok(false)
            } else {
                Err(WorldError::ConflictingInput)
            };
        }
        self.transaction(|candidate| candidate.apply_status_inner(observation))
    }

    pub(super) fn apply_status_inner(
        &mut self,
        observation: StatusObservation,
    ) -> Result<bool, WorldError> {
        if observation.observed_at != self.tick
            || observation.input_id.trim().is_empty()
            || observation.source.trim().is_empty()
            || observation.proof.trim().is_empty()
        {
            return Err(WorldError::InvalidObservation);
        }
        let existing_internal_group_ids =
            Some(self.institutions.internal_groups.keys().copied().collect());
        let person = self
            .people
            .get_mut(&observation.subject)
            .ok_or(WorldError::MissingPerson(observation.subject))?;
        let changed = match observation.change {
            LifeChange::Dead if matches!(person.life, LifeState::Dead { .. }) => false,
            LifeChange::Dead => {
                person.die(self.tick).map_err(WorldError::People)?;
                true
            }
            LifeChange::Detained | LifeChange::Released if person.life != LifeState::Alive => {
                return Err(WorldError::InvalidObservation);
            }
            LifeChange::Detained if matches!(person.legal_status, LegalStatus::Detained { .. }) => {
                false
            }
            LifeChange::Detained => {
                person.detain(self.tick).map_err(WorldError::People)?;
                true
            }
            LifeChange::Released
                if !matches!(person.legal_status, LegalStatus::Detained { .. }) =>
            {
                false
            }
            LifeChange::Released => {
                person.release(self.tick).map_err(WorldError::People)?;
                true
            }
        };
        if changed {
            let terminal = observation.change == LifeChange::Dead;
            self.interrupt_action_after_status(observation.subject, terminal)?;
            if observation.change != LifeChange::Released {
                self.interrupt_travel_after_status(observation.subject, &observation.input_id)?;
            }
            if observation.change != LifeChange::Released {
                self.apply_office_availability(observation.subject, terminal)?;
            }
            if observation.change == LifeChange::Released {
                self.restore_pending_case_assignments(observation.subject, &observation.input_id)?;
            }
        }
        self.status.events.push(StatusEvent {
            input_id: observation.input_id.clone(),
            changed,
            existing_internal_group_ids,
            existing_split_receipts: Some(self.split_receipts.len()),
            existing_operation_receipts: Some(self.operation_receipts.len()),
            existing_lifecycle_entries: Some(self.lifecycle_journal.len()),
        });
        let witness =
            u64::try_from(self.status.events.len() - 1).map_err(|_| WorldError::Overflow)?;
        let (subject, change) = (observation.subject, observation.change);
        self.status
            .observations
            .insert(observation.input_id.clone(), observation);
        if changed {
            self.interrupt_operations_after_status(subject, change, witness);
        }
        Ok(changed)
    }

    fn apply_office_availability(
        &mut self,
        person: PersonId,
        terminal: bool,
    ) -> Result<(), WorldError> {
        let eligibility = self.eligibility();
        for organization in self.institutions.organizations.values_mut() {
            let mut uncovered = BTreeSet::new();
            for office in &mut organization.offices {
                for assignment in &mut office.acting {
                    if assignment.person == person && assignment.end.is_none() {
                        assignment.end = Some(self.tick);
                        assignment.end_reason = Some(if terminal {
                            AssignmentEndReason::Death
                        } else {
                            AssignmentEndReason::TemporaryServiceEnded
                        });
                        office.history.push(assignment.clone());
                        uncovered.insert(office.id);
                    }
                }
            }
            let titular: Vec<_> = organization
                .offices
                .iter()
                .filter(|office| {
                    office
                        .titular
                        .iter()
                        .any(|assignment| assignment.person == person && assignment.end.is_none())
                })
                .map(|office| office.id)
                .collect();
            if terminal {
                for office_id in titular {
                    // A permanent successor replaces the existing acting cover.
                    let office = organization
                        .offices
                        .iter_mut()
                        .find(|office| office.id == office_id)
                        .expect("known office");
                    for assignment in &mut office.acting {
                        if assignment.end.is_none() {
                            assignment.end = Some(self.tick);
                            assignment.end_reason =
                                Some(AssignmentEndReason::TemporaryServiceEnded);
                            office.history.push(assignment.clone());
                        }
                    }
                    organization
                        .succession(office_id, person, self.tick, &eligibility)
                        .map_err(WorldError::Institution)?;
                }
            } else if !titular.is_empty() {
                organization
                    .suspend(person, self.tick, &eligibility)
                    .map_err(WorldError::Institution)?;
            }
            for office in uncovered {
                Self::restore_acting_cover(organization, office, self.tick, &eligibility);
            }
        }
        Ok(())
    }

    fn restore_acting_cover(
        organization: &mut Organization,
        office_id: OfficeId,
        tick: Tick,
        eligibility: &[Eligibility],
    ) {
        let members: BTreeSet<_> = organization
            .members
            .iter()
            .filter(|member| member.left.is_none() && member.joined <= tick)
            .map(|member| member.person)
            .collect();
        let office = organization
            .offices
            .iter_mut()
            .find(|office| office.id == office_id)
            .expect("known office");
        let eligible = |person| {
            eligibility.iter().any(|candidate| {
                candidate.person == person
                    && members.contains(&person)
                    && candidate.can_hold(organization.id, &office.required_skills)
            })
        };
        if office.titular.iter().any(|assignment| {
            assignment.end.is_none() && !assignment.suspended && eligible(assignment.person)
        }) || office.acting.iter().any(|assignment| {
            assignment.end.is_none() && !assignment.suspended && eligible(assignment.person)
        }) || !office
            .titular
            .iter()
            .any(|assignment| assignment.end.is_none() && assignment.suspended)
        {
            return;
        }
        if let Some(person) = eligibility
            .iter()
            .filter(|candidate| {
                eligible(candidate.person)
                    && !office.titular.iter().any(|assignment| {
                        assignment.person == candidate.person && assignment.end.is_none()
                    })
            })
            .map(|candidate| candidate.person)
            .min()
        {
            office.acting.push(Assignment {
                person,
                start: tick,
                end: None,
                temporary: true,
                suspended: false,
                end_reason: None,
            });
            office
                .acting
                .sort_by_key(|assignment| (assignment.person, assignment.start));
            organization.history.push(format!(
                "acting_cover:{}:{}:{}",
                office_id.0,
                person.0,
                tick.get()
            ));
        }
    }
}
