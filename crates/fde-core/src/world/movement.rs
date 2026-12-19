//! Deterministic personal movement over explicitly observed semantic routes.
//! This module owns logical positions and journey history; it never owns or
//! relocates inventory, residence, tiles, or provider authority.

use std::collections::{BTreeMap, BTreeSet};

use fde_types::{LocationId, PersonId, Quantity, ResourceId, Tick};
use serde::{Deserialize, Serialize};

use super::{World, WorldError};
use crate::economy::{AccountId, AccountOwner, CargoStatus, LedgerId, LedgerMovement};
use crate::people::{LegalStatus, LifeState};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CurrentPosition {
    KnownAt(LocationId),
    Unknown,
    InTransit { journey_id: u64 },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MovementAuthority {
    FdeLogical,
    NativeObserved,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RouteAvailability {
    Open,
    Blocked,
    Unknown,
    Unsupported,
    TemporarilyUnavailable,
    Stale,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct TravelCost {
    pub resource: ResourceId,
    pub amount: Quantity,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct TravelFee {
    pub payer_resource: ResourceId,
    pub amount: Quantity,
    pub recipient: AccountId,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct RouteObservation {
    pub input_id: String,
    pub route_id: String,
    pub from: LocationId,
    pub to: LocationId,
    pub path: Vec<LocationId>,
    pub duration: u64,
    pub costs: Vec<TravelCost>,
    pub fees: Vec<TravelFee>,
    pub status: RouteAvailability,
    pub schema_version: u32,
    pub observed_at: Tick,
    pub expires_at: Tick,
    pub source: String,
    pub proof: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct RelocationObservation {
    pub input_id: String,
    pub subject: PersonId,
    pub observed_at: Tick,
    pub position: CurrentPosition,
    pub source: String,
    pub proof: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PositionEventKind {
    Relocation { input_id: String },
    JourneyStarted { journey_id: u64 },
    JourneyArrived { journey_id: u64 },
    JourneyInterrupted { input_id: String },
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct PositionEvent {
    pub actor: PersonId,
    pub at: Tick,
    pub position: CurrentPosition,
    pub cause: PositionEventKind,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JourneyStatus {
    InTransit,
    Paused,
    Arrived,
    Interrupted,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct TravelJourney {
    pub id: u64,
    pub actor: PersonId,
    pub route_id: String,
    pub route_input_id: String,
    pub path: Vec<LocationId>,
    pub from: LocationId,
    pub to: LocationId,
    pub started_at: Tick,
    pub eta: Tick,
    pub duration: u64,
    pub remaining: u64,
    pub last_progress_at: Tick,
    pub receipt_transaction_id: u64,
    pub status: JourneyStatus,
    pub interruption_input: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct TravelReceipt {
    pub transaction_id: u64,
    pub journey_id: u64,
    pub actor: PersonId,
    pub account: AccountId,
    pub route_id: String,
    pub route_input_id: String,
    pub path: Vec<LocationId>,
    pub from: LocationId,
    pub to: LocationId,
    pub duration: u64,
    pub costs: Vec<TravelCost>,
    pub fees: Vec<TravelFee>,
    pub started_at: Tick,
    pub eta: Tick,
    pub ledger_ids: Vec<LedgerId>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum TravelOutcome {
    Started {
        journey_id: u64,
        eta: Tick,
    },
    PendingNativeConfirmation {
        route_id: String,
    },
    InTransit {
        journey_id: u64,
        remaining: u64,
        eta: Tick,
    },
    Paused {
        journey_id: u64,
        remaining: u64,
        eta: Tick,
    },
    Resumed {
        journey_id: u64,
        remaining: u64,
        eta: Tick,
    },
    Arrived {
        journey_id: u64,
        at: Tick,
        location: LocationId,
    },
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct RelocationRecord {
    input: RelocationObservation,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(super) struct MovementStore {
    positions: BTreeMap<PersonId, CurrentPosition>,
    position_history: Vec<PositionEvent>,
    authorities: BTreeMap<PersonId, MovementAuthority>,
    routes: BTreeMap<String, RouteObservation>,
    route_inputs: BTreeMap<String, RouteObservation>,
    input_order: Vec<String>,
    relocations: BTreeMap<String, RelocationRecord>,
    relocation_order: Vec<String>,
    native_requests: BTreeMap<PersonId, String>,
    journeys: BTreeMap<u64, TravelJourney>,
    active_journeys: BTreeMap<PersonId, u64>,
    receipts: Vec<TravelReceipt>,
    next_journey: u64,
}

impl Default for MovementStore {
    fn default() -> Self {
        Self {
            positions: BTreeMap::new(),
            position_history: Vec::new(),
            authorities: BTreeMap::new(),
            routes: BTreeMap::new(),
            route_inputs: BTreeMap::new(),
            input_order: Vec::new(),
            relocations: BTreeMap::new(),
            relocation_order: Vec::new(),
            native_requests: BTreeMap::new(),
            journeys: BTreeMap::new(),
            active_journeys: BTreeMap::new(),
            receipts: Vec::new(),
            next_journey: 1,
        }
    }
}

impl MovementStore {
    fn authority(&self, actor: PersonId) -> MovementAuthority {
        self.authorities
            .get(&actor)
            .copied()
            .unwrap_or(MovementAuthority::FdeLogical)
    }

    fn position(&self, actor: PersonId) -> CurrentPosition {
        self.positions
            .get(&actor)
            .copied()
            .unwrap_or(CurrentPosition::Unknown)
    }

    pub(super) fn journey(&self, id: u64) -> Result<&TravelJourney, WorldError> {
        self.journeys.get(&id).ok_or(WorldError::InvalidMovement)
    }

    pub(super) fn relocation(&self, input_id: &str) -> Option<&RelocationObservation> {
        self.relocations.get(input_id).map(|record| &record.input)
    }
}

impl World {
    /// Apply host-ordered initial logical observations to an unpublished World.
    /// The caller supplies resolved locations, never tiles or game queries.
    pub fn with_initial_positions(
        mut self,
        observations: Vec<RelocationObservation>,
    ) -> Result<Self, WorldError> {
        if self.tick != Tick::ZERO
            || self.rules_revision != 1
            || !self.actors.is_empty()
            || !self.movement.position_history.is_empty()
            || observations
                .windows(2)
                .any(|pair| pair[0].subject >= pair[1].subject)
        {
            return Err(WorldError::ConfigurationLocked);
        }
        let mut ids = BTreeSet::new();
        for observation in observations {
            if !ids.insert(observation.input_id.clone()) {
                return Err(WorldError::ConflictingInput);
            }
            self.apply_relocation_inner(observation)?;
        }
        self.validate()?;
        Ok(self)
    }

    pub(super) fn movement_authority(&self, actor: PersonId) -> MovementAuthority {
        self.movement.authority(actor)
    }

    pub(super) fn movement_position(&self, actor: PersonId) -> CurrentPosition {
        self.movement.position(actor)
    }

    pub(super) fn has_native_travel_request(&self, actor: PersonId) -> bool {
        self.movement.native_requests.contains_key(&actor)
    }

    pub fn current_position(&self, actor: PersonId) -> Option<CurrentPosition> {
        self.people()
            .contains_key(&actor)
            .then(|| self.movement.position(actor))
    }

    /// Whether the person is travelling or awaiting a native movement result.
    pub(super) fn movement_engages(&self, person: PersonId) -> bool {
        self.movement.active_journeys.contains_key(&person)
            || self.movement.native_requests.contains_key(&person)
    }

    /// The currently observed route with this id, if any.
    pub fn route_observation(&self, route_id: &str) -> Option<&RouteObservation> {
        self.movement.routes.get(route_id)
    }

    /// Every currently observed route, by id.
    pub fn route_observations(&self) -> impl Iterator<Item = &RouteObservation> {
        self.movement.routes.values()
    }

    /// Destination of the currently observed route, if any.
    pub(super) fn movement_route_target(&self, route_id: &str) -> Option<LocationId> {
        self.movement.routes.get(route_id).map(|route| route.to)
    }

    pub fn journeys(&self) -> &BTreeMap<u64, TravelJourney> {
        &self.movement.journeys
    }

    pub fn travel_receipts(&self) -> &[TravelReceipt] {
        &self.movement.receipts
    }

    pub fn position_history(&self) -> &[PositionEvent] {
        &self.movement.position_history
    }

    pub fn set_movement_authority(
        &mut self,
        actor: PersonId,
        authority: MovementAuthority,
    ) -> Result<(), WorldError> {
        self.transaction(|candidate| {
            if !candidate.people().contains_key(&actor)
                || candidate.movement.active_journeys.contains_key(&actor)
                || candidate.movement.native_requests.contains_key(&actor)
            {
                return Err(WorldError::InvalidMovement);
            }
            candidate.movement.authorities.insert(actor, authority);
            Ok(())
        })
    }

    pub fn apply_route_observation(
        &mut self,
        observation: RouteObservation,
    ) -> Result<bool, WorldError> {
        if let Some(old) = self.movement.route_inputs.get(&observation.input_id) {
            return if old == &observation {
                Ok(false)
            } else {
                Err(WorldError::ConflictingInput)
            };
        }
        self.transaction(|candidate| candidate.apply_route_inner(observation))
    }

    fn apply_route_inner(&mut self, observation: RouteObservation) -> Result<bool, WorldError> {
        if observation.schema_version != 1
            || observation.input_id.trim().is_empty()
            || observation.route_id.trim().is_empty()
            || observation.source.trim().is_empty()
            || observation.proof.trim().is_empty()
            || observation.observed_at != self.tick
            || observation.expires_at < observation.observed_at
            || observation.duration == 0
            || observation.from == observation.to
            || observation.path.len() < 2
            || observation.path.first() != Some(&observation.from)
            || observation.path.last() != Some(&observation.to)
            || observation
                .path
                .iter()
                .copied()
                .collect::<BTreeSet<_>>()
                .len()
                != observation.path.len()
            || observation
                .costs
                .iter()
                .any(|cost| cost.amount <= Quantity::ZERO)
            || observation
                .fees
                .iter()
                .any(|fee| fee.amount <= Quantity::ZERO)
        {
            return Err(WorldError::InvalidRoute);
        }
        for cost in &observation.costs {
            let definition = self
                .economy()
                .catalogue
                .get(cost.resource)
                .ok_or(WorldError::InvalidRoute)?;
            if definition.precision > 3
                || (definition.precision < 3
                    && cost.amount.scaled() % 10_i64.pow(u32::from(3 - definition.precision)) != 0)
            {
                return Err(WorldError::InvalidRoute);
            }
        }
        for fee in &observation.fees {
            let definition = self
                .economy()
                .catalogue
                .get(fee.payer_resource)
                .ok_or(WorldError::InvalidRoute)?;
            let recipient = self
                .economy()
                .account(fee.recipient)
                .map_err(WorldError::Economy)?;
            if recipient.location != Some(crate::economy::StockLocation(observation.from.0))
                || self
                    .economy()
                    .catalogue
                    .validate_transfer(fee.payer_resource, fee.amount)
                    .is_err()
                || definition.precision > 3
                || (definition.precision < 3
                    && fee.amount.scaled() % 10_i64.pow(u32::from(3 - definition.precision)) != 0)
            {
                return Err(WorldError::InvalidRoute);
            }
        }
        if self
            .movement
            .routes
            .get(&observation.route_id)
            .is_some_and(|old| old.observed_at > observation.observed_at)
        {
            return Err(WorldError::InvalidRoute);
        }
        // Conservatively pause active journeys when route evidence declares a
        // gap. A later refresh cannot retroactively credit ticks during which
        // the route was blocked, expired, unknown, or changed underneath them.
        let previous = self.movement.routes.get(&observation.route_id).cloned();
        let gap = observation.status != RouteAvailability::Open
            || previous.as_ref().is_some_and(|old| {
                self.tick > old.expires_at
                    || old.status != RouteAvailability::Open
                    || old.from != observation.from
                    || old.to != observation.to
                    || old.path != observation.path
            });
        if gap {
            let active_id = self
                .movement
                .active_journeys
                .iter()
                .filter_map(|(actor, journey_id)| {
                    self.movement
                        .journeys
                        .get(journey_id)
                        .is_some_and(|journey| journey.route_id == observation.route_id)
                        .then_some((*actor, *journey_id))
                })
                .collect::<Vec<_>>();
            for (_, journey_id) in active_id {
                let journey = self
                    .movement
                    .journeys
                    .get_mut(&journey_id)
                    .ok_or(WorldError::InvalidMovement)?;
                if journey.status == JourneyStatus::InTransit {
                    journey.status = JourneyStatus::Paused;
                    journey.last_progress_at = self.tick;
                    journey.eta = self
                        .tick
                        .checked_add(journey.remaining)
                        .ok_or(WorldError::Overflow)?;
                }
            }
        }
        self.movement
            .route_inputs
            .insert(observation.input_id.clone(), observation.clone());
        self.movement.input_order.push(observation.input_id.clone());
        self.movement
            .routes
            .insert(observation.route_id.clone(), observation);
        Ok(true)
    }

    pub fn apply_relocation(
        &mut self,
        observation: RelocationObservation,
    ) -> Result<bool, WorldError> {
        if let Some(old) = self.movement.relocations.get(&observation.input_id) {
            return if old.input == observation {
                Ok(false)
            } else {
                Err(WorldError::ConflictingInput)
            };
        }
        self.transaction(|candidate| candidate.apply_relocation_inner(observation))
    }

    fn apply_relocation_inner(
        &mut self,
        observation: RelocationObservation,
    ) -> Result<bool, WorldError> {
        if observation.input_id.trim().is_empty()
            || observation.source.trim().is_empty()
            || observation.proof.trim().is_empty()
            || observation.observed_at != self.tick
            || !self.people().contains_key(&observation.subject)
            || !matches!(
                observation.position,
                CurrentPosition::KnownAt(_) | CurrentPosition::Unknown
            )
        {
            return Err(WorldError::InvalidRelocation);
        }
        if let Some(journey_id) = self.movement.active_journeys.remove(&observation.subject) {
            let journey = self
                .movement
                .journeys
                .get_mut(&journey_id)
                .ok_or(WorldError::InvalidMovement)?;
            journey.status = JourneyStatus::Interrupted;
            journey.interruption_input = Some(observation.input_id.clone());
            self.movement
                .positions
                .insert(observation.subject, CurrentPosition::Unknown);
            self.movement.position_history.push(PositionEvent {
                actor: observation.subject,
                at: self.tick,
                position: CurrentPosition::Unknown,
                cause: PositionEventKind::JourneyInterrupted {
                    input_id: observation.input_id.clone(),
                },
            });
            self.settle_journey_cargo(journey_id, CargoStatus::Stranded)?;
        }
        self.movement.native_requests.remove(&observation.subject);
        self.movement
            .positions
            .insert(observation.subject, observation.position);
        self.movement.position_history.push(PositionEvent {
            actor: observation.subject,
            at: self.tick,
            position: observation.position,
            cause: PositionEventKind::Relocation {
                input_id: observation.input_id.clone(),
            },
        });
        self.interrupt_services_after_relocation(observation.subject)?;
        self.movement
            .relocation_order
            .push(observation.input_id.clone());
        self.movement.relocations.insert(
            observation.input_id.clone(),
            RelocationRecord { input: observation },
        );
        Ok(true)
    }

    /// Start a logical trip using an explicitly observed route and the actor's
    /// default wallet at the known origin. Native travel remains pending until
    /// the host records a matching relocation observation.
    pub fn start_travel(
        &mut self,
        actor: PersonId,
        route_id: &str,
    ) -> Result<TravelOutcome, WorldError> {
        self.transaction(|candidate| candidate.start_travel_inner(actor, route_id, None))
    }

    /// Start travel with a specific actor-owned wallet at the current origin.
    /// The default entry point deterministically selects an owned account at
    /// that same location when a person has more than one wallet.
    pub fn start_travel_at(
        &mut self,
        actor: PersonId,
        route_id: &str,
        account: AccountId,
    ) -> Result<TravelOutcome, WorldError> {
        self.transaction(|candidate| candidate.start_travel_inner(actor, route_id, Some(account)))
    }

    pub(super) fn start_travel_inner(
        &mut self,
        actor: PersonId,
        route_id: &str,
        selected_account: Option<AccountId>,
    ) -> Result<TravelOutcome, WorldError> {
        let person = self
            .people()
            .get(&actor)
            .ok_or(WorldError::MissingPerson(actor))?;
        if person.life != LifeState::Alive
            || matches!(person.legal_status, LegalStatus::Detained { .. })
            || person.activity.is_some()
            || person.suspended_activity.is_some()
            || self.pending.contains_key(&actor)
            || self.movement.active_journeys.contains_key(&actor)
            || self.movement.native_requests.contains_key(&actor)
            || self.is_operating(actor)
            || self.is_claimed_service_staff(actor)
            // The bound do not leave.
            || self.bound_employer(actor).is_some()
            // Nor does a hostage.
            || self.hostage_of(actor).is_some()
        {
            return Err(WorldError::Busy);
        }
        let CurrentPosition::KnownAt(origin) = self.movement.position(actor) else {
            return Err(WorldError::InvalidMovement);
        };
        let route = self
            .movement
            .routes
            .get(route_id)
            .cloned()
            .ok_or(WorldError::InvalidRoute)?;
        if route.from != origin
            || route.status != RouteAvailability::Open
            || self.tick > route.expires_at
        {
            return Err(WorldError::InvalidRoute);
        }
        if self.movement.authority(actor) == MovementAuthority::NativeObserved {
            self.movement
                .native_requests
                .insert(actor, route.route_id.clone());
            return Ok(TravelOutcome::PendingNativeConfirmation {
                route_id: route.route_id,
            });
        }
        let account = match selected_account {
            Some(account) => account,
            None => self
                .economy()
                .accounts
                .values()
                .find(|account| {
                    account.owner == AccountOwner::Person(actor)
                        && account.location == Some(crate::economy::StockLocation(origin.0))
                })
                .map(|account| account.id)
                .ok_or(WorldError::InvalidMovement)?,
        };
        let economic = self
            .economy()
            .account(account)
            .map_err(WorldError::Economy)?;
        if economic.owner != AccountOwner::Person(actor)
            || economic.location != Some(crate::economy::StockLocation(origin.0))
        {
            return Err(WorldError::InvalidMovement);
        }
        let eta = self
            .tick
            .checked_add(route.duration)
            .ok_or(WorldError::Overflow)?;
        let journey_id = self.movement.next_journey;
        let next_journey = journey_id.checked_add(1).ok_or(WorldError::Overflow)?;
        let transaction_id = self.next_transaction;
        self.next_transaction = transaction_id.checked_add(1).ok_or(WorldError::Overflow)?;
        let first_ledger = self.economy().ledger.len();
        for cost in &route.costs {
            self.economy
                .consume(account, cost.resource, cost.amount, self.tick)
                .map_err(WorldError::Economy)?;
        }
        for fee in &route.fees {
            self.economy
                .transfer(
                    account,
                    fee.recipient,
                    fee.payer_resource,
                    fee.amount,
                    self.tick,
                )
                .map_err(WorldError::Economy)?;
        }
        let ledger_ids = self.economy().ledger[first_ledger..]
            .iter()
            .map(|entry| entry.id)
            .collect();
        self.movement.receipts.push(TravelReceipt {
            transaction_id,
            journey_id,
            actor,
            account,
            route_id: route.route_id.clone(),
            route_input_id: route.input_id.clone(),
            path: route.path.clone(),
            from: route.from,
            to: route.to,
            duration: route.duration,
            costs: route.costs.clone(),
            fees: route.fees.clone(),
            started_at: self.tick,
            eta,
            ledger_ids,
        });
        self.movement.journeys.insert(
            journey_id,
            TravelJourney {
                id: journey_id,
                actor,
                route_id: route.route_id.clone(),
                route_input_id: route.input_id,
                path: route.path,
                from: route.from,
                to: route.to,
                started_at: self.tick,
                eta,
                duration: route.duration,
                remaining: route.duration,
                last_progress_at: self.tick,
                receipt_transaction_id: transaction_id,
                status: JourneyStatus::InTransit,
                interruption_input: None,
            },
        );
        self.movement.next_journey = next_journey;
        self.movement.active_journeys.insert(actor, journey_id);
        self.movement
            .positions
            .insert(actor, CurrentPosition::InTransit { journey_id });
        self.movement.position_history.push(PositionEvent {
            actor,
            at: self.tick,
            position: CurrentPosition::InTransit { journey_id },
            cause: PositionEventKind::JourneyStarted { journey_id },
        });
        Ok(TravelOutcome::Started { journey_id, eta })
    }

    pub fn progress_travel(&mut self, actor: PersonId) -> Result<TravelOutcome, WorldError> {
        self.transaction(|candidate| candidate.progress_travel_inner(actor))
    }

    fn progress_travel_inner(&mut self, actor: PersonId) -> Result<TravelOutcome, WorldError> {
        let journey_id = *self
            .movement
            .active_journeys
            .get(&actor)
            .ok_or(WorldError::MissingJourney)?;
        let journey = self
            .movement
            .journeys
            .get(&journey_id)
            .cloned()
            .ok_or(WorldError::InvalidMovement)?;
        let route = self.movement.routes.get(&journey.route_id);
        let route_usable = route.is_some_and(|current| {
            current.status == RouteAvailability::Open
                && self.tick <= current.expires_at
                && current.from == journey.from
                && current.to == journey.to
                && current.path == journey.path
        });
        if !route_usable {
            let eta = self
                .tick
                .checked_add(journey.remaining)
                .ok_or(WorldError::Overflow)?;
            let updated = self.movement.journeys.get_mut(&journey_id).unwrap();
            updated.status = JourneyStatus::Paused;
            updated.last_progress_at = self.tick;
            updated.eta = eta;
            return Ok(TravelOutcome::Paused {
                journey_id,
                remaining: journey.remaining,
                eta,
            });
        }
        if journey.status == JourneyStatus::Paused {
            let eta = self
                .tick
                .checked_add(journey.remaining)
                .ok_or(WorldError::Overflow)?;
            let updated = self.movement.journeys.get_mut(&journey_id).unwrap();
            updated.status = JourneyStatus::InTransit;
            updated.last_progress_at = self.tick;
            updated.eta = eta;
            return Ok(TravelOutcome::Resumed {
                journey_id,
                remaining: journey.remaining,
                eta,
            });
        }
        let elapsed = self
            .tick
            .get()
            .checked_sub(journey.last_progress_at.get())
            .ok_or(WorldError::RetrogradeTick)?;
        if elapsed == 0 {
            return Err(WorldError::Busy);
        }
        let travelled = elapsed.min(journey.remaining);
        let remaining = journey.remaining - travelled;
        let updated_eta = self
            .tick
            .checked_add(remaining)
            .ok_or(WorldError::Overflow)?;
        let updated = self.movement.journeys.get_mut(&journey_id).unwrap();
        updated.remaining = remaining;
        updated.last_progress_at = self.tick;
        updated.eta = updated_eta;
        if remaining > 0 {
            return Ok(TravelOutcome::InTransit {
                journey_id,
                remaining,
                eta: updated_eta,
            });
        }
        updated.status = JourneyStatus::Arrived;
        self.movement.active_journeys.remove(&actor);
        self.movement
            .positions
            .insert(actor, CurrentPosition::KnownAt(journey.to));
        self.movement.position_history.push(PositionEvent {
            actor,
            at: self.tick,
            position: CurrentPosition::KnownAt(journey.to),
            cause: PositionEventKind::JourneyArrived { journey_id },
        });
        self.settle_journey_cargo(journey_id, CargoStatus::Credited)?;
        Ok(TravelOutcome::Arrived {
            journey_id,
            at: self.tick,
            location: journey.to,
        })
    }

    pub(super) fn interrupt_travel_after_status(
        &mut self,
        actor: PersonId,
        input_id: &str,
    ) -> Result<(), WorldError> {
        if let Some(journey_id) = self.movement.active_journeys.remove(&actor) {
            let journey = self
                .movement
                .journeys
                .get_mut(&journey_id)
                .ok_or(WorldError::InvalidMovement)?;
            journey.status = JourneyStatus::Interrupted;
            journey.interruption_input = Some(input_id.to_owned());
            self.movement
                .positions
                .insert(actor, CurrentPosition::Unknown);
            self.movement.position_history.push(PositionEvent {
                actor,
                at: self.tick,
                position: CurrentPosition::Unknown,
                cause: PositionEventKind::JourneyInterrupted {
                    input_id: input_id.to_owned(),
                },
            });
            self.settle_journey_cargo(journey_id, CargoStatus::Inaccessible)?;
        }
        self.movement.native_requests.remove(&actor);
        Ok(())
    }

    pub(super) fn validate_movement(&self) -> Result<(), WorldError> {
        if self.movement.next_journey == 0
            || self.movement.input_order.len() != self.movement.route_inputs.len()
            || self.movement.relocation_order.len() != self.movement.relocations.len()
        {
            return Err(WorldError::InvalidMovement);
        }
        for (id, position) in &self.movement.positions {
            if !self.people().contains_key(id) {
                return Err(WorldError::MissingPerson(*id));
            }
            if let CurrentPosition::InTransit { journey_id } = position
                && self.movement.active_journeys.get(id) != Some(journey_id)
            {
                return Err(WorldError::InvalidMovement);
            }
        }
        let mut latest_positions = BTreeMap::<PersonId, CurrentPosition>::new();
        let mut journey_start_events = BTreeMap::<u64, usize>::new();
        let mut journey_arrival_events = BTreeMap::<u64, usize>::new();
        let mut journey_interruption_events = BTreeMap::<u64, usize>::new();
        let mut prior_position_tick = Tick::ZERO;
        for event in &self.movement.position_history {
            if !self.people().contains_key(&event.actor)
                || event.at > self.tick
                || event.at < prior_position_tick
            {
                return Err(WorldError::InvalidMovement);
            }
            match &event.cause {
                PositionEventKind::Relocation { input_id } => {
                    if !self
                        .movement
                        .relocations
                        .get(input_id)
                        .is_some_and(|record| {
                            record.input.subject == event.actor
                                && record.input.observed_at == event.at
                                && record.input.position == event.position
                        })
                    {
                        return Err(WorldError::InvalidMovement);
                    }
                }
                PositionEventKind::JourneyStarted { journey_id } => {
                    if !matches!(event.position, CurrentPosition::InTransit { journey_id: id } if id == *journey_id)
                        || !self
                            .movement
                            .journeys
                            .get(journey_id)
                            .is_some_and(|journey| {
                                journey.actor == event.actor && journey.started_at == event.at
                            })
                    {
                        return Err(WorldError::InvalidMovement);
                    }
                    *journey_start_events.entry(*journey_id).or_default() += 1;
                }
                PositionEventKind::JourneyArrived { journey_id } => {
                    if !matches!(event.position, CurrentPosition::KnownAt(location)
                    if self.movement.journeys.get(journey_id).is_some_and(|journey| {
                        journey.actor == event.actor
                            && journey.to == location
                            && journey.eta == event.at
                    })) {
                        return Err(WorldError::InvalidMovement);
                    }
                    *journey_arrival_events.entry(*journey_id).or_default() += 1;
                }
                PositionEventKind::JourneyInterrupted { input_id } => {
                    let relocation = self.movement.relocations.get(input_id);
                    let status = self.status_observation(input_id);
                    if event.position != CurrentPosition::Unknown
                        || !self.movement.journeys.values().any(|journey| {
                            journey.actor == event.actor
                                && journey.interruption_input.as_deref() == Some(input_id)
                        })
                        || !(status.is_some_and(|observation| {
                            observation.subject == event.actor
                                && observation.observed_at == event.at
                                && matches!(
                                    observation.change,
                                    super::LifeChange::Dead | super::LifeChange::Detained
                                )
                        }) || relocation.is_some_and(|record| {
                            record.input.subject == event.actor
                                && record.input.observed_at == event.at
                        }))
                    {
                        return Err(WorldError::InvalidMovement);
                    }
                    let journey_id = self
                        .movement
                        .journeys
                        .values()
                        .find(|journey| {
                            journey.actor == event.actor
                                && journey.interruption_input.as_deref() == Some(input_id)
                        })
                        .map(|journey| journey.id)
                        .ok_or(WorldError::InvalidMovement)?;
                    *journey_interruption_events.entry(journey_id).or_default() += 1;
                }
            }
            latest_positions.insert(event.actor, event.position);
            prior_position_tick = event.at;
        }
        if latest_positions != self.movement.positions {
            return Err(WorldError::InvalidMovement);
        }
        for (id, journey) in &self.movement.journeys {
            let arrivals = journey_arrival_events.get(id).copied().unwrap_or(0);
            let interruptions = journey_interruption_events.get(id).copied().unwrap_or(0);
            if journey_start_events.get(id).copied() != Some(1)
                || (journey.status == JourneyStatus::Arrived) != (arrivals == 1)
                || (journey.status == JourneyStatus::Interrupted
                    && journey
                        .interruption_input
                        .as_ref()
                        .is_some_and(|input| self.movement.relocations.contains_key(input))
                    && interruptions != 1)
                || (journey.status == JourneyStatus::Interrupted
                    && journey
                        .interruption_input
                        .as_ref()
                        .is_some_and(|input| self.status_observation(input).is_some())
                    && interruptions != 1)
                || (journey.status != JourneyStatus::Interrupted && interruptions != 0)
            {
                return Err(WorldError::InvalidMovement);
            }
        }
        let mut route_ids = BTreeSet::new();
        let mut latest_by_id = BTreeMap::<&str, &RouteObservation>::new();
        let mut previous_route_tick = Tick::ZERO;
        for input_id in &self.movement.input_order {
            let route = self
                .movement
                .route_inputs
                .get(input_id)
                .ok_or(WorldError::InvalidRoute)?;
            if !route_ids.insert(input_id)
                || route.input_id != *input_id
                || route.schema_version != 1
                || route.input_id.trim().is_empty()
                || route.route_id.trim().is_empty()
                || route.source.trim().is_empty()
                || route.proof.trim().is_empty()
                || route.observed_at > self.tick
                || route.observed_at < previous_route_tick
                || route.expires_at < route.observed_at
                || route.from == route.to
                || route.path.first() != Some(&route.from)
                || route.path.last() != Some(&route.to)
                || route.path.len() < 2
                || route.path.iter().copied().collect::<BTreeSet<_>>().len() != route.path.len()
                || route.duration == 0
                || route.costs.iter().any(|cost| cost.amount <= Quantity::ZERO)
                || route.costs.iter().any(|cost| {
                    self.economy()
                        .catalogue
                        .get(cost.resource)
                        .is_none_or(|definition| {
                            definition.precision > 3
                                || (definition.precision < 3
                                    && cost.amount.scaled()
                                        % 10_i64.pow(u32::from(3 - definition.precision))
                                        != 0)
                        })
                })
                || route.fees.iter().any(|fee| {
                    fee.amount <= Quantity::ZERO
                        || self
                            .economy()
                            .catalogue
                            .validate_transfer(fee.payer_resource, fee.amount)
                            .is_err()
                        || self
                            .economy()
                            .account(fee.recipient)
                            .map_or(true, |account| {
                                account.location
                                    != Some(crate::economy::StockLocation(route.from.0))
                            })
                })
            {
                return Err(WorldError::InvalidRoute);
            }
            if latest_by_id
                .get(route.route_id.as_str())
                .is_some_and(|prior| prior.observed_at > route.observed_at)
            {
                return Err(WorldError::InvalidRoute);
            }
            latest_by_id.insert(route.route_id.as_str(), route);
            previous_route_tick = route.observed_at;
        }
        for (id, route) in &self.movement.routes {
            if id != &route.route_id || !self.movement.route_inputs.contains_key(&route.input_id) {
                return Err(WorldError::InvalidRoute);
            }
        }
        if self.movement.routes.len() != latest_by_id.len()
            || latest_by_id
                .iter()
                .any(|(id, route)| self.movement.routes.get(*id) != Some(*route))
        {
            return Err(WorldError::InvalidRoute);
        }
        let mut seen_relocations = BTreeSet::new();
        let mut previous_relocation_tick = Tick::ZERO;
        for input_id in &self.movement.relocation_order {
            let record = self
                .movement
                .relocations
                .get(input_id)
                .ok_or(WorldError::InvalidRelocation)?;
            if input_id != &record.input.input_id
                || record.input.observed_at > self.tick
                || record.input.observed_at < previous_relocation_tick
                || record.input.input_id.trim().is_empty()
                || record.input.source.trim().is_empty()
                || record.input.proof.trim().is_empty()
                || !seen_relocations.insert(input_id)
                || !self.people().contains_key(&record.input.subject)
                || matches!(record.input.position, CurrentPosition::InTransit { .. })
            {
                return Err(WorldError::InvalidRelocation);
            }
            previous_relocation_tick = record.input.observed_at;
        }
        if seen_relocations.len() != self.movement.relocations.len()
            || self
                .movement
                .authorities
                .keys()
                .any(|actor| !self.people().contains_key(actor))
        {
            return Err(WorldError::InvalidRelocation);
        }
        let mut receipt_by_journey = BTreeMap::new();
        let mut used_ledgers = BTreeSet::new();
        let mut prior_transaction = 0;
        for receipt in &self.movement.receipts {
            let journey = self
                .movement
                .journeys
                .get(&receipt.journey_id)
                .ok_or(WorldError::InvalidMovement)?;
            if receipt.transaction_id <= prior_transaction
                || receipt.transaction_id >= self.next_transaction
                || receipt.account == AccountId(0)
                || receipt.duration == 0
                || receipt.started_at.checked_add(receipt.duration) != Some(receipt.eta)
                || receipt.started_at > self.tick
                || receipt.actor != journey.actor
                || receipt.route_id != journey.route_id
                || receipt.route_input_id != journey.route_input_id
                || receipt.path != journey.path
                || receipt.from != journey.from
                || receipt.to != journey.to
                || receipt.duration != journey.duration
                || receipt.eta
                    != journey
                        .started_at
                        .checked_add(journey.duration)
                        .ok_or(WorldError::InvalidMovement)?
                || receipt.transaction_id != journey.receipt_transaction_id
                || receipt.ledger_ids.len() != receipt.costs.len() + receipt.fees.len()
                || receipt_by_journey
                    .insert(receipt.journey_id, receipt)
                    .is_some()
            {
                return Err(WorldError::InvalidMovement);
            }
            let route = self
                .movement
                .route_inputs
                .get(&receipt.route_input_id)
                .ok_or(WorldError::InvalidMovement)?;
            if route.input_id != receipt.route_input_id
                || route.route_id != receipt.route_id
                || route.status != RouteAvailability::Open
                || route.observed_at > receipt.started_at
                || route.expires_at < receipt.started_at
                || route.from != receipt.from
                || route.to != receipt.to
                || route.path != receipt.path
                || route.duration != receipt.duration
                || route.costs != receipt.costs
                || route.fees != receipt.fees
            {
                return Err(WorldError::InvalidMovement);
            }
            let account = self
                .economy()
                .account(receipt.account)
                .map_err(WorldError::Economy)?;
            if account.owner != AccountOwner::Person(receipt.actor)
                || account.location != Some(crate::economy::StockLocation(receipt.from.0))
            {
                return Err(WorldError::InvalidMovement);
            }
            let mut expected = Vec::new();
            for cost in &receipt.costs {
                expected.push((
                    Some(receipt.account),
                    None,
                    cost.resource,
                    cost.amount,
                    LedgerMovement::Sink,
                    "consume",
                ));
            }
            for fee in &receipt.fees {
                expected.push((
                    Some(receipt.account),
                    Some(fee.recipient),
                    fee.payer_resource,
                    fee.amount,
                    LedgerMovement::Transfer,
                    "transfer",
                ));
            }
            for (ledger_id, (from, to, resource, amount, movement, operation)) in
                receipt.ledger_ids.iter().zip(expected)
            {
                let entry = self
                    .economy()
                    .ledger
                    .iter()
                    .find(|entry| entry.id == *ledger_id)
                    .ok_or(WorldError::InvalidMovement)?;
                let recipient_location_valid = to.is_none_or(|target| {
                    self.economy().account(target).is_ok_and(|account| {
                        account.location == Some(crate::economy::StockLocation(receipt.from.0))
                    })
                });
                if !used_ledgers.insert(*ledger_id)
                    || entry.tick != receipt.started_at
                    || entry.from != from
                    || entry.to != to
                    || entry.resource != resource
                    || entry.quantity != amount
                    || entry.movement != movement
                    || entry.operation != operation
                    || !recipient_location_valid
                {
                    return Err(WorldError::InvalidMovement);
                }
            }
            prior_transaction = receipt.transaction_id;
        }
        let max_journey = self
            .movement
            .journeys
            .keys()
            .next_back()
            .copied()
            .unwrap_or(0);
        if self.movement.next_journey <= max_journey
            || self.movement.receipts.len() != receipt_by_journey.len()
        {
            return Err(WorldError::InvalidMovement);
        }
        for (id, journey) in &self.movement.journeys {
            let receipt = receipt_by_journey
                .get(id)
                .ok_or(WorldError::InvalidMovement)?;
            let interruptions = journey_interruption_events.get(id).copied().unwrap_or(0);
            if *id != journey.id
                || journey.actor != receipt.actor
                || journey.started_at != receipt.started_at
                || journey.path != receipt.path
                || journey.remaining > journey.duration
                || journey.started_at > self.tick
                || journey.eta < journey.started_at
                || journey.last_progress_at > self.tick
                || journey.last_progress_at.checked_add(journey.remaining) != Some(journey.eta)
            {
                return Err(WorldError::InvalidMovement);
            }
            match journey.status {
                JourneyStatus::InTransit | JourneyStatus::Paused => {
                    if self.movement.active_journeys.get(&journey.actor) != Some(id)
                        || self.movement.position(journey.actor)
                            != (CurrentPosition::InTransit { journey_id: *id })
                        || journey.remaining == 0
                        || journey_arrival_events.contains_key(id)
                        || journey_interruption_events.contains_key(id)
                    {
                        return Err(WorldError::InvalidMovement);
                    }
                }
                JourneyStatus::Arrived => {
                    if self.movement.active_journeys.get(&journey.actor) == Some(id)
                        || journey.remaining != 0
                    {
                        return Err(WorldError::InvalidMovement);
                    }
                }
                JourneyStatus::Interrupted => {
                    let interruption_is_recorded =
                        journey.interruption_input.as_ref().is_some_and(|input| {
                            self.movement.relocations.contains_key(input)
                                || self.status_observation(input).is_some_and(|observation| {
                                    observation.subject == journey.actor
                                        && matches!(
                                            observation.change,
                                            super::LifeChange::Dead | super::LifeChange::Detained
                                        )
                                })
                        });
                    if self.movement.active_journeys.get(&journey.actor) == Some(id)
                        || !interruption_is_recorded
                        || interruptions != 1
                    {
                        return Err(WorldError::InvalidMovement);
                    }
                }
            }
        }
        for (actor, id) in &self.movement.active_journeys {
            if !self.people().contains_key(actor)
                || self
                    .movement
                    .journeys
                    .get(id)
                    .is_none_or(|journey| journey.actor != *actor)
            {
                return Err(WorldError::InvalidMovement);
            }
        }
        for (actor, route_id) in &self.movement.native_requests {
            if self.movement.authority(*actor) != MovementAuthority::NativeObserved
                || !self.people().contains_key(actor)
                || !self.movement.routes.contains_key(route_id)
                || self.movement.active_journeys.contains_key(actor)
            {
                return Err(WorldError::InvalidMovement);
            }
        }
        Ok(())
    }
}
