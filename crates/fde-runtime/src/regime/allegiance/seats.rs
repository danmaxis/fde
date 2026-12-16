//! The seats of an organization that was founded: who leads, who answers to
//! him, and when they put him out. Core keeps the seats and lets them be
//! held in custody; who sits in them, and what keeps a leader, is here.
use super::*;
use fde_core::institutions::Organization;
use fde_core::world::{AppointInput, DeposeInput, FoundOffice, OpenOfficeInput};
use fde_types::OfficeId;

/// The name of the seat whose holder leads.
const LEADER: &str = "leader";

/// An organization that was founded has a leader, and one lieutenant more
/// for every `every` members past the first. Seats go by standing: what
/// somebody feels for the organization, then the longest member, then the
/// lower id; a lieutenant goes before a member for the leader's.
///
/// Each lieutenant begins with at least `begins` trust in the leader, for
/// the first period of either in the seat. The
/// leader keeps a lieutenant who trusts him `trust` or more and feels
/// `loyalty` or more for the organization; both must hold, and each asks
/// `held_more` more while he is in custody. The lieutenants he does not
/// keep put him out together where they are `support` percent or more of
/// all lieutenants, one in custody counting `held_weight` percent of one
/// who is free. The one of them with most standing leads.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Seats {
    pub every: u32,
    pub begins: u8,
    pub trust: u8,
    pub loyalty: u8,
    #[serde(default)]
    pub held_more: u8,
    pub held_weight: u8,
    pub support: u8,
}

/// Members with no seat who trust a lieutenant `margin` or more above the
/// leader are that lieutenant's. A lieutenant the leader does not keep, with
/// too few others to put him out, does it with his own, where they are
/// `at_least` or more and `support` percent of all who have no seat.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clique {
    pub margin: u8,
    pub at_least: u32,
    pub support: u8,
}

impl Clique {
    pub(super) fn is_valid(&self) -> bool {
        self.margin <= 100 && self.at_least >= 1 && (1..=100).contains(&self.support)
    }

    /// Which of `against` has enough of his own, the one with most first,
    /// and who they are.
    fn behind(
        &self,
        world: &World,
        (organization, leader): (OrganizationId, PersonId),
        against: &[PersonId],
    ) -> Option<(PersonId, Vec<PersonId>)> {
        let seated = seats(world, organization);
        let mut rest = by_standing(world, organization);
        rest.retain(|person| seated.iter().all(|(_, _, holder)| *holder != Some(*person)));
        rest.sort();
        let mut best: Option<(PersonId, Vec<PersonId>)> = None;
        for lieutenant in against {
            let own: Vec<PersonId> = rest
                .iter()
                .copied()
                .filter(|person| {
                    world.regard(*person, *lieutenant).trust
                        >= world.regard(*person, leader).trust + i16::from(self.margin)
                })
                .collect();
            if own.len() >= self.at_least as usize
                && own.len() * 100 >= usize::from(self.support) * rest.len()
                && best.as_ref().is_none_or(|(_, most)| own.len() > most.len())
            {
                best = Some((*lieutenant, own));
            }
        }
        best
    }
}

impl Seats {
    pub(super) fn is_valid(&self) -> bool {
        self.every >= 1
            && [
                self.begins,
                self.trust,
                self.loyalty,
                self.held_more,
                self.held_weight,
            ]
            .iter()
            .all(|value| *value <= 100)
            && (1..=100).contains(&self.support)
    }
}

/// The seats an organization is founded with, where `c` declares any.
pub(in crate::regime) fn first(c: &Canonical, leader: PersonId) -> Vec<FoundOffice> {
    c.config
        .regime
        .as_ref()
        .and_then(|regime| regime.allegiance.as_ref())
        .and_then(|rule| rule.seats)
        .map(|_| FoundOffice {
            name: LEADER.into(),
            holder: leader,
            held_in_custody: true,
        })
        .into_iter()
        .collect()
}

fn row(world: &World, organization: OrganizationId) -> Option<&Organization> {
    world
        .institutions()
        .organizations
        .get(&organization)
        .filter(|row| !row.dissolved)
}

/// Each seat and whoever sits in it, the leader's first.
fn seats(world: &World, organization: OrganizationId) -> Vec<(OfficeId, bool, Option<PersonId>)> {
    let mut seats: Vec<_> = row(world, organization)
        .into_iter()
        .flat_map(|row| &row.offices)
        .map(|office| {
            let holder = office
                .titular
                .iter()
                .find(|seat| seat.end.is_none())
                .map(|seat| seat.person);
            (office.id, office.name == LEADER, holder)
        })
        .collect();
    seats.sort_by_key(|(office, leads, _)| (!leads, *office));
    seats
}

