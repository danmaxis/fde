//! Contract effects in the same ordered replay that validates ordinary cargo.

use super::*;
use crate::economy::{
    ContractEvent, ContractEventKind, ContractId, Reservation, ReservationId, SupplyContract,
};
use crate::world::contracts::{ContractCommand, contract_input_shape_ok, contract_phase_marker};

pub(super) struct ContractReplayState {
    contracts: BTreeMap<ContractId, SupplyContract>,
    reservations: BTreeMap<ReservationId, Reservation>,
    consumed: BTreeSet<ReservationId>,
    high: u64,
    cursor: usize,
}

impl ContractReplayState {
    pub(super) fn new(world: &World) -> Self {
        let boot = &world.contract_journal.bootstrap;
        let mut consumed = BTreeSet::new();
        let mut high = boot.reservations.keys().map(|id| id.0).max().unwrap_or(0);
        for ship in world.logistics.bootstrap.shipments.values() {
            if let Some(id) = ship.escrow_reservation {
                high = high.max(id.0);
                if !is_active(ship.status) {
                    consumed.insert(id);
                }
            }
        }
        Self {
            contracts: boot.contracts.clone(),
            reservations: boot.reservations.clone(),
            consumed,
            high,
            cursor: boot.contract_event_boundary,
        }
    }

    fn insert(&mut self, hold: Reservation) -> Result<(), WorldError> {
        require(hold.id.0 > self.high)?;
        self.high = hold.id.0;
        require(self.reservations.insert(hold.id, hold).is_none())
    }

    fn remove(&mut self, id: ReservationId) -> Result<Reservation, WorldError> {
        let hold = self
            .reservations
            .remove(&id)
            .ok_or(WorldError::InvalidReceipt)?;
        require(self.consumed.insert(id))?;
        Ok(hold)
    }
}

struct ContractOutcome {
    accounts: Vec<AccountId>,
    ledger: Vec<Spec>,
    event: Option<(ShipmentId, ShipmentEventKind, String)>,
    events: Vec<ContractEvent>,
}

fn times(quantity: Quantity, count: u64) -> Result<Quantity, WorldError> {
    i128::from(quantity.scaled())
        .checked_mul(i128::from(count))
        .and_then(|value| i64::try_from(value).ok())
        .and_then(Quantity::from_scaled)
        .ok_or(WorldError::Overflow)
}

fn hold_spec(hold: &Reservation, operation: &'static str) -> Spec {
    Spec {
        resource: hold.resource,
        quantity: hold.quantity,
        from: hold.account,
        to: Some(hold.account),
        cause: hold.purpose.clone(),
        operation,
        movement: LedgerMovement::BucketMovement,
    }
}

impl<'a> Replay<'a> {
    pub(super) fn contract_receipt(
        &mut self,
        index: usize,
        r: &'a ContractReceipt,
    ) -> Result<(), WorldError> {
        let world = self.world;
        let boot = &world.contract_journal.bootstrap;
        let floor = self.floor;
        let snapshot = world
            .rule_snapshot(r.rules_revision)
            .map_err(|_| WorldError::InvalidReceipt)?;
        let next_capture = r
            .rules_revision
            .checked_add(1)
            .and_then(|next| world.rule_snapshot(next).ok())
            .map(|next| next.captured_at);
        let sequence = u64::try_from(index).ok().and_then(|n| n.checked_add(1));
        require(
            sequence == Some(r.sequence)
                && contract_input_shape_ok(&r.input)
                && self.input_ids.insert((true, r.input.input_id.as_str()))
                && r.input.observed_at == r.tick
                && (floor.tick.max(boot.tick)..=world.tick).contains(&r.tick)
                && (floor.revision.max(boot.rules_revision)..=world.rules_revision)
                    .contains(&r.rules_revision)
                && snapshot.captured_at <= r.tick
                && next_capture.is_none_or(|at| r.tick <= at)
                && (floor.ownership.max(boot.ownership_sequence)
                    ..=max_ownership_sequence(&world.economy))
                    .contains(&r.ownership_sequence)
                && (floor.ledger.max(boot.ledger_boundary)..=self.ledger_tail)
                    .contains(&r.ledger_before)
                && self.phase_last.is_none_or(|at| r.phase_history_index > at)
                && world.institutions.history.get(r.phase_history_index)
                    == Some(&contract_phase_marker(r)?),
        )?;
        let out = self.contract_command(r)?;
        let ids: Vec<_> = r.ledger_ids.iter().map(|id| id.0).collect();
        let after = ids.last().copied().unwrap_or(r.ledger_before);
        require(
            ids.len() == out.ledger.len()
                && ids.first().is_none_or(|id| *id > r.ledger_before)
                && ids.windows(2).all(|p| p[0] < p[1])
                && ids.iter().zip(&out.ledger).all(|(id, spec)| {
                    self.ledger
                        .get(id)
                        .is_some_and(|entry| spec.matches(entry, r.tick))
                })
                && (ids.is_empty()
                    || self
                        .ledger
                        .range((Bound::Excluded(r.ledger_before), Bound::Included(after)))
                        .map(|(id, _)| *id)
                        .eq(ids.iter().copied()))
                && ids.iter().all(|id| !self.claimed_ledger.contains(id)),
        )?;
        let event_id = match (out.event, r.shipment_events.as_slice()) {
            (None, []) => None,
            (Some((shipment, kind, cause)), [id]) if id.0 > floor.event => {
                require(self.events.get(&id.0).is_some_and(|event| {
                    event.shipment == shipment
                        && event.tick == r.tick
                        && event.kind == kind
                        && event.cause == cause
                }))?;
                Some(id.0)
            }
            _ => return Err(WorldError::InvalidReceipt),
        };
        let parties = out
            .accounts
            .into_iter()
            .map(|account| Ok((account, self.owner(account, r.ownership_sequence)?)))
            .collect::<Result<BTreeMap<_, _>, WorldError>>()?;
        let end = self
            .contract_state
            .cursor
            .checked_add(out.events.len())
            .ok_or(WorldError::Overflow)?;
        require(
            parties.into_iter().collect::<Vec<_>>() == r.parties
                && r.contract_event_start == self.contract_state.cursor
                && r.contract_event_count == out.events.len()
                && world
                    .economy
                    .contract_events
                    .get(self.contract_state.cursor..end)
                    == Some(out.events.as_slice())
                && self.ownership_fits(r.ownership_sequence, r.tick, r.ledger_before, after),
        )?;
        self.contract_state.cursor = end;
        self.claimed_ledger.extend(ids);
        if let Some(id) = event_id {
            self.claimed_events.insert(id);
        }
        self.floor = Floor {
            tick: r.tick,
            ownership: r.ownership_sequence,
            ledger: after,
            event: event_id.unwrap_or(floor.event),
            revision: r.rules_revision,
        };
        self.phase_last = Some(r.phase_history_index);
        self.phases.insert(r.phase_history_index);
        Ok(())
    }

