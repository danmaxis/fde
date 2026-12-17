//! A leader has somebody he sent got out before they are told of.
use super::*;
use std::collections::BTreeSet;

/// How the joining of somebody got out is entered, and their leaving.
const EXTRACTED: &str = "extracted";

/// Somebody sent into another organization is in danger once a living
/// member of it has found them out. At `word` in a hundred a period their
/// leader hears of it and orders them out. The free member of his with whom
/// he shares the most trust, `trust` at least each way, gets them out; with
/// nobody like that he goes himself, if he is free. Somebody in custody
/// cannot be got out. At `slips` in a hundred it fails and gives them away,
/// and always where whoever goes is secretly the other organization's;
/// done, whoever did it and the leader trust each other `bond` more.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Extract {
    pub word: u8,
    pub trust: u8,
    pub slips: u8,
    #[serde(default)]
    pub bond: u8,
}

impl Extract {
    pub(super) fn is_valid(&self) -> bool {
        (1..=100).contains(&self.word)
            && [self.trust, self.slips, self.bond]
                .iter()
                .all(|value| *value <= 100)
    }
}

/// Whether `person` was once got out of `organization`: they are known
/// there.
pub(super) fn was_out_of(world: &World, person: PersonId, organization: OrganizationId) -> bool {
    let prefix = format!("regime:allegiance:{EXTRACTED}:");
    world.departure_receipts().iter().any(|receipt| {
        receipt.input.subject == person
            && receipt.input.organization == organization
            && receipt.input.input_id.starts_with(&prefix)
    })
}

pub(super) fn free(world: &World, person: PersonId) -> bool {
    living(world, person)
        && world
            .people()
            .get(&person)
            .is_some_and(|row| !matches!(row.legal_status, LegalStatus::Detained { .. }))
}

/// Who gets somebody out for `head`: see `Extract`.
fn sent_for(
    world: &World,
    organization: OrganizationId,
    head: PersonId,
    trust: u8,
) -> Option<PersonId> {
    members(world, organization, head)
        .into_iter()
        .filter(|person| free(world, *person))
        .map(|person| {
            let both = world
                .regard(head, person)
                .trust
                .min(world.regard(person, head).trust);
            (both, person)
        })
        .filter(|(both, _)| *both >= i16::from(trust))
        .max_by_key(|(both, person)| {
            (
                *both,
                std::cmp::Reverse(standing(world, *person, organization)),
            )
        })
        .map(|(_, person)| person)
        .or_else(|| free(world, head).then_some(head))
}

/// Everybody in danger whose leader hears of it is got out, or given away
/// in the attempt: those, with whose they are, are returned.
pub(super) fn turn(
    c: &mut Canonical,
    tick: Tick,
    rule: Extract,
    acts: &mut Vec<Value>,
) -> Result<BTreeSet<(PersonId, OrganizationId)>, RuntimeError> {
    let mut slipped = BTreeSet::new();
    let agents: Vec<(PersonId, OrganizationId, OrganizationId, u8)> = c
        .world
        .people()
        .values()
        .filter(|person| free(&c.world, person.id))
        .filter_map(|person| {
            let main = person.relations.membership?;
            let (sender, ..) = credit::sent_by(&c.world, person.id, main)?;
            let row = c
                .world
                .affiliation(person.id, sender)
                .filter(|row| row.secret)?;
            let inside = members(&c.world, main, person.id);
            row.known_to
                .keys()
                .any(|knower| {
                    // One of the sender's own is no danger to them.
                    inside.contains(knower) && c.world.affiliation(*knower, sender).is_none()
                })
                .then_some((person.id, main, sender, row.loyalty))
        })
        .collect();
    for (agent, main, sender, loyalty) in agents {
        if roll(c.seed, agent, tick, 43) >= u64::from(rule.word) {
            continue;
        }
        let Some(head) = leader(&c.world, sender) else {
            continue;
        };
        let Some(by) = sent_for(&c.world, sender, head, rule.trust) else {
            continue;
        };
        let entry = |act: &str| {
            json!({
                "act": act, "tick": tick, "person": agent, "organization": sender,
                "main": main, "by": by, "leader": head,
            })
        };
        if roll(c.seed, agent, tick, 44) < u64::from(rule.slips)
            || inquiry::is_of(&c.world, by, main)
        {
            if soft(c.world.disclose_affiliation(agent, sender))?.is_some() {
                acts.push(entry("extraction_failed"));
                slipped.insert((agent, sender));
            }
            continue;
        }
        if !leave(c, tick, agent, main, EXTRACTED)?
            || soft(c.world.end_affiliation(agent, sender))?.is_none()
        {
            continue;
        }
        let joined = soft(c.world.record_joining(JoinInput {
            input_id: format!(
                "regime:allegiance:{EXTRACTED}:joined:{}:{}:{}",
                agent.0,
                sender.0,
                tick.get()
            ),
            subject: agent,
            organization: sender,
            observed_at: tick,
            source: SOURCE.into(),
            proof: REGIME_RULE.into(),
            // As loyal as they stayed while they were in there.
            loyalty: Some(loyalty),
        }))?;
        if joined.is_none() {
            continue;
        }
        acts.push(entry("extracted"));
        if by != head && rule.bond > 0 {
            for (from, toward) in [(head, by), (by, head)] {
                soft(c.world.shift_regard(from, toward, i16::from(rule.bond), 0))?;
            }
        }
    }
    Ok(slipped)
}
