//! A leader looks for whoever at his own table tells a rival of his orders.
use super::*;
use std::collections::BTreeSet;

/// Those seated beside a leader know whom he sends into another
/// organization. One of them who is secretly of that one, and more loyal to
/// it, tells it of them, at `tells` in a hundred a period, while free.
///
/// The leader learns only that it was known: somebody he sent is told of,
/// or is in danger and has to be got out. He takes everybody who knew of
/// the order to be `suspicion` less loyal, and tries the one he takes to be
/// least loyal, at `test_at` or less, with an order only they know of. If
/// it comes to a rival within `within_ticks` he accuses them; if not, they
/// are cleared. One who is a rival's tells it at `tells` in a hundred a
/// period as before, and is found out; an order may also come out by itself,
/// at `leaks` in a hundred a period. Then nothing can be shown of the one
/// accused, whatever they are, and they trust him `wronged` less. He trusts
/// whoever he accuses `doubted` less.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inquiry {
    pub tells: u8,
    pub suspicion: u8,
    pub test_at: u8,
    pub within_ticks: u64,
    #[serde(default)]
    pub leaks: u8,
    #[serde(default)]
    pub wronged: u8,
    #[serde(default)]
    pub doubted: u8,
}

impl Inquiry {
    pub(super) fn is_valid(&self) -> bool {
        (1..=100).contains(&self.tells)
            && (1..=100).contains(&self.suspicion)
            // Somebody nothing is held against is not tried.
            && self.test_at < 100
            && (1..=MAX_REGIME_DUE_TICKS).contains(&self.within_ticks)
            && [self.leaks, self.wronged, self.doubted]
                .iter()
                .all(|value| *value <= 100)
    }
}

/// Somebody under trial: who, by which leader, and since when.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoyaltyTest {
    pub of: PersonId,
    pub by: PersonId,
    pub since: Tick,
}

/// By the organization whose leader it is: one at a time.
pub type LoyaltyTests = BTreeMap<OrganizationId, LoyaltyTest>;

/// Those seated beside `head` who were when an order was given at `ordered`.
fn knew(
    world: &World,
    organization: OrganizationId,
    head: PersonId,
    ordered: Tick,
) -> BTreeSet<PersonId> {
    world
        .institutions()
        .organizations
        .get(&organization)
        .into_iter()
        .flat_map(|row| &row.offices)
        .flat_map(|office| &office.titular)
        .filter(|seat| seat.end.is_none() && seat.start <= ordered && seat.person != head)
        .map(|seat| seat.person)
        .filter(|person| living(world, *person))
        .collect()
}

/// Whether `person` is secretly of `rival` and more loyal to it than to
/// where they belong.
pub(super) fn is_of(world: &World, person: PersonId, rival: OrganizationId) -> bool {
    world
        .affiliation(person, rival)
        .is_some_and(|row| row.secret && row.loyalty > world.loyalty(person, None))
}

/// Whoever is a rival's tells it of those sent into it whom they know of.
pub(super) fn tell(
    c: &mut Canonical,
    tick: Tick,
    rule: Inquiry,
    acts: &mut Vec<Value>,
) -> Result<(), RuntimeError> {
    let sent: Vec<(PersonId, OrganizationId, OrganizationId, Tick)> = c
        .world
        .people()
        .values()
        .filter(|person| person.life == LifeState::Alive)
        .filter_map(|person| {
            let main = person.relations.membership?;
            let (sender, ordered, _) = credit::sent_by(&c.world, person.id, main)?;
            c.world
                .affiliation(person.id, sender)
                .filter(|row| row.secret)?;
            Some((person.id, main, sender, ordered))
        })
        .collect();
    for (agent, main, sender, ordered) in sent {
        let Some(head) = leader(&c.world, sender) else {
            continue;
        };
        // It hears of them from its leader, or whoever is there.
        let Some(to) = leader(&c.world, main)
            .filter(|person| *person != agent)
            .or_else(|| {
                by_standing(&c.world, main)
                    .into_iter()
                    .find(|person| *person != agent)
            })
        else {
            continue;
        };
        if c.world
            .affiliation(agent, sender)
            .is_some_and(|row| row.known_to.contains_key(&to))
        {
            continue;
        }
        let by = knew(&c.world, sender, head, ordered)
            .into_iter()
            .filter(|person| extract::free(&c.world, *person) && is_of(&c.world, *person, main))
            .find(|person| {
                roll(c.seed, *person, tick, 45u64.wrapping_add(agent.0)) < u64::from(rule.tells)
            });
        if let Some(by) = by
            && soft(c.world.learn_affiliation(to, agent, sender))?.is_some()
        {
            acts.push(json!({
                "act": "order_betrayed", "tick": tick, "person": agent,
                "organization": sender, "main": main, "by": by, "to": to,
            }));
        }
    }
    Ok(())
}

