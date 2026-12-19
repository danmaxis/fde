//! People of several organizations. Besides the main membership, which the
//! rest of the world reads, somebody may belong to others, openly or in
//! secret. Core keeps the rows, who knows of a secret, what each person
//! feels for each of their organizations and how loyal each observer takes
//! them to be. Who may join what, what moves loyalty and what follows from
//! a secret found out belong to the host.
use fde_types::{OrganizationId, PersonId, Tick};
use serde::{Deserialize, Serialize};

use super::logistics::ensure;
use super::{World, WorldError};
use crate::people::{Affiliation, FULL_LOYALTY, LifeState};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AffiliateInput {
    pub subject: PersonId,
    pub organization: OrganizationId,
    pub secret: bool,
    pub loyalty: u8,
}

fn moved(now: u8, by: i16) -> u8 {
    u8::try_from(
        i16::from(now)
            .saturating_add(by)
            .clamp(0, i16::from(FULL_LOYALTY)),
    )
    .unwrap_or(FULL_LOYALTY)
}

impl World {
    /// The further membership of `subject` in `organization` under way.
    pub fn affiliation(
        &self,
        subject: PersonId,
        organization: OrganizationId,
    ) -> Option<&Affiliation> {
        self.people.get(&subject).and_then(|person| {
            person
                .relations
                .affiliations
                .iter()
                .find(|row| row.organization == organization && row.ended.is_none())
        })
    }

    fn affiliation_mut(
        &mut self,
        subject: PersonId,
        organization: OrganizationId,
    ) -> Result<&mut Affiliation, WorldError> {
        self.people
            .get_mut(&subject)
            .ok_or(WorldError::MissingPerson(subject))?
            .relations
            .affiliations
            .iter_mut()
            .find(|row| row.organization == organization && row.ended.is_none())
            .ok_or(WorldError::InvalidBinding)
    }

    /// The living `subject` belongs to `organization` besides their main
    /// one from this tick.
    pub fn affiliate(&mut self, input: AffiliateInput) -> Result<(), WorldError> {
        let tick = self.tick;
        ensure(
            input.loyalty <= FULL_LOYALTY
                && self
                    .institutions
                    .organizations
                    .get(&input.organization)
                    .is_some_and(|organization| !organization.dissolved)
                && self
                    .affiliation(input.subject, input.organization)
                    .is_none(),
            WorldError::InvalidBinding,
        )?;
        let person = self
            .people
            .get_mut(&input.subject)
            .ok_or(WorldError::MissingPerson(input.subject))?;
        ensure(
            person.life == LifeState::Alive
                && person.relations.membership != Some(input.organization),
            WorldError::InvalidBinding,
        )?;
        person.relations.affiliations.push(Affiliation {
            organization: input.organization,
            since: tick,
            ended: None,
            secret: input.secret,
            loyalty: input.loyalty,
            known_to: Default::default(),
        });
        Ok(())
    }

    /// It ends at this tick and stays on record.
    pub fn end_affiliation(
        &mut self,
        subject: PersonId,
        organization: OrganizationId,
    ) -> Result<(), WorldError> {
        let tick = self.tick;
        self.affiliation_mut(subject, organization)?.ended = Some(tick);
        Ok(())
    }

    /// A secret one becomes open.
    pub fn disclose_affiliation(
        &mut self,
        subject: PersonId,
        organization: OrganizationId,
    ) -> Result<(), WorldError> {
        self.affiliation_mut(subject, organization)?.secret = false;
        Ok(())
    }

    /// The living `observer` finds out the secret membership of `subject`.
    pub fn learn_affiliation(
        &mut self,
        observer: PersonId,
        subject: PersonId,
        organization: OrganizationId,
    ) -> Result<(), WorldError> {
        let tick = self.tick;
        ensure(
            observer != subject
                && self
                    .people
                    .get(&observer)
                    .is_some_and(|person| person.life == LifeState::Alive),
            WorldError::InvalidBinding,
        )?;
        self.affiliation_mut(subject, organization)?
            .known_to
            .entry(observer)
            .or_insert(tick);
        Ok(())
    }