fn in_custody(world: &World, person: PersonId) -> bool {
    world
        .people()
        .get(&person)
        .is_some_and(|person| matches!(person.legal_status, LegalStatus::Detained { .. }))
}

/// Its living members, the one with most standing first.
fn by_standing(world: &World, organization: OrganizationId) -> Vec<PersonId> {
    let mut people: Vec<_> = row(world, organization)
        .into_iter()
        .flat_map(|row| &row.members)
        .filter(|member| member.left.is_none() && living(world, member.person))
        .map(|member| {
            (
                std::cmp::Reverse(world.loyalty(member.person, None)),
                member.joined,
                member.person,
            )
        })
        .collect();
    people.sort();
    people.into_iter().map(|(_, _, person)| person).collect()
}

/// `subject` leaves `office`, and `successor` takes it where one is named.
fn vacate(
    c: &mut Canonical,
    tick: Tick,
    (organization, office): (OrganizationId, OfficeId),
    subject: PersonId,
    successor: Option<PersonId>,
) -> Result<bool, RuntimeError> {
    Ok(soft(c.world.record_deposition(DeposeInput {
        input_id: format!(
            "regime:allegiance:seat:left:{}:{}:{}",
            office.0,
            subject.0,
            tick.get()
        ),
        subject,
        organization,
        office,
        successor,
        observed_at: tick,
        source: SOURCE.into(),
        proof: REGIME_RULE.into(),
    }))?
    .is_some())
}

pub(super) fn turn(
    c: &mut Canonical,
    tick: Tick,
    (rule, clique): (Seats, Option<Clique>),
    acts: &mut Vec<Value>,
) -> Result<(), RuntimeError> {
    let founded: BTreeSet<OrganizationId> = c
        .world
        .foundings()
        .iter()
        .map(|receipt| receipt.organization)
        .collect();
    for organization in founded {
        if by_standing(&c.world, organization).is_empty() {
            continue;
        }
        trusts(c, tick, rule, organization);
        contest(c, tick, (rule, clique), organization, acts)?;
        fill(c, tick, organization, acts)?;
        open(c, tick, rule, organization, acts)?;
    }
    Ok(())
}

/// The lieutenants the leader does not keep put him out, where they are
/// enough, or one of them does with his own.
fn contest(
    c: &mut Canonical,
    tick: Tick,
    (rule, clique): (Seats, Option<Clique>),
    organization: OrganizationId,
    acts: &mut Vec<Value>,
) -> Result<(), RuntimeError> {
    let all = seats(&c.world, organization);
    let Some((office, leader)) = all
        .iter()
        .find_map(|(office, leads, holder)| leads.then_some(*office).zip(*holder))
    else {
        return Ok(());
    };
    let lieutenants: BTreeSet<PersonId> = all
        .iter()
        .filter(|(_, leads, _)| !leads)
        .filter_map(|(_, _, holder)| *holder)
        .filter(|person| *person != leader && living(&c.world, *person))
        .collect();
    let held = in_custody(&c.world, leader);
    let more = if held { i16::from(rule.held_more) } else { 0 };
    let asked = |least: u8| (i16::from(least) + more).min(100);
    let against: Vec<PersonId> = by_standing(&c.world, organization)
        .into_iter()
        .filter(|person| lieutenants.contains(person))
        .filter(|person| {
            c.world.regard(*person, leader).trust < asked(rule.trust)
                || i16::from(c.world.loyalty(*person, None)) < asked(rule.loyalty)
        })
        .collect();
    let weight: usize = against
        .iter()
        .map(|person| {
            if in_custody(&c.world, *person) {
                usize::from(rule.held_weight)
            } else {
                100
            }
        })
        .sum();
    let Some(next) = against.first().copied() else {
        return Ok(());
    };
    let (next, mut people, backed_by) = if weight >= usize::from(rule.support) * lieutenants.len() {
        (next, against, None)
    } else if let Some((own, backers)) =
        clique.and_then(|rule| rule.behind(&c.world, (organization, leader), &against))
    {
        (own, vec![own], Some(backers))
    } else {
        return Ok(());
    };
    if !vacate(c, tick, (organization, office), leader, Some(next))? {
        return Ok(());
    }
    people.sort();
    let mut row = json!({
        "act": "leader_deposed", "tick": tick, "person": leader, "by": next,
        "organization": organization, "people": people, "of": lieutenants.len(),
        "held": held, "weight": weight, "support": rule.support,
    });
    if let Some(backers) = backed_by {
        row["backed_by"] = json!(backers);
    }
    acts.push(row);
    Ok(())
}

