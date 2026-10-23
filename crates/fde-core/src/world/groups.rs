//! World-composed creation and validation of virtual internal groups.

use serde::{Deserialize, Serialize};

use fde_types::{OrganizationId, PersonId, Tick};

use super::{World, WorldError};
use crate::{
    institutions::{
        Authorization, AuthorizationRequest, GovernancePolicy, InternalGroupRequest, LifecycleMode,
    },
    people::LifeState,
};

const RECEIPT_PREFIX: &str = "world_internal_group_created:";

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct InternalGroupFormationRequest {
    pub parent: OrganizationId,
    pub id: u64,
    pub name: String,
    pub leader: PersonId,
    pub members: Vec<PersonId>,
    pub authorization: AuthorizationRequest,
    pub tick: Tick,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct InternalGroupReceipt {
    pub id: u64,
    pub parent: OrganizationId,
    pub leader: PersonId,
    pub members: Vec<PersonId>,
    pub name: String,
    pub created_at: Tick,
    pub support: u32,
    pub minimum_support: u32,
    pub lifecycle_sequence: u64,
    pub rules_revision: u64,
    pub authorization_request: AuthorizationRequest,
    pub authorization: Authorization,
}

impl World {
    /// Create an internal, virtual group without changing the parent's
    /// membership or any native, economic, asset, or legal state.
    pub fn create_internal_group(
        &mut self,
        request: InternalGroupFormationRequest,
    ) -> Result<InternalGroupReceipt, WorldError> {
        self.transaction(|world| {
            if request.tick != world.tick || request.authorization.tick != world.tick {
                return Err(WorldError::RetrogradeTick);
            }
            if !request.authorization.local_scope || request.authorization.amount != 0 {
                return Err(WorldError::InvalidConfiguration);
            }
            if request.name.trim().is_empty()
                || request.name.trim() != request.name
                || request.name.chars().any(char::is_control)
                || request.members.is_empty()
                || request.members.windows(2).any(|pair| pair[0] >= pair[1])
                || !request.members.contains(&request.leader)
            {
                return Err(WorldError::InvalidReference);
            }

            let parent = world
                .institutions
                .organizations
                .get(&request.parent)
                .ok_or(WorldError::MissingOrganization(request.parent))?;
            if parent.dissolved || parent.lifecycle_mode == LifecycleMode::Fixed {
                return Err(WorldError::InvalidConfiguration);
            }
            if world.institutions.internal_groups.contains_key(&request.id) {
                return Err(WorldError::InvalidReference);
            }

            let eligibility = world.eligibility();
            let lookup = |id: PersonId| eligibility.iter().find(|candidate| candidate.person == id);
            let active_parent_member = |id: PersonId| {
                parent
                    .members
                    .iter()
                    .any(|member| member.person == id && member.left.is_none())
                    && world
                        .people
                        .get(&id)
                        .is_some_and(|person| person.relations.membership == Some(request.parent))
            };

            for member in &request.members {
                let person = world
                    .people
                    .get(member)
                    .ok_or(WorldError::MissingPerson(*member))?;
                let Some(summary) = lookup(*member) else {
                    return Err(WorldError::MissingPerson(*member));
                };
                if person.life != LifeState::Alive
                    || !active_parent_member(*member)
                    || !summary.member_of.contains(&request.parent)
                {
                    return Err(WorldError::InvalidReference);
                }
            }

            let leader = lookup(request.leader).ok_or(WorldError::MissingPerson(request.leader))?;
            if leader.in_custody || !leader.can_hold(request.parent, &[]) {
                return Err(WorldError::InvalidReference);
            }
            let support =
                u32::try_from(leader.support).map_err(|_| WorldError::InvalidReference)?;
            if support > 100 {
                return Err(WorldError::InvalidReference);
            }
            let minimum_support = world.lifecycle_policy.minimum_support;
            if support < minimum_support {
                return Err(WorldError::InvalidConfiguration);
            }

            let authorization_request = request.authorization;
            let authorization = world
                .institutions
                .organizations
                .get_mut(&request.parent)
                .expect("parent was checked above")
                .authorize(authorization_request.clone(), &eligibility)
                .map_err(WorldError::Institution)?;
            if !authorization.allowed {
                return Err(WorldError::InvalidConfiguration);
            }

            let receipt = InternalGroupReceipt {
                id: request.id,
                parent: request.parent,
                leader: request.leader,
                members: request.members.clone(),
                name: request.name.clone(),
                created_at: world.tick,
                support,
                minimum_support,
                lifecycle_sequence: world.current_authority_sequence(),
                rules_revision: world.rules_revision,
                authorization_request,
                authorization,
            };
            let marker = receipt_marker(&receipt)?;
            world
                .institutions
                .create_internal_group(InternalGroupRequest {
                    parent: request.parent,
                    id: request.id,
                    name: request.name,
                    members: request.members,
                    minimum_support,
                    support,
                    tick: world.tick,
                })
                .map_err(WorldError::Institution)?;
            world.institutions.history.push(marker.clone());
            world
                .institutions
                .internal_groups
                .get_mut(&request.id)
                .expect("group was created above")
                .history
                .push(marker);
            Ok(receipt)
        })
    }

    pub(super) fn validate_internal_groups(&self) -> Result<(), WorldError> {
        let mut global = std::collections::BTreeMap::<u64, String>::new();
        for marker in self
            .institutions
            .history
            .iter()
            .filter(|entry| entry.starts_with(RECEIPT_PREFIX))
        {
            let (receipt, canonical) = parse_receipt_marker(marker)?;
            if global.insert(receipt.id, canonical).is_some() {
                return Err(WorldError::InvalidReference);
            }
        }

        let mut local_ids = std::collections::BTreeSet::new();
        for (id, group) in &self.institutions.internal_groups {
            let mut local: Option<(InternalGroupReceipt, String)> = None;
            for marker in group
                .history
                .iter()
                .filter(|entry| entry.starts_with(RECEIPT_PREFIX))
            {
                let (receipt, canonical) = parse_receipt_marker(marker)?;
                if receipt.id != *id || local.replace((receipt, canonical)).is_some() {
                    return Err(WorldError::InvalidReference);
                }
            }
            let Some((receipt, canonical)) = local else {
                continue; // Bootstrap groups predate World-authored markers.
            };
            if !local_ids.insert(*id)
                || global.get(id) != Some(&canonical)
                || receipt.id != *id
                || receipt.name != group.name
                || receipt.members != group.members
                || !creation_history_matches_receipt(group, &receipt, &canonical)
                || receipt.created_at > self.tick
                || receipt.authorization_request.tick != receipt.created_at
                || !receipt.authorization_request.local_scope
                || receipt.authorization_request.amount != 0
                || !receipt.authorization.allowed
                || receipt.support > 100
                || receipt.minimum_support > 100
                || receipt.support < receipt.minimum_support
                || receipt.name.trim().is_empty()
                || receipt.name.trim() != receipt.name
                || receipt.name.chars().any(char::is_control)
                || receipt.members.is_empty()
                || receipt.members.windows(2).any(|pair| pair[0] >= pair[1])
                || !receipt.members.contains(&receipt.leader)
                || receipt
                    .members
                    .iter()
                    .any(|person| !self.people.contains_key(person))
                || !self
                    .people
                    .contains_key(&receipt.authorization_request.actor)
                || !self.group_id_matches_status_history(*id, receipt.created_at)
                || !receipt_membership_is_valid(self, &receipt)
                || !support_matches_current(self, &receipt)
                || !authorization_matches_governance(self, &receipt)
                || !receipt_rules_match(self, &receipt)
                || !self
                    .authority_sequence_matches_tick(receipt.lifecycle_sequence, receipt.created_at)
                || !self
                    .internal_group_id_matches_lifecycle_sequence(*id, receipt.lifecycle_sequence)
                || resolve_parent_after_lifecycle(self, *id, &receipt)? != group.parent
            {
                return Err(WorldError::InvalidReference);
            }
        }

        if global.len() != local_ids.len() || global.keys().any(|id| !local_ids.contains(id)) {
            return Err(WorldError::InvalidReference);
        }
        Ok(())
    }
}

fn receipt_rules_match(world: &World, receipt: &InternalGroupReceipt) -> bool {
    let Ok(snapshot) = world.rule_snapshot(receipt.rules_revision) else {
        return false;
    };
    snapshot.captured_at <= receipt.created_at
        && snapshot.lifecycle_policy.minimum_support == receipt.minimum_support
        && world.internal_group_id_matches_rules_revision(receipt.id, receipt.rules_revision)
}

fn receipt_membership_is_valid(world: &World, receipt: &InternalGroupReceipt) -> bool {
    receipt.members.iter().all(|person| {
        member_at_lifecycle_phase(
            world,
            receipt.parent,
            *person,
            receipt.created_at,
            receipt.lifecycle_sequence,
        ) && world
            .group_person_availability(*person, receipt.id, receipt.created_at)
            .is_some_and(|(alive, _)| alive)
    }) && member_at_lifecycle_phase(
        world,
        receipt.parent,
        receipt.authorization_request.actor,
        receipt.created_at,
        receipt.lifecycle_sequence,
    ) && person_available_at_phase(world, receipt, receipt.authorization_request.actor)
        && receipt
            .authorization_request
            .votes
            .iter()
            .all(|(person, _, _)| person_available_at_phase(world, receipt, *person))
}

fn person_available_at_phase(
    world: &World,
    receipt: &InternalGroupReceipt,
    person: PersonId,
) -> bool {
    world
        .group_person_availability(person, receipt.id, receipt.created_at)
        .is_some_and(|(alive, detained)| alive && !detained)
}

fn member_at_lifecycle_phase(
    world: &World,
    organization: fde_types::OrganizationId,
    person: fde_types::PersonId,
    tick: Tick,
    sequence: u64,
) -> bool {
    let Some(org) = world.institutions.organizations.get(&organization) else {
        return false;
    };
    org.members
        .iter()
        .filter(|member| member.person == person)
        .any(|member| {
            let joined = if member.joined < tick {
                true
            } else if member.joined > tick {
                false
            } else {
                !world.lifecycle_journal.iter().any(|entry| {
                    entry.successor == organization
                        && entry.tick == tick
                        && entry.sequence > sequence
                })
            };
            let not_left = match member.left {
                None => true,
                Some(left) if left > tick => true,
                Some(left) if left < tick => false,
                Some(_) => world.lifecycle_journal.iter().any(|entry| {
                    entry.source == organization && entry.tick == tick && entry.sequence > sequence
                }),
            };
            joined && not_left
        })
}

fn support_matches_current(world: &World, receipt: &InternalGroupReceipt) -> bool {
    let Some(person) = world.people.get(&receipt.leader) else {
        return false;
    };
    u32::try_from((i32::from(person.reputation(receipt.parent)) + 100) / 2).ok()
        == Some(receipt.support)
}

fn authorization_matches_governance(world: &World, receipt: &InternalGroupReceipt) -> bool {
    let Some(parent) = world.institutions.organizations.get(&receipt.parent) else {
        return false;
    };
    let request = &receipt.authorization_request;
    let actor_is_member = member_at_lifecycle_phase(
        world,
        receipt.parent,
        request.actor,
        receipt.created_at,
        receipt.lifecycle_sequence,
    );
    let actor_is_available =
        actor_is_member && person_available_at_phase(world, receipt, request.actor);
    let (allowed, reason, yes_weight, total_weight) = match parent.governance {
        GovernancePolicy::Hierarchical { office } => (
            actor_is_available && office_holder_at_phase(world, receipt, office, request.actor),
            "hierarchical authority",
            1,
            1,
        ),
        GovernancePolicy::Council { quorum, majority } => {
            let (yes, total, ballots_valid) = council_ballots_at_phase(world, receipt);
            (
                actor_is_available
                    && ballots_valid
                    && total >= u64::from(quorum)
                    && yes >= u64::from(majority)
                    && yes > total - yes,
                "quorum/majority",
                yes,
                total,
            )
        }
        GovernancePolicy::Democracy {
            quorum,
            majority,
            period,
        } => {
            let (yes, total, ballots_valid) = council_ballots_at_phase(world, receipt);
            (
                actor_is_available
                    && request.tick.get().is_multiple_of(period)
                    && ballots_valid
                    && total >= u64::from(quorum)
                    && yes >= u64::from(majority)
                    && yes > total - yes,
                "quorum/majority",
                yes,
                total,
            )
        }
        GovernancePolicy::Board {
            quorum_weight,
            majority_weight,
        } => {
            let (yes, total, ballots_valid) = board_ballots_at_phase(world, receipt);
            (
                actor_is_available
                    && ballots_valid
                    && total >= quorum_weight
                    && yes >= majority_weight
                    && yes > total - yes,
                "weighted board vote",
                yes,
                total,
            )
        }
        GovernancePolicy::Charismatic {
            leader,
            minimum_support,
        } => (
            request.actor == leader
                && actor_is_available
                && world.people.get(&leader).is_some_and(|person| {
                    (i32::from(person.reputation(receipt.parent)) + 100) / 2 >= minimum_support
                }),
            "eligible charismatic leader",
            1,
            1,
        ),
        GovernancePolicy::Decentralized { local_limit } => (
            request.local_scope && actor_is_available && request.amount <= local_limit,
            "bounded local authorization",
            1,
            1,
        ),
    };
    receipt.authorization
        == (Authorization {
            allowed,
            reason: reason.into(),
            yes_weight,
            total_weight,
        })
        && allowed
}

fn council_ballots_at_phase(world: &World, receipt: &InternalGroupReceipt) -> (u64, u64, bool) {
    let mut voters = std::collections::BTreeSet::new();
    let mut yes = 0u64;
    let mut total = 0u64;
    for (person, vote, weight) in &receipt.authorization_request.votes {
        if !voters.insert(*person)
            || *weight != 1
            || !member_at_lifecycle_phase(
                world,
                receipt.parent,
                *person,
                receipt.created_at,
                receipt.lifecycle_sequence,
            )
            || !person_available_at_phase(world, receipt, *person)
        {
            return (yes, total, false);
        }
        total = match total.checked_add(1) {
            Some(total) => total,
            None => return (yes, total, false),
        };
        if *vote {
            yes = match yes.checked_add(1) {
                Some(yes) => yes,
                None => return (yes, total, false),
            };
        }
    }
    (yes, total, true)
}

fn board_ballots_at_phase(world: &World, receipt: &InternalGroupReceipt) -> (u64, u64, bool) {
    let Some(parent) = world.institutions.organizations.get(&receipt.parent) else {
        return (0, 0, false);
    };
    let mut voters = std::collections::BTreeSet::new();
    let mut yes = 0u64;
    let mut total = 0u64;
    for (person, vote, weight) in &receipt.authorization_request.votes {
        if !voters.insert(*person)
            || !member_at_lifecycle_phase(
                world,
                receipt.parent,
                *person,
                receipt.created_at,
                receipt.lifecycle_sequence,
            )
            || !person_available_at_phase(world, receipt, *person)
            || parent
                .board_weights
                .iter()
                .find(|(registered, _)| registered == person)
                .is_none_or(|(_, registered)| registered != weight)
        {
            return (yes, total, false);
        }
        total = match total.checked_add(*weight) {
            Some(total) => total,
            None => return (yes, total, false),
        };
        if *vote {
            yes = match yes.checked_add(*weight) {
                Some(yes) => yes,
                None => return (yes, total, false),
            };
        }
    }
    (yes, total, true)
}

fn office_holder_at_phase(
    world: &World,
    receipt: &InternalGroupReceipt,
    mut office: fde_types::OfficeId,
    actor: PersonId,
) -> bool {
    let mut owner = receipt.parent;
    for entry in &world.lifecycle_journal {
        if entry.sequence <= receipt.lifecycle_sequence || entry.source != owner {
            continue;
        }
        if let Some((_, remapped)) = entry.office_remaps.iter().find(|(old, _)| *old == office) {
            office = *remapped;
        }
        owner = entry.successor;
    }
    world
        .institutions
        .organizations
        .values()
        .flat_map(|organization| &organization.offices)
        .find(|candidate| candidate.id == office)
        .is_some_and(|candidate| {
            candidate
                .titular
                .iter()
                .chain(&candidate.acting)
                .any(|assignment| {
                    assignment.person == actor
                        && assignment.start <= receipt.created_at
                        && assignment.end.is_none_or(|end| end >= receipt.created_at)
                })
        })
}

fn creation_history_matches_receipt(
    group: &crate::institutions::InternalGroup,
    receipt: &InternalGroupReceipt,
    marker: &str,
) -> bool {
    let expected = format!("created:{}", receipt.created_at.get());
    group.history.first() == Some(&expected)
        && group.history.get(1).is_some_and(|entry| entry == marker)
        && group
            .history
            .iter()
            .filter(|entry| entry.starts_with("created:"))
            .count()
            == 1
}

fn receipt_marker(receipt: &InternalGroupReceipt) -> Result<String, WorldError> {
    let json = serde_json::to_string(receipt).map_err(|_| WorldError::InvalidReference)?;
    Ok(format!("{RECEIPT_PREFIX}{json}"))
}

fn parse_receipt_marker(marker: &str) -> Result<(InternalGroupReceipt, String), WorldError> {
    let json = marker
        .strip_prefix(RECEIPT_PREFIX)
        .ok_or(WorldError::InvalidReference)?;
    let receipt: InternalGroupReceipt =
        serde_json::from_str(json).map_err(|_| WorldError::InvalidReference)?;
    let canonical = receipt_marker(&receipt)?;
    if canonical != marker {
        return Err(WorldError::InvalidReference);
    }
    Ok((receipt, canonical))
}

fn resolve_parent_after_lifecycle(
    world: &World,
    id: u64,
    receipt: &InternalGroupReceipt,
) -> Result<OrganizationId, WorldError> {
    let mut parent = receipt.parent;
    for entry in &world.lifecycle_journal {
        if entry.sequence <= receipt.lifecycle_sequence {
            continue;
        }
        if entry.existing_internal_group_ids.contains(&id) && entry.source == parent {
            parent = entry.successor;
        }
    }
    Ok(parent)
}