/// The trial under way goes on, and a new one begins where there is
/// somebody to try. Who was found out, with whose they are.
pub(super) fn turn(
    c: &mut Canonical,
    tick: Tick,
    rule: Inquiry,
    acts: &mut Vec<Value>,
) -> Result<BTreeSet<(PersonId, OrganizationId)>, RuntimeError> {
    let mut found = BTreeSet::new();
    let organizations: Vec<OrganizationId> = c
        .world
        .institutions()
        .organizations
        .values()
        .filter(|row| !row.dissolved)
        .map(|row| row.id)
        .collect();
    c.loyalty_tests
        .retain(|organization, _| organizations.contains(organization));
    for organization in organizations {
        let head = leader(&c.world, organization);
        let Some(test) = c.loyalty_tests.get(&organization).copied() else {
            if let Some(head) = head.filter(|head| extract::free(&c.world, *head)) {
                begin(c, tick, rule, (organization, head), acts);
            }
            continue;
        };
        // Another leads now, or they are no longer at his table.
        if head != Some(test.by)
            || !knew(&c.world, organization, test.by, test.since).contains(&test.of)
        {
            c.loyalty_tests.remove(&organization);
            continue;
        }
        let entry = |act: &str| {
            json!({
                "act": act, "tick": tick, "person": test.of, "organization": organization,
                "by": test.by,
            })
        };
        let rival = c.world.people()[&test.of]
            .relations
            .affiliations
            .iter()
            .filter(|row| row.ended.is_none() && row.secret)
            .map(|row| row.organization)
            .find(|rival| {
                hostile(&c.world, organization, *rival) && is_of(&c.world, test.of, *rival)
            })
            .filter(|_| {
                extract::free(&c.world, test.of)
                    && roll(c.seed, test.of, tick, 46) < u64::from(rule.tells)
            });
        let out = roll(c.seed, test.of, tick, 47) < u64::from(rule.leaks);
        if rival.is_some() || out {
            c.loyalty_tests.remove(&organization);
            let mut row = entry("accused");
            row["proven"] = json!(rival.is_some());
            row["rival"] = json!(rival);
            acts.push(row);
            soft(
                c.world
                    .shift_regard(test.by, test.of, -i16::from(rule.doubted), 0),
            )?;
            match rival {
                Some(rival) => {
                    if soft(c.world.disclose_affiliation(test.of, rival))?.is_some() {
                        found.insert((test.of, rival));
                    }
                }
                None => {
                    soft(
                        c.world
                            .shift_regard(test.of, test.by, -i16::from(rule.wronged), 0),
                    )?;
                }
            }
        } else if tick.get() >= test.since.get().saturating_add(rule.within_ticks) {
            c.loyalty_tests.remove(&organization);
            // Nothing is held against them any more.
            soft(c.world.shift_seen_loyalty(test.by, test.of, 100))?;
            acts.push(entry("cleared"));
        }
    }
    Ok(found)
}

/// He tries whoever of those beside him he takes to be least loyal.
fn begin(
    c: &mut Canonical,
    tick: Tick,
    rule: Inquiry,
    (organization, head): (OrganizationId, PersonId),
    acts: &mut Vec<Value>,
) {
    let next = knew(&c.world, organization, head, tick)
        .into_iter()
        .map(|person| {
            let seen = c.world.seen_loyalty(head, person);
            (
                seen,
                c.world.regard(head, person).trust,
                standing(&c.world, person, organization),
            )
        })
        .filter(|(seen, ..)| *seen <= rule.test_at)
        .min();
    if let Some((seen, _, (_, _, person))) = next {
        c.loyalty_tests.insert(
            organization,
            LoyaltyTest {
                of: person,
                by: head,
                since: tick,
            },
        );
        acts.push(json!({
            "act": "tested", "tick": tick, "person": person, "organization": organization,
            "by": head, "seen": seen,
        }));
    }
}

/// What this turn's acts let a leader see was known to a rival: he suspects
/// whoever knew of the order, and whoever went for somebody and failed.
pub(super) fn suspect(
    c: &mut Canonical,
    tick: Tick,
    rule: Inquiry,
    acts: &mut Vec<Value>,
) -> Result<(), RuntimeError> {
    let mut rows = Vec::new();
    for row in acts.iter() {
        let act = row["act"].as_str().unwrap_or_default();
        if !["reported", "extracted", "extraction_failed"].contains(&act) {
            continue;
        }
        let id = |field: &str| row[field].as_u64();
        let Some(((agent, organization), main)) = id("person")
            .map(PersonId)
            .zip(id("organization").map(OrganizationId))
            .zip(id("main").map(OrganizationId))
        else {
            continue;
        };
        // Only whom he sent himself, and led already when he did.
        let Some((head, ordered)) = credit::sent_by(&c.world, agent, main)
            .filter(|(sender, ..)| *sender == organization)
            .and_then(|(_, ordered, _)| Some((leader(&c.world, organization)?, ordered)))
            .filter(|(head, ordered)| {
                credit::leads_since(&c.world, organization, *head)
                    .is_some_and(|since| since <= *ordered)
            })
        else {
            continue;
        };
        let mut people = knew(&c.world, organization, head, ordered);
        if act == "extraction_failed"
            && let Some(went) = id("by").map(PersonId).filter(|went| *went != head)
        {
            people.insert(went);
        }
        if people.is_empty() {
            continue;
        }
        for person in &people {
            soft(
                c.world
                    .shift_seen_loyalty(head, *person, -i16::from(rule.suspicion)),
            )?;
        }
        rows.push(json!({
            "act": "suspected", "tick": tick, "organization": organization, "by": head,
            "over": agent, "people": people, "change": -i64::from(rule.suspicion),
        }));
    }
    acts.extend(rows);
    Ok(())
}