    fn contract_command(&mut self, r: &ContractReceipt) -> Result<ContractOutcome, WorldError> {
        let world = self.world;
        let (tick, seq) = (r.tick, r.ownership_sequence);
        match &r.input.command {
            ContractCommand::CreateRemote {
                customer_by,
                provider_by,
                customer,
                provider,
                escrow,
                resource,
                payment_resource,
                quantity_per_period,
                wage_per_period,
                period_ticks,
                evidence,
            } => {
                let route = &evidence.route;
                let id = r.contract.ok_or(WorldError::InvalidReceipt)?;
                let located = |account: &AccountId, at: Option<&crate::economy::StockLocation>| {
                    world
                        .economy
                        .accounts
                        .get(account)
                        .is_some_and(|a| a.location == at.copied())
                };
                require(
                    r.shipment.is_none()
                        && evidence_usable(evidence, tick)
                        && customer != provider
                        && *period_ticks > 0
                        && *quantity_per_period > Quantity::ZERO
                        && *wage_per_period > Quantity::ZERO
                        && route.locations.len() >= 2
                        && route.duration > 0
                        && route.capacity >= *quantity_per_period
                        && route.risk <= route.maximum_accepted_risk
                        && route.maximum_accepted_risk <= 1000
                        && located(provider, route.locations.first())
                        && located(customer, route.locations.last())
                        && located(escrow, route.locations.first())
                        && self.owner(*provider, seq)? == *provider_by
                        && self.owner(*customer, seq)? == *customer_by
                        && self.owner(*escrow, seq)? == *customer_by
                        && id.0
                            > self
                                .contract_state
                                .contracts
                                .keys()
                                .next_back()
                                .map_or(0, |id| id.0)
                        && evidence.claims.iter().all(|claim| {
                            claim.normalized_quantity > Quantity::ZERO
                                && world
                                    .economy
                                    .capacity_pools
                                    .get(&claim.pool)
                                    .is_some_and(|pool| pool.unit_profile == claim.unit_profile)
                        }),
                )?;
                let [goods_id, payment_id] = r.reservation_ids.as_slice() else {
                    return Err(WorldError::InvalidReceipt);
                };
                let goods = Reservation {
                    id: *goods_id,
                    account: *provider,
                    resource: *resource,
                    quantity: *quantity_per_period,
                    purpose: "remote_contract_goods".into(),
                };
                let payment = Reservation {
                    id: *payment_id,
                    account: *escrow,
                    resource: *payment_resource,
                    quantity: *wage_per_period,
                    purpose: "remote_contract_escrow".into(),
                };
                let ledger = vec![hold_spec(&goods, "reserve"), hold_spec(&payment, "reserve")];
                self.contract_state.insert(goods)?;
                self.contract_state.insert(payment)?;
                let next_period = tick
                    .get()
                    .checked_div(*period_ticks)
                    .and_then(|period| period.checked_add(1))
                    .ok_or(WorldError::Overflow)?;
                self.contract_state.contracts.insert(
                    id,
                    SupplyContract {
                        id,
                        customer: *customer,
                        provider: *provider,
                        resource: *resource,
                        payment_resource: *payment_resource,
                        quantity_per_period: *quantity_per_period,
                        wage_per_period: *wage_per_period,
                        period_ticks: *period_ticks,
                        last_paid_period: None,
                        arrears: 0,
                        goods_reservation: Some(*goods_id),
                        payment_reservation: Some(*payment_id),
                        next_period,
                        active: true,
                        suspended: false,
                        failed: false,
                        failure_cause: None,
                        route: Some(route.clone()),
                        payment_account: Some(*escrow),
                        pending_shipment: None,
                        capacity_claims: evidence.claims.clone(),
                    },
                );
                Ok(ContractOutcome {
                    accounts: vec![*customer, *provider, *escrow],
                    ledger,
                    event: None,
                    events: vec![ContractEvent {
                        contract: id,
                        tick,
                        period: next_period,
                        kind: ContractEventKind::Created,
                        cause: "remote_contract_created".into(),
                    }],
                })
            }
            ContractCommand::DispatchPeriod { contract, evidence } => {
                let state = self
                    .contract_state
                    .contracts
                    .get(contract)
                    .cloned()
                    .ok_or(WorldError::InvalidReceipt)?;
                let route = state.route.clone().ok_or(WorldError::InvalidReceipt)?;
                let shipment = r.shipment.ok_or(WorldError::InvalidReceipt)?;
                require(
                    r.contract == Some(*contract)
                        && state.active
                        && !state.suspended
                        && state.pending_shipment.is_none()
                        && evidence_usable(evidence, tick)
                        && route == evidence.route
                        && evidence.claims == state.capacity_claims
                        && shipment.0 > self.shipments.keys().next_back().map_or(0, |id| id.0),
                )?;
                let period = tick
                    .get()
                    .checked_div(state.period_ticks)
                    .ok_or(WorldError::InvalidReceipt)?;
                let count = period
                    .checked_sub(state.next_period)
                    .and_then(|n| n.checked_add(1))
                    .and_then(|n| n.checked_add(state.arrears))
                    .ok_or(WorldError::InvalidReceipt)?;
                let goods = times(state.quantity_per_period, count)?;
                let pay = times(state.wage_per_period, count)?;
                let claims = state
                    .capacity_claims
                    .iter()
                    .map(|claim| {
                        Ok(CapacityClaim {
                            pool: claim.pool,
                            unit_profile: claim.unit_profile.clone(),
                            normalized_quantity: times(claim.normalized_quantity, count)?,
                        })
                    })
                    .collect::<Result<Vec<_>, WorldError>>()?;
                require(
                    route.capacity >= goods
                        && self.route_fits(&route, state.resource, goods, None)
                        && self.claims_fit(&claims, None),
                )?;
                let [escrow_id] = r.reservation_ids.as_slice() else {
                    return Err(WorldError::InvalidReceipt);
                };
                let escrow = state.payment_account.ok_or(WorldError::InvalidReceipt)?;
                let mut ledger = Vec::new();
                for id in [state.goods_reservation, state.payment_reservation]
                    .into_iter()
                    .flatten()
                {
                    let hold = self.contract_state.remove(id)?;
                    ledger.push(hold_spec(&hold, "release"));
                }
                let probe = Reservation {
                    id: ReservationId(0),
                    account: state.provider,
                    resource: state.resource,
                    quantity: goods,
                    purpose: "remote_contract_goods".into(),
                };
                ledger.push(hold_spec(&probe, "reserve"));
                ledger.push(hold_spec(&probe, "release"));
                let hold = Reservation {
                    id: *escrow_id,
                    account: escrow,
                    resource: state.payment_resource,
                    quantity: pay,
                    purpose: "remote_contract_escrow".into(),
                };
                ledger.push(hold_spec(&hold, "reserve"));
                self.contract_state.insert(hold)?;
                ledger.push(Spec {
                    resource: state.resource,
                    quantity: goods,
                    from: state.provider,
                    to: Some(state.provider),
                    cause: "shipment_dispatch".into(),
                    operation: "dispatch",
                    movement: LedgerMovement::BucketMovement,
                });
                self.shipments.insert(
                    shipment,
                    Shipment {
                        id: shipment,
                        from: state.provider,
                        to: state.customer,
                        resource: state.resource,
                        quantity: goods,
                        tariffs: vec![TariffSettlement {
                            payer: escrow,
                            recipient: escrow,
                            resource: state.payment_resource,
                            amount: Quantity::ZERO,
                        }],
                        dispatched_at: tick,
                        arrival_at: tick
                            .checked_add(route.duration)
                            .ok_or(WorldError::Overflow)?,
                        route: route.locations.clone(),
                        route_risk: route.risk,
                        maximum_accepted_risk: route.maximum_accepted_risk,
                        route_capacity: route.capacity,
                        capacity_claims: claims,
                        contract: Some(*contract),
                        contract_period: Some(state.next_period),
                        contract_period_count: Some(count),
                        escrow_reservation: Some(*escrow_id),
                        status: ShipmentStatus::InTransit,
                    },
                );
                self.exposures.push(exposure(world, shipment, &route, seq));
                self.last_event.insert(shipment, tick);
                let pending = self
                    .contract_state
                    .contracts
                    .get_mut(contract)
                    .ok_or(WorldError::InvalidReceipt)?;
                pending.goods_reservation = None;
                pending.payment_reservation = Some(*escrow_id);
                pending.pending_shipment = Some(shipment);
                Ok(ContractOutcome {
                    accounts: vec![state.provider, state.customer, escrow],
                    ledger,
                    event: Some((
                        shipment,
                        ShipmentEventKind::Dispatched,
                        "shipment_dispatched".to_owned(),
                    )),
                    events: vec![],
                })
            }
            ContractCommand::Arrive { shipment } => {
                let ship = self
                    .shipments
                    .get(shipment)
                    .cloned()
                    .ok_or(WorldError::InvalidReceipt)?;
                let id = ship.contract.ok_or(WorldError::InvalidReceipt)?;
                let state = self
                    .contract_state
                    .contracts
                    .get(&id)
                    .cloned()
                    .ok_or(WorldError::InvalidReceipt)?;
                let escrow_id = ship.escrow_reservation.ok_or(WorldError::InvalidReceipt)?;
                let count = ship
                    .contract_period_count
                    .ok_or(WorldError::InvalidReceipt)?;
                require(
                    r.contract == Some(id)
                        && r.shipment == Some(*shipment)
                        && ship.status == ShipmentStatus::InTransit
                        && tick >= ship.arrival_at
                        && state.pending_shipment == Some(*shipment)
                        && state.payment_reservation == Some(escrow_id)
                        && r.reservation_ids == [escrow_id]
                        && ship.from == state.provider
                        && ship.to == state.customer
                        && ship.resource == state.resource
                        && ship.quantity == times(state.quantity_per_period, count)?
                        && self.last_event.get(shipment).is_none_or(|at| tick >= *at),
                )?;
                let hold = self.contract_state.remove(escrow_id)?;
                require(
                    Some(hold.account) == state.payment_account
                        && hold.resource == state.payment_resource
                        && hold.quantity == times(state.wage_per_period, count)?,
                )?;
                self.shipments
                    .get_mut(shipment)
                    .ok_or(WorldError::InvalidReceipt)?
                    .status = ShipmentStatus::Delivered;
                record_delivery(&mut self.trust, ship.from, ship.to, true)
                    .ok_or(WorldError::InvalidReceipt)?;
                self.last_event.insert(*shipment, tick);
                let next = ship
                    .dispatched_at
                    .get()
                    .checked_div(state.period_ticks)
                    .and_then(|period| period.checked_add(1))
                    .ok_or(WorldError::Overflow)?;
                let period = next.checked_sub(1).ok_or(WorldError::Overflow)?;
                let settled = self
                    .contract_state
                    .contracts
                    .get_mut(&id)
                    .ok_or(WorldError::InvalidReceipt)?;
                settled.pending_shipment = None;
                settled.payment_reservation = None;
                settled.next_period = next;
                settled.arrears = 0;
                settled.last_paid_period = Some(period);
                Ok(ContractOutcome {
                    accounts: vec![ship.from, ship.to, hold.account],
                    ledger: vec![
                        Spec {
                            resource: ship.resource,
                            quantity: ship.quantity,
                            from: ship.from,
                            to: Some(ship.to),
                            cause: "shipment_arrival".into(),
                            operation: "arrival",
                            movement: LedgerMovement::Transfer,
                        },
                        Spec {
                            resource: hold.resource,
                            quantity: hold.quantity,
                            from: hold.account,
                            to: Some(ship.from),
                            cause: "remote_contract_payment".into(),
                            operation: "reserved_transfer",
                            movement: LedgerMovement::Transfer,
                        },
                    ],
                    event: Some((
                        *shipment,
                        ShipmentEventKind::Arrived,
                        "shipment_arrived".to_owned(),
                    )),
                    events: vec![ContractEvent {
                        contract: id,
                        tick,
                        period,
                        kind: ContractEventKind::Settled,
                        cause: "remote_delivery_settled".into(),
                    }],
                })
            }
            ContractCommand::Block { shipment, cause } => {
                let t = self.interrupted(r, *shipment, &[ShipmentStatus::InTransit])?;
                self.set_status(t.ship.id, ShipmentStatus::Blocked, tick)?;
                Ok(self.stopped(&t, ShipmentEventKind::Blocked, cause.clone()))
            }
            ContractCommand::Delay {
                shipment,
                new_arrival,
                cause,
            } => {
                let t = self.interrupted(
                    r,
                    *shipment,
                    &[ShipmentStatus::InTransit, ShipmentStatus::Blocked],
                )?;
                require(*new_arrival > t.ship.arrival_at && *new_arrival > tick)?;
                self.shipments
                    .get_mut(shipment)
                    .ok_or(WorldError::InvalidReceipt)?
                    .arrival_at = *new_arrival;
                self.set_status(t.ship.id, ShipmentStatus::InTransit, tick)?;
                Ok(self.stopped(&t, ShipmentEventKind::Delayed, cause.clone()))
            }
            ContractCommand::CancelShipment {
                by,
                shipment,
                cause,
            } => {
                let t = self.interrupted(r, *shipment, &ACTIVE)?;
                require(self.owner(t.ship.from, seq)? == *by)?;
                self.failed(&t, ShipmentStatus::Cancelled, cause.clone(), tick, true)
            }
            ContractCommand::Lose { shipment, cause } => {
                let t = self.interrupted(r, *shipment, &ACTIVE)?;
                self.failed(&t, ShipmentStatus::Lost, cause.clone(), tick, false)
            }
            ContractCommand::Suspend {
                by,
                contract,
                cause,
            } => {
                let state = self
                    .contract_state
                    .contracts
                    .get(contract)
                    .cloned()
                    .ok_or(WorldError::InvalidReceipt)?;
                let escrow = state.payment_account.ok_or(WorldError::InvalidReceipt)?;
                require(
                    r.contract == Some(*contract)
                        && state.route.is_some()
                        && state.active
                        && !state.suspended
                        && self.owner(state.provider, seq)? == *by
                        && r.shipment == state.pending_shipment,
                )?;
                let mut ledger = Vec::new();
                let mut events = Vec::new();
                let mut expected = Vec::new();
                let mut event = None;
                if let Some(shipment) = state.pending_shipment {
                    // Economy's suspension cancels pending cargo exactly like a
                    // cancellation: bucket return, escrow release, arrears event.
                    let t = self.interrupted(r, shipment, &ACTIVE)?;
                    let out =
                        self.failed(&t, ShipmentStatus::Cancelled, cause.clone(), tick, true)?;
                    ledger.extend(out.ledger);
                    events.extend(out.events);
                    expected.push(t.escrow.id);
                    event = out.event;
                }
                // Economy defers every still-uncovered due period before
                // suspending, so the same Arrears row must appear here ahead of
                // the Suspended row, with the cursor moved past the due period.
                let mut cursor = self
                    .contract_state
                    .contracts
                    .get(contract)
                    .cloned()
                    .ok_or(WorldError::InvalidReceipt)?;
                let period = tick
                    .get()
                    .checked_div(cursor.period_ticks)
                    .ok_or(WorldError::Overflow)?;
                if period >= cursor.next_period {
                    let elapsed = period
                        .checked_sub(cursor.next_period)
                        .and_then(|n| n.checked_add(1))
                        .ok_or(WorldError::Overflow)?;
                    for id in [cursor.goods_reservation, cursor.payment_reservation]
                        .into_iter()
                        .flatten()
                    {
                        let hold = self.contract_state.remove(id)?;
                        ledger.push(hold_spec(&hold, "release"));
                        expected.push(id);
                    }
                    let k = self
                        .contract_state
                        .contracts
                        .get_mut(contract)
                        .ok_or(WorldError::InvalidReceipt)?;
                    k.arrears = k.arrears.checked_add(elapsed).ok_or(WorldError::Overflow)?;
                    k.next_period = period.checked_add(1).ok_or(WorldError::Overflow)?;
                    k.goods_reservation = None;
                    k.payment_reservation = None;
                    cursor.arrears = k.arrears;
                    cursor.next_period = k.next_period;
                    events.push(ContractEvent {
                        contract: *contract,
                        tick,
                        period,
                        kind: ContractEventKind::Arrears,
                        cause: cause.clone(),
                    });
                }
                // Suspension releases whatever holds the deferral did not.
                let remaining = self
                    .contract_state
                    .contracts
                    .get(contract)
                    .ok_or(WorldError::InvalidReceipt)?
                    .clone();
                for id in [remaining.goods_reservation, remaining.payment_reservation]
                    .into_iter()
                    .flatten()
                {
                    let hold = self.contract_state.remove(id)?;
                    ledger.push(hold_spec(&hold, "release"));
                    expected.push(id);
                }
                require(r.reservation_ids == expected)?;
                let k = self
                    .contract_state
                    .contracts
                    .get_mut(contract)
                    .ok_or(WorldError::InvalidReceipt)?;
                k.active = false;
                k.suspended = true;
                k.goods_reservation = None;
                k.payment_reservation = None;
                events.push(ContractEvent {
                    contract: *contract,
                    tick,
                    period: cursor.next_period,
                    kind: ContractEventKind::Suspended,
                    cause: cause.clone(),
                });
                Ok(ContractOutcome {
                    accounts: vec![state.provider, state.customer, escrow],
                    ledger,
                    event,
                    events,
                })
            }
            ContractCommand::DeferPeriod {
                by,
                contract,
                cause,
            } => {
                let state = self
                    .contract_state
                    .contracts
                    .get(contract)
                    .cloned()
                    .ok_or(WorldError::InvalidReceipt)?;
                let escrow = state.payment_account.ok_or(WorldError::InvalidReceipt)?;
                let holds: Vec<ReservationId> =
                    [state.goods_reservation, state.payment_reservation]
                        .into_iter()
                        .flatten()
                        .collect();
                require(
                    r.contract == Some(*contract)
                        && r.shipment.is_none()
                        && state.route.is_some()
                        && state.active
                        && !state.suspended
                        && state.pending_shipment.is_none()
                        && self.owner(state.provider, seq)? == *by
                        && r.reservation_ids == holds,
                )?;
                let period = tick
                    .get()
                    .checked_div(state.period_ticks)
                    .ok_or(WorldError::InvalidReceipt)?;
                let elapsed = period
                    .checked_sub(state.next_period)
                    .and_then(|n| n.checked_add(1))
                    .ok_or(WorldError::InvalidReceipt)?;
                let arrears = state
                    .arrears
                    .checked_add(elapsed)
                    .ok_or(WorldError::Overflow)?;
                let next_period = period.checked_add(1).ok_or(WorldError::Overflow)?;
                let mut ledger = Vec::new();
                for id in holds {
                    let hold = self.contract_state.remove(id)?;
                    ledger.push(hold_spec(&hold, "release"));
                }
                let k = self
                    .contract_state
                    .contracts
                    .get_mut(contract)
                    .ok_or(WorldError::InvalidReceipt)?;
                k.arrears = arrears;
                k.next_period = next_period;
                k.goods_reservation = None;
                k.payment_reservation = None;
                Ok(ContractOutcome {
                    accounts: vec![state.provider, state.customer, escrow],
                    ledger,
                    event: None,
                    events: vec![ContractEvent {
                        contract: *contract,
                        tick,
                        period,
                        kind: ContractEventKind::Arrears,
                        cause: cause.clone(),
                    }],
                })
            }
            ContractCommand::Cancel { by, contract } => {
                self.terminal(r, by, contract, "contract_cancelled", false)
            }
            ContractCommand::Fail {
                by,
                contract,
                cause,
            } => self.terminal(r, by, contract, cause, true),
            ContractCommand::Resume { by, contract } => {
                let state = self
                    .contract_state
                    .contracts
                    .get(contract)
                    .cloned()
                    .ok_or(WorldError::InvalidReceipt)?;
                let escrow = state.payment_account.ok_or(WorldError::InvalidReceipt)?;
                require(
                    r.contract == Some(*contract)
                        && r.shipment.is_none()
                        && state.route.is_some()
                        && state.suspended
                        && !state.active
                        && state.pending_shipment.is_none()
                        && state.quantity_per_period > Quantity::ZERO
                        && state.wage_per_period > Quantity::ZERO
                        && self.owner(state.provider, seq)? == *by,
                )?;
                let next = tick
                    .get()
                    .checked_div(state.period_ticks)
                    .and_then(|period| period.checked_add(1))
                    .ok_or(WorldError::Overflow)?
                    .max(state.next_period);
                let [goods_id, payment_id] = r.reservation_ids.as_slice() else {
                    return Err(WorldError::InvalidReceipt);
                };
                let goods = Reservation {
                    id: *goods_id,
                    account: state.provider,
                    resource: state.resource,
                    quantity: state.quantity_per_period,
                    purpose: "contract_supply".into(),
                };
                let payment = Reservation {
                    id: *payment_id,
                    account: escrow,
                    resource: state.payment_resource,
                    quantity: state.wage_per_period,
                    purpose: "remote_contract_escrow".into(),
                };
                let ledger = vec![hold_spec(&goods, "reserve"), hold_spec(&payment, "reserve")];
                self.contract_state.insert(goods)?;
                self.contract_state.insert(payment)?;
                let k = self
                    .contract_state
                    .contracts
                    .get_mut(contract)
                    .ok_or(WorldError::InvalidReceipt)?;
                k.next_period = next;
                k.active = true;
                k.suspended = false;
                k.goods_reservation = Some(*goods_id);
                k.payment_reservation = Some(*payment_id);
                Ok(ContractOutcome {
                    accounts: vec![state.provider, state.customer, escrow],
                    ledger,
                    event: None,
                    events: vec![ContractEvent {
                        contract: *contract,
                        tick,
                        period: next,
                        kind: ContractEventKind::Resumed,
                        cause: "contract_resumed".into(),
                    }],
                })
            }
        }
    }

