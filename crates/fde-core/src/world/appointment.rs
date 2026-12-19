//! Appointment to a vacant office. The host chooses whom; core checks that
//! the seat is free and that the person may hold it, and keeps a receipt.
//! Succession on death or departure stays core's own (FDE-04 § 3).

use serde::{Deserialize, Serialize};

use fde_types::{OfficeId, OrganizationId, PersonId, Tick};

use super::{World, WorldError};

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppointInput {
    pub input_id: String,
    pub subject: PersonId,
    pub organization: OrganizationId,
    pub office: OfficeId,
    pub observed_at: Tick,
    pub source: String,
    pub proof: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppointReceipt {
    /// 1-based and contiguous in `World::appointment_receipts()`.
    pub sequence: u64,
    pub input: AppointInput,
    /// Where the appointment sits in the institutions' shared history, so
    /// that the offices can be replayed in order with every other cause.
    pub phase_history_index: usize,
}

const PHASE: &str = "world_appointment_phase:";

fn marker(receipt: &AppointReceipt) -> String {
    let input = &receipt.input;
    format!(
        "{PHASE}{}:{}:{}:{}:{}",
        receipt.sequence,
        input.organization.0,
        input.office.0,
        input.subject.0,
        input.observed_at.get()
    )
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AppointStore {
    receipts: Vec<AppointReceipt>,
}

impl AppointStore {
    pub(super) fn is_empty(&self) -> bool {
        self.receipts.is_empty()
    }
}

impl World {
    pub fn appointment_receipts(&self) -> &[AppointReceipt] {
        &self.appointment_journal.receipts
    }

    /// The living, free member `subject` of `organization` holds its
    /// `office` from this tick, where the office has a seat free and the
    /// person the skills it asks. An exact retry returns the first receipt.
    pub fn record_appointment(
        &mut self,
        input: AppointInput,
    ) -> Result<AppointReceipt, WorldError> {
        if let Some(receipt) = self
            .appointment_receipts()
            .iter()
            .find(|receipt| receipt.input.input_id == input.input_id)
        {
            return if receipt.input == input {
                Ok(receipt.clone())
            } else {
                Err(WorldError::ConflictingInput)
            };
        }
        self.transaction(|world| {
            if input.observed_at != world.tick
                || input.input_id.trim().is_empty()
                || input.source.trim().is_empty()
                || input.proof.trim().is_empty()
            {
                return Err(WorldError::InvalidObservation);
            }
            let eligibility = world
                .eligibility()
                .into_iter()
                .find(|row| row.person == input.subject)
                .ok_or(WorldError::MissingPerson(input.subject))?;
            let tick = world.tick;
            world
                .institutions
                .organizations
                .get_mut(&input.organization)
                .ok_or(WorldError::MissingOrganization(input.organization))?
                .assign(input.office, &eligibility, tick, false)
                .map_err(|_| WorldError::InvalidReference)?;
            let sequence = u64::try_from(world.appointment_journal.receipts.len())
                .ok()
                .and_then(|count| count.checked_add(1))
                .ok_or(WorldError::Overflow)?;
            let receipt = AppointReceipt {
                sequence,
                input,
                phase_history_index: world.institutions.history.len(),
            };
            world.institutions.history.push(marker(&receipt));
            world.appointment_journal.receipts.push(receipt.clone());
            Ok(receipt)
        })
    }

    /// The appointment recorded at `phase` of the shared history.
    pub(super) fn appointment_at_phase(&self, phase: usize) -> Option<&AppointReceipt> {
        self.appointment_receipts()
            .iter()
            .find(|receipt| receipt.phase_history_index == phase)
    }

    /// Every receipt names a titular seat that began at its tick, in order.
    pub(super) fn validate_appointments(&self) -> Result<(), WorldError> {
        let mut last = Tick::ZERO;
        let mut position = None;
        let markers = self
            .institutions
            .history
            .iter()
            .filter(|entry| entry.starts_with(PHASE))
            .count();
        if markers != self.appointment_receipts().len() {
            return Err(WorldError::InvalidReceipt);
        }
        let mut ids = std::collections::BTreeSet::new();
        for (index, receipt) in self.appointment_receipts().iter().enumerate() {
            let input = &receipt.input;
            // The office may have gone to another organization since.
            let (owner, id) = self.office_now(
                input.organization,
                input.office,
                receipt.phase_history_index,
            )?;
            let seated = self
                .institutions
                .organizations
                .get(&owner)
                .and_then(|organization| organization.offices.iter().find(|office| office.id == id))
                .is_some_and(|office| {
                    office.titular.iter().chain(&office.history).any(|seat| {
                        seat.person == input.subject
                            && seat.start == input.observed_at
                            && !seat.temporary
                    })
                });
            if receipt.sequence != index as u64 + 1
                || input.observed_at < last
                || position.is_some_and(|before| before >= receipt.phase_history_index)
                || self.institutions.history.get(receipt.phase_history_index)
                    != Some(&marker(receipt))
                || input.observed_at > self.tick
                || input.input_id.trim().is_empty()
                || input.source.trim().is_empty()
                || input.proof.trim().is_empty()
                || !ids.insert(input.input_id.as_str())
                || !self.people.contains_key(&input.subject)
                || !seated
            {
                return Err(WorldError::InvalidReceipt);
            }
            last = input.observed_at;
            position = Some(receipt.phase_history_index);
        }
        Ok(())
    }
}
