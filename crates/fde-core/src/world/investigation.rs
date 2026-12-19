//! Who investigates a case: one person, one case at a time, for as long as
//! their work takes (A14, step 6).
//!
//! Which office investigates, who is put on which case and how long they
//! need is the host's policy. Core holds that whoever is named can do it:
//! alive, free, exercising that office, not at work on another case and not
//! accused in this one.
use fde_types::{OfficeId, OrganizationId, PersonId, Tick};
use serde::{Deserialize, Serialize};

use super::{World, WorldError};
use crate::{
    justice::{CaseStage, Competency, Investigation},
    people::{LegalStatus, LifeState},
};

/// Put one person on one case. A case only reported is taken up by it; one
/// already under investigation goes to them where whoever was on it can no
/// longer do it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssignInvestigator {
    pub case_id: String,
    pub authority: OrganizationId,
    /// The office of the authority they investigate from.
    pub office: OfficeId,
    pub person: PersonId,
    /// The tick their work is done, after now.
    pub until: Tick,
}

impl World {
    /// Whether `person` can investigate from `office` of `authority`: alive,
    /// free and exercising it.
    pub fn can_investigate(
        &self,
        authority: OrganizationId,
        office: OfficeId,
        person: PersonId,
    ) -> bool {
        self.people.get(&person).is_some_and(|row| {
            row.life == LifeState::Alive
                && !matches!(row.legal_status, LegalStatus::Detained { .. })
        }) && self
            .institutions
            .organizations
            .get(&authority)
            .filter(|organization| !organization.dissolved)
            .and_then(|organization| organization.offices.iter().find(|row| row.id == office))
            .is_some_and(|office| {
                office
                    .titular
                    .iter()
                    .chain(office.acting.iter())
                    .any(|seat| seat.person == person && seat.end.is_none() && !seat.suspended)
            })
    }

    pub fn assign_investigator(&mut self, input: AssignInvestigator) -> Result<(), WorldError> {
        let AssignInvestigator {
            case_id,
            authority,
            office,
            person,
            until,
        } = input;
        let case = self
            .justice
            .cases
            .get(&case_id)
            .ok_or(WorldError::InvalidCase)?;
        if until <= self.tick
            || case.subject == person
            || !self.can_investigate(authority, office, person)
            || self.justice.case_of(person, self.tick).is_some()
            || !self.can_spare(authority, person)
        {
            return Err(WorldError::InvalidCase);
        }
        let taken_up = case.stage == CaseStage::Investigating;
        if taken_up {
            // Theirs to take over: the same authority has it, and nobody
            // able to is on it.
            let same = case
                .filings
                .last()
                .is_some_and(|filing| filing.authority == authority);
            if !same
                || !self.has_current_operational_authority(
                    authority,
                    Competency::Investigate,
                    &case.jurisdiction,
                )
                || self.investigator_able(&case_id)
            {
                return Err(WorldError::InvalidCase);
            }
        } else if case.stage != CaseStage::Reported {
            return Err(WorldError::InvalidCase);
        }
        self.transaction(|candidate| {
            if !taken_up {
                candidate.advance_case(
                    &case_id,
                    CaseStage::Investigating,
                    authority,
                    Some(person),
                )?;
            }
            candidate
                .justice
                .put_on(
                    &case_id,
                    Investigation {
                        authority,
                        office,
                        person,
                        taken: candidate.tick,
                        until,
                        ended: None,
                    },
                )
                .map_err(|_| WorldError::InvalidCase)
        })
    }

    /// Whether somebody is on the case and can still do it.
    pub fn investigator_able(&self, case_id: &str) -> bool {
        self.justice
            .investigator_of(case_id)
            .is_some_and(|row| self.can_investigate(row.authority, row.office, row.person))
    }

    pub(super) fn validate_investigations(&self) -> Result<(), WorldError> {
        let unknown = |row: &Investigation| {
            !self.people.contains_key(&row.person)
                || !self.institutions.organizations.contains_key(&row.authority)
                || row.taken > self.tick
                || row.ended.is_some_and(|ended| ended > self.tick)
        };
        if self.justice.investigations.values().flatten().any(unknown) {
            return Err(WorldError::InvalidCase);
        }
        Ok(())
    }
}
