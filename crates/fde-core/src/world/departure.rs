//! Canonical membership departure. Provenance is host-resolved, not authentication.
use std::collections::{BTreeMap, BTreeSet};

use fde_types::{OfficeId, OrganizationId, PersonId, Tick};
use serde::{Deserialize, Serialize};

use super::{World, WorldError};
use crate::{
    institutions::{
        Assignment, AssignmentEndReason, Eligibility, GovernancePolicy, Institutions, Office,
        Organization,
    },
    people::{Individual, LifeState},
};

const PHASE: &str = "world_departure_phase:";
const SPLIT_PHASE: &str = "world_split_phase:";
const BOOTSTRAP_PHASE: &str = "world_departure_office_bootstrap:";

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DepartureInput {
    pub input_id: String,
    pub subject: PersonId,
    pub organization: OrganizationId,
    pub observed_at: Tick,
    pub source: String,
    pub proof: String,
}

/// The exact service identity, not merely a person who held the office later.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DepartureService {
    pub office: OfficeId,
    pub person: PersonId,
    pub started_at: Tick,
    pub temporary: bool,
    /// Zero-based occurrence among identical person/start/kind rows. Same-tick
    /// legal removal and reappointment can otherwise name two different tenures.
    pub occurrence: usize,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum DepartureOfficeOutcome {
    CoHolderServing(DepartureService),
    TemporaryCoverServing(DepartureService),
    Successor(DepartureService),
    Vacancy { office: OfficeId },
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DepartureReceipt {
    pub version: u32,
    pub sequence: u64,
    pub input: DepartureInput,
    pub joined_at: Tick,
    pub ended_service: Vec<DepartureService>,
    pub office_outcomes: Vec<DepartureOfficeOutcome>,
    /// One entry per departing acting office. None means no NEW appointment;
    /// an already-serving cover may still provide coverage.
    pub acting_replacements: Vec<(OfficeId, Option<DepartureService>)>,
    pub ended_board_weight: Option<u64>,
    pub group_departures: Vec<u64>,
    pub phase_history_index: usize,
    pub lifecycle_entries_before: usize,
    pub split_receipts_before: usize,
    pub rules_revision: u64,
    pub operation_receipts_before: usize,
    pub status_events_before: usize,
    pub interrupted_operations: Vec<u64>,
    pub retired_case_links: Vec<super::cases::DepartureCaseLink>,
    pub retired_pending: Vec<super::cases::DeparturePendingFinding>,
}

/// Imported facts are an explicit trust boundary. New facts must be receipted;
/// this does not authenticate a coherent replacement of the entire bootstrap.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DepartureStore {
    version: u32,
    bootstrap: DepartureFacts,
    bootstrap_lifecycle_entries: usize,
    bootstrap_split_receipts: usize,
    bootstrap_tick: Tick,
    bootstrap_history_len: usize,
    office_bootstrap: Vec<OfficeAnchor>,
    board_bootstrap: BTreeMap<OrganizationId, BTreeMap<PersonId, u64>>,
    bootstrap_operations: Vec<super::OperationReceipt>,
    bootstrap_case_links: Vec<super::cases::CaseOfficeKey>,
    pub(super) receipts: Vec<DepartureReceipt>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct OfficeAnchor {
    organization: OrganizationId,
    office: Office,
}

/// Runtime-only origin proof. New origins are reconstructed from a successful
/// split; no caller-supplied office snapshot or independent clock is accepted.
struct OfficeLineage {
    organization: OrganizationId,
    office: Office,
    after: (u64, usize),
    history_start: usize,
    at: Tick,
    split_origin: Option<usize>,
    /// Made by a founding or opened after one, by a receipt of its own.
    founded: bool,
}

impl OfficeLineage {
    /// Whether a receipt made the office, and so owns its whole service.
    fn born(&self) -> bool {
        self.split_origin.is_some() || self.founded
    }
}

type GovernanceBootstrapWitness = (
    u32,
    Tick,
    usize,
    usize,
    usize,
    DepartureFacts,
    Vec<OfficeAnchor>,
    super::split::BoardStanding,
    Vec<super::OperationReceipt>,
    Vec<super::cases::CaseOfficeKey>,
);

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DepartureFacts {
    desertions: Vec<(PersonId, Tick)>,
    memberships: Vec<(OrganizationId, PersonId, Tick, Tick)>,
    service: Vec<(OrganizationId, OfficeId, PersonId, Tick, Tick, bool)>,
    organization_leaves: Vec<(OrganizationId, String)>,
    board_endings: Vec<(OrganizationId, String)>,
    group_leaves: Vec<(u64, String)>,
}

impl DepartureFacts {
    fn capture(people: &BTreeMap<PersonId, Individual>, institutions: &Institutions) -> Self {
        let mut facts = Self::default();
        for (id, person) in people {
            facts
                .desertions
                .extend(person.desertion_history.iter().map(|at| (*id, *at)));
        }
        for (id, org) in &institutions.organizations {
            facts.memberships.extend(
                org.members
                    .iter()
                    .filter_map(|row| row.left.map(|left| (*id, row.person, row.joined, left))),
            );
            for office in &org.offices {
                // Preserve the canonical ending sequence's multiplicity. The
                // titular/acting mirror is checked independently below.
                let rows = office
                    .history
                    .iter()
                    .filter(|a| a.end_reason == Some(AssignmentEndReason::Departure))
                    .filter_map(|a| {
                        a.end
                            .map(|end| (*id, office.id, a.person, a.start, end, a.temporary))
                    })
                    .collect::<Vec<_>>();
                facts.service.extend(rows);
            }
            facts.organization_leaves.extend(
                org.history
                    .iter()
                    .filter(|e| e.starts_with("member_left:"))
                    .map(|e| (*id, e.clone())),
            );
            facts.board_endings.extend(
                org.history
                    .iter()
                    .filter(|e| e.starts_with("board_share_ended:"))
                    .map(|e| (*id, e.clone())),
            );
        }
        for (id, group) in &institutions.internal_groups {
            facts.group_leaves.extend(
                group
                    .history
                    .iter()
                    .filter(|e| e.starts_with("member_left:"))
                    .map(|e| (*id, e.clone())),
            );
        }
        facts.sort();
        facts
    }

    fn sort(&mut self) {
        self.desertions.sort();
        self.memberships.sort();
        self.service.sort();
        self.organization_leaves.sort();
        self.board_endings.sort();
        self.group_leaves.sort();
    }
}

impl DepartureStore {
    pub(super) fn bootstrap(
        people: &BTreeMap<PersonId, Individual>,
        institutions: &mut Institutions,
        lifecycle_entries: usize,
        split_receipts: usize,
        operation_receipts: &[super::OperationReceipt],
        case_links: Vec<super::cases::CaseOfficeKey>,
        tick: Tick,
    ) -> Self {
        let office_bootstrap: Vec<_> = institutions
            .organizations
            .values()
            .flat_map(|org| {
                org.offices.iter().map(move |office| OfficeAnchor {
                    organization: org.id,
                    office: office.clone(),
                })
            })
            .collect();
        let store = Self {
            version: 1,
            bootstrap: DepartureFacts::capture(people, institutions),
            bootstrap_lifecycle_entries: lifecycle_entries,
            bootstrap_split_receipts: split_receipts,
            bootstrap_tick: tick,
            bootstrap_history_len: institutions.history.len()
                + usize::from(
                    !office_bootstrap.is_empty()
                        || !operation_receipts.is_empty()
                        || !case_links.is_empty()
                        || institutions
                            .organizations
                            .values()
                            .any(|org| !org.board_weights.is_empty()),
                ),
            office_bootstrap,
            board_bootstrap: institutions
                .organizations
                .iter()
                .map(|(id, org)| (*id, org.board_weights.iter().copied().collect()))
                .collect(),
            bootstrap_operations: operation_receipts
                .iter()
                .cloned()
                .map(|mut r| {
                    r.interrupted = None;
                    r
                })
                .collect(),
            bootstrap_case_links: case_links,
            receipts: vec![],
        };
        // No office anchors means no office proof to publish. In particular,
        // unrelated officeless offer/status histories acquire no extra event.
        if store.has_governance_anchor() {
            institutions.history.push(store.office_bootstrap_marker());
        }
        store
    }

    fn office_bootstrap_marker(&self) -> String {
        format!(
            "{BOOTSTRAP_PHASE}{}",
            serde_json::to_string(&(
                self.version,
                self.bootstrap_tick,
                self.bootstrap_lifecycle_entries,
                self.bootstrap_split_receipts,
                self.bootstrap_history_len,
                &self.bootstrap,
                &self.office_bootstrap,
                &self.board_bootstrap,
                &self.bootstrap_operations,
                &self.bootstrap_case_links,
            ))
            .expect("typed bootstrap tuples serialize")
        )
    }

    fn has_governance_anchor(&self) -> bool {
        !self.office_bootstrap.is_empty()
            || !self.bootstrap_operations.is_empty()
            || !self.bootstrap_case_links.is_empty()
            || self
                .board_bootstrap
                .values()
                .any(|weights| !weights.is_empty())
    }
}

fn identity(office: &Office, assignment: &Assignment) -> DepartureService {
    let rows = if assignment.temporary {
        &office.acting
    } else {
        &office.titular
    };
    let index = rows
        .iter()
        .position(|a| std::ptr::eq(a, assignment))
        .expect("office-owned row");
    DepartureService {
        office: office.id,
        person: assignment.person,
        started_at: assignment.start,
        temporary: assignment.temporary,
        occurrence: rows[..index]
            .iter()
            .filter(|a| a.person == assignment.person && a.start == assignment.start)
            .count(),
    }
}

fn marker(receipt: &DepartureReceipt) -> Result<String, WorldError> {
    Ok(format!(
        "{PHASE}{}",
        serde_json::to_string(receipt).map_err(|_| WorldError::InvalidReceipt)?
    ))
}

struct TransformationPhases {
    lifecycle: Vec<usize>,
    splits: Vec<Option<usize>>,
}

#[derive(Default)]
struct DerivedOfficeEffects {
    ended: Vec<DepartureService>,
    outcomes: Vec<DepartureOfficeOutcome>,
    acting: Vec<(OfficeId, Option<DepartureService>)>,
}

#[derive(Deserialize)]
struct OfficeStatusPhase {
    input_id: String,
    subject: PersonId,
    change: super::LifeChange,
    at: Tick,
}

fn split_marker(receipt: &super::SplitReceipt) -> String {
    format!(
        "{SPLIT_PHASE}{}:{}:{}:{}:{}",
        receipt.sequence,
        receipt.lifecycle_sequence,
        receipt.request.source.0,
        receipt.request.target.0,
        receipt.request.tick.get()
    )
}

fn outcome_office(outcome: &DepartureOfficeOutcome) -> OfficeId {
    match outcome {
        DepartureOfficeOutcome::CoHolderServing(s)
        | DepartureOfficeOutcome::TemporaryCoverServing(s)
        | DepartureOfficeOutcome::Successor(s) => s.office,
        DepartureOfficeOutcome::Vacancy { office } => *office,
    }
}

fn apply_projected_status(
    organization: &mut Organization,
    status: &OfficeStatusPhase,
    eligibility: &[Eligibility],
) -> Result<(), WorldError> {
    if status.change == super::LifeChange::Released {
        return Ok(());
    }
    let terminal = status.change == super::LifeChange::Dead;
    let office = &mut organization.offices[0];
    let id = office.id;
    let mut uncovered = false;
    for row in &mut office.acting {
        if row.person == status.subject && row.end.is_none() {
            row.end = Some(status.at);
            row.end_reason = Some(if terminal {
                AssignmentEndReason::Death
            } else {
                AssignmentEndReason::TemporaryServiceEnded
            });
            office.history.push(row.clone());
            uncovered = true;
        }
    }
    let titular = office
        .titular
        .iter()
        .any(|a| a.person == status.subject && a.end.is_none());
    if titular && terminal {
        for row in &mut office.acting {
            if row.end.is_none() {
                row.end = Some(status.at);
                row.end_reason = Some(AssignmentEndReason::TemporaryServiceEnded);
                office.history.push(row.clone());
            }
        }
        organization
            .succession(id, status.subject, status.at, eligibility)
            .map_err(WorldError::Institution)?;
    } else if titular
        && office
            .titular
            .iter()
            .any(|a| a.person == status.subject && a.end.is_none() && !a.suspended)
    {
        organization
            .suspend(status.subject, status.at, eligibility)
            .map_err(WorldError::Institution)?;
    }
    if uncovered {
        World::restore_acting_cover(organization, id, status.at, eligibility);
    }
    Ok(())
}

fn apply_projected_departure(
    organization: &mut Organization,
    person: PersonId,
    at: Tick,
    eligibility: &[Eligibility],
) -> Result<DerivedOfficeEffects, WorldError> {
    let before = organization.offices[0].clone();
    let mut effects = DerivedOfficeEffects {
        ended: before
            .titular
            .iter()
            .chain(&before.acting)
            .filter(|a| a.person == person && a.end.is_none())
            .map(|a| identity(&before, a))
            .collect(),
        ..DerivedOfficeEffects::default()
    };
    if effects.ended.is_empty() {
        return Ok(effects);
    }
    if before
        .titular
        .iter()
        .any(|a| a.person == person && a.end.is_none())
    {
        let eligible = |a: &&Assignment| {
            a.person != person
                && a.end.is_none()
                && !a.suspended
                && eligibility.iter().any(|e| {
                    e.person == a.person && e.can_hold(organization.id, &before.required_skills)
                })
        };
        let outcome = if let Some(row) = before
            .titular
            .iter()
            .filter(eligible)
            .min_by_key(|a| a.person)
        {
            DepartureOfficeOutcome::CoHolderServing(identity(&before, row))
        } else if let Some(row) = before
            .acting
            .iter()
            .filter(eligible)
            .min_by_key(|a| a.person)
        {
            DepartureOfficeOutcome::TemporaryCoverServing(identity(&before, row))
        } else {
            let candidates: Vec<_> = eligibility
                .iter()
                .filter(|e| {
                    !before
                        .acting
                        .iter()
                        .any(|a| a.person == e.person && a.end.is_none())
                })
                .cloned()
                .collect();
            match organization
                .succession_with_reason(
                    before.id,
                    person,
                    AssignmentEndReason::Departure,
                    at,
                    &candidates,
                )
                .map_err(WorldError::Institution)?
            {
                Some(successor) => {
                    let after = &organization.offices[0];
                    let row = after
                        .titular
                        .iter()
                        .find(|a| a.person == successor && a.end.is_none())
                        .expect("derived successor");
                    DepartureOfficeOutcome::Successor(identity(after, row))
                }
                None => DepartureOfficeOutcome::Vacancy { office: before.id },
            }
        };
        effects.outcomes.push(outcome);
    }
    organization
        .leave_member(person, at)
        .map_err(WorldError::Institution)?;
    if before
        .acting
        .iter()
        .any(|a| a.person == person && a.end.is_none())
    {
        World::restore_acting_cover(organization, before.id, at, eligibility);
        let after = &organization.offices[0];
        let cover = after
            .acting
            .iter()
            .filter(|a| a.end.is_none() && !a.suspended)
            .map(|a| identity(after, a))
            .find(|service| {
                !before
                    .acting
                    .iter()
                    .any(|a| a.end.is_none() && identity(&before, a) == *service)
            });
        effects.acting.push((before.id, cover));
    }
    Ok(effects)
}

impl World {
    pub(super) fn imported_case_association(&self, key: &super::cases::CaseOfficeKey) -> bool {
        self.departure_journal.bootstrap_case_links.contains(key)
    }
    pub fn departure_receipts(&self) -> &[DepartureReceipt] {
        &self.departure_journal.receipts
    }

    pub fn record_departure(
        &mut self,
        input: DepartureInput,
    ) -> Result<DepartureReceipt, WorldError> {
        if let Some(receipt) = self
            .departure_receipts()
            .iter()
            .find(|r| r.input.input_id == input.input_id)
        {
            return if receipt.input == input {
                Ok(receipt.clone())
            } else {
                Err(WorldError::ConflictingInput)
            };
        }
        self.transaction(|world| world.record_departure_in(input))
    }

    pub(super) fn record_departure_in(
        &mut self,
        input: DepartureInput,
    ) -> Result<DepartureReceipt, WorldError> {
        if input.observed_at != self.tick
            || input.input_id.trim().is_empty()
            || input.source.trim().is_empty()
            || input.proof.trim().is_empty()
        {
            return Err(WorldError::InvalidObservation);
        }
        let person = self
            .people
            .get(&input.subject)
            .ok_or(WorldError::MissingPerson(input.subject))?;
        if person.life != LifeState::Alive
            || person.relations.membership != Some(input.organization)
        {
            return Err(WorldError::InvalidReference);
        }
        let org = self
            .institutions
            .organizations
            .get(&input.organization)
            .ok_or(WorldError::MissingOrganization(input.organization))?;
        let joined_at = org
            .members
            .iter()
            .find(|m| m.person == input.subject && m.left.is_none())
            .ok_or(WorldError::InvalidReference)?
            .joined;
        let offices = org.offices.clone();
        let mut receipt = DepartureReceipt {
            version: 1,
            sequence: u64::try_from(self.departure_receipts().len())
                .map_err(|_| WorldError::Overflow)?
                .checked_add(1)
                .ok_or(WorldError::Overflow)?,
            input: input.clone(),
            joined_at,
            ended_service: vec![],
            office_outcomes: vec![],
            acting_replacements: vec![],
            ended_board_weight: org
                .board_weights
                .iter()
                .find(|(p, _)| *p == input.subject)
                .map(|(_, w)| *w),
            group_departures: self
                .institutions
                .internal_groups
                .values()
                .filter(|g| g.parent == input.organization && g.members.contains(&input.subject))
                .map(|g| g.id)
                .collect(),
            phase_history_index: 0,
            lifecycle_entries_before: self.lifecycle_journal.len(),
            split_receipts_before: self.split_receipts.len(),
            rules_revision: self.rules_revision,
            operation_receipts_before: self.operation_receipts.len(),
            status_events_before: self.status_facts()?.len(),
            interrupted_operations: vec![],
            retired_case_links: vec![],
            retired_pending: vec![],
        };
        let eligibility = self.eligibility();
        for office in &offices {
            receipt.ended_service.extend(
                office
                    .titular
                    .iter()
                    .chain(&office.acting)
                    .filter(|a| a.person == input.subject && a.end.is_none())
                    .map(|a| identity(office, a)),
            );
            if !office
                .titular
                .iter()
                .any(|a| a.person == input.subject && a.end.is_none())
            {
                continue;
            }
            let eligible = |a: &&Assignment| {
                a.person != input.subject
                    && a.end.is_none()
                    && !a.suspended
                    && eligibility.iter().any(|e| {
                        e.person == a.person
                            && e.can_hold(input.organization, &office.required_skills)
                    })
            };
            let outcome = if let Some(a) = office
                .titular
                .iter()
                .filter(eligible)
                .min_by_key(|a| a.person)
            {
                DepartureOfficeOutcome::CoHolderServing(identity(office, a))
            } else if let Some(a) = office
                .acting
                .iter()
                .filter(eligible)
                .min_by_key(|a| a.person)
            {
                DepartureOfficeOutcome::TemporaryCoverServing(identity(office, a))
            } else {
                let candidates: Vec<_> = eligibility
                    .iter()
                    .filter(|e| {
                        !office
                            .acting
                            .iter()
                            .any(|a| a.person == e.person && a.end.is_none())
                    })
                    .cloned()
                    .collect();
                let org = self
                    .institutions
                    .organizations
                    .get_mut(&input.organization)
                    .expect("checked organization");
                match org
                    .succession_with_reason(
                        office.id,
                        input.subject,
                        AssignmentEndReason::Departure,
                        self.tick,
                        &candidates,
                    )
                    .map_err(WorldError::Institution)?
                {
                    Some(person) => {
                        let appointed = org
                            .offices
                            .iter()
                            .find(|o| o.id == office.id)
                            .expect("known office");
                        let row = appointed
                            .titular
                            .iter()
                            .find(|a| a.person == person && a.end.is_none())
                            .expect("appointed successor");
                        DepartureOfficeOutcome::Successor(identity(appointed, row))
                    }
                    None => DepartureOfficeOutcome::Vacancy { office: office.id },
                }
            };
            receipt.office_outcomes.push(outcome);
        }
        self.institutions
            .leave_member(input.organization, input.subject, self.tick)
            .map_err(WorldError::Institution)?;
        let person = self.people.get_mut(&input.subject).expect("checked person");
        person.desert(self.tick).map_err(WorldError::People)?;
        // What they felt for it stays on the membership that ended; nowhere,
        // they are at the ordinary full and nothing is seen of them.
        let felt = std::mem::replace(&mut person.relations.loyalty, crate::people::FULL_LOYALTY);
        person.relations.seen.clear();
        let tick = self.tick;
        if let Some(row) = self
            .institutions
            .organizations
            .get_mut(&input.organization)
            .and_then(|organization| {
                organization.members.iter_mut().rev().find(|row| {
                    row.person == input.subject && row.left == Some(tick) && row.felt.is_none()
                })
            })
        {
            row.felt = Some(felt);
        }
        let eligibility = self.eligibility();
        let org = self
            .institutions
            .organizations
            .get_mut(&input.organization)
            .expect("checked organization");
        for office in &offices {
            if !office
                .acting
                .iter()
                .any(|a| a.person == input.subject && a.end.is_none())
            {
                continue;
            }
            Self::restore_acting_cover(org, office.id, self.tick, &eligibility);
            let after = org
                .offices
                .iter()
                .find(|o| o.id == office.id)
                .expect("known office");
            let cover = after
                .acting
                .iter()
                .find(|a| a.end.is_none() && !a.suspended)
                .map(|a| identity(after, a))
                .filter(|service| {
                    !office
                        .acting
                        .iter()
                        .any(|a| a.end.is_none() && identity(office, a) == *service)
                });
            receipt.acting_replacements.push((office.id, cover));
        }
        receipt.phase_history_index = self.institutions.history.len();
        (receipt.retired_case_links, receipt.retired_pending) =
            self.retire_departed_case_assignments(&receipt)?;
        receipt.interrupted_operations = self.interrupt_operations_after_departure(&receipt);
        self.institutions.history.push(marker(&receipt)?);
        self.departure_journal.receipts.push(receipt.clone());
        Ok(receipt)
    }

    pub(super) fn group_phase_index(&self, id: u64) -> Option<usize> {
        let receipt = self.group_creation_receipt(id)?;
        let marker = format!(
            "world_internal_group_created:{}",
            serde_json::to_string(&receipt).ok()?
        );
        self.institutions
            .history
            .iter()
            .position(|entry| *entry == marker)
    }

    pub(super) fn departure_before_group(&self, receipt: &DepartureReceipt, id: u64) -> bool {
        self.group_phase_index(id)
            .is_some_and(|phase| receipt.phase_history_index < phase)
    }

    pub(super) fn validate_departures(&self) -> Result<(), WorldError> {
        let invalid = || WorldError::InvalidReceipt;
        if self.departure_journal.version != 1
            || self.departure_journal.bootstrap_lifecycle_entries > self.lifecycle_journal.len()
            || self.departure_journal.bootstrap_split_receipts > self.split_receipts.len()
        {
            return Err(invalid());
        }
        let phases = self.validate_departure_phase_history()?;
        let lineages = self.departure_office_lineages()?;
        let standing = self.board_standing_at_phase(
            self.departure_journal.bootstrap_lifecycle_entries as u64,
            self.departure_journal.bootstrap_split_receipts,
            0,
        )?;
        for (owner, weights) in &standing {
            if self
                .departure_journal
                .board_bootstrap
                .get(owner)
                .is_none_or(|bootstrap| bootstrap != weights)
                && !weights.is_empty()
            {
                return Err(invalid());
            }
        }
        if self
            .departure_journal
            .board_bootstrap
            .iter()
            .any(|(owner, bootstrap)| standing.get(owner) != Some(bootstrap))
        {
            return Err(invalid());
        }
        let mut expected = self.departure_journal.bootstrap.clone();
        for row in &mut expected.service {
            let (owner, office) = self.office_location_after(
                row.0,
                row.1,
                (
                    self.departure_journal.bootstrap_lifecycle_entries as u64,
                    self.departure_journal.bootstrap_split_receipts,
                ),
            );
            row.0 = owner;
            row.1 = office;
        }
        // A governing clone copies the exact source ending prefix, but not its
        // titular/acting rows. Account for each verified copy, once per birth.
        for lineage in lineages.iter().filter(|a| a.split_origin.is_some()) {
            let (owner, office) = self.anchor_location(lineage);
            expected.service.extend(
                lineage
                    .office
                    .history
                    .iter()
                    .filter(|a| a.end_reason == Some(AssignmentEndReason::Departure))
                    .filter_map(|a| {
                        a.end
                            .map(|end| (owner, office, a.person, a.start, end, a.temporary))
                    }),
            );
        }
        let mut ids = BTreeSet::new();
        let mut previous: Option<&DepartureReceipt> = None;
        let status_phases = self.status_history_indices()?;
        let status_facts = self.status_facts()?;
        for (index, receipt) in self.departure_receipts().iter().enumerate() {
            let input = &receipt.input;
            if receipt.version != 1
                || u64::try_from(index).ok().and_then(|n| n.checked_add(1))
                    != Some(receipt.sequence)
                || !ids.insert(&input.input_id)
                || input.input_id.trim().is_empty()
                || input.source.trim().is_empty()
                || input.proof.trim().is_empty()
                || input.observed_at > self.tick
                || input.observed_at < self.departure_journal.bootstrap_tick
                || receipt.phase_history_index < self.departure_journal.bootstrap_history_len
                || receipt.joined_at > input.observed_at
                || previous.is_some_and(|p| {
                    p.phase_history_index >= receipt.phase_history_index
                        || p.input.observed_at > input.observed_at
                        || p.lifecycle_entries_before > receipt.lifecycle_entries_before
                        || p.split_receipts_before > receipt.split_receipts_before
                        || p.operation_receipts_before > receipt.operation_receipts_before
                        || p.status_events_before > receipt.status_events_before
                })
                || self.institutions.history.get(receipt.phase_history_index)
                    != Some(&marker(receipt)?)
                || receipt.lifecycle_entries_before > self.lifecycle_journal.len()
                || receipt.split_receipts_before > self.split_receipts.len()
                || receipt.operation_receipts_before > self.operation_receipts.len()
                || receipt.operation_receipts_before
                    < self.departure_journal.bootstrap_operations.len()
                || receipt.status_events_before > status_facts.len()
                || receipt.group_departures.windows(2).any(|p| p[0] >= p[1])
            {
                return Err(invalid());
            }
            self.validate_departure_position(
                &phases,
                receipt.phase_history_index,
                receipt.lifecycle_entries_before as u64,
                receipt.split_receipts_before,
                input.observed_at,
            )?;
            for (index, operation) in self.operation_receipts.iter().enumerate() {
                if let Some(phase) = operation.phase_history_index {
                    if (index < receipt.operation_receipts_before)
                        != (phase < receipt.phase_history_index)
                    {
                        return Err(invalid());
                    }
                } else if index >= receipt.operation_receipts_before {
                    return Err(invalid());
                }
                if (operation.request.tick < input.observed_at
                    && index >= receipt.operation_receipts_before)
                    || (operation.request.tick > input.observed_at
                        && index < receipt.operation_receipts_before)
                {
                    return Err(invalid());
                }
            }
            for fact in &status_facts {
                if let Some(phase) = status_phases.get(&fact.index) {
                    if (fact.index < receipt.status_events_before)
                        != (*phase < receipt.phase_history_index)
                    {
                        return Err(invalid());
                    }
                } else if fact.changed && fact.index >= receipt.status_events_before {
                    return Err(invalid());
                }
                if (fact.at < input.observed_at && fact.index >= receipt.status_events_before)
                    || (fact.at > input.observed_at && fact.index < receipt.status_events_before)
                {
                    return Err(invalid());
                }
            }
            let interrupted: Vec<_> = self
                .operation_receipts
                .iter()
                .filter(|operation| {
                    operation.interrupted.as_ref().is_some_and(|event| {
                        event.witness == receipt.sequence
                            && event.at == input.observed_at
                            && event.cause
                                == (super::OperationInterruption::ParticipantLeft {
                                    person: input.subject,
                                    organization: input.organization,
                                })
                    })
                })
                .map(|r| r.sequence)
                .collect();
            if interrupted != receipt.interrupted_operations {
                return Err(invalid());
            }
            previous = Some(receipt);
            expected.desertions.push((input.subject, input.observed_at));
            expected.memberships.push((
                input.organization,
                input.subject,
                receipt.joined_at,
                input.observed_at,
            ));
            expected.organization_leaves.push((
                input.organization,
                format!(
                    "member_left:{}:{}",
                    input.subject.0,
                    input.observed_at.get()
                ),
            ));
            if let Some(weight) = receipt.ended_board_weight {
                expected.board_endings.push((
                    input.organization,
                    format!("board_share_ended:{}:{weight}", input.subject.0),
                ));
            }
            let mut services = BTreeSet::new();
            for service in &receipt.ended_service {
                if service.person != input.subject
                    || !services.insert((
                        service.office,
                        service.started_at,
                        service.temporary,
                        service.occurrence,
                    ))
                    || !self.departure_service_exists(receipt, service, true)
                {
                    return Err(invalid());
                }
                let (owner, office) = self.office_location_after(
                    input.organization,
                    service.office,
                    (
                        receipt.lifecycle_entries_before as u64,
                        receipt.split_receipts_before,
                    ),
                );
                expected.service.push((
                    owner,
                    office,
                    input.subject,
                    service.started_at,
                    input.observed_at,
                    service.temporary,
                ));
            }
            let titular_offices: Vec<_> = receipt
                .ended_service
                .iter()
                .filter(|s| !s.temporary)
                .map(|s| s.office)
                .collect();
            let outcome_offices: Vec<_> = receipt
                .office_outcomes
                .iter()
                .map(|outcome| match outcome {
                    DepartureOfficeOutcome::CoHolderServing(s)
                    | DepartureOfficeOutcome::TemporaryCoverServing(s)
                    | DepartureOfficeOutcome::Successor(s) => s.office,
                    DepartureOfficeOutcome::Vacancy { office } => *office,
                })
                .collect();
            if titular_offices != outcome_offices
                || outcome_offices.windows(2).any(|p| p[0] >= p[1])
            {
                return Err(invalid());
            }
            for outcome in &receipt.office_outcomes {
                let kind_valid = match outcome {
                    DepartureOfficeOutcome::CoHolderServing(s) => !s.temporary,
                    DepartureOfficeOutcome::TemporaryCoverServing(s) => s.temporary,
                    DepartureOfficeOutcome::Successor(s) => {
                        !s.temporary && s.started_at == input.observed_at
                    }
                    DepartureOfficeOutcome::Vacancy { .. } => true,
                };
                if !kind_valid {
                    return Err(invalid());
                }
                let service = match outcome {
                    DepartureOfficeOutcome::CoHolderServing(s)
                    | DepartureOfficeOutcome::TemporaryCoverServing(s)
                    | DepartureOfficeOutcome::Successor(s) => Some(s),
                    DepartureOfficeOutcome::Vacancy { .. } => None,
                };
                if let Some(service) = service
                    && (service.person == input.subject
                        || !self.departure_service_exists(receipt, service, false))
                {
                    return Err(invalid());
                }
            }
            for (_, service) in &receipt.acting_replacements {
                if let Some(service) = service
                    && !self.departure_service_exists(receipt, service, false)
                {
                    return Err(invalid());
                }
            }
            for id in &receipt.group_departures {
                let group = self
                    .institutions
                    .internal_groups
                    .get(id)
                    .ok_or_else(invalid)?;
                if self.departure_before_group(receipt, *id)
                    || group.members.contains(&input.subject)
                {
                    return Err(invalid());
                }
                expected
                    .group_leaves
                    .push((*id, format!("member_left:{}", input.subject.0)));
            }
        }
        let markers = self
            .institutions
            .history
            .iter()
            .filter(|e| e.starts_with(PHASE))
            .count();
        if markers != self.departure_receipts().len() {
            return Err(invalid());
        }
        let mut actual = DepartureFacts::capture(&self.people, &self.institutions);
        // The expected multiset comes from event occurrences, never from the
        // number of actual matching rows. Replay consumes one exact tenure per
        // hop. Bootstrap and departure occurrences already have their owners;
        // only post-bootstrap L/S hops contribute additional closure rows.
        expected
            .memberships
            .extend(self.transformation_membership_endings_after(
                self.departure_journal.bootstrap_lifecycle_entries,
                self.departure_journal.bootstrap_split_receipts,
                &self.departure_journal.bootstrap.memberships,
            )?);
        expected.sort();
        actual.sort();
        if actual != expected {
            return Err(invalid());
        }
        self.validate_departure_offices(&lineages)?;
        Ok(())
    }

    /// This marker binds an actual split receipt identity and its L/tick to a
    /// shared-history position. Legacy imported receipts need no invented order.
    pub(super) fn push_split_receipt_with_phase(&mut self, receipt: super::SplitReceipt) {
        self.institutions.history.push(split_marker(&receipt));
        self.split_receipts.push(receipt);
    }

    pub(super) fn lifecycle_history_index(&self, index: usize) -> Result<usize, WorldError> {
        self.validate_departure_phase_history()?
            .lifecycle
            .get(index)
            .copied()
            .ok_or(WorldError::InvalidReceipt)
    }

    pub(super) fn validate_history_position(
        &self,
        phase: usize,
        lifecycle: u64,
        splits: usize,
        tick: Tick,
    ) -> Result<(), WorldError> {
        self.validate_departure_position(
            &self.validate_departure_phase_history()?,
            phase,
            lifecycle,
            splits,
            tick,
        )
    }

    pub(super) fn split_history_index(&self, index: usize) -> Result<Option<usize>, WorldError> {
        self.validate_departure_phase_history()?
            .splits
            .get(index)
            .copied()
            .ok_or(WorldError::InvalidReceipt)
    }

    fn validate_departure_phase_history(&self) -> Result<TransformationPhases, WorldError> {
        let store = &self.departure_journal;
        let invalid = || WorldError::InvalidReceipt;
        if store.bootstrap_tick > self.tick
            || store.bootstrap_history_len > self.institutions.history.len()
            || (store.has_governance_anchor()
                && (store.bootstrap_history_len == 0
                    || self
                        .institutions
                        .history
                        .get(store.bootstrap_history_len - 1)
                        != Some(&store.office_bootstrap_marker())))
        {
            return Err(invalid());
        }
        if store
            .bootstrap
            .desertions
            .iter()
            .any(|(_, at)| *at > store.bootstrap_tick)
            || store
                .bootstrap
                .memberships
                .iter()
                .any(|(_, _, _, at)| *at > store.bootstrap_tick)
            || store
                .bootstrap
                .service
                .iter()
                .any(|(_, _, _, _, at, _)| *at > store.bootstrap_tick)
        {
            return Err(invalid());
        }
        let unique_position = |marker: &str| -> Result<Option<usize>, WorldError> {
            let mut matches = self
                .institutions
                .history
                .iter()
                .enumerate()
                .filter(|(_, e)| e.as_str() == marker);
            let first = matches.next().map(|(index, _)| index);
            if matches.next().is_some() {
                return Err(invalid());
            }
            Ok(first)
        };
        let mut phases = TransformationPhases {
            lifecycle: vec![],
            splits: vec![],
        };
        for (index, entry) in self.lifecycle_journal.iter().enumerate() {
            let phase =
                unique_position(&format!("merged:{}:{}", entry.source.0, entry.successor.0))?
                    .ok_or_else(invalid)?;
            let imported = index < store.bootstrap_lifecycle_entries;
            if imported != (phase < store.bootstrap_history_len)
                || (imported && entry.tick > store.bootstrap_tick)
                || (!imported && entry.tick < store.bootstrap_tick)
                || phases.lifecycle.last().is_some_and(|last| *last >= phase)
            {
                return Err(invalid());
            }
            phases.lifecycle.push(phase);
        }
        for (index, split) in self.split_receipts.iter().enumerate() {
            let imported = index < store.bootstrap_split_receipts;
            let phase = unique_position(&split_marker(split))?;
            if (!imported && phase.is_none())
                || phase.is_some_and(|phase| imported != (phase < store.bootstrap_history_len))
                || (imported && split.request.tick > store.bootstrap_tick)
                || (!imported && split.request.tick < store.bootstrap_tick)
                || phase.is_some_and(|phase| {
                    phases
                        .splits
                        .iter()
                        .flatten()
                        .last()
                        .is_some_and(|last| *last >= phase)
                })
            {
                return Err(invalid());
            }
            phases.splits.push(phase);
        }
        if store.bootstrap_operations.len() > self.operation_receipts.len() {
            return Err(invalid());
        }
        let mut operation_phases = BTreeSet::new();
        let mut prior_operation_phase = None;
        for (index, operation) in self.operation_receipts.iter().enumerate() {
            let imported = index < store.bootstrap_operations.len();
            if imported {
                let mut birth = operation.clone();
                birth.interrupted = None;
                if store.bootstrap_operations[index] != birth
                    || operation.request.tick > store.bootstrap_tick
                {
                    return Err(invalid());
                }
            } else if operation.request.tick < store.bootstrap_tick {
                return Err(invalid());
            }
            if let Some(phase) = operation.phase_history_index {
                if prior_operation_phase.is_some_and(|prior| prior >= phase)
                    || !operation_phases.insert(phase)
                    || imported != (phase < store.bootstrap_history_len)
                    || self.institutions.history.get(phase)
                        != Some(&super::operations::operation_phase_marker(operation))
                {
                    return Err(invalid());
                }
                let lifecycle = operation.lifecycle_entries_before.ok_or_else(invalid)?;
                let splits = usize::try_from(operation.split_receipts_before.ok_or_else(invalid)?)
                    .map_err(|_| invalid())?;
                self.validate_departure_position(
                    &phases,
                    phase,
                    lifecycle,
                    splits,
                    operation.request.tick,
                )?;
                prior_operation_phase = Some(phase);
            } else if !imported {
                return Err(invalid());
            }
        }
        if self
            .institutions
            .history
            .iter()
            .enumerate()
            .any(|(index, entry)| {
                entry.starts_with("world_operation_phase:") && !operation_phases.contains(&index)
            })
        {
            return Err(invalid());
        }
        let expected_markers = phases.splits.iter().flatten().count();
        if self
            .institutions
            .history
            .iter()
            .filter(|e| e.starts_with(SPLIT_PHASE))
            .count()
            != expected_markers
        {
            return Err(invalid());
        }
        for (index, split) in self.split_receipts.iter().enumerate() {
            if let Some(phase) = phases.splits[index] {
                self.validate_departure_position(
                    &phases,
                    phase,
                    split.lifecycle_sequence,
                    index,
                    split.request.tick,
                )?;
            }
        }
        for group in self.institutions.internal_groups.keys() {
            if let Some(receipt) = self.group_creation_receipt(*group) {
                let phase = self.group_phase_index(*group).ok_or_else(invalid)?;
                let split_floor =
                    usize::try_from(receipt.existing_split_receipts).map_err(|_| invalid())?;
                self.validate_departure_position(
                    &phases,
                    phase,
                    receipt.lifecycle_sequence,
                    split_floor,
                    receipt.created_at,
                )?;
            }
        }
        for (index, entry) in self
            .institutions
            .history
            .iter()
            .enumerate()
            .skip(store.bootstrap_history_len)
        {
            if entry.starts_with("merged:") && !phases.lifecycle.contains(&index) {
                return Err(invalid());
            }
        }
        Ok(phases)
    }

    fn validate_departure_position(
        &self,
        phases: &TransformationPhases,
        phase: usize,
        lifecycle: u64,
        split_floor: usize,
        tick: Tick,
    ) -> Result<(), WorldError> {
        let store = &self.departure_journal;
        let invalid = || WorldError::InvalidReceipt;
        if !self.authority_sequence_matches_tick(lifecycle, tick)
            || split_floor > self.split_receipts.len()
            || split_floor
                .checked_sub(1)
                .is_some_and(|last| self.split_receipts[last].request.tick > tick)
            || self
                .split_receipts
                .get(split_floor)
                .is_some_and(|next| next.request.tick < tick)
            || (phase >= store.bootstrap_history_len
                && (tick < store.bootstrap_tick
                    || lifecycle < store.bootstrap_lifecycle_entries as u64
                    || split_floor < store.bootstrap_split_receipts))
        {
            return Err(invalid());
        }
        for (index, marker) in phases.lifecycle.iter().enumerate() {
            if (*marker < phase) != ((index as u64) < lifecycle) {
                return Err(invalid());
            }
        }
        for (index, marker) in phases.splits.iter().enumerate() {
            if let Some(marker) = marker
                && (*marker < phase) != (index < split_floor)
            {
                return Err(invalid());
            }
        }
        Ok(())
    }

    pub(super) fn departure_authority_at_group(
        &self,
        owner: OrganizationId,
        office: OfficeId,
        actor: PersonId,
        group: u64,
    ) -> Option<bool> {
        let location = (owner, office);
        if !self.departure_receipts().iter().any(|r| {
            r.ended_service.iter().any(|s| {
                self.office_location_after(
                    r.input.organization,
                    s.office,
                    (r.lifecycle_entries_before as u64, r.split_receipts_before),
                ) == location
            })
        }) {
            return None;
        }
        let Some(phase) = self.group_phase_index(group) else {
            return Some(false);
        };
        let lineages = if phase < self.departure_journal.bootstrap_history_len {
            self.historical_office_lineages(phase)
        } else {
            self.departure_office_lineages()
        };
        let Ok(lineages) = lineages else {
            return Some(false);
        };
        let Some(anchor) = lineages
            .iter()
            .find(|a| self.anchor_location(a) == location)
        else {
            return Some(false);
        };
        let Ok(projected) = self.project_departure_office(anchor, phase, &mut BTreeMap::new())
        else {
            return Some(false);
        };
        Some(
            projected
                .titular
                .iter()
                .chain(&projected.acting)
                .any(|a| a.person == actor && a.end.is_none() && !a.suspended),
        )
    }

    pub(super) fn validate_case_office_projection(
        &self,
        event: &super::cases::CaseOfficeEvent,
    ) -> Result<(), WorldError> {
        let lineages = if event.phase_history_index < self.departure_journal.bootstrap_history_len {
            self.historical_office_lineages(event.phase_history_index)?
        } else {
            self.departure_office_lineages()?
        };
        let through = self.office_coordinates(event.phase_history_index)?;
        for (owner, office) in self.case_office_event_targets(event) {
            let mut matching = lineages.iter().filter(|lineage| {
                self.office_location_between(
                    lineage.organization,
                    lineage.office.id,
                    lineage.after,
                    through,
                ) == (owner, office)
            });
            let lineage = matching.next().ok_or(WorldError::InvalidCase)?;
            if matching.next().is_some() || owner != event.organization {
                return Err(WorldError::InvalidCase);
            }
            self.project_departure_office(
                lineage,
                event.phase_history_index + 1,
                &mut BTreeMap::new(),
            )?;
        }
        Ok(())
    }

    fn departure_office_lineages(&self) -> Result<Vec<OfficeLineage>, WorldError> {
        let store = &self.departure_journal;
        self.office_lineages_from(
            &store.office_bootstrap,
            (
                store.bootstrap_lifecycle_entries as u64,
                store.bootstrap_split_receipts,
            ),
            store.bootstrap_history_len,
            store.bootstrap_tick,
        )
    }

    /// A genuine legacy import may put an old World-authored group before the
    /// current bootstrap. Use its earlier canonical anchor, validated against
    /// real history and tenures; never project an import snapshot backwards by
    /// inclusive ticks or invent an order for unmarked legacy events.
    fn historical_office_lineages(&self, phase: usize) -> Result<Vec<OfficeLineage>, WorldError> {
        let phases = self.validate_departure_phase_history()?;
        for (index, marker) in self
            .institutions
            .history
            .iter()
            .enumerate()
            .take(phase)
            .rev()
        {
            let Some(json) = marker.strip_prefix(BOOTSTRAP_PHASE) else {
                continue;
            };
            let proof: GovernanceBootstrapWitness =
                serde_json::from_str(json).map_err(|_| WorldError::InvalidReceipt)?;
            if format!(
                "{BOOTSTRAP_PHASE}{}",
                serde_json::to_string(&proof).map_err(|_| WorldError::InvalidReceipt)?
            ) != *marker
                || proof.0 != 1
                || proof.4 != index + 1
                || proof.1 > self.departure_journal.bootstrap_tick
                || proof.2 > self.departure_journal.bootstrap_lifecycle_entries
                || proof.3 > self.departure_journal.bootstrap_split_receipts
            {
                return Err(WorldError::InvalidReceipt);
            }
            self.validate_departure_position(&phases, index, proof.2 as u64, proof.3, proof.1)?;
            return self.office_lineages_from(
                &proof.6,
                (proof.2 as u64, proof.3),
                proof.4,
                proof.1,
            );
        }
        Err(WorldError::InvalidReceipt)
    }

    fn office_lineages_from(
        &self,
        anchors: &[OfficeAnchor],
        after: (u64, usize),
        history_start: usize,
        at: Tick,
    ) -> Result<Vec<OfficeLineage>, WorldError> {
        let mut lineages: Vec<_> = anchors
            .iter()
            .map(|anchor| OfficeLineage {
                organization: anchor.organization,
                office: anchor.office.clone(),
                after,
                history_start,
                at,
                split_origin: None,
                founded: false,
            })
            .collect();
        for lineage in &lineages {
            if lineage
                .office
                .titular
                .iter()
                .chain(&lineage.office.acting)
                .chain(&lineage.office.history)
                .any(|a| a.start > at || a.end.is_some_and(|end| end > at))
            {
                return Err(WorldError::InvalidReceipt);
            }
            self.validate_office_projection(lineage, &lineage.office, at)?;
        }
        // A seat made since begins where its own receipt says; one made
        // before is among the anchors already.
        for birth in self.seat_births()? {
            if birth.phase < history_start {
                continue;
            }
            let lineage = OfficeLineage {
                organization: birth.organization,
                office: birth.office,
                after: self.office_coordinates(birth.phase)?,
                history_start: birth.phase + 1,
                at: birth.at,
                split_origin: None,
                founded: true,
            };
            self.validate_office_projection(&lineage, &lineage.office, lineage.at)?;
            lineages.push(lineage);
        }
        let phases = self.validate_departure_phase_history()?;
        for (index, receipt) in self.split_receipts.iter().enumerate().skip(after.1) {
            if receipt.outcome != super::SplitOutcome::Split {
                continue;
            }
            let GovernancePolicy::Hierarchical { office: new_id } =
                receipt.request.target_governance
            else {
                continue;
            };
            if receipt.request.target_office_id != Some(new_id) {
                return Err(WorldError::InvalidReceipt);
            }
            let source = self
                .institutions
                .organizations
                .get(&receipt.request.source)
                .ok_or(WorldError::InvalidReceipt)?;
            let GovernancePolicy::Hierarchical { office: source_id } = source.governance else {
                return Err(WorldError::InvalidReceipt);
            };
            let phase = phases.splits[index].ok_or(WorldError::InvalidReceipt)?;
            let before = (receipt.lifecycle_sequence, index);
            let mut origins = lineages.iter().filter(|lineage| {
                self.office_location_between(
                    lineage.organization,
                    lineage.office.id,
                    lineage.after,
                    before,
                ) == (receipt.request.source, source_id)
            });
            let origin = origins.next().ok_or(WorldError::InvalidReceipt)?;
            if origins.next().is_some() {
                return Err(WorldError::InvalidReceipt);
            }
            let mut office = self.project_departure_office(origin, phase, &mut BTreeMap::new())?;
            let eligibility = self.office_eligibility(
                receipt.request.source,
                phase,
                receipt.request.tick,
                receipt.rules_revision,
            )?;
            if !receipt.request.members.contains(&receipt.request.leader)
                || !eligibility.iter().any(|e| {
                    e.person == receipt.request.leader
                        && e.can_hold(receipt.request.source, &office.required_skills)
                })
            {
                return Err(WorldError::InvalidReceipt);
            }
            // institutions::split_with_capacity clones the pre-split source
            // definition/history, clears BOTH service tables, and appoints only
            // the leader at birth. This is not an office move or old tenure.
            office.id = new_id;
            office.titular.clear();
            office.acting.clear();
            office.titular.push(Assignment {
                person: receipt.request.leader,
                start: receipt.request.tick,
                end: None,
                temporary: false,
                suspended: false,
                end_reason: None,
            });
            let lineage = OfficeLineage {
                organization: receipt.request.target,
                office,
                after: (receipt.lifecycle_sequence, index + 1),
                history_start: phase + 1,
                at: receipt.request.tick,
                split_origin: Some(index),
                founded: false,
            };
            self.validate_office_projection(&lineage, &lineage.office, lineage.at)?;
            lineages.push(lineage);
        }
        Ok(lineages)
    }

    fn anchor_location(&self, anchor: &OfficeLineage) -> (OrganizationId, OfficeId) {
        self.office_location_after(anchor.organization, anchor.office.id, anchor.after)
    }

    fn actual_anchor_office(&self, anchor: &OfficeLineage) -> Result<&Office, WorldError> {
        let (owner, office) = self.anchor_location(anchor);
        self.institutions
            .organizations
            .get(&owner)
            .and_then(|org| org.offices.iter().find(|o| o.id == office))
            .ok_or(WorldError::InvalidReceipt)
    }

    /// Bind the projection to the actual append-only ending prefix, and bind
    /// each continuing row by occurrence, not by any later matching tenure.
    fn validate_office_projection(
        &self,
        anchor: &OfficeLineage,
        projected: &Office,
        at: Tick,
    ) -> Result<(), WorldError> {
        let actual = self.actual_anchor_office(anchor)?;
        if actual.name != projected.name
            || actual.cardinality != projected.cardinality
            || actual.required_skills != projected.required_skills
            || actual.held_in_custody != projected.held_in_custody
            || !actual.history.starts_with(&projected.history)
            || (anchor.born()
                && actual
                    .titular
                    .iter()
                    .chain(&actual.acting)
                    .any(|a| a.start < anchor.at))
        {
            return Err(WorldError::InvalidReceipt);
        }
        for rows in [&projected.titular, &projected.acting] {
            for row in rows {
                let service = identity(projected, row);
                let actual_rows = if row.temporary {
                    &actual.acting
                } else {
                    &actual.titular
                };
                let Some(found) = actual_rows
                    .iter()
                    .filter(|a| {
                        a.person == row.person
                            && a.start == row.start
                            && a.temporary == row.temporary
                    })
                    .nth(service.occurrence)
                else {
                    return Err(WorldError::InvalidReceipt);
                };
                if row.end.is_some() {
                    if found != row {
                        return Err(WorldError::InvalidReceipt);
                    }
                } else if found.end.is_some_and(|end| end < at)
                    || (found.end.is_some()
                        && !actual.history[projected.history.len()..]
                            .iter()
                            .any(|a| a == found))
                {
                    return Err(WorldError::InvalidReceipt);
                }
            }
        }
        Ok(())
    }

    fn validate_departure_offices(&self, lineages: &[OfficeLineage]) -> Result<(), WorldError> {
        let store = &self.departure_journal;
        let mut bootstrap_service = Vec::new();
        let mut locations = BTreeSet::new();
        let mut derived = BTreeMap::<u64, DerivedOfficeEffects>::new();
        for anchor in lineages {
            if !locations.insert(self.anchor_location(anchor)) {
                return Err(WorldError::InvalidReceipt);
            }
            if anchor.office.titular.iter().any(|a| a.temporary)
                || anchor.office.acting.iter().any(|a| !a.temporary)
            {
                return Err(WorldError::InvalidReceipt);
            }
            if anchor
                .office
                .titular
                .iter()
                .chain(&anchor.office.acting)
                .chain(&anchor.office.history)
                .any(|a| a.start > anchor.at || a.end.is_some_and(|at| at > anchor.at))
            {
                return Err(WorldError::InvalidReceipt);
            }
            // Validate bootstrap cardinality, membership-free structural rules,
            // and its independently mirrored canonical ending facts.
            let mut initial = Organization::new(
                anchor.organization,
                "departure projection",
                GovernancePolicy::Decentralized { local_limit: 1 },
            )
            .map_err(WorldError::Institution)?;
            for row in anchor
                .office
                .titular
                .iter()
                .chain(&anchor.office.acting)
                .filter(|a| a.end.is_none())
            {
                if !initial.members.iter().any(|m| m.person == row.person) {
                    initial
                        .add_member(row.person, Tick::ZERO)
                        .map_err(WorldError::Institution)?;
                }
            }
            initial.offices.push(anchor.office.clone());
            initial.validate().map_err(|_| WorldError::InvalidReceipt)?;
            self.validate_office_projection(anchor, &anchor.office, anchor.at)?;
            if anchor.born() {
                // The creation receipt owns the entire newborn service state.
                // Its copied prefix plus subsequent supported canonical causes
                // must explain ALL rows, not merely a matching history prefix.
                let current = self.project_departure_office(
                    anchor,
                    self.institutions.history.len(),
                    &mut BTreeMap::new(),
                )?;
                let actual = self.actual_anchor_office(anchor)?;
                if actual.history != current.history
                    || actual.titular != current.titular
                    || actual.acting != current.acting
                {
                    return Err(WorldError::InvalidReceipt);
                }
            }
            if anchor.split_origin.is_none() {
                bootstrap_service.extend(
                    anchor
                        .office
                        .history
                        .iter()
                        .filter(|a| a.end_reason == Some(AssignmentEndReason::Departure))
                        .filter_map(|a| {
                            a.end.map(|end| {
                                (
                                    anchor.organization,
                                    anchor.office.id,
                                    a.person,
                                    a.start,
                                    end,
                                    a.temporary,
                                )
                            })
                        }),
                );
            }
            let last = self
                .departure_receipts()
                .iter()
                .filter(|r| {
                    // The lineage's actual birth and bounded office-remap
                    // chain determine scope, never the receipt's effect claims
                    // or a current row's caller-editable ending reason. Replay
                    // each owning organization's departures, including those
                    // whose subject serves no office; the projected then-open
                    // rows independently determine the complete effect sets.
                    r.phase_history_index >= anchor.history_start
                        && self
                            .office_location_between(
                                anchor.organization,
                                anchor.office.id,
                                anchor.after,
                                (r.lifecycle_entries_before as u64, r.split_receipts_before),
                            )
                            .0
                            == r.input.organization
                })
                .map(|r| r.phase_history_index)
                .max();
            if let Some(last) = last {
                self.project_departure_office(anchor, last + 1, &mut derived)?;
            }
        }
        bootstrap_service.sort();
        if bootstrap_service != store.bootstrap.service {
            return Err(WorldError::InvalidReceipt);
        }
        for org in self.institutions.organizations.values() {
            for office in &org.offices {
                let mut mirror: Vec<_> = office
                    .titular
                    .iter()
                    .chain(&office.acting)
                    .filter(|a| a.end_reason == Some(AssignmentEndReason::Departure))
                    .collect();
                // Imported prefixes are anchored; new copied prefixes are
                // derived from the source at the split phase. Both may contain
                // inherited endings without copied titular/acting rows.
                let base = lineages
                    .iter()
                    .find(|a| self.anchor_location(a) == (org.id, office.id));
                if let Some(base) = base {
                    for row in base
                        .office
                        .titular
                        .iter()
                        .chain(&base.office.acting)
                        .filter(|a| a.end_reason == Some(AssignmentEndReason::Departure))
                    {
                        let Some(index) = mirror.iter().position(|a| *a == row) else {
                            return Err(WorldError::InvalidReceipt);
                        };
                        mirror.remove(index);
                    }
                }
                for row in office
                    .history
                    .iter()
                    .skip(base.map_or(0, |a| a.office.history.len()))
                    .filter(|a| a.end_reason == Some(AssignmentEndReason::Departure))
                {
                    let Some(index) = mirror.iter().position(|a| *a == row) else {
                        return Err(WorldError::InvalidReceipt);
                    };
                    mirror.remove(index);
                }
                if !mirror.is_empty() {
                    return Err(WorldError::InvalidReceipt);
                }
            }
        }
        for receipt in self.departure_receipts() {
            let mut effects = derived.remove(&receipt.sequence).unwrap_or_default();
            effects
                .ended
                .sort_by_key(|s| (s.office, s.temporary, s.started_at, s.occurrence));
            effects.outcomes.sort_by_key(outcome_office);
            effects.acting.sort_by_key(|(office, _)| *office);
            if effects.ended != receipt.ended_service
                || effects.outcomes != receipt.office_outcomes
                || effects.acting != receipt.acting_replacements
            {
                return Err(WorldError::InvalidReceipt);
            }
        }
        Ok(())
    }

    /// Where the office that was `office` of `organization` at `phase` of
    /// the shared history is now, after every merger and split since.
    pub(super) fn office_now(
        &self,
        organization: OrganizationId,
        office: OfficeId,
        phase: usize,
    ) -> Result<(OrganizationId, OfficeId), WorldError> {
        let after = self.office_coordinates(phase)?;
        Ok(self.office_location_between(organization, office, after, (u64::MAX, usize::MAX)))
    }

    fn office_coordinates(&self, phase: usize) -> Result<(u64, usize), WorldError> {
        let phases = self.validate_departure_phase_history()?;
        let lifecycle = phases
            .lifecycle
            .iter()
            .take_while(|index| **index < phase)
            .count() as u64;
        let splits = phases
            .splits
            .iter()
            .enumerate()
            .filter(|(index, marker)| {
                marker.is_some_and(|marker| marker < phase)
                    || (marker.is_none()
                        && *index < self.departure_journal.bootstrap_split_receipts)
            })
            .count();
        Ok((lifecycle, splits))
    }

    fn office_status_phases(&self) -> Result<Vec<(usize, OfficeStatusPhase)>, WorldError> {
        self.institutions
            .history
            .iter()
            .enumerate()
            .filter_map(|(index, marker)| {
                marker
                    .strip_prefix(super::legal::STATUS_PHASE_PREFIX)
                    .map(|json| (index, json))
            })
            .map(|(index, json)| {
                let status: OfficeStatusPhase =
                    serde_json::from_str(json).map_err(|_| WorldError::InvalidReceipt)?;
                let input = self
                    .status_observation(&status.input_id)
                    .ok_or(WorldError::InvalidReceipt)?;
                if input.subject != status.subject
                    || input.change != status.change
                    || input.observed_at != status.at
                {
                    return Err(WorldError::InvalidReceipt);
                }
                Ok((index, status))
            })
            .collect()
    }

    fn office_eligibility(
        &self,
        owner: OrganizationId,
        phase: usize,
        at: Tick,
        revision: u64,
    ) -> Result<Vec<Eligibility>, WorldError> {
        let coordinates = self.office_coordinates(phase)?;
        let departures = self
            .departure_receipts()
            .iter()
            .take_while(|r| r.phase_history_index < phase)
            .count();
        let statuses = self.office_status_phases()?;
        let rules = self.rule_snapshot(revision)?;
        if rules.captured_at > at {
            return Err(WorldError::InvalidReceipt);
        }
        self.people
            .values()
            .map(|person| {
                let mut alive = person.life == LifeState::Alive;
                let mut detained = matches!(
                    person.legal_status,
                    crate::people::LegalStatus::Detained { .. }
                );
                for (_, status) in statuses
                    .iter()
                    .rev()
                    .filter(|(index, status)| *index >= phase && status.subject == person.id)
                {
                    match status.change {
                        super::LifeChange::Dead => alive = true,
                        super::LifeChange::Detained => detained = false,
                        super::LifeChange::Released => detained = true,
                    }
                }
                let member = self.member_at_departure_phase(
                    owner,
                    person.id,
                    at,
                    coordinates.0,
                    coordinates.1,
                    departures,
                );
                Ok(Eligibility {
                    person: person.id,
                    alive,
                    in_custody: detained,
                    skills: rules
                        .actors
                        .get(&person.id)
                        .map(|actor| {
                            actor
                                .skills
                                .iter()
                                .filter(|(_, level)| **level > 0)
                                .map(|(skill, _)| skill.clone())
                                .collect()
                        })
                        .unwrap_or_default(),
                    support: (i32::from(person.reputation(owner)) + 100) / 2,
                    member_of: if member { vec![owner] } else { vec![] },
                })
            })
            .collect()
    }

    /// A narrow reconstruction of offices affected by departure. Events are the
    /// existing status/departure markers, not a new global event framework.
    fn project_departure_office(
        &self,
        anchor: &OfficeLineage,
        until: usize,
        derived: &mut BTreeMap<u64, DerivedOfficeEffects>,
    ) -> Result<Office, WorldError> {
        if until < anchor.history_start {
            return Err(WorldError::InvalidReceipt);
        }
        let mut office = anchor.office.clone();
        let statuses = self.office_status_phases()?;
        for phase in anchor.history_start..until.min(self.institutions.history.len()) {
            let status = statuses
                .iter()
                .find(|(index, _)| *index == phase)
                .map(|(_, status)| status);
            let departure = self
                .departure_receipts()
                .iter()
                .find(|r| r.phase_history_index == phase);
            let case_event = self.case_office_event_at(phase);
            let appointment = self.appointment_at_phase(phase);
            let deposition = self.deposition_at_phase(phase);
            if status.is_none()
                && departure.is_none()
                && case_event.is_none()
                && appointment.is_none()
                && deposition.is_none()
            {
                continue;
            }
            let coordinates = self.office_coordinates(phase)?;
            let (owner, id) = self.office_location_between(
                anchor.organization,
                anchor.office.id,
                anchor.after,
                coordinates,
            );
            office.id = id;
            let at = departure
                .map(|r| r.input.observed_at)
                .or_else(|| status.map(|s| s.at))
                .or_else(|| case_event.map(|e| e.at))
                .or_else(|| appointment.map(|r| r.input.observed_at))
                .or_else(|| deposition.map(|r| r.input.observed_at))
                .expect("office event");
            let revision = departure
                .map(|r| r.rules_revision)
                .or_else(|| case_event.map(|e| e.rules_revision))
                .unwrap_or_else(|| {
                    self.rules_history
                        .iter()
                        .filter(|r| r.captured_at <= at)
                        .map(|r| r.revision)
                        .max()
                        .unwrap_or(1)
                });
            let eligibility = self.office_eligibility(owner, phase, at, revision)?;
            let mut organization = Organization::new(
                owner,
                "departure projection",
                GovernancePolicy::Decentralized { local_limit: 1 },
            )
            .map_err(WorldError::Institution)?;
            for candidate in eligibility.iter().filter(|e| e.member_of.contains(&owner)) {
                organization
                    .add_member(candidate.person, Tick::ZERO)
                    .map_err(WorldError::Institution)?;
            }
            organization.offices.push(office);
            if let Some(receipt) = appointment
                && receipt.input.organization == owner
                && receipt.input.office == id
            {
                let chosen = eligibility
                    .iter()
                    .find(|row| row.person == receipt.input.subject)
                    .ok_or(WorldError::InvalidReceipt)?;
                organization
                    .assign(id, chosen, at, false)
                    .map_err(|_| WorldError::InvalidReceipt)?;
            }
            if let Some(receipt) = deposition
                && receipt.input.organization == owner
                && receipt.input.office == id
            {
                let successor = match receipt.input.successor {
                    Some(person) => Some(
                        eligibility
                            .iter()
                            .find(|row| row.person == person)
                            .ok_or(WorldError::InvalidReceipt)?,
                    ),
                    None => None,
                };
                organization
                    .depose(id, receipt.input.subject, at, successor)
                    .map_err(|_| WorldError::InvalidReceipt)?;
            }
            if let Some(status) = status {
                apply_projected_status(&mut organization, status, &eligibility)?;
            }
            if let Some(event) = case_event {
                self.replay_case_office_event(event, &mut organization, &eligibility)?;
            }
            if let Some(receipt) = departure
                && receipt.input.organization == owner
            {
                let effects = apply_projected_departure(
                    &mut organization,
                    receipt.input.subject,
                    at,
                    &eligibility,
                )?;
                let output = derived.entry(receipt.sequence).or_default();
                output.ended.extend(effects.ended);
                output.outcomes.extend(effects.outcomes);
                output.acting.extend(effects.acting);
            }
            office = organization.offices.remove(0);
            self.validate_office_projection(anchor, &office, at)?;
        }
        Ok(office)
    }

    fn departure_service_exists(
        &self,
        receipt: &DepartureReceipt,
        service: &DepartureService,
        ended: bool,
    ) -> bool {
        let (org, office) = self.office_location_after(
            receipt.input.organization,
            service.office,
            (
                receipt.lifecycle_entries_before as u64,
                receipt.split_receipts_before,
            ),
        );
        let Some(office) = self
            .institutions
            .organizations
            .get(&org)
            .and_then(|org| org.offices.iter().find(|o| o.id == office))
        else {
            return false;
        };
        let matches = |a: &&Assignment| {
            a.person == service.person
                && a.start == service.started_at
                && a.temporary == service.temporary
        };
        let rows = if service.temporary {
            &office.acting
        } else {
            &office.titular
        };
        let Some(row) = rows.iter().filter(matches).nth(service.occurrence) else {
            return false;
        };
        if ended {
            row.end == Some(receipt.input.observed_at)
                && row.end_reason == Some(AssignmentEndReason::Departure)
                && office.history.iter().any(|a| a == row)
        } else {
            row.start <= receipt.input.observed_at
                && row.end.is_none_or(|at| at >= receipt.input.observed_at)
        }
    }
}
