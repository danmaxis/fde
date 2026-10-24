//! World-composed creation and validation of virtual internal groups.

use serde::{Deserialize, Serialize};

use fde_types::{OrganizationId, PersonId, Tick};

use super::{SplitOutcome, World, WorldError};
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
    /// `split_receipts.len()` when the group was created; orders a same-tick
    /// creation against splits. Legacy receipts omit it (0, valid only when
    /// the group predates every split).
    #[serde(default)]
    pub existing_split_receipts: u64,
}

impl World {
    /// Create an internal, virtual group without changing the parent's
    /// membership or any native, economic, asset, or legal state.
    pub fn create_internal_group(
        &mut self,
        request: InternalGroupFormationRequest,
    ) -> Result<InternalGroupReceipt, WorldError> {
        self.transaction(|world| world.create_internal_group_in(request))
    }

    /// Group creation on an already-open transaction candidate.
    pub(super) fn create_internal_group_in(
        &mut self,
        request: InternalGroupFormationRequest,
    ) -> Result<InternalGroupReceipt, WorldError> {
        let world = self;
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
        let support = u32::try_from(leader.support).map_err(|_| WorldError::InvalidReference)?;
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
            existing_split_receipts: u64::try_from(world.split_receipts.len())
                .map_err(|_| WorldError::Overflow)?,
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
    }

    /// The World-authored creation receipt recorded in a group's history.
    pub(super) fn group_creation_receipt(&self, id: u64) -> Option<InternalGroupReceipt> {
        let group = self.institutions.internal_groups.get(&id)?;
        let marker = group
            .history
            .iter()
            .find_map(|entry| entry.strip_prefix(RECEIPT_PREFIX))?;
        serde_json::from_str(marker).ok()
    }

