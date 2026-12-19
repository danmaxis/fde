//! Stage 2 travel slice 1: a conserved personal travel purse.
//!
//! Departure, arrival, interruption and recovery each happen inside the World
//! transaction that changes the journey, so departed stock is never
//! `available` at the origin again. The Economy holds the records and their
//! buckets; only this module can build the witness that unlocks them.
//!
//! Cargo retained by custody is reclaimed only on host evidence: a recorded
//! release that follows the detention, then a recorded relocation confirming
//! the released carrier's site. A dead carrier's cargo waits for an estate rule.

use std::collections::BTreeSet;

use fde_types::PersonId;
use serde::{Deserialize, Serialize};

use super::{
    CurrentPosition, JourneyStatus, LifeChange, MovementAuthority, TravelOutcome, World, WorldError,
};
use crate::economy::{
    AccountId, AccountOwner, CargoLine, CargoStatus, CarriedCargo, StockLocation,
};
use crate::people::{LegalStatus, LifeState};

/// Capability for the Economy's cargo transitions. Its field is private, so
/// it can only be built here, after the World has validated the journey.
pub(crate) struct CargoWitness {
    _seal: (),
}

const WITNESS: CargoWitness = CargoWitness { _seal: () };

/// A purse carried from `purse` (at the route origin) to
/// `destination_account` (at the route destination), both owned by the actor.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct TravelCargoRequest {
    pub purse: AccountId,
    pub destination_account: AccountId,
    pub lines: Vec<CargoLine>,
}

impl World {
    pub fn travel_cargo(&self) -> &std::collections::BTreeMap<u64, CarriedCargo> {
        &self.economy.travel_cargo
    }

    /// Start an FDE-logical journey paid from `purse` and carry the listed
    /// stock with it, in one transaction. Native-observed actors get no
    /// purse: core cannot observe a native departure.
    pub fn start_travel_with_cargo(
        &mut self,
        actor: PersonId,
        route_id: &str,
        request: TravelCargoRequest,
    ) -> Result<(TravelOutcome, u64), WorldError> {
        self.transaction(|candidate| {
            candidate.start_travel_with_cargo_inner(actor, route_id, request)
        })
    }

    /// `start_travel_with_cargo` without its own transaction, for callers that
    /// start the journey inside a larger one.
    pub(super) fn start_travel_with_cargo_inner(
        &mut self,
        actor: PersonId,
        route_id: &str,
        request: TravelCargoRequest,
    ) -> Result<(TravelOutcome, u64), WorldError> {
        {
            let candidate = self;
            if candidate.movement_authority(actor) != MovementAuthority::FdeLogical
                || request.purse == request.destination_account
                || request.lines.is_empty()
                || request
                    .lines
                    .windows(2)
                    .any(|pair| pair[0].resource >= pair[1].resource)
                || request
                    .lines
                    .iter()
                    .any(|line| line.quantity <= fde_types::Quantity::ZERO)
            {
                return Err(WorldError::InvalidMovement);
            }
            let outcome = candidate.start_travel_inner(actor, route_id, Some(request.purse))?;
            let TravelOutcome::Started { journey_id, .. } = outcome else {
                return Err(WorldError::InvalidMovement);
            };
            let to = candidate.movement.journey(journey_id)?.to;
            if !candidate.account_is_owned_at(request.destination_account, actor, to) {
                return Err(WorldError::InvalidMovement);
            }
            let id = candidate
                .economy
                .travel_cargo
                .keys()
                .next_back()
                .map_or(Some(1), |last| last.checked_add(1))
                .ok_or(WorldError::Overflow)?;
            let tick = candidate.tick;
            candidate
                .economy
                .cargo_depart(
                    &WITNESS,
                    CarriedCargo {
                        id,
                        actor,
                        journey: journey_id,
                        origin: request.purse,
                        destination: request.destination_account,
                        lines: request.lines,
                        departed_at: tick,
                        status: CargoStatus::InTransit,
                    },
                    tick,
                )
                .map_err(WorldError::Economy)?;
            Ok((outcome, id))
        }
    }

