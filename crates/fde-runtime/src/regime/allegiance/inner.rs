//! A group within, with its hidden side (A14, step 7.4).
use fde_core::institutions::{AuthorizationRequest, GovernancePolicy};
use fde_core::people::{LegalStatus, LifeState};
use fde_core::world::{BridgeInput, InternalGroupFormationRequest, World};
use fde_types::{OrganizationId, PersonId, Tick};
use serde_json::{Value, json};

use super::{Inner, REGIME_RULE, SOURCE, standing};
use crate::{Canonical, RuntimeError};

fn at_liberty(world: &World, person: PersonId, origin: OrganizationId) -> bool {
    world.people().get(&person).is_some_and(|row| {
        row.life == LifeState::Alive
            && !matches!(row.legal_status, LegalStatus::Detained { .. })
            && row.relations.membership == Some(origin)
    })
}

/// `people`, members of `origin` with cause to leave it, form a group in
/// it where that is allowed, and the group gets its hidden organization.
/// All of it or none.
pub(super) fn form(
    c: &mut Canonical,
    tick: Tick,
    rule: Inner,
    (origin, mut people, leader, causes): (
        OrganizationId,
        Vec<PersonId>,
        PersonId,
        serde_json::Map<String, Value>,
    ),
    acts: &mut Vec<Value>,
) -> Result<bool, RuntimeError> {
    people.sort();
    people.dedup();
    // Somebody of them who is free leads it.
    let Some(leader) = std::iter::once(leader)
        .chain(people.iter().copied())
        .find(|person| people.contains(person) && at_liberty(&c.world, *person, origin))
    else {
        return Ok(false);
    };
    let Some(row) = c.world.institutions().organizations.get(&origin) else {
        return Ok(false);
    };
    let name = row.name.clone();
    let for_it = |world: &World, person: PersonId| {
        people.contains(&person)
            || rule
                .unless_seen
                .is_none_or(|seen| world.seen_loyalty(person, leader) > seen)
    };
    // Who is asked, and what each says.
    let (actor, votes, by, allowed) = match row.governance {
        GovernancePolicy::Hierarchical { office } => {
            let mut holders: Vec<PersonId> = row
                .offices
                .iter()
                .filter(|seat| seat.id == office)
                .flat_map(|seat| seat.titular.iter().chain(seat.acting.iter()))
                .filter(|seat| seat.end.is_none() && !seat.suspended)
                .map(|seat| seat.person)
                .filter(|person| at_liberty(&c.world, *person, origin))
                .collect();
            holders.sort_by_key(|person| standing(&c.world, *person, origin));
            // Nobody to ask: it waits.
            let Some(holder) = holders.first().copied() else {
                return Ok(false);
            };
            (holder, vec![], holder, for_it(&c.world, holder))
        }
        _ => {
            let mut voters: Vec<PersonId> = row
                .members
                .iter()
                .filter(|member| member.left.is_none())
                .map(|member| member.person)
                .filter(|person| at_liberty(&c.world, *person, origin))
                .collect();
            voters.sort();
            voters.dedup();
            let votes: Vec<(PersonId, bool, u64)> = voters
                .iter()
                .map(|person| (*person, for_it(&c.world, *person), 1))
                .collect();
            let yes = votes.iter().filter(|vote| vote.1).count();
            let allowed = yes * 2 > votes.len();
            // Named for it: the first outside the group who said what was
            // decided, or the leader where there is none.
            let by = votes
                .iter()
                .find(|vote| vote.1 == allowed && !people.contains(&vote.0))
                .map_or(leader, |vote| vote.0);
            (leader, votes, by, allowed)
        }
    };
    let formed = allowed.then(|| {
        let mut trial = c.world.clone();
        let group = trial
            .institutions()
            .internal_groups
            .keys()
            .next_back()
            .map_or(Some(1), |last| last.checked_add(1))?;
        let name = format!("Circle within {name} at tick {}", tick.get());
        trial
            .create_internal_group(InternalGroupFormationRequest {
                parent: origin,
                id: group,
                name: name.clone(),
                leader,
                members: people.clone(),
                authorization: AuthorizationRequest {
                    actor,
                    local_scope: true,
                    amount: 0,
                    tick,
                    votes,
                },
                tick,
            })
            .ok()?;
        let bridge = trial
            .bridge_internal_group(BridgeInput {
                input_id: format!(
                    "regime:allegiance:inner_group:{}:{group}:{}",
                    origin.0,
                    tick.get()
                ),
                group,
                name: format!("{name}, its hidden side"),
                loyalty: rule.loyalty,
                observed_at: tick,
                source: SOURCE.into(),
                proof: REGIME_RULE.into(),
            })
            .ok()?;
        Some((trial, group, bridge.organization))
    });
    let Some(Some((trial, group, organization))) = formed else {
        if let std::collections::btree_map::Entry::Vacant(first) = c.breakaway_denials.entry(origin)
        {
            first.insert(tick);
            acts.push(json!({
                "act": "inner_group_denied", "tick": tick, "origin": origin,
                "leader": leader, "people": people, "causes": causes, "by": by,
            }));
        }
        return Ok(false);
    };
    c.world = trial;
    acts.push(json!({
        "act": "inner_group_formed", "tick": tick, "origin": origin,
        "group": group, "organization": organization, "leader": leader,
        "people": people, "causes": causes, "allowed_by": by,
    }));
    Ok(true)
}