    fn terminal(
        &mut self,
        r: &ContractReceipt,
        by: &AccountOwner,
        contract: &ContractId,
        cause: &str,
        fail: bool,
    ) -> Result<ContractOutcome, WorldError> {
        let (tick, seq) = (r.tick, r.ownership_sequence);
        let state = self
            .contract_state
            .contracts
            .get(contract)
            .cloned()
            .ok_or(WorldError::InvalidReceipt)?;
        let escrow = state.payment_account.ok_or(WorldError::InvalidReceipt)?;
        require(
            r.contract == Some(*contract)
                && state.route.is_some()
                && (state.active || state.suspended)
                && self.owner(state.provider, seq)? == *by
                && r.shipment == state.pending_shipment,
        )?;
        let mut ledger = Vec::new();
        let mut events = Vec::new();
        let mut expected = Vec::new();
        let mut event = None;
        if let Some(shipment) = state.pending_shipment {
            let t = self.interrupted(r, shipment, &ACTIVE)?;
            let out = self.failed(&t, ShipmentStatus::Cancelled, cause.to_owned(), tick, true)?;
            ledger.extend(out.ledger);
            events.extend(out.events);
            expected.push(t.escrow.id);
            event = out.event;
        }
        let mut cursor = self
            .contract_state
            .contracts
            .get(contract)
            .cloned()
            .ok_or(WorldError::InvalidReceipt)?;
        let period = tick
            .get()
            .checked_div(cursor.period_ticks)
            .ok_or(WorldError::Overflow)?;
        if cursor.active && period >= cursor.next_period {
            let elapsed = period
                .checked_sub(cursor.next_period)
                .and_then(|n| n.checked_add(1))
                .ok_or(WorldError::Overflow)?;
            for id in [cursor.goods_reservation, cursor.payment_reservation]
                .into_iter()
                .flatten()
            {
                let hold = self.contract_state.remove(id)?;
                ledger.push(hold_spec(&hold, "release"));
                expected.push(id);
            }
            let k = self
                .contract_state
                .contracts
                .get_mut(contract)
                .ok_or(WorldError::InvalidReceipt)?;
            k.arrears = k.arrears.checked_add(elapsed).ok_or(WorldError::Overflow)?;
            k.next_period = period.checked_add(1).ok_or(WorldError::Overflow)?;
            k.goods_reservation = None;
            k.payment_reservation = None;
            cursor.next_period = k.next_period;
            events.push(ContractEvent {
                contract: *contract,
                tick,
                period,
                kind: ContractEventKind::Arrears,
                cause: cause.to_owned(),
            });
        }
        let remaining = self
            .contract_state
            .contracts
            .get(contract)
            .ok_or(WorldError::InvalidReceipt)?
            .clone();
        for id in [remaining.goods_reservation, remaining.payment_reservation]
            .into_iter()
            .flatten()
        {
            let hold = self.contract_state.remove(id)?;
            ledger.push(hold_spec(&hold, "release"));
            expected.push(id);
        }
        require(r.reservation_ids == expected)?;
        let k = self
            .contract_state
            .contracts
            .get_mut(contract)
            .ok_or(WorldError::InvalidReceipt)?;
        k.active = false;
        k.suspended = false;
        k.goods_reservation = None;
        k.payment_reservation = None;
        if fail {
            k.failed = true;
            k.failure_cause = Some(cause.to_owned());
        }
        events.push(ContractEvent {
            contract: *contract,
            tick,
            period: cursor.next_period,
            kind: if fail {
                ContractEventKind::Failed
            } else {
                ContractEventKind::Cancelled
            },
            cause: cause.to_owned(),
        });
        Ok(ContractOutcome {
            accounts: vec![state.provider, state.customer, escrow],
            ledger,
            event,
            events,
        })
    }

