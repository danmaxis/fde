//! Deposition: a holder is put out of an office by force, and somebody named
//! may take the seat. The host decides that it happens, to whom and for
//! whom; core checks the seat and the successor, keeps a receipt and replays
//! it with every other cause of an office changing. Membership, legal
//! status and everything else of the deposed are untouched.

use serde::{Deserialize, Serialize};

use fde_types::{OfficeId, OrganizationId, PersonId, Tick};

use super::{World, WorldError};
use crate::institutions::AssignmentEndReason;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeposeInput {
    pub input_id: String,
    pub subject: PersonId,
    pub organization: OrganizationId,
    pub office: OfficeId,
    /// Who takes the seat; nobody leaves it vacant.
    pub successor: Option<PersonId>,
    pub observed_at: Tick,
    pub source: String,
    pub proof: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeposeReceipt {
    /// 1-based and contiguous in `World::deposition_receipts()`.
    pub sequence: u64,
    pub input: DeposeInput,
    /// Where it sits in the institutions' shared history.
    pub phase_history_index: usize,
}

const PHASE: &str = "world_deposition_phase:";

fn marker(receipt: &DeposeReceipt) -> String {
    let input = &receipt.input;
    format!(
        "{PHASE}{}:{}:{}:{}:{}:{}",
        receipt.sequence,
        input.organization.0,
        input.office.0,
        input.subject.0,
        input.successor.map_or(0, |person| person.0),
        input.observed_at.get()
    )
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DeposeStore {
    receipts: Vec<DeposeReceipt>,
}

impl DeposeStore {
    pub(super) fn is_empty(&self) -> bool {
        self.receipts.is_empty()
    }
}

impl World {
    pub fn deposition_receipts(&self) -> &[DeposeReceipt] {
        &self.deposition_journal.receipts
    }

    /// `subject` no longer holds `office` of `organization` from this tick,
    /// and `successor`, a living, free member who may hold it, does. An
    /// exact retry returns the first receipt.
    pub fn record_deposition(&mut self, input: DeposeInput) -> Result<DeposeReceipt, WorldError> {
        if let Some(receipt) = self
            .deposition_receipts()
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
            if !world.people.contains_key(&input.subject) {
                return Err(WorldError::MissingPerson(input.subject));
            }
            let eligibility = world.eligibility();
            let successor = match input.successor {
                Some(person) => Some(
                    eligibility
                        .iter()
                        .find(|row| row.person == person)
                        .ok_or(WorldError::MissingPerson(person))?,
                ),
                None => None,
            };
            let tick = world.tick;
            world
                .institutions
                .organizations
                .get_mut(&input.organization)
                .ok_or(WorldError::MissingOrganization(input.organization))?
                .depose(input.office, input.subject, tick, successor)
                .map_err(|_| WorldError::InvalidReference)?;
            let sequence = u64::try_from(world.deposition_journal.receipts.len())
                .ok()
                .and_then(|count| count.checked_add(1))
                .ok_or(WorldError::Overflow)?;
            let receipt = DeposeReceipt {
                sequence,
                input,
                phase_history_index: world.institutions.history.len(),
            };
            world.institutions.history.push(marker(&receipt));
            world.deposition_journal.receipts.push(receipt.clone());
            Ok(receipt)
        })
    }

    /// The deposition recorded at `phase` of the shared history.
    pub(super) fn deposition_at_phase(&self, phase: usize) -> Option<&DeposeReceipt> {
        self.deposition_receipts()
            .iter()
            .find(|receipt| receipt.phase_history_index == phase)
    }

    /// Every receipt names a seat that ended by force at its tick and, where
    /// it names a successor, one that began then; in order.
    pub(super) fn validate_depositions(&self) -> Result<(), WorldError> {
        let mut last = Tick::ZERO;
        let mut position = None;
        let markers = self
            .institutions
            .history
            .iter()
            .filter(|entry| entry.starts_with(PHASE))
            .count();
        if markers != self.deposition_receipts().len() {
            return Err(WorldError::InvalidReceipt);
        }
        let mut ids = std::collections::BTreeSet::new();
        for (index, receipt) in self.deposition_receipts().iter().enumerate() {
            let input = &receipt.input;
            // The office may have gone to another organization since.
            let (owner, id) = self.office_now(
                input.organization,
                input.office,
                receipt.phase_history_index,
            )?;
            let office = self
                .institutions
                .organizations
                .get(&owner)
                .and_then(|organization| {
                    organization.offices.iter().find(|office| office.id == id)
                });
            let ended = office.is_some_and(|office| {
                office.history.iter().any(|seat| {
                    seat.person == input.subject
                        && seat.end == Some(input.observed_at)
                        && seat.end_reason == Some(AssignmentEndReason::Deposed)
                })
            });
            let seated = input.successor.is_none_or(|successor| {
                office.is_some_and(|office| {
                    office.titular.iter().chain(&office.history).any(|seat| {
                        seat.person == successor
                            && seat.start == input.observed_at
                            && !seat.temporary
                    })
                })
            });
            if receipt.sequence != index as u64 + 1
                || input.observed_at < last
                || input.observed_at > self.tick
                || position.is_some_and(|before| before >= receipt.phase_history_index)
                || self.institutions.history.get(receipt.phase_history_index)
                    != Some(&marker(receipt))
                || input.input_id.trim().is_empty()
                || input.source.trim().is_empty()
                || input.proof.trim().is_empty()
                || !ids.insert(input.input_id.as_str())
                || !self.people.contains_key(&input.subject)
                || !ended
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
