//! People who belong nowhere found an organization. The host has already
//! resolved who may and why; core creates it with them as its members and
//! keeps the receipt.
use fde_types::{OfficeId, OrganizationId, PersonId, Tick};
use serde::{Deserialize, Serialize};

use super::logistics::ensure;
use super::{World, WorldError};
use crate::economy::{AccountId, AccountOwner, StockLocation};
use crate::institutions::{
    Assignment, GovernancePolicy, LifecycleMode, Office, Organization, Relation,
};
use crate::people::LifeState;

/// The next office id: one past the highest of every organization, and of
/// `new`, one not yet among them. Office ids are unique across the world.
fn next_office(world: &World, new: Option<&Organization>) -> Result<OfficeId, WorldError> {
    world
        .institutions
        .organizations
        .values()
        .chain(new)
        .flat_map(|organization| &organization.offices)
        .map(|office| office.id.0)
        .max()
        .map_or(Some(1), |last| last.checked_add(1))
        .map(OfficeId)
        .ok_or(WorldError::Overflow)
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FoundInput {
    pub input_id: String,
    pub observed_at: Tick,
    pub source: String,
    pub proof: String,
    pub name: String,
    /// At least two living people who belong nowhere, ascending.
    pub founders: Vec<PersonId>,
    /// Organizations it is against from the start, ascending and unique,
    /// each with how hostile it is to them, 1 to 100.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rivals: Vec<(OrganizationId, u8)>,
    /// The seats it starts with, each held by a founder; names unique.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub offices: Vec<FoundOffice>,
    /// Whether it may be merged, split or dissolved by its own decision.
    /// Absent it may not, and no input recorded before says it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dynamic: bool,
}

/// A seat a founded organization starts with, of one holder and asking no
/// skill.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FoundOffice {
    pub name: String,
    pub holder: PersonId,
    /// Held even in custody (see `Office::held_in_custody`).
    #[serde(default)]
    pub held_in_custody: bool,
}

/// A further seat on an organization that was founded, nobody in it yet.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpenOfficeInput {
    pub input_id: String,
    pub organization: OrganizationId,
    pub name: String,
    #[serde(default)]
    pub held_in_custody: bool,
    pub observed_at: Tick,
    pub source: String,
    pub proof: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpenOfficeReceipt {
    pub sequence: u64,
    pub input: OpenOfficeInput,
    pub office: OfficeId,
    /// Where the opening sits in the institutions' shared history.
    pub phase_history_index: usize,
}

/// A seat as it was made: what it was then, and where that sits in the
/// shared history. What became of it since is replayed from there.
pub(super) struct SeatBirth {
    pub organization: OrganizationId,
    pub office: Office,
    pub phase: usize,
    pub at: Tick,
}

const PHASE: &str = "world_seats_phase:";

