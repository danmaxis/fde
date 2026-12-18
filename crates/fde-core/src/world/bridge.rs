//! An internal group tied to a hidden organization. The group stays the
//! visible record; the organization is what its members belong to besides,
//! in secret, and so what loyalty and control from inside are read from.
use fde_types::{OrganizationId, PersonId, Tick};
use serde::{Deserialize, Serialize};

use super::logistics::ensure;
use super::{World, WorldError};
use crate::institutions::{GovernancePolicy, LifecycleMode, Organization};
use crate::people::{Affiliation, FULL_LOYALTY, LifeState};

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BridgeInput {
    pub input_id: String,
    /// An internal group with no bridge yet.
    pub group: u64,
    /// The name of the organization made.
    pub name: String,
    /// How loyal to it each member begins, 0 to 100.
    pub loyalty: u8,
    pub observed_at: Tick,
    pub source: String,
    pub proof: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BridgeReceipt {
    pub sequence: u64,
    pub input: BridgeInput,
    /// The organization made, bound to the group.
    pub organization: OrganizationId,
    /// The parent of the group then.
    pub parent: OrganizationId,
    /// Who was made of it besides, ascending.
    pub members: Vec<PersonId>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct BridgeStore {
    receipts: Vec<BridgeReceipt>,
}

impl BridgeStore {
    pub(super) fn is_empty(&self) -> bool {
        self.receipts.is_empty()
    }
}

impl World {
    pub fn bridges(&self) -> &[BridgeReceipt] {
        &self.bridge_journal.receipts
    }

    /// The hidden organization `group` is tied to.
    pub fn bridge_of(&self, group: u64) -> Option<OrganizationId> {
        self.bridges()
            .iter()
            .find(|receipt| receipt.input.group == group)
            .map(|receipt| receipt.organization)
    }

    /// The organization inside which `organization` is hidden: the parent
    /// of its group now, or the one it had where the group is gone.
    pub fn bound_to(&self, organization: OrganizationId) -> Option<OrganizationId> {
        let receipt = self
            .bridges()
            .iter()
            .find(|receipt| receipt.organization == organization)?;
        Some(
            self.institutions
                .internal_groups
                .get(&receipt.input.group)
                .map_or(receipt.parent, |group| group.parent),
        )
    }

    /// A new organization, with no members and no offices, bound to an
    /// internal group that has none yet. Each living member of the group
    /// who is still of its parent belongs to it besides from this tick, in
    /// secret, and knows of the others; at least two. An exact retry
    /// returns the first receipt.
    pub fn bridge_internal_group(
        &mut self,
        input: BridgeInput,
    ) -> Result<BridgeReceipt, WorldError> {
        if let Some(receipt) = self
            .bridges()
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
                input.loyalty <= FULL_LOYALTY
                    && !input.name.trim().is_empty()
                    && world.bridge_of(input.group).is_none(),
                WorldError::InvalidReference,
            )?;
            let group = world
                .institutions
                .internal_groups
                .get(&input.group)
                .ok_or(WorldError::InvalidReference)?;
            let parent = group.parent;
            ensure(
                world
                    .institutions
                    .organizations
                    .get(&parent)
                    .is_some_and(|parent| {
                        !parent.dissolved && parent.lifecycle_mode != LifecycleMode::Fixed
                    }),
                WorldError::InvalidReference,
            )?;
            let mut members: Vec<PersonId> = group
                .members
                .iter()
                .copied()
                .filter(|member| {
                    world.people.get(member).is_some_and(|person| {
                        person.life == LifeState::Alive
                            && person.relations.membership == Some(parent)
                    })
                })
                .collect();
            members.sort();
            members.dedup();
            ensure(members.len() >= 2, WorldError::InvalidReference)?;
            let id = world
                .institutions
                .organizations
                .keys()
                .next_back()
                .map_or(Some(1), |last| last.0.checked_add(1))
                .map(OrganizationId)
                .ok_or(WorldError::Overflow)?;
            let organization = Organization::new(
                id,
                input.name.clone(),
                GovernancePolicy::Council {
                    quorum: 1,
                    majority: 1,
                },
            )
            .map_err(|_| WorldError::InvalidReference)?;
            world.institutions.organizations.insert(id, organization);
            let tick = world.tick;
            for member in &members {
                let known_to = members
                    .iter()
                    .filter(|other| *other != member)
                    .map(|other| (*other, tick))
                    .collect();
                world
                    .people
                    .get_mut(member)
                    .ok_or(WorldError::MissingPerson(*member))?
                    .relations
                    .affiliations
                    .push(Affiliation {
                        organization: id,
                        since: tick,
                        ended: None,
                        secret: true,
                        loyalty: input.loyalty,
                        known_to,
                    });
            }
            let sequence = u64::try_from(world.bridge_journal.receipts.len())
                .ok()
                .and_then(|count| count.checked_add(1))
                .ok_or(WorldError::Overflow)?;
            let receipt = BridgeReceipt {
                sequence,
                input,
                organization: id,
                parent,
                members,
            };
            world.bridge_journal.receipts.push(receipt.clone());
            Ok(receipt)
        })
    }

    /// Receipts are in order with unique ids, one for a group and one for
    /// an organization, which is known, is not the parent, and has never
    /// had a member; nobody's own organization is one.
    pub(super) fn validate_bridges(&self) -> Result<(), WorldError> {
        let mut ids = std::collections::BTreeSet::new();
        let mut groups = std::collections::BTreeSet::new();
        let mut bound = std::collections::BTreeSet::new();
        let mut last = Tick::ZERO;
        for (index, receipt) in self.bridges().iter().enumerate() {
            let input = &receipt.input;
            ensure(
                receipt.sequence == index as u64 + 1
                    && input.observed_at >= last
                    && input.observed_at <= self.tick
                    && !input.input_id.trim().is_empty()
                    && !input.source.trim().is_empty()
                    && !input.proof.trim().is_empty()
                    && !input.name.trim().is_empty()
                    && input.loyalty <= FULL_LOYALTY
                    && ids.insert(input.input_id.as_str())
                    && groups.insert(input.group)
                    && bound.insert(receipt.organization)
                    && receipt.organization != receipt.parent
                    && self
                        .institutions
                        .organizations
                        .contains_key(&receipt.parent)
                    && self
                        .institutions
                        .organizations
                        .get(&receipt.organization)
                        .is_some_and(|organization| organization.members.is_empty())
                    && receipt.members.len() >= 2
                    && receipt.members.windows(2).all(|pair| pair[0] < pair[1])
                    && receipt.members.iter().all(|member| {
                        self.people.get(member).is_some_and(|person| {
                            person.relations.affiliations.iter().any(|row| {
                                row.organization == receipt.organization
                                    && row.since == input.observed_at
                            })
                        })
                    }),
                WorldError::InvalidReceipt,
            )?;
            last = input.observed_at;
        }
        ensure(
            self.people.values().all(|person| {
                person
                    .relations
                    .membership
                    .is_none_or(|own| !bound.contains(&own))
            }),
            WorldError::InvalidReceipt,
        )
    }
}
