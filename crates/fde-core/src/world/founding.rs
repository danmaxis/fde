//! People who belong nowhere found an organization. The host has already
//! resolved who may and why; core creates it with them as its members and
//! keeps the receipt.
use fde_types::{OrganizationId, PersonId, Tick};
use serde::{Deserialize, Serialize};

use super::logistics::ensure;
use super::{World, WorldError};
use crate::institutions::{GovernancePolicy, Organization, Relation};
use crate::people::LifeState;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FoundInput {
    pub input_id: String,
    pub observed_at: Tick,
    pub source: String,
    pub proof: String,
    pub name: String,
    /// At least two living people who belong nowhere, ascending.
    pub founders: Vec<PersonId>,
    /// Organizations it is against from the start, ascending and unique,
    /// each with how hostile it is to them, 1 to 100.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rivals: Vec<(OrganizationId, u8)>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FoundReceipt {
    pub sequence: u64,
    pub input: FoundInput,
    pub organization: OrganizationId,
    /// Where the founding sits among the other changes of membership: it
    /// begins the founders' memberships as a joining begins one.
    #[serde(default)]
    pub lifecycle_entries_before: usize,
    #[serde(default)]
    pub split_receipts_before: usize,
    #[serde(default)]
    pub departures_before: usize,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct FoundStore {
    receipts: Vec<FoundReceipt>,
}

impl FoundStore {
    pub(super) fn is_empty(&self) -> bool {
        self.receipts.is_empty()
    }
}

impl World {
    pub fn foundings(&self) -> &[FoundReceipt] {
        &self.founding_journal.receipts
    }

    /// A new organization, governed by its members in council, with the
    /// founders as members from this tick. An exact retry returns the
    /// first receipt.
    pub fn found_organization(&mut self, input: FoundInput) -> Result<FoundReceipt, WorldError> {
        if let Some(receipt) = self
            .foundings()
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
            ensure(
                input.observed_at == world.tick
                    && !input.input_id.trim().is_empty()
                    && !input.source.trim().is_empty()
                    && !input.proof.trim().is_empty(),
                WorldError::InvalidObservation,
            )?;
            ensure(
                input.founders.len() >= 2
                    && input.founders.windows(2).all(|pair| pair[0] < pair[1])
                    && input.founders.iter().all(|founder| {
                        world.people.get(founder).is_some_and(|person| {
                            person.life == LifeState::Alive && person.relations.membership.is_none()
                        })
                    }),
                WorldError::InvalidReference,
            )?;
            ensure(
                input.rivals.windows(2).all(|pair| pair[0].0 < pair[1].0)
                    && input.rivals.iter().all(|(rival, hostility)| {
                        (1..=100).contains(hostility)
                            && world
                                .institutions
                                .organizations
                                .get(rival)
                                .is_some_and(|rival| !rival.dissolved)
                    }),
                WorldError::InvalidReference,
            )?;
            let id = world
                .institutions
                .organizations
                .keys()
                .next_back()
                .map_or(Some(1), |last| last.0.checked_add(1))
                .map(OrganizationId)
                .ok_or(WorldError::Overflow)?;
            let mut organization = Organization::new(
                id,
                input.name.clone(),
                GovernancePolicy::Council {
                    quorum: 1,
                    majority: 1,
                },
            )
            .map_err(|_| WorldError::InvalidReference)?;
            for founder in &input.founders {
                organization
                    .add_member(*founder, world.tick)
                    .map_err(|_| WorldError::InvalidReference)?;
            }
            organization.relations = input
                .rivals
                .iter()
                .map(|(rival, hostility)| Relation {
                    target: *rival,
                    trust: 0,
                    hostility: i32::from(*hostility),
                    dependence: 0,
                    legal_cooperation: 0,
                })
                .collect();
            world.institutions.organizations.insert(id, organization);
            for founder in &input.founders {
                let relations = &mut world
                    .people
                    .get_mut(founder)
                    .ok_or(WorldError::MissingPerson(*founder))?
                    .relations;
                relations.membership = Some(id);
                // Founders begin at the ordinary full, unseen.
                relations.loyalty = crate::people::FULL_LOYALTY;
                relations.seen.clear();
            }
            let sequence = u64::try_from(world.founding_journal.receipts.len())
                .ok()
                .and_then(|count| count.checked_add(1))
                .ok_or(WorldError::Overflow)?;
            let receipt = FoundReceipt {
                sequence,
                input,
                organization: id,
                lifecycle_entries_before: world.lifecycle_journal.len(),
                split_receipts_before: world.split_receipts.len(),
                departures_before: world.departure_receipts().len(),
            };
            world.founding_journal.receipts.push(receipt.clone());
            Ok(receipt)
        })
    }

    /// Receipts are in order with unique ids, each naming a known
    /// organization founded no later than now by what a founding takes.
    pub(super) fn validate_foundings(&self) -> Result<(), WorldError> {
        let mut ids = std::collections::BTreeSet::new();
        let mut last = Tick::ZERO;
        let mut position = (0, 0, 0);
        let departures = self.departure_receipts();
        for (index, receipt) in self.foundings().iter().enumerate() {
            // Departures recorded before the founding are not later than
            // it, and those recorded after are not earlier.
            let at = receipt.input.observed_at;
            let here = (
                receipt.lifecycle_entries_before,
                receipt.split_receipts_before,
                receipt.departures_before,
            );
            ensure(
                here >= position
                    && here.0 <= self.lifecycle_journal.len()
                    && here.1 <= self.split_receipts.len()
                    && here.2 <= departures.len()
                    && departures.iter().enumerate().all(|(index, departure)| {
                        if index < here.2 {
                            departure.input.observed_at <= at
                                && departure.lifecycle_entries_before <= here.0
                                && departure.split_receipts_before <= here.1
                        } else {
                            departure.input.observed_at >= at
                                && departure.lifecycle_entries_before >= here.0
                                && departure.split_receipts_before >= here.1
                        }
                    }),
                WorldError::InvalidReceipt,
            )?;
            position = here;
            ensure(
                receipt.sequence == index as u64 + 1
                    && receipt.input.observed_at >= last
                    && receipt.input.observed_at <= self.tick
                    && ids.insert(receipt.input.input_id.as_str()),
                WorldError::InvalidReceipt,
            )?;
            // What a founding must be, as when it was made: at least two
            // known founders in order, each a member from that tick (they
            // may have left or died since), and rivals within bounds.
            let input = &receipt.input;
            let organization = self
                .institutions
                .organizations
                .get(&receipt.organization)
                .ok_or(WorldError::InvalidReceipt)?;
            ensure(
                !input.input_id.trim().is_empty()
                    && !input.source.trim().is_empty()
                    && !input.proof.trim().is_empty()
                    && input.founders.len() >= 2
                    && input.founders.windows(2).all(|pair| pair[0] < pair[1])
                    && input.founders.iter().all(|founder| {
                        self.people.contains_key(founder)
                            && organization.members.iter().any(|member| {
                                member.person == *founder && member.joined == input.observed_at
                            })
                    })
                    && input.rivals.windows(2).all(|pair| pair[0].0 < pair[1].0)
                    && input.rivals.iter().all(|(rival, hostility)| {
                        (1..=100).contains(hostility)
                            && *rival != receipt.organization
                            && self.institutions.organizations.contains_key(rival)
                    }),
                WorldError::InvalidReceipt,
            )?;
            last = receipt.input.observed_at;
        }
        Ok(())
    }
}
