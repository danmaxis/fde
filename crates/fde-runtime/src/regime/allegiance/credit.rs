//! A leader answers for what he orders: his people's trust in him moves
//! with how it turns out.
use super::*;

/// How much the trust of an organization's members in their leader moves
/// with what came of his orders, each 0 to 100, one of them at least more
/// than nothing. Less, where somebody he sent into another organization is
/// found out (`exposed`), is beaten for it (`hurt`) or killed for it, or he
/// has one of their own killed (`killed`). More, where what he ordered is
/// done (`succeeded`): somebody struck back at, somebody marked killed,
/// somebody he sent got out in time.
///
/// Only a leader who led already when it was ordered answers for it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Credit {
    #[serde(default)]
    pub exposed: u8,
    #[serde(default)]
    pub hurt: u8,
    #[serde(default)]
    pub killed: u8,
    #[serde(default)]
    pub succeeded: u8,
}

impl Credit {
    pub(super) fn is_valid(&self) -> bool {
        let all = [self.exposed, self.hurt, self.killed, self.succeeded];
        all.iter().all(|value| *value <= 100) && all.iter().any(|value| *value > 0)
    }
}

/// What came of an order: whose, about whom, given when, and what it does
/// to the trust in whoever gave it.
struct Outcome {
    organization: OrganizationId,
    over: PersonId,
    ordered: Tick,
    cause: &'static str,
    change: i16,
}

/// Who sent `person` into `organization`, and when, where somebody did.
/// They stayed the sender's from the tick they joined.
pub(super) fn sent_by(
    world: &World,
    person: PersonId,
    organization: OrganizationId,
) -> Option<(OrganizationId, Tick)> {
    let joined = world
        .join_receipts()
        .iter()
        .rev()
        .find(|receipt| {
            receipt.input.subject == person && receipt.input.organization == organization
        })
        .filter(|receipt| receipt.input.input_id.starts_with(PLANTED))?
        .input
        .observed_at;
    world
        .people()
        .get(&person)?
        .relations
        .affiliations
        .iter()
        .find(|row| row.since == joined && row.organization != organization)
        .map(|row| (row.organization, joined))
}

/// Since when `person` leads `organization`: in the first office they hold,
/// which is the one they lead by, or, where nobody holds one, as its
/// longest-standing member.
fn leads_since(world: &World, organization: OrganizationId, person: PersonId) -> Option<Tick> {
    let row = world.institutions().organizations.get(&organization)?;
    row.offices
        .iter()
        .flat_map(|office| &office.titular)
        .find(|seat| seat.end.is_none() && seat.person == person)
        .map(|seat| seat.start)
        .or_else(|| {
            row.members
                .iter()
                .find(|member| member.left.is_none() && member.person == person)
                .map(|member| member.joined)
        })
}

/// What this turn's acts say came of orders.
fn outcomes(world: &World, tick: Tick, rule: Credit, acts: &[Value]) -> Vec<Outcome> {
    let mut found = Vec::new();
    for row in acts {
        let id = |field: &str| row[field].as_u64();
        let Some((over, organization)) = id("person")
            .map(PersonId)
            .zip(id("organization").map(OrganizationId))
        else {
            continue;
        };
        let mut put = |organization, ordered, cause, by: u8, sign: i16| {
            if by > 0 {
                found.push(Outcome {
                    organization,
                    over,
                    ordered,
                    cause,
                    change: sign * i16::from(by),
                });
            }
        };
        match row["act"].as_str().unwrap_or_default() {
            // Told of in `main`, where they were sent.
            "reported" => {
                if let Some((sender, ordered)) = id("main")
                    .and_then(|main| sent_by(world, over, OrganizationId(main)))
                    .filter(|(sender, _)| *sender == organization)
                {
                    put(sender, ordered, "exposed", rule.exposed, -1);
                }
            }
            // He ordered them out this turn, whoever sent them.
            "extracted" => put(organization, tick, "succeeded", rule.succeeded, 1),
            "extraction_failed" => put(organization, tick, "exposed", rule.exposed, -1),
            // A beating of their kin is not one of somebody sent.
            "beaten" if row["for"].is_null() => {
                if let Some((sender, ordered)) = sent_by(world, over, organization) {
                    put(sender, ordered, "hurt", rule.hurt, -1);
                }
            }
            "mark_killed" => {
                if let Some((sender, ordered)) = sent_by(world, over, organization) {
                    put(sender, ordered, "killed", rule.killed, -1);
                }
                let ordered = id("since").map_or(tick, Tick::new);
                put(organization, ordered, "succeeded", rule.succeeded, 1);
            }
            "silenced_by_own" => put(organization, tick, "killed", rule.killed, -1),
            "retaliated" => put(organization, tick, "succeeded", rule.succeeded, 1),
            _ => {}
        }
    }
    found
}

/// Whoever leads answers for what this turn's acts say came of his orders.
pub(super) fn turn(
    c: &mut Canonical,
    tick: Tick,
    rule: Credit,
    acts: &mut Vec<Value>,
) -> Result<(), RuntimeError> {
    for outcome in outcomes(&c.world, tick, rule, acts) {
        let organization = outcome.organization;
        let Some(head) = leader(&c.world, organization).filter(|head| {
            leads_since(&c.world, organization, *head).is_some_and(|since| since <= outcome.ordered)
        }) else {
            continue;
        };
        answer(
            c,
            tick,
            (organization, head),
            (outcome.cause, outcome.change, Some(outcome.over)),
            acts,
        )?;
    }
    Ok(())
}

/// The trust of everybody `head` leads moves by `change`, for `cause`.
/// With nobody to think it, nothing is recorded.
pub(super) fn answer(
    c: &mut Canonical,
    tick: Tick,
    (organization, head): (OrganizationId, PersonId),
    (cause, change, over): (&str, i16, Option<PersonId>),
    acts: &mut Vec<Value>,
) -> Result<(), RuntimeError> {
    let people = members(&c.world, organization, head);
    if people.is_empty() || change == 0 {
        return Ok(());
    }
    for person in &people {
        soft(c.world.shift_regard(*person, head, change, 0))?;
    }
    acts.push(json!({
        "act": "leader_answers", "tick": tick, "person": head, "organization": organization,
        "cause": cause, "change": change, "over": over, "people": people,
    }));
    Ok(())
}