    /// Whether the living `observer` knows of it: an open one is known to
    /// all, a secret one to whoever found it out.
    pub fn knows_affiliation(
        &self,
        observer: PersonId,
        subject: PersonId,
        organization: OrganizationId,
    ) -> bool {
        self.people
            .get(&observer)
            .is_some_and(|person| person.life == LifeState::Alive)
            && self
                .affiliation(subject, organization)
                .is_some_and(|row| !row.secret || row.known_to.contains_key(&observer))
    }

    /// What `subject` feels for `organization`, or for the main one.
    pub fn loyalty(&self, subject: PersonId, organization: Option<OrganizationId>) -> u8 {
        match organization {
            None => self
                .people
                .get(&subject)
                .map_or(0, |person| person.relations.loyalty),
            Some(organization) => self
                .affiliation(subject, organization)
                .map_or(0, |row| row.loyalty),
        }
    }

    /// Move it by so much, kept within 0 to 100.
    pub fn shift_loyalty(
        &mut self,
        subject: PersonId,
        organization: Option<OrganizationId>,
        by: i16,
    ) -> Result<u8, WorldError> {
        let loyalty = match organization {
            None => {
                &mut self
                    .people
                    .get_mut(&subject)
                    .ok_or(WorldError::MissingPerson(subject))?
                    .relations
                    .loyalty
            }
            Some(organization) => &mut self.affiliation_mut(subject, organization)?.loyalty,
        };
        *loyalty = moved(*loyalty, by);
        Ok(*loyalty)
    }

    /// How loyal to their main organization `observer` takes `subject` to be.
    pub fn seen_loyalty(&self, observer: PersonId, subject: PersonId) -> u8 {
        self.people
            .get(&subject)
            .and_then(|person| person.relations.seen.get(&observer))
            .copied()
            .unwrap_or(FULL_LOYALTY)
    }

    /// Move that view by so much, kept within 0 to 100.
    pub fn shift_seen_loyalty(
        &mut self,
        observer: PersonId,
        subject: PersonId,
        by: i16,
    ) -> Result<u8, WorldError> {
        ensure(
            observer != subject && self.people.contains_key(&observer),
            WorldError::InvalidBinding,
        )?;
        let person = self
            .people
            .get_mut(&subject)
            .ok_or(WorldError::MissingPerson(subject))?;
        let next = moved(
            person
                .relations
                .seen
                .get(&observer)
                .copied()
                .unwrap_or(FULL_LOYALTY),
            by,
        );
        if next == FULL_LOYALTY {
            person.relations.seen.remove(&observer);
        } else {
            person.relations.seen.insert(observer, next);
        }
        Ok(next)
    }

    /// Move what `from` holds against `toward` by so much, kept within 0
    /// to 100; one way only. No relation is kept where all of it is
    /// nothing. What moves it, and by how much, is the host's to say. What
    /// it is afterwards.
    pub fn shift_hostility(
        &mut self,
        from: OrganizationId,
        toward: OrganizationId,
        by: i16,
    ) -> Result<i32, WorldError> {
        ensure(
            from != toward && self.institutions.organizations.contains_key(&toward),
            WorldError::InvalidReference,
        )?;
        let organization = self
            .institutions
            .organizations
            .get_mut(&from)
            .ok_or(WorldError::InvalidReference)?;
        let at = organization
            .relations
            .binary_search_by_key(&toward, |relation| relation.target);
        let now = at.map_or(0, |index| organization.relations[index].hostility);
        let next = now.saturating_add(i32::from(by)).clamp(0, 100);
        match at {
            Ok(index) => {
                let relation = &mut organization.relations[index];
                relation.hostility = next;
                if [
                    relation.trust,
                    relation.hostility,
                    relation.dependence,
                    relation.legal_cooperation,
                ] == [0; 4]
                {
                    organization.relations.remove(index);
                }
            }
            Err(index) if next > 0 => organization.relations.insert(
                index,
                crate::institutions::Relation {
                    target: toward,
                    trust: 0,
                    hostility: next,
                    dependence: 0,
                    legal_cooperation: 0,
                },
            ),
            Err(_) => {}
        }
        Ok(next)
    }