    /// Credit stranded cargo to an actor-owned account at the site a recorded
    /// relocation placed the actor at, after the interruption.
    pub fn recover_travel_cargo(
        &mut self,
        cargo_id: u64,
        relocation_input_id: &str,
        account: AccountId,
    ) -> Result<(), WorldError> {
        self.transaction(|candidate| {
            let carried = candidate
                .economy
                .travel_cargo
                .get(&cargo_id)
                .cloned()
                .ok_or(WorldError::InvalidReference)?;
            if carried.status != CargoStatus::Stranded {
                return Err(WorldError::InvalidMovement);
            }
            let site = candidate
                .recovery_site(&carried, relocation_input_id)
                .ok_or(WorldError::InvalidReference)?;
            if candidate.movement_position(carried.actor) != CurrentPosition::KnownAt(site)
                || !candidate.account_is_owned_at(account, carried.actor, site)
            {
                return Err(WorldError::InvalidMovement);
            }
            let tick = candidate.tick;
            candidate
                .economy
                .cargo_settle(
                    &WITNESS,
                    cargo_id,
                    CargoStatus::Recovered {
                        account,
                        evidence: relocation_input_id.to_owned(),
                    },
                    tick,
                )
                .map_err(WorldError::Economy)
        })
    }

    /// Credit custody-retained cargo to an actor-owned account at the site a
    /// recorded relocation confirms after a recorded release. The account may
    /// be the purse itself when the carrier is confirmed back at the origin.
    pub fn reclaim_travel_cargo(
        &mut self,
        cargo_id: u64,
        release_input_id: &str,
        relocation_input_id: &str,
        account: AccountId,
    ) -> Result<(), WorldError> {
        self.transaction(|candidate| {
            let carried = candidate
                .economy
                .travel_cargo
                .get(&cargo_id)
                .cloned()
                .ok_or(WorldError::InvalidReference)?;
            if carried.status != CargoStatus::Inaccessible
                || candidate.detention_index(&carried).is_none()
            {
                return Err(WorldError::InvalidMovement);
            }
            let site = candidate
                .reclaim_site(&carried, release_input_id, relocation_input_id)
                .ok_or(WorldError::InvalidReference)?;
            let person = candidate
                .people
                .get(&carried.actor)
                .ok_or(WorldError::MissingPerson(carried.actor))?;
            if person.life != LifeState::Alive {
                return Err(WorldError::InvalidMovement);
            }
            if matches!(person.legal_status, LegalStatus::Detained { .. }) {
                return Err(WorldError::Busy);
            }
            if candidate.movement_position(carried.actor) != CurrentPosition::KnownAt(site)
                || !candidate.account_is_owned_at(account, carried.actor, site)
            {
                return Err(WorldError::InvalidMovement);
            }
            let tick = candidate.tick;
            candidate
                .economy
                .cargo_settle(
                    &WITNESS,
                    cargo_id,
                    CargoStatus::Reclaimed {
                        account,
                        release: release_input_id.to_owned(),
                        relocation: relocation_input_id.to_owned(),
                    },
                    tick,
                )
                .map_err(WorldError::Economy)
        })
    }

    /// Status-history position of the detention that interrupted the journey.
    fn detention_index(&self, carried: &CarriedCargo) -> Option<usize> {
        let journey = self.movement.journey(carried.journey).ok()?;
        let input = journey.interruption_input.as_deref()?;
        let observation = self.status_observation(input)?;
        (journey.status == JourneyStatus::Interrupted
            && observation.subject == carried.actor
            && observation.change == LifeChange::Detained)
            .then(|| self.changed_status_index(input))
            .flatten()
    }

    /// The site confirmed by `relocation`, when `release` is a recorded
    /// release of the carrier after the detention and `relocation` places the
    /// carrier at a known site no earlier than the release.
    fn reclaim_site(
        &self,
        carried: &CarriedCargo,
        release: &str,
        relocation: &str,
    ) -> Option<fde_types::LocationId> {
        let detained_at = self.detention_index(carried)?;
        let freed = self.status_observation(release)?;
        if freed.subject != carried.actor
            || freed.change != LifeChange::Released
            || self.changed_status_index(release)? <= detained_at
        {
            return None;
        }
        let evidence = self.movement.relocation(relocation)?;
        match evidence.position {
            CurrentPosition::KnownAt(site)
                if evidence.subject == carried.actor
                    && evidence.observed_at >= freed.observed_at =>
            {
                Some(site)
            }
            _ => None,
        }
    }

