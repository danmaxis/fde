//! A person with no organization joins one. The host has already resolved who
//! may join what; core records the membership and keeps the receipt.
use fde_types::{OrganizationId, PersonId, Tick};
use serde::{Deserialize, Serialize};

use super::{World, WorldError};
use crate::people::{FULL_LOYALTY, LifeState};

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JoinInput {
    pub input_id: String,
    pub subject: PersonId,
    pub organization: OrganizationId,
    pub observed_at: Tick,
    pub source: String,
    pub proof: String,
    /// What they feel for it from the start, 0 to 100; absent, the
    /// ordinary full. The host decides.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loyalty: Option<u8>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JoinReceipt {
    pub sequence: u64,
    pub input: JoinInput,
    /// Where the joining sits among the other changes of membership.
    pub lifecycle_entries_before: usize,
    pub split_receipts_before: usize,
    pub departures_before: usize,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct JoinStore {
    receipts: Vec<JoinReceipt>,
}

impl JoinStore {
    pub(super) fn is_empty(&self) -> bool {
        self.receipts.is_empty()
    }
}

impl World {
    pub fn join_receipts(&self) -> &[JoinReceipt] {
        &self.join_journal.receipts
    }

    /// The living, unfactioned `subject` becomes a member of `organization`
    /// from this tick. An exact retry returns the first receipt.
    pub fn record_joining(&mut self, input: JoinInput) -> Result<JoinReceipt, WorldError> {
        if let Some(receipt) = self
            .join_receipts()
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
                || input.loyalty.is_some_and(|loyalty| loyalty > FULL_LOYALTY)
            {
                return Err(WorldError::InvalidObservation);
            }
            let person = world
                .people
                .get(&input.subject)
                .ok_or(WorldError::MissingPerson(input.subject))?;
            // Nobody has the hidden side of a group as their own.
            if person.life != LifeState::Alive
                || person.relations.membership.is_some()
                || world.bound_to(input.organization).is_some()
            {
                return Err(WorldError::InvalidReference);
            }
            world
                .institutions
                .organizations
                .get_mut(&input.organization)
                .ok_or(WorldError::MissingOrganization(input.organization))?
                .add_member(input.subject, world.tick)
                .map_err(|_| WorldError::InvalidReference)?;
            let relations = &mut world
                .people
                .get_mut(&input.subject)
                .ok_or(WorldError::MissingPerson(input.subject))?
                .relations;
            relations.membership = Some(input.organization);
            // A membership begins at what the host passes, unseen.
            relations.loyalty = input.loyalty.unwrap_or(FULL_LOYALTY);
            relations.seen.clear();
            let sequence = u64::try_from(world.join_journal.receipts.len())
                .ok()
                .and_then(|count| count.checked_add(1))
                .ok_or(WorldError::Overflow)?;
            let receipt = JoinReceipt {
                sequence,
                input,
                lifecycle_entries_before: world.lifecycle_journal.len(),
                split_receipts_before: world.split_receipts.len(),
                departures_before: world.departure_receipts().len(),
            };
            world.join_journal.receipts.push(receipt.clone());
            Ok(receipt)
        })
    }

    /// Every receipt names a membership that began at its tick, in order.
    pub(super) fn validate_joinings(&self) -> Result<(), WorldError> {
        let mut last = Tick::ZERO;
        let mut position = (0, 0, 0);
        let mut ids = std::collections::BTreeSet::new();
        let departures = self.departure_receipts();
        for (index, receipt) in self.join_receipts().iter().enumerate() {
            let input = &receipt.input;
            let here = (
                receipt.lifecycle_entries_before,
                receipt.split_receipts_before,
                receipt.departures_before,
            );
            // Departures recorded before the joining are not later than it,
            // and those recorded after are not earlier.
            let ordered = here >= position
                && here.0 <= self.lifecycle_journal.len()
                && here.1 <= self.split_receipts.len()
                && here.2 <= departures.len()
                && departures.iter().enumerate().all(|(at, departure)| {
                    if at < here.2 {
                        departure.input.observed_at <= input.observed_at
                            && departure.lifecycle_entries_before <= here.0
                            && departure.split_receipts_before <= here.1
                    } else {
                        departure.input.observed_at >= input.observed_at
                            && departure.lifecycle_entries_before >= here.0
                            && departure.split_receipts_before >= here.1
                    }
                });
            position = here;
            let recorded =
                self.institutions
                    .organizations
                    .get(&input.organization)
                    .is_some_and(|organization| {
                        organization.members.iter().any(|row| {
                            row.person == input.subject && row.joined == input.observed_at
                        })
                    });
            if receipt.sequence != index as u64 + 1
                || !ordered
                || input.observed_at < last
                || input.observed_at > self.tick
                || input.input_id.trim().is_empty()
                || !ids.insert(input.input_id.as_str())
                || !self.people.contains_key(&input.subject)
                || !recorded
            {
                return Err(WorldError::InvalidReceipt);
            }
            last = input.observed_at;
        }
        Ok(())
    }
}