    /// Everybody's view of `subject` is forgotten: they are taken at their
    /// word again. How many views there were.
    pub fn forget_seen_loyalty(&mut self, subject: PersonId) -> Result<usize, WorldError> {
        let person = self
            .people
            .get_mut(&subject)
            .ok_or(WorldError::MissingPerson(subject))?;
        Ok(std::mem::take(&mut person.relations.seen).len())
    }

    /// The organization that controls `organization` from inside: the one
    /// to which more than half of those who exercise its offices now
    /// belong besides and are more loyal than to their own. An office is
    /// exercised by its holders who are not suspended and by whoever
    /// covers for one who is. Where several organizations qualify, the one
    /// those people are more loyal to, all together; equally, none. None
    /// where nobody exercises an office.
    pub fn controller_of(&self, organization: OrganizationId) -> Option<OrganizationId> {
        let holders: std::collections::BTreeSet<PersonId> = self
            .institutions
            .organizations
            .get(&organization)?
            .offices
            .iter()
            .flat_map(|office| office.titular.iter().chain(&office.acting))
            .filter(|row| row.end.is_none() && !row.suspended)
            .map(|row| row.person)
            .filter(|person| {
                self.people.get(person).is_some_and(|person| {
                    person.life == LifeState::Alive
                        && person.relations.membership == Some(organization)
                })
            })
            .collect();
        // By organization: how many of them serve it, and how loyal to it
        // they are together.
        let mut served = std::collections::BTreeMap::<OrganizationId, (usize, u32)>::new();
        for holder in &holders {
            let relations = &self.people[holder].relations;
            for row in &relations.affiliations {
                if row.ended.is_none() && row.loyalty > relations.loyalty {
                    let entry = served.entry(row.organization).or_default();
                    entry.0 += 1;
                    entry.1 += u32::from(row.loyalty);
                }
            }
        }
        let mut within: Vec<(u32, OrganizationId)> = served
            .into_iter()
            .filter(|(_, (count, _))| count * 2 > holders.len())
            .map(|(inner, (_, loyalty))| (loyalty, inner))
            .collect();
        within.sort_by(|a, b| b.cmp(a));
        match within.as_slice() {
            [(first, _), (second, _), ..] if first == second => None,
            [(_, inner), ..] => Some(*inner),
            [] => None,
        }
    }

    /// Rows name known organizations other than the main one, at most one
    /// under way for each, in order of beginning; whoever knows a secret or
    /// holds a view is somebody else who is known; everything is within
    /// bounds and kept only where it is anything.
    pub(super) fn validate_allegiances(&self) -> Result<(), WorldError> {
        let invalid = WorldError::InvalidReceipt;
        for person in self.people.values() {
            let relations = &person.relations;
            ensure(relations.loyalty <= FULL_LOYALTY, invalid.clone())?;
            let mut open = std::collections::BTreeSet::new();
            let mut last = Tick::ZERO;
            for row in &relations.affiliations {
                ensure(
                    self.institutions
                        .organizations
                        .contains_key(&row.organization)
                        && row.loyalty <= FULL_LOYALTY
                        && row.since >= last
                        && row.since <= self.tick
                        && row
                            .ended
                            .is_none_or(|ended| ended >= row.since && ended <= self.tick)
                        && row.known_to.iter().all(|(observer, since)| {
                            *observer != person.id
                                && self.people.contains_key(observer)
                                && *since >= row.since
                                && *since <= self.tick
                        }),
                    invalid.clone(),
                )?;
                last = row.since;
                if row.ended.is_none() {
                    ensure(
                        relations.membership != Some(row.organization)
                            && open.insert(row.organization),
                        invalid.clone(),
                    )?;
                }
            }
            for (observer, seen) in &relations.seen {
                ensure(
                    *observer != person.id
                        && self.people.contains_key(observer)
                        && *seen < FULL_LOYALTY,
                    invalid.clone(),
                )?;
            }
        }
        Ok(())
    }
}