    /// Capture the exact escrow before replay consumes it.
    fn interrupted(
        &self,
        r: &ContractReceipt,
        shipment: ShipmentId,
        allowed: &[ShipmentStatus],
    ) -> Result<Interruption, WorldError> {
        let ship = self
            .shipments
            .get(&shipment)
            .cloned()
            .ok_or(WorldError::InvalidReceipt)?;
        let contract = ship.contract.ok_or(WorldError::InvalidReceipt)?;
        let escrow_id = ship.escrow_reservation.ok_or(WorldError::InvalidReceipt)?;
        let count = ship
            .contract_period_count
            .ok_or(WorldError::InvalidReceipt)?;
        let period = ship.contract_period.ok_or(WorldError::InvalidReceipt)?;
        // Cancellation and loss consume exactly the pending escrow. Suspension
        // additionally consumes any standing holds, in release order: pending
        // escrow first, then goods, then payment. The exact list is checked
        // against `expected` by the caller; here only the order is pinned.
        match r.input.command {
            ContractCommand::CancelShipment { .. } | ContractCommand::Lose { .. } => {
                require(r.reservation_ids == [escrow_id])?
            }
            ContractCommand::Suspend { .. }
            | ContractCommand::Cancel { .. }
            | ContractCommand::Fail { .. } => require(
                r.reservation_ids
                    .first()
                    .is_some_and(|first| *first == escrow_id),
            )?,
            _ => require(r.reservation_ids.is_empty())?,
        }
        let state = self.contract_state.contracts.get(&contract);
        require(
            r.contract == Some(contract)
                && r.shipment == Some(shipment)
                && allowed.contains(&ship.status)
                && state.is_some_and(|s| {
                    s.pending_shipment == Some(shipment)
                        && s.payment_reservation == Some(escrow_id)
                        && s.active
                })
                && r.tick >= ship.dispatched_at
                && self
                    .last_event
                    .get(&shipment)
                    .is_none_or(|at| r.tick >= *at),
        )?;
        let escrow = self
            .contract_state
            .reservations
            .get(&escrow_id)
            .cloned()
            .ok_or(WorldError::InvalidReceipt)?;
        Ok(Interruption {
            ship,
            escrow,
            period,
            count,
        })
    }