/// Whoever leads sits in no other seat, and an empty seat goes by standing.
fn fill(
    c: &mut Canonical,
    tick: Tick,
    organization: OrganizationId,
    acts: &mut Vec<Value>,
) -> Result<(), RuntimeError> {
    let leader = |world: &World| {
        seats(world, organization)
            .into_iter()
            .find_map(|(_, leads, holder)| holder.filter(|_| leads))
    };
    for (office, leads, holder) in seats(&c.world, organization) {
        let head = leader(&c.world);
        if holder.is_some() && (leads || holder != head) {
            continue;
        }
        if let Some(head) = holder
            && !vacate(c, tick, (organization, office), head, None)?
        {
            continue;
        }
        let now = seats(&c.world, organization);
        let sits = |person: PersonId| now.iter().any(|(_, _, holder)| *holder == Some(person));
        // Whoever was put out of the leader's seat is not seated again.
        let put_out = |person: PersonId| {
            c.world.deposition_receipts().iter().any(|receipt| {
                receipt.input.subject == person
                    && now
                        .iter()
                        .any(|(office, leads, _)| *leads && *office == receipt.input.office)
            })
        };
        let standing = by_standing(&c.world, organization);
        let next = standing
            .iter()
            .copied()
            .filter(|person| leads && sits(*person))
            .chain(standing.iter().copied().filter(|person| !sits(*person)))
            .find(|person| !put_out(*person));
        let Some(next) = next else {
            continue;
        };
        let done = soft(c.world.record_appointment(AppointInput {
            input_id: format!(
                "regime:allegiance:seat:taken:{}:{}:{}",
                office.0,
                next.0,
                tick.get()
            ),
            subject: next,
            organization,
            office,
            observed_at: tick,
            source: SOURCE.into(),
            proof: REGIME_RULE.into(),
        }))?;
        if done.is_some() {
            acts.push(json!({
                "act": "seated", "tick": tick, "person": next, "organization": organization,
                "office": office, "by": head.filter(|head| *head != next),
            }));
        }
    }
    Ok(())
}

/// For the first period of a leader, or of a lieutenant, the lieutenant
/// trusts the leader at least as much as they begin with; from then on it
/// is what he made of it. A seat core filled when its holder died counts
/// like any other.
fn trusts(c: &mut Canonical, tick: Tick, rule: Seats, organization: OrganizationId) {
    let period = c
        .config
        .regime
        .as_ref()
        .map_or(1, |regime| regime.period_ticks);
    let sitting: Vec<(bool, PersonId, Tick)> = row(&c.world, organization)
        .into_iter()
        .flat_map(|row| &row.offices)
        .filter_map(|office| {
            office
                .titular
                .iter()
                .find(|seat| seat.end.is_none())
                .map(|seat| (office.name == LEADER, seat.person, seat.start))
        })
        .collect();
    let Some((_, leader, since)) = sitting.iter().find(|(leads, ..)| *leads).copied() else {
        return;
    };
    for (_, person, seated) in sitting {
        let began = since.get().max(seated.get());
        if person == leader || began.saturating_add(period) < tick.get() {
            continue;
        }
        let lacks = i16::from(rule.begins) - c.world.regard(person, leader).trust;
        if lacks > 0 {
            let _ = c.world.shift_regard(person, leader, lacks, 0);
        }
    }
}

/// The seats its members ask for and it does not have yet. Nobody sits in
/// a new one until the next period.
fn open(
    c: &mut Canonical,
    tick: Tick,
    rule: Seats,
    organization: OrganizationId,
    acts: &mut Vec<Value>,
) -> Result<(), RuntimeError> {
    let people = by_standing(&c.world, organization).len();
    let asked = people.saturating_sub(1) / rule.every.max(1) as usize;
    let names = std::iter::once(LEADER.to_string())
        .chain((1..=asked).map(|number| format!("lieutenant {number}")));
    for name in names {
        let Some(row) = row(&c.world, organization) else {
            return Ok(());
        };
        if row.offices.iter().any(|office| office.name == name) {
            continue;
        }
        let opened = soft(c.world.open_office(OpenOfficeInput {
            input_id: format!("regime:allegiance:seat:{}:{name}", organization.0),
            organization,
            name: name.clone(),
            held_in_custody: true,
            observed_at: tick,
            source: SOURCE.into(),
            proof: REGIME_RULE.into(),
        }))?;
        if let Some(receipt) = opened {
            acts.push(json!({
                "act": "seat_opened", "tick": tick, "organization": organization,
                "office": receipt.office, "name": name,
            }));
        }
    }
    Ok(())
}
