//! Cross-store referential integrity for the composed World.
//!
//! Each subsystem validates its own invariants; these passes check what only
//! the composition can see: references between people, organizations,
//! accounts and cases, and that no fact is stamped after the canonical clock.
//! The passes run in a fixed order so a corrupt World reports a stable error.

use std::collections::BTreeMap;

use fde_types::{OrganizationId, Quantity, ResourceId};

use super::{World, WorldError};
use crate::{
    economy::AccountOwner,
    people::{LegalStatus, LifeState},
};

impl World {
    pub(super) fn validate_people_references(&self) -> Result<(), WorldError> {
        for (id, person) in &self.people {
            if *id != person.id {
                return Err(WorldError::InvalidPeople);
            }
            person.validate().map_err(|_| WorldError::InvalidPeople)?;
            if person.last_event_tick.is_some_and(|at| at > self.tick) {
                return Err(WorldError::InvalidPeople);
            }
            for belief in person.beliefs.values() {
                if belief.observed_at > self.tick {
                    return Err(WorldError::InvalidPeople);
                }
                if let Some(source) = belief.source {
                    self.require_person(source)?;
                }
            }
            for source in person
                .reputation_by_audience
                .values()
                .map(|record| record.source)
                .chain(
                    person
                        .social_by_audience
                        .values()
                        .map(|record| record.source),
                )
                .chain(person.reputation_history.iter().map(|event| event.source))
            {
                self.require_person(source)?;
            }
            if (person.activity.is_some() || person.suspended_activity.is_some())
                && !self.pending.contains_key(id)
            {
                return Err(WorldError::InvalidReservation);
            }
            for organization in [
                person.relations.membership,
                person.relations.employment,
                person.relations.protection,
            ]
            .into_iter()
            .flatten()
            .chain(person.relations.supplied_by.iter().copied())
            {
                self.require_organization(organization)?;
            }
            for audience in person
                .reputation_by_audience
                .keys()
                .chain(person.social_by_audience.keys())
                .chain(
                    person
                        .reputation_history
                        .iter()
                        .map(|event| &event.audience),
                )
            {
                self.require_organization(*audience)?;
            }
            let memberships: Vec<_> = self
                .institutions
                .organizations
                .values()
                .filter(|organization| {
                    organization
                        .members
                        .iter()
                        .any(|member| member.person == *id && member.left.is_none())
                })
                .map(|organization| organization.id)
                .collect();
            if memberships.as_slice() != person.relations.membership.as_slice() {
                return Err(WorldError::InvalidReference);
            }
        }
        Ok(())
    }

    pub(super) fn validate_economy_references(&self) -> Result<(), WorldError> {
        if self
            .economy
            .ledger
            .iter()
            .any(|entry| entry.tick > self.tick)
        {
            return Err(WorldError::InvalidEconomy);
        }
        for account in self.economy.accounts.values() {
            self.require_owner(account.owner)?;
        }
        for event in self.economy.ownership_history.values().flatten() {
            if event.tick > self.tick {
                return Err(WorldError::InvalidEconomy);
            }
            for owner in [event.previous_owner, Some(event.new_owner)]
                .into_iter()
                .flatten()
            {
                self.require_owner(owner)?;
            }
        }
        Ok(())
    }

    pub(super) fn validate_organization_references(&self) -> Result<(), WorldError> {
        for (id, organization) in &self.institutions.organizations {
            if *id != organization.id {
                return Err(WorldError::InvalidReference);
            }
            for member in &organization.members {
                self.require_person(member.person)?;
                if member.joined > self.tick || member.left.is_some_and(|at| at > self.tick) {
                    return Err(WorldError::InvalidInstitutions);
                }
            }
            for office in &organization.offices {
                for assignment in office
                    .titular
                    .iter()
                    .chain(&office.acting)
                    .chain(&office.history)
                {
                    let person = self
                        .people
                        .get(&assignment.person)
                        .ok_or(WorldError::MissingPerson(assignment.person))?;
                    // An open, unsuspended assignment needs a living, free
                    // holder; in an office held even in custody, a living one.
                    let holder_unavailable = person.life != LifeState::Alive
                        || (!office.held_in_custody
                            && matches!(person.legal_status, LegalStatus::Detained { .. }));
                    if assignment.start > self.tick
                        || assignment.end.is_some_and(|at| at > self.tick)
                        || (assignment.end.is_none() && !assignment.suspended && holder_unavailable)
                    {
                        return Err(WorldError::InvalidInstitutions);
                    }
                }
            }
            if organization.resources != self.owned_resources(*id)? {
                return Err(WorldError::InvalidEconomy);
            }
        }
        Ok(())
    }

    pub(super) fn validate_justice_references(&self) -> Result<(), WorldError> {
        for authority in &self.justice.authorities {
            self.require_organization(authority.organization)?;
        }
        for case in self.justice.cases.values() {
            self.require_person(case.subject)?;
        }
        Ok(())
    }

    fn require_person(&self, id: fde_types::PersonId) -> Result<(), WorldError> {
        if self.people.contains_key(&id) {
            Ok(())
        } else {
            Err(WorldError::MissingPerson(id))
        }
    }

    fn require_organization(&self, id: OrganizationId) -> Result<(), WorldError> {
        if self.institutions.organizations.contains_key(&id) {
            Ok(())
        } else {
            Err(WorldError::MissingOrganization(id))
        }
    }

    fn require_owner(&self, owner: AccountOwner) -> Result<(), WorldError> {
        match owner {
            AccountOwner::Person(id) => self.require_person(id),
            AccountOwner::Organization(id) => self.require_organization(id),
        }
    }

    /// Every bucket of every organization-owned account, summed per resource.
    pub(super) fn owned_resources(
        &self,
        owner: OrganizationId,
    ) -> Result<Vec<(ResourceId, Quantity)>, WorldError> {
        let mut totals = BTreeMap::<ResourceId, Quantity>::new();
        for account in self
            .economy
            .accounts
            .values()
            .filter(|account| account.owner == AccountOwner::Organization(owner))
        {
            for (resource, balance) in &account.balances {
                for amount in [
                    balance.available,
                    balance.reserved,
                    balance.in_transit,
                    balance.inaccessible,
                ] {
                    let total = totals.entry(*resource).or_insert(Quantity::ZERO);
                    *total = total.checked_add(amount).ok_or(WorldError::Overflow)?;
                }
            }
        }
        Ok(totals
            .into_iter()
            .filter(|(_, amount)| *amount != Quantity::ZERO)
            .collect())
    }

    /// Rewrite each organization's derived resource summary from the ledger.
    pub(super) fn refresh_resources(&mut self) -> Result<(), WorldError> {
        let summaries = self
            .institutions
            .organizations
            .keys()
            .map(|id| Ok((*id, self.owned_resources(*id)?)))
            .collect::<Result<Vec<_>, WorldError>>()?;
        for (id, resources) in summaries {
            self.institutions
                .organizations
                .get_mut(&id)
                .expect("known organization")
                .resources = resources;
        }
        Ok(())
    }
}