    fn stopped(&self, t: &Interruption, kind: ShipmentEventKind, cause: String) -> ContractOutcome {
        ContractOutcome {
            accounts: vec![t.ship.from, t.ship.to, t.escrow.account],
            ledger: vec![],
            event: Some((t.ship.id, kind, cause)),
            events: vec![],
        }
    }

    fn failed(
        &mut self,
        t: &Interruption,
        status: ShipmentStatus,
        cause: String,
        tick: Tick,
        returned: bool,
    ) -> Result<ContractOutcome, WorldError> {
        let contract = t.ship.contract.ok_or(WorldError::InvalidReceipt)?;
        self.set_status(t.ship.id, status, tick)?;
        let (kind, to, operation) = if returned {
            (
                ShipmentEventKind::Cancelled,
                Some(t.ship.from),
                "shipment_cancel",
            )
        } else {
            record_delivery(&mut self.trust, t.ship.from, t.ship.to, false)
                .ok_or(WorldError::InvalidReceipt)?;
            for x in self
                .exposures
                .iter_mut()
                .filter(|x| x.shipment == t.ship.id)
            {
                x.realized_loss = true;
            }
            (ShipmentEventKind::Lost, None, "loss")
        };
        let entry = Spec {
            resource: t.ship.resource,
            quantity: t.ship.quantity,
            from: t.ship.from,
            to,
            cause: cause.clone(),
            operation,
            movement: if returned {
                LedgerMovement::BucketMovement
            } else {
                LedgerMovement::Sink
            },
        };
        let hold = self.contract_state.remove(t.escrow.id)?;
        require(hold == t.escrow && t.ship.escrow_reservation == Some(hold.id))?;
        let state = self
            .contract_state
            .contracts
            .get_mut(&contract)
            .ok_or(WorldError::InvalidReceipt)?;
        let next = t
            .ship
            .dispatched_at
            .get()
            .checked_div(state.period_ticks)
            .and_then(|period| period.checked_add(1))
            .ok_or(WorldError::Overflow)?;
        state.pending_shipment = None;
        state.payment_reservation = None;
        state.next_period = next;
        state.arrears = t.count;
        Ok(ContractOutcome {
            accounts: vec![t.ship.from, t.ship.to, t.escrow.account],
            ledger: vec![entry, hold_spec(&hold, "release")],
            event: Some((t.ship.id, kind, cause.clone())),
            events: vec![ContractEvent {
                contract,
                tick,
                period: t.period,
                kind: ContractEventKind::Arrears,
                cause,
            }],
        })
    }

    fn set_status(
        &mut self,
        shipment: ShipmentId,
        status: ShipmentStatus,
        tick: Tick,
    ) -> Result<(), WorldError> {
        self.shipments
            .get_mut(&shipment)
            .ok_or(WorldError::InvalidReceipt)?
            .status = status;
        self.last_event.insert(shipment, tick);
        Ok(())
    }

    pub(super) fn finish_contracts(&self) -> Result<(), WorldError> {
        let economy = &self.world.economy;
        require(
            economy.contracts == self.contract_state.contracts
                && economy.contract_events.len() == self.contract_state.cursor
                && self
                    .contract_state
                    .reservations
                    .iter()
                    .all(|(id, hold)| economy.reservations.get(id) == Some(hold))
                && self
                    .contract_state
                    .consumed
                    .iter()
                    .all(|id| !economy.reservations.contains_key(id))
                && economy.reservations.iter().all(|(id, hold)| {
                    !hold.purpose.starts_with("remote_contract_")
                        || self.contract_state.reservations.get(id) == Some(hold)
                }),
        )
    }
}

struct Interruption {
    ship: Shipment,
    escrow: Reservation,
    period: u64,
    count: u64,
}