    /// Settle the cargo carried on `journey_id`, if any, as the journey ends.
    pub(super) fn settle_journey_cargo(
        &mut self,
        journey_id: u64,
        next: CargoStatus,
    ) -> Result<(), WorldError> {
        let carried = self
            .economy
            .travel_cargo
            .values()
            .find(|carried| {
                carried.journey == journey_id && carried.status == CargoStatus::InTransit
            })
            .map(|carried| carried.id);
        if let Some(id) = carried {
            let tick = self.tick;
            self.economy
                .cargo_settle(&WITNESS, id, next, tick)
                .map_err(WorldError::Economy)?;
        }
        Ok(())
    }

    pub(super) fn validate_travel_cargo(&self) -> Result<(), WorldError> {
        let mut journeys = BTreeSet::new();
        for carried in self.economy.travel_cargo.values() {
            let journey = self.movement.journey(carried.journey)?;
            let interruption = journey.interruption_input.as_deref();
            let interrupted_by_relocation = journey.status == JourneyStatus::Interrupted
                && interruption.is_some_and(|input| self.movement.relocation(input).is_some());
            let interrupted_by_status = journey.status == JourneyStatus::Interrupted
                && interruption
                    .and_then(|input| self.status_observation(input))
                    .is_some_and(|observation| {
                        matches!(observation.change, LifeChange::Detained | LifeChange::Dead)
                    });
            let live = matches!(
                carried.status,
                CargoStatus::InTransit | CargoStatus::Stranded
            );
            let consistent = match &carried.status {
                CargoStatus::InTransit => {
                    matches!(
                        journey.status,
                        JourneyStatus::InTransit | JourneyStatus::Paused
                    )
                }
                CargoStatus::Credited => journey.status == JourneyStatus::Arrived,
                CargoStatus::Stranded => interrupted_by_relocation,
                CargoStatus::Inaccessible => interrupted_by_status,
                CargoStatus::Reclaimed {
                    account,
                    release,
                    relocation,
                } => self
                    .reclaim_site(carried, release, relocation)
                    .is_some_and(|site| self.account_location_is(*account, site)),
                CargoStatus::Recovered { account, evidence } => {
                    interrupted_by_relocation
                        && self
                            .recovery_site(carried, evidence)
                            .is_some_and(|site| self.account_location_is(*account, site))
                }
            };
            if !journeys.insert(carried.journey)
                || journey.actor != carried.actor
                || journey.started_at != carried.departed_at
                || !self.account_location_is(carried.origin, journey.from)
                || !self.account_location_is(carried.destination, journey.to)
                || (live
                    && (!self.account_is_owned_at(carried.origin, carried.actor, journey.from)
                        || !self.account_is_owned_at(
                            carried.destination,
                            carried.actor,
                            journey.to,
                        )))
                || !consistent
            {
                return Err(WorldError::InvalidMovement);
            }
        }
        Ok(())
    }

    /// The site a recorded relocation of the carrier confirms, at or after the
    /// relocation that stranded the cargo.
    fn recovery_site(
        &self,
        carried: &CarriedCargo,
        input_id: &str,
    ) -> Option<fde_types::LocationId> {
        let journey = self.movement.journey(carried.journey).ok()?;
        let stranded_at = self
            .movement
            .relocation(journey.interruption_input.as_deref()?)?
            .observed_at;
        let evidence = self.movement.relocation(input_id)?;
        match evidence.position {
            CurrentPosition::KnownAt(site)
                if evidence.subject == carried.actor && evidence.observed_at >= stranded_at =>
            {
                Some(site)
            }
            _ => None,
        }
    }

    fn account_location_is(&self, account: AccountId, site: fde_types::LocationId) -> bool {
        self.economy
            .account(account)
            .is_ok_and(|account| account.location == Some(StockLocation(site.0)))
    }

    fn account_is_owned_at(
        &self,
        account: AccountId,
        actor: PersonId,
        site: fde_types::LocationId,
    ) -> bool {
        self.account_location_is(account, site)
            && self
                .economy
                .account(account)
                .is_ok_and(|account| account.owner == AccountOwner::Person(actor))
    }
}