/// The entry of the shared history that `offices` were made by.
fn marker(organization: OrganizationId, offices: &[OfficeId], at: Tick) -> String {
    let offices: Vec<String> = offices.iter().map(|office| office.0.to_string()).collect();
    format!(
        "{PHASE}{}:{}:{}",
        organization.0,
        offices.join(","),
        at.get()
    )
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FoundReceipt {
    pub sequence: u64,
    pub input: FoundInput,
    pub organization: OrganizationId,
    /// Where the founding sits among the other changes of membership: it
    /// begins the founders' memberships as a joining begins one.
    #[serde(default)]
    pub lifecycle_entries_before: usize,
    #[serde(default)]
    pub split_receipts_before: usize,
    #[serde(default)]
    pub departures_before: usize,
    /// The offices its seats were given, in the order asked, and where they
    /// begin in the institutions' shared history.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub offices: Vec<OfficeId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seats_phase: Option<usize>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct FoundStore {
    receipts: Vec<FoundReceipt>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    seats: Vec<OpenOfficeReceipt>,
}

impl FoundStore {
    pub(super) fn is_empty(&self) -> bool {
        self.receipts.is_empty() && self.seats.is_empty()
    }
}

impl World {
    pub fn opened_offices(&self) -> &[OpenOfficeReceipt] {
        &self.founding_journal.seats
    }

    /// Every seat made by a founding or opened later, as it was then, in
    /// the order of the shared history. Each is bound to its entry there,
    /// and no entry is without its receipt.
    pub(super) fn seat_births(&self) -> Result<Vec<SeatBirth>, WorldError> {
        let seat = |office: OfficeId, name: &str, held: bool| {
            let mut seat = Office::new(office, name, 1, vec![]);
            seat.held_in_custody = held;
            seat
        };
        let entry = |phase: usize, expected: String| {
            ensure(
                self.institutions.history.get(phase) == Some(&expected),
                WorldError::InvalidReceipt,
            )
        };
        let mut births = Vec::new();
        let mut phases = std::collections::BTreeSet::new();
        for receipt in self.foundings() {
            let input = &receipt.input;
            ensure(
                receipt.offices.len() == input.offices.len()
                    && receipt.seats_phase.is_some() != input.offices.is_empty(),
                WorldError::InvalidReceipt,
            )?;
            let Some(phase) = receipt.seats_phase else {
                continue;
            };
            entry(
                phase,
                marker(receipt.organization, &receipt.offices, input.observed_at),
            )?;
            ensure(phases.insert(phase), WorldError::InvalidReceipt)?;
            for (id, asked) in receipt.offices.iter().zip(&input.offices) {
                let mut office = seat(*id, &asked.name, asked.held_in_custody);
                office.titular.push(Assignment {
                    person: asked.holder,
                    start: input.observed_at,
                    end: None,
                    temporary: false,
                    suspended: false,
                    end_reason: None,
                });
                births.push(SeatBirth {
                    organization: receipt.organization,
                    office,
                    phase,
                    at: input.observed_at,
                });
            }
        }
        for receipt in self.opened_offices() {
            let (input, phase) = (&receipt.input, receipt.phase_history_index);
            entry(
                phase,
                marker(input.organization, &[receipt.office], input.observed_at),
            )?;
            ensure(phases.insert(phase), WorldError::InvalidReceipt)?;
            births.push(SeatBirth {
                organization: input.organization,
                office: seat(receipt.office, &input.name, input.held_in_custody),
                phase,
                at: input.observed_at,
            });
        }
        let entries = self
            .institutions
            .history
            .iter()
            .filter(|entry| entry.starts_with(PHASE))
            .count();
        ensure(entries == phases.len(), WorldError::InvalidReceipt)?;
        births.sort_by_key(|birth| (birth.phase, birth.office.id));
        Ok(births)
    }

    /// A further seat, of one holder and asking no skill, on an
    /// organization that was founded and still stands. Nobody sits in it
    /// yet. An exact retry returns the first receipt.
    pub fn open_office(&mut self, input: OpenOfficeInput) -> Result<OpenOfficeReceipt, WorldError> {
        if let Some(receipt) = self
            .opened_offices()
            .iter()
            .find(|receipt| receipt.input.input_id == input.input_id)
        {
            return if receipt.input == input {
                Ok(receipt.clone())
            } else {
                Err(WorldError::ConflictingInput)
            };
        }
        self.transaction(|world| {
            ensure(
                input.observed_at == world.tick
                    && !input.input_id.trim().is_empty()
                    && !input.source.trim().is_empty()
                    && !input.proof.trim().is_empty(),
                WorldError::InvalidObservation,
            )?;
            ensure(
                world
                    .foundings()
                    .iter()
                    .any(|receipt| receipt.organization == input.organization),
                WorldError::InvalidReference,
            )?;
            let office = next_office(world, None)?;
            let organization = world
                .institutions
                .organizations
                .get_mut(&input.organization)
                .ok_or(WorldError::MissingOrganization(input.organization))?;
            ensure(
                !organization.dissolved
                    && !input.name.trim().is_empty()
                    && organization
                        .offices
                        .iter()
                        .all(|office| office.name != input.name),
                WorldError::InvalidReference,
            )?;
            let mut seat = Office::new(office, input.name.clone(), 1, vec![]);
            seat.held_in_custody = input.held_in_custody;
            organization
                .define_office(seat)
                .map_err(|_| WorldError::InvalidReference)?;
            let sequence = u64::try_from(world.founding_journal.seats.len())
                .ok()
                .and_then(|count| count.checked_add(1))
                .ok_or(WorldError::Overflow)?;
            let receipt = OpenOfficeReceipt {
                sequence,
                office,
                phase_history_index: world.institutions.history.len(),
                input,
            };
            world.institutions.history.push(marker(
                receipt.input.organization,
                &[office],
                receipt.input.observed_at,
            ));
            world.founding_journal.seats.push(receipt.clone());
            Ok(receipt)
        })
    }

    /// An account, with nothing in it, of an organization that was founded
    /// and still stands: one at a place. Its beginning is on the ownership
    /// history, as that of every account.
    pub fn open_account(
        &mut self,
        organization: OrganizationId,
        location: StockLocation,
    ) -> Result<AccountId, WorldError> {
        self.transaction(|world| {
            let owner = AccountOwner::Organization(organization);
            ensure(
                world
                    .foundings()
                    .iter()
                    .any(|receipt| receipt.organization == organization)
                    && world
                        .institutions
                        .organizations
                        .get(&organization)
                        .is_some_and(|row| !row.dissolved)
                    && world
                        .economy
                        .accounts
                        .values()
                        .all(|row| row.owner != owner || row.location != Some(location)),
                WorldError::InvalidReference,
            )?;
            let tick = world.tick;
            world
                .economy
                .create_account_at(owner, Some(location), tick, "founded_account")
                .map_err(WorldError::Economy)
        })
    }

    pub fn foundings(&self) -> &[FoundReceipt] {
        &self.founding_journal.receipts
    }

    /// A new organization, governed by its members in council, with the
    /// founders as members from this tick. An exact retry returns the
    /// first receipt.
    pub fn found_organization(&mut self, input: FoundInput) -> Result<FoundReceipt, WorldError> {
        if let Some(receipt) = self
            .foundings()
            .iter()
            .find(|receipt| receipt.input.input_id == input.input_id)
        {
            return if receipt.input == input {
                Ok(receipt.clone())
            } else {
                Err(WorldError::ConflictingInput)
            };
        }
        self.transaction(|world| {
            ensure(
                input.observed_at == world.tick
                    && !input.input_id.trim().is_empty()
                    && !input.source.trim().is_empty()
                    && !input.proof.trim().is_empty(),
                WorldError::InvalidObservation,
            )?;
            ensure(
                input.founders.len() >= 2
                    && input.founders.windows(2).all(|pair| pair[0] < pair[1])
                    && input.founders.iter().all(|founder| {
                        world.people.get(founder).is_some_and(|person| {
                            person.life == LifeState::Alive && person.relations.membership.is_none()
                        })
                    }),
                WorldError::InvalidReference,
            )?;
            ensure(
                input.rivals.windows(2).all(|pair| pair[0].0 < pair[1].0)
                    && input.rivals.iter().all(|(rival, hostility)| {
                        (1..=100).contains(hostility)
                            && world
                                .institutions
                                .organizations
                                .get(rival)
                                .is_some_and(|rival| !rival.dissolved)
                    }),
                WorldError::InvalidReference,
            )?;
            let id = world
                .institutions
                .organizations
                .keys()
                .next_back()
                .map_or(Some(1), |last| last.0.checked_add(1))
                .map(OrganizationId)
                .ok_or(WorldError::Overflow)?;
            let mut organization = Organization::new(
                id,
                input.name.clone(),
                GovernancePolicy::Council {
                    quorum: 1,
                    majority: 1,
                },
            )
            .map_err(|_| WorldError::InvalidReference)?;
            if input.dynamic {
                organization.set_lifecycle_mode(LifecycleMode::Dynamic);
            }
            for founder in &input.founders {
                organization
                    .add_member(*founder, world.tick)
                    .map_err(|_| WorldError::InvalidReference)?;
            }
            organization.relations = input
                .rivals
                .iter()
                .map(|(rival, hostility)| Relation {
                    target: *rival,
                    trust: 0,
                    hostility: i32::from(*hostility),
                    dependence: 0,
                    legal_cooperation: 0,
                })
                .collect();
            // Its seats, each taken by the founder named.
            ensure(
                input.offices.iter().enumerate().all(|(index, seat)| {
                    !seat.name.trim().is_empty()
                        && input.founders.contains(&seat.holder)
                        && input.offices[..index]
                            .iter()
                            .all(|other| other.name != seat.name)
                }),
                WorldError::InvalidReference,
            )?;
            let eligibility = world.eligibility();
            let mut offices = Vec::new();
            for seat in &input.offices {
                let office = next_office(world, Some(&organization))?;
                offices.push(office);
                let mut defined = Office::new(office, seat.name.clone(), 1, vec![]);
                defined.held_in_custody = seat.held_in_custody;
                organization
                    .define_office(defined)
                    .map_err(|_| WorldError::InvalidReference)?;
                // Whoever founds it belongs nowhere until now.
                let mut holder = eligibility
                    .iter()
                    .find(|row| row.person == seat.holder)
                    .cloned()
                    .ok_or(WorldError::MissingPerson(seat.holder))?;
                holder.member_of = vec![id];
                organization
                    .assign(office, &holder, world.tick, false)
                    .map_err(|_| WorldError::InvalidReference)?;
            }
            world.institutions.organizations.insert(id, organization);
            for founder in &input.founders {
                let relations = &mut world
                    .people
                    .get_mut(founder)
                    .ok_or(WorldError::MissingPerson(*founder))?
                    .relations;
                relations.membership = Some(id);
                // Founders begin at the ordinary full, unseen.
                relations.loyalty = crate::people::FULL_LOYALTY;
                relations.seen.clear();
            }
            let sequence = u64::try_from(world.founding_journal.receipts.len())
                .ok()
                .and_then(|count| count.checked_add(1))
                .ok_or(WorldError::Overflow)?;
            // Where its seats begin. One founded with none leaves no entry.
            let seats_phase = (!offices.is_empty()).then(|| {
                let phase = world.institutions.history.len();
                world
                    .institutions
                    .history
                    .push(marker(id, &offices, input.observed_at));
                phase
            });
            let receipt = FoundReceipt {
                sequence,
                input,
                organization: id,
                offices,
                seats_phase,
                lifecycle_entries_before: world.lifecycle_journal.len(),
                split_receipts_before: world.split_receipts.len(),
                departures_before: world.departure_receipts().len(),
            };
            world.founding_journal.receipts.push(receipt.clone());
            Ok(receipt)
        })
    }

    /// Receipts are in order with unique ids, each naming a known
    /// organization founded no later than now by what a founding takes.
    pub(super) fn validate_foundings(&self) -> Result<(), WorldError> {
        let mut ids = std::collections::BTreeSet::new();
        let mut last = Tick::ZERO;
        let mut position = (0, 0, 0);
        let departures = self.departure_receipts();
        for (index, receipt) in self.foundings().iter().enumerate() {
            // Departures recorded before the founding are not later than
            // it, and those recorded after are not earlier.
            let at = receipt.input.observed_at;
            let here = (
                receipt.lifecycle_entries_before,
                receipt.split_receipts_before,
                receipt.departures_before,
            );
            ensure(
                here >= position
                    && here.0 <= self.lifecycle_journal.len()
                    && here.1 <= self.split_receipts.len()
                    && here.2 <= departures.len()
                    && departures.iter().enumerate().all(|(index, departure)| {
                        if index < here.2 {
                            departure.input.observed_at <= at
                                && departure.lifecycle_entries_before <= here.0
                                && departure.split_receipts_before <= here.1
                        } else {
                            departure.input.observed_at >= at
                                && departure.lifecycle_entries_before >= here.0
                                && departure.split_receipts_before >= here.1
                        }
                    }),
                WorldError::InvalidReceipt,
            )?;
            position = here;
            ensure(
                receipt.sequence == index as u64 + 1
                    && receipt.input.observed_at >= last
                    && receipt.input.observed_at <= self.tick
                    && ids.insert(receipt.input.input_id.as_str()),
                WorldError::InvalidReceipt,
            )?;
            // What a founding must be, as when it was made: at least two
            // known founders in order, each a member from that tick (they
            // may have left or died since), and rivals within bounds.
            let input = &receipt.input;
            let organization = self
                .institutions
                .organizations
                .get(&receipt.organization)
                .ok_or(WorldError::InvalidReceipt)?;
            ensure(
                !input.input_id.trim().is_empty()
                    && !input.source.trim().is_empty()
                    && !input.proof.trim().is_empty()
                    && input.founders.len() >= 2
                    && input.founders.windows(2).all(|pair| pair[0] < pair[1])
                    && input.founders.iter().all(|founder| {
                        self.people.contains_key(founder)
                            && organization.members.iter().any(|member| {
                                member.person == *founder && member.joined == input.observed_at
                            })
                    })
                    && input.rivals.windows(2).all(|pair| pair[0].0 < pair[1].0)
                    && input.rivals.iter().all(|(rival, hostility)| {
                        (1..=100).contains(hostility)
                            && *rival != receipt.organization
                            && self.institutions.organizations.contains_key(rival)
                    }),
                WorldError::InvalidReceipt,
            )?;
            last = receipt.input.observed_at;
        }
        self.seat_births()?;
        // An office held even in custody is of a founded organization, and
        // every further seat opened is on one, in order, and still there.
        let founded = |organization: OrganizationId| {
            self.foundings()
                .iter()
                .any(|receipt| receipt.organization == organization)
        };
        ensure(
            self.institutions
                .organizations
                .values()
                .all(|organization| {
                    founded(organization.id)
                        || organization
                            .offices
                            .iter()
                            .all(|office| !office.held_in_custody)
                }),
            WorldError::InvalidReceipt,
        )?;
        let mut ids = std::collections::BTreeSet::new();
        let mut last = Tick::ZERO;
        for (index, receipt) in self.opened_offices().iter().enumerate() {
            let input = &receipt.input;
            ensure(
                receipt.sequence == index as u64 + 1
                    && input.observed_at >= last
                    && input.observed_at <= self.tick
                    && !input.input_id.trim().is_empty()
                    && !input.source.trim().is_empty()
                    && !input.proof.trim().is_empty()
                    && ids.insert(input.input_id.as_str())
                    && founded(input.organization)
                    && self
                        .institutions
                        .organizations
                        .get(&input.organization)
                        .is_some_and(|organization| {
                            organization.offices.iter().any(|office| {
                                office.id == receipt.office
                                    && office.name == input.name
                                    && office.held_in_custody == input.held_in_custody
                            })
                        }),
                WorldError::InvalidReceipt,
            )?;
            last = input.observed_at;
        }
        Ok(())
    }
}