    pub(super) fn validate_internal_groups(&self) -> Result<(), WorldError> {
        let mut global = std::collections::BTreeMap::<u64, String>::new();
        let mut receipts = std::collections::BTreeMap::<u64, InternalGroupReceipt>::new();
        for marker in self
            .institutions
            .history
            .iter()
            .filter(|entry| entry.starts_with(RECEIPT_PREFIX))
        {
            let (receipt, canonical) = parse_receipt_marker(marker)?;
            let id = receipt.id;
            if global.insert(id, canonical).is_some() {
                return Err(WorldError::InvalidReference);
            }
            receipts.insert(id, receipt);
        }
        let final_members = self.replay_group_departures(&receipts)?;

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
            self.group_departure_history_matches(group, local.is_none())?;
            let Some((receipt, canonical)) = local else {
                continue; // Bootstrap groups predate World-authored markers.
            };
            if !local_ids.insert(*id)
                || global.get(id) != Some(&canonical)
                || receipt.id != *id
                || receipt.name != group.name
                || final_members.get(id) != Some(&group.members)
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
            usize::try_from(receipt.existing_split_receipts).ok(),
        ) && world
            .group_person_availability(*person, receipt.id, receipt.created_at)
            .is_some_and(|(alive, _)| alive)
    }) && member_at_lifecycle_phase(
        world,
        receipt.parent,
        receipt.authorization_request.actor,
        receipt.created_at,
        receipt.lifecycle_sequence,
        None,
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
    split_floor: Option<usize>,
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
                Some(_) => {
                    world.lifecycle_journal.iter().any(|entry| {
                        entry.source == organization
                            && entry.tick == tick
                            && entry.sequence > sequence
                    }) || split_floor.is_some_and(|floor| {
                        // Closed by a split positioned after the creation.
                        world.split_receipts.iter().skip(floor).any(|split| {
                            split.outcome == SplitOutcome::Split
                                && split.request.source == organization
                                && split.request.tick == tick
                                && split.lifecycle_sequence >= sequence
                                && split.request.members.contains(&person)
                        })
                    })
                }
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
        None,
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
                None,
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
                None,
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

/// Rewrite legacy receipt markers (written before `existing_split_receipts`)
/// to the canonical encoding with a derived witness: the leading split
/// receipts that precede the group (earlier tick, or same tick with a lower
/// lifecycle sequence). Same-tick ambiguity reads as "group first"; legacy
/// splits recorded no departures, so membership outcomes cannot differ. Only
/// an exact legacy re-encoding is accepted; anything else is left untouched
/// and fails the canonical comparison.
pub(super) fn normalize_legacy_markers(history: &mut [String], splits: &[super::SplitReceipt]) {
    for entry in history {
        let Some(json) = entry.strip_prefix(RECEIPT_PREFIX) else {
            continue;
        };
        let Ok(mut receipt) = serde_json::from_str::<InternalGroupReceipt>(json) else {
            continue;
        };
        let derived = splits
            .iter()
            .take_while(|split| {
                split.request.tick < receipt.created_at
                    || (split.request.tick == receipt.created_at
                        && split.lifecycle_sequence < receipt.lifecycle_sequence)
            })
            .count();
        let Ok(derived) = u64::try_from(derived) else {
            continue;
        };
        receipt.existing_split_receipts = derived;
        let Ok(canonical) = receipt_marker(&receipt) else {
            continue;
        };
        let legacy = canonical
            .strip_suffix(&format!(",\"existing_split_receipts\":{derived}}}"))
            .map(|prefix| format!("{prefix}}}"));
        if legacy.as_deref() == Some(entry.as_str()) {
            *entry = canonical;
        }
    }
}

fn group_parent_before_split(
    world: &World,
    id: u64,
    receipt: &InternalGroupReceipt,
    split_sequence: u64,
) -> OrganizationId {
    let mut parent = receipt.parent;
    for entry in &world.lifecycle_journal {
        if entry.sequence > receipt.lifecycle_sequence
            && entry.sequence <= split_sequence
            && entry.existing_internal_group_ids.contains(&id)
            && entry.source == parent
        {
            parent = entry.successor;
        }
    }
    parent
}

fn strictly_ascending<T: Ord>(items: &[T]) -> bool {
    items.windows(2).all(|pair| pair[0] < pair[1])
}

impl World {
    /// Replay split departures over every World-authored group and check the
    /// receipts' recorded `group_departures` against the replay. Returns each
    /// receipted group's expected current members.
    fn replay_group_departures(
        &self,
        receipts: &std::collections::BTreeMap<u64, InternalGroupReceipt>,
    ) -> Result<std::collections::BTreeMap<u64, Vec<PersonId>>, WorldError> {
        let invalid = || WorldError::InvalidReference;
        let splits = &self.split_receipts;
        let mut expected: Vec<std::collections::BTreeMap<u64, Vec<PersonId>>> =
            vec![std::collections::BTreeMap::new(); splits.len()];
        let mut finals = std::collections::BTreeMap::new();
        for (id, receipt) in receipts {
            if !self.institutions.internal_groups.contains_key(id) {
                continue;
            }
            let floor = usize::try_from(receipt.existing_split_receipts).map_err(|_| invalid())?;
            if floor > splits.len() {
                return Err(invalid());
            }
            for (index, split) in splits.iter().enumerate() {
                let ordered = if index < floor {
                    split.request.tick <= receipt.created_at
                        && split.lifecycle_sequence <= receipt.lifecycle_sequence
                } else {
                    split.request.tick >= receipt.created_at
                        && split.lifecycle_sequence >= receipt.lifecycle_sequence
                };
                if !ordered {
                    return Err(invalid());
                }
            }
            let mut members = receipt.members.clone();
            for (index, split) in splits.iter().enumerate().skip(floor) {
                if split.outcome != SplitOutcome::Split
                    || group_parent_before_split(self, *id, receipt, split.lifecycle_sequence)
                        != split.request.source
                {
                    continue;
                }
                let departed: Vec<PersonId> = members
                    .iter()
                    .filter(|person| split.request.members.contains(person))
                    .copied()
                    .collect();
                if departed.is_empty() {
                    continue;
                }
                // Leader, authorizer and voters pin the historical receipt.
                let request = &receipt.authorization_request;
                if departed.iter().any(|person| {
                    *person == receipt.leader
                        || *person == request.actor
                        || request.votes.iter().any(|(voter, _, _)| voter == person)
                }) {
                    return Err(invalid());
                }
                members.retain(|person| !departed.contains(person));
                if members.is_empty() {
                    return Err(invalid());
                }
                expected[index].insert(*id, departed);
            }
            finals.insert(*id, members);
        }
        for (index, split) in splits.iter().enumerate() {
            let recorded = &split.group_departures;
            if split.outcome != SplitOutcome::Split && !recorded.is_empty() {
                return Err(invalid());
            }
            let ids: Vec<u64> = recorded.iter().map(|(id, _)| *id).collect();
            if !strictly_ascending(&ids) {
                return Err(invalid());
            }
            for (id, people) in recorded {
                if people.is_empty() || !strictly_ascending(people) {
                    return Err(invalid());
                }
                let group = self
                    .institutions
                    .internal_groups
                    .get(id)
                    .ok_or_else(invalid)?;
                if receipts.contains_key(id) {
                    if expected[index].get(id) != Some(people) {
                        return Err(invalid());
                    }
                } else if people.iter().any(|person| {
                    !split.request.members.contains(person) || group.members.contains(person)
                }) {
                    // Bootstrap group: only the shape of the claim is known.
                    return Err(invalid());
                }
            }
            for (id, people) in &expected[index] {
                if !recorded.iter().any(|(rid, rp)| rid == id && rp == people) {
                    return Err(invalid());
                }
            }
        }
        Ok(finals)
    }

    /// A group's `member_left_split` history must match the recorded
    /// departures exactly (World-authored groups) or cover them (bootstrap
    /// groups, whose pre-L4b-6 departures were not receipted).
    fn group_departure_history_matches(
        &self,
        group: &crate::institutions::InternalGroup,
        bootstrap: bool,
    ) -> Result<(), WorldError> {
        let mut actual: Vec<&str> = group
            .history
            .iter()
            .filter(|entry| entry.starts_with("member_left_split:"))
            .map(String::as_str)
            .collect();
        actual.sort_unstable();
        let mut recorded: Vec<String> = self
            .split_receipts
            .iter()
            .flat_map(|split| {
                split
                    .group_departures
                    .iter()
                    .filter(|(id, _)| *id == group.id)
                    .flat_map(move |(_, people)| {
                        people.iter().map(move |person| {
                            format!(
                                "member_left_split:{}:{}",
                                person.0,
                                split.request.tick.get()
                            )
                        })
                    })
            })
            .collect();
        recorded.sort_unstable();
        let ok = if bootstrap {
            let mut remaining = actual;
            recorded.iter().all(|entry| {
                remaining
                    .iter()
                    .position(|candidate| *candidate == entry.as_str())
                    .map(|at| remaining.remove(at))
                    .is_some()
            })
        } else {
            actual.len() == recorded.len()
                && actual.iter().zip(&recorded).all(|(a, b)| *a == b.as_str())
        };
        if ok {
            Ok(())
        } else {
            Err(WorldError::InvalidReference)
        }
    }
}
