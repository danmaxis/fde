//! Contract effects in the same ordered replay that validates ordinary cargo.

use super::*;
use crate::economy::{
    ContractEvent, ContractEventKind, ContractId, Reservation, ReservationId, ShortCause,
    ShortSide, Shortfall, SupplyContract,
};
use crate::world::contracts::{
    ContractCommand, allocator_id as allocator_id_at, contract_input_shape_ok,
    contract_phase_marker, is_local_hold_purpose, reservation_anchor,
};
use std::collections::VecDeque;

/// Transit causes of a settled local period. `reserve`/`release` rows carry the
/// hold purpose, these two carry the transfer cause.
const LOCAL_TRANSFER_CAUSES: [&str; 2] = ["contract_supply_delivery", "contract_wage_payment"];

fn is_local_ledger_cause(cause: &str) -> bool {
    is_local_hold_purpose(cause) || LOCAL_TRANSFER_CAUSES.contains(&cause)
}

/// The reservation id Economy handed out for the `reserve` ledger row `row`,
/// re-derived from the imported anchor and the canonical ledger alone.
fn allocator_id(world: &World, boundary: u64, anchor: u64, row: u64) -> Option<ReservationId> {
    allocator_id_at(&world.economy, boundary, anchor, row).map(ReservationId)
}

pub(super) struct ContractReplayState {
    contracts: BTreeMap<ContractId, SupplyContract>,
    reservations: BTreeMap<ReservationId, Reservation>,
    consumed: BTreeSet<ReservationId>,
    high: u64,
    /// First reservation id Economy may hand out after the bootstrap economy was
    /// imported, and whether that anchor could be derived at all.
    anchor: Option<u64>,
    /// Post-bootstrap `reserve` rows already claimed by receipts, as allocator
    /// ids, so no two receipts can claim the same allocation.
    allocated: BTreeSet<u64>,
    /// Canonical allocator ids of the `reserve` rows this receipt appended, in
    /// ledger order. Every allocation site in the receipt must consume the next
    /// entry, so a receipt cannot name an id the allocator never handed out.
    pending: VecDeque<ReservationId>,
    /// Ledger boundary the allocator anchor is relative to.
    boundary: u64,
    cursor: usize,
}

impl ContractReplayState {
    pub(super) fn new(world: &World) -> Self {
        let boot = &world.contract_journal.bootstrap;
        let mut consumed = BTreeSet::new();
        let mut high = boot
            .reservations
            .keys()
            .chain(boot.imported_local_holds.keys())
            .map(|id| id.0)
            .max()
            .unwrap_or(0);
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
            anchor: reservation_anchor(&world.economy, boot.ledger_boundary),
            allocated: BTreeSet::new(),
            pending: VecDeque::new(),
            boundary: boot.ledger_boundary,
            cursor: boot.contract_event_boundary,
        }
    }

    /// ADR-0007: the contracts, their holds and the contract-event position
    /// as the replay left them, for a baseline at that point.
    pub(super) fn into_baseline(
        self,
    ) -> (
        BTreeMap<ContractId, SupplyContract>,
        BTreeMap<ReservationId, Reservation>,
        usize,
    ) {
        (self.contracts, self.reservations, self.cursor)
    }

    /// Load the allocator sequence for the receipt about to be replayed. Its
    /// ledger rows are the canonical record of which ids this call was handed:
    /// each post-boundary `reserve` row is one counter step.
    fn begin(&mut self, world: &World, ledger_ids: &[LedgerId]) -> Result<(), WorldError> {
        let anchor = self.anchor.ok_or(WorldError::InvalidReceipt)?;
        self.pending.clear();
        for row in ledger_ids {
            let entry = world
                .economy
                .ledger
                .iter()
                .find(|entry| entry.id == *row)
                .ok_or(WorldError::InvalidReceipt)?;
            if entry.operation != "reserve" {
                continue;
            }
            let id = allocator_id(world, self.boundary, anchor, row.0)
                .ok_or(WorldError::InvalidReceipt)?;
            require(self.allocated.insert(id.0))?;
            self.pending.push_back(id);
        }
        Ok(())
    }

    /// Claim the next allocator id for a hold this receipt creates. A hold that
    /// Economy consumed in the same call still consumes its slot, so callers must
    /// claim it even when the hold never survives.
    fn claim(&mut self) -> Result<ReservationId, WorldError> {
        self.pending.pop_front().ok_or(WorldError::InvalidReceipt)
    }

    fn insert(&mut self, hold: Reservation) -> Result<(), WorldError> {
        let allocated = self.claim()?;
        require(hold.id == allocated && hold.id.0 > self.high)?;
        self.high = hold.id.0;
        require(self.reservations.insert(hold.id, hold).is_none())
    }

    fn finish_receipt(&self) -> Result<(), WorldError> {
        require(self.pending.is_empty())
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

/// A settled local hold: the reservation settlement debits only the holder's
/// reserved bucket and credits only the recipient's available bucket.
fn transfer_spec(hold: &Reservation, to: AccountId, cause: &'static str) -> Spec {
    Spec {
        resource: hold.resource,
        quantity: hold.quantity,
        from: hold.account,
        to: Some(to),
        cause: cause.into(),
        operation: "reserved_transfer",
        movement: LedgerMovement::Transfer,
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
        let sequence = u64::try_from(index)
            .ok()
            .and_then(|n| n.checked_add(world.contract_journal.folded))
            .and_then(|n| n.checked_add(1));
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
        self.contract_state.begin(world, &r.ledger_ids)?;
        let out = self.contract_command(r)?;
        self.contract_state.finish_receipt()?;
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

    /// Available balance of one account/resource at a ledger boundary, derived
    /// from the canonical journal through the same fold `world::split` uses.
    /// Unknown account or resource is a hard failure, never a silent zero.
    fn available_at(
        &self,
        account: AccountId,
        resource: ResourceId,
        boundary: u64,
    ) -> Result<Quantity, WorldError> {
        if !self.world.economy.accounts.contains_key(&account)
            || self.world.economy.catalogue.get(resource).is_none()
        {
            return Err(WorldError::InvalidReceipt);
        }
        // The ledger accounts for the whole balance history, so folding every
        // row up to the boundary needs no separate opening-balance term.
        Ok(self
            .world
            .ledger_available_at(&[account], boundary)?
            .into_iter()
            .find(|(held, _)| *held == resource)
            .map_or(Quantity::ZERO, |(_, amount)| amount))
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
                late,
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
                                && self
                                    .pools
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
                        shortfalls: vec![],
                        late: *late,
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
            ContractCommand::CreateLocal {
                customer_by,
                provider_by,
                customer,
                provider,
                resource,
                payment_resource,
                quantity_per_period,
                wage_per_period,
                period_ticks,
                late,
            } => {
                let id = r.contract.ok_or(WorldError::InvalidReceipt)?;
                let location = |account: AccountId| {
                    world
                        .economy
                        .accounts
                        .get(&account)
                        .map(|account| account.location)
                };
                require(
                    r.shipment.is_none()
                        && *customer != *provider
                        && *period_ticks > 0
                        && (*quantity_per_period > Quantity::ZERO
                            || *wage_per_period > Quantity::ZERO)
                        && location(*provider).is_some()
                        && location(*customer) == location(*provider)
                        && self.owner(*provider, seq)? == *provider_by
                        && self.owner(*customer, seq)? == *customer_by
                        && id.0
                            > self
                                .contract_state
                                .contracts
                                .keys()
                                .next_back()
                                .map_or(0, |id| id.0),
                )?;
                let mut ids = r.reservation_ids.iter();
                let mut holds: Vec<Reservation> = Vec::new();
                let mut ledger = Vec::new();
                if *quantity_per_period > Quantity::ZERO {
                    holds.push(Reservation {
                        id: ReservationId(0),
                        account: *provider,
                        resource: *resource,
                        quantity: *quantity_per_period,
                        purpose: "contract_supply".into(),
                    });
                }
                if *wage_per_period > Quantity::ZERO {
                    holds.push(Reservation {
                        id: ReservationId(0),
                        account: *customer,
                        resource: *payment_resource,
                        quantity: *wage_per_period,
                        purpose: "contract_payment".into(),
                    });
                }
                // Economy reserves only for a nonzero amount, in goods-then-payment
                // order, so the receipt must list exactly those holds.
                require(r.reservation_ids.len() == holds.len())?;
                for hold in &mut holds {
                    hold.id = *ids.next().ok_or(WorldError::InvalidReceipt)?;
                    ledger.push(hold_spec(hold, "reserve"));
                    self.contract_state.insert(hold.clone())?;
                }
                require(ids.next().is_none())?;
                let goods_reservation =
                    (*quantity_per_period > Quantity::ZERO).then(|| holds[0].id);
                let payment_reservation =
                    (*wage_per_period > Quantity::ZERO).then(|| holds[holds.len() - 1].id);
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
                        shortfalls: vec![],
                        late: *late,
                        goods_reservation,
                        payment_reservation,
                        next_period,
                        active: true,
                        suspended: false,
                        failed: false,
                        failure_cause: None,
                        route: None,
                        payment_account: None,
                        pending_shipment: None,
                        capacity_claims: vec![],
                    },
                );
                let held = self
                    .contract_state
                    .contracts
                    .get(&id)
                    .ok_or(WorldError::InvalidReceipt)?;
                require(
                    held.goods_reservation.is_some() == (*quantity_per_period > Quantity::ZERO)
                        && held.payment_reservation.is_some()
                            == (*wage_per_period > Quantity::ZERO),
                )?;
                Ok(ContractOutcome {
                    accounts: vec![*customer, *provider],
                    ledger,
                    event: None,
                    events: vec![ContractEvent {
                        contract: id,
                        tick,
                        period: next_period,
                        kind: ContractEventKind::Created,
                        cause: "contract_created".into(),
                    }],
                })
            }
            ContractCommand::SettleLocalPeriod { contract } => {
                let state = self
                    .contract_state
                    .contracts
                    .get(contract)
                    .cloned()
                    .ok_or(WorldError::InvalidReceipt)?;
                require(
                    r.contract == Some(*contract)
                        && r.shipment.is_none()
                        && state.route.is_none()
                        && state.active
                        && !state.suspended
                        && state.pending_shipment.is_none()
                        && state.payment_account.is_none()
                        && state.capacity_claims.is_empty(),
                )?;
                let period = tick
                    .get()
                    .checked_div(state.period_ticks)
                    .ok_or(WorldError::Overflow)?;
                // The already-paid and not-yet-due branches are receipt-less
                // no-ops in World, so a receipt claiming them is impossible.
                require(period >= state.next_period && state.last_paid_period != Some(period))?;
                let elapsed = period
                    .checked_sub(state.next_period)
                    .and_then(|n| n.checked_add(1))
                    .ok_or(WorldError::Overflow)?;
                let due = elapsed
                    .checked_add(state.arrears)
                    .ok_or(WorldError::Overflow)?;
                let has_goods = state.goods_reservation.is_some();
                let has_payment = state.payment_reservation.is_some();
                let more_goods = due
                    .checked_sub(u64::from(has_goods))
                    .ok_or(WorldError::InvalidReceipt)?;
                let more_pay = due
                    .checked_sub(u64::from(has_payment))
                    .ok_or(WorldError::InvalidReceipt)?;
                let required_goods =
                    if more_goods > 0 && state.quantity_per_period != Quantity::ZERO {
                        times(state.quantity_per_period, more_goods)?
                    } else {
                        Quantity::ZERO
                    };
                let required_pay = if more_pay > 0 && state.wage_per_period != Quantity::ZERO {
                    times(state.wage_per_period, more_pay)?
                } else {
                    Quantity::ZERO
                };
                // The funded/arrears branch is the one discretionary decision in
                // this journal. Re-derive it from the canonical ledger at the
                // receipt's own boundary rather than trusting the receipt.
                let provider_available =
                    self.available_at(state.provider, state.resource, r.ledger_before)?;
                let customer_available =
                    self.available_at(state.customer, state.payment_resource, r.ledger_before)?;
                let funded =
                    provider_available >= required_goods && customer_available >= required_pay;
                let accounts = vec![state.customer, state.provider];
                if !funded {
                    // Economy records one Arrears event, keeps every standing hold
                    // and writes no ledger row for this outcome, unless the
                    // contract's declared limit of missed periods is reached:
                    // then it releases the standing holds and fails.
                    let limit = state.late.map_or(0, |late| late.missed_limit);
                    let at_limit = limit > 0
                        && state
                            .arrears
                            .checked_add(elapsed)
                            .ok_or(WorldError::Overflow)?
                            >= limit;
                    let mut ledger = Vec::new();
                    let mut events = vec![ContractEvent {
                        contract: *contract,
                        tick,
                        period,
                        kind: ContractEventKind::Arrears,
                        cause: "insufficient_resources".into(),
                    }];
                    if at_limit {
                        let standing: Vec<ReservationId> =
                            [state.goods_reservation, state.payment_reservation]
                                .into_iter()
                                .flatten()
                                .collect();
                        require(r.reservation_ids == standing)?;
                        for id in standing {
                            let held = self.contract_state.remove(id)?;
                            ledger.push(hold_spec(&held, "release"));
                        }
                        events.push(ContractEvent {
                            contract: *contract,
                            tick,
                            period,
                            kind: ContractEventKind::Failed,
                            cause: "missed_periods_limit".into(),
                        });
                    } else {
                        require(r.reservation_ids.is_empty())?;
                    }
                    let k = self
                        .contract_state
                        .contracts
                        .get_mut(contract)
                        .ok_or(WorldError::InvalidReceipt)?;
                    k.arrears = k.arrears.checked_add(elapsed).ok_or(WorldError::Overflow)?;
                    k.next_period = period.checked_add(1).ok_or(WorldError::Overflow)?;
                    k.shortfalls.push(Shortfall {
                        periods: elapsed,
                        side: match (
                            provider_available < required_goods,
                            customer_available < required_pay,
                        ) {
                            (true, true) => ShortSide::Both,
                            (true, false) => ShortSide::Provider,
                            _ => ShortSide::Customer,
                        },
                        cause: ShortCause::Shortage,
                    });
                    if at_limit {
                        k.active = false;
                        k.failed = true;
                        k.failure_cause = Some("missed_periods_limit".into());
                        k.goods_reservation = None;
                        k.payment_reservation = None;
                    }
                    return Ok(ContractOutcome {
                        accounts,
                        ledger,
                        event: None,
                        events,
                    });
                }
                // Available balance for the next-period holds, folded exactly as
                // Economy's balance mutations do. Only same-resource flows can
                // fund a hold: the wage credits the provider's goods balance
                // solely when both are the same resource, and vice versa.
                let same_resource = state.payment_resource == state.resource;
                let mut provider_after = provider_available
                    .checked_sub(required_goods)
                    .ok_or(WorldError::Overflow)?;
                let mut customer_after = customer_available
                    .checked_sub(required_pay)
                    .ok_or(WorldError::Overflow)?;
                if same_resource {
                    if has_payment {
                        provider_after = provider_after
                            .checked_add(state.wage_per_period)
                            .ok_or(WorldError::Overflow)?;
                    }
                    provider_after = provider_after
                        .checked_add(required_pay)
                        .ok_or(WorldError::Overflow)?;
                    if has_goods {
                        customer_after = customer_after
                            .checked_add(state.quantity_per_period)
                            .ok_or(WorldError::Overflow)?;
                    }
                    customer_after = customer_after
                        .checked_add(required_goods)
                        .ok_or(WorldError::Overflow)?;
                }
                // Standing ids come first: Economy allocated them when the
                // contract was created, before any id in this receipt.
                let mut expected: Vec<ReservationId> =
                    [state.goods_reservation, state.payment_reservation]
                        .into_iter()
                        .flatten()
                        .collect();
                require(
                    r.reservation_ids
                        .iter()
                        .take(expected.len())
                        .copied()
                        .eq(expected.iter().copied()),
                )?;
                let mut cursor = expected.len();
                let mut ledger = Vec::new();
                let mut catchup_goods = None;
                let mut catchup_pay = None;
                for (amount, account, resource, purpose) in [
                    (
                        required_goods,
                        state.provider,
                        state.resource,
                        "contract_catchup_supply",
                    ),
                    (
                        required_pay,
                        state.customer,
                        state.payment_resource,
                        "contract_catchup_payment",
                    ),
                ] {
                    if amount == Quantity::ZERO {
                        continue;
                    }
                    let id = *r
                        .reservation_ids
                        .get(cursor)
                        .ok_or(WorldError::InvalidReceipt)?;
                    cursor += 1;
                    let hold = Reservation {
                        id,
                        account,
                        resource,
                        quantity: amount,
                        purpose: purpose.into(),
                    };
                    ledger.push(hold_spec(&hold, "reserve"));
                    self.contract_state.insert(hold.clone())?;
                    expected.push(id);
                    if purpose == "contract_catchup_supply" {
                        catchup_goods = Some(hold);
                    } else {
                        catchup_pay = Some(hold);
                    }
                }
                // Economy transfers the standing goods hold, then the catch-up
                // goods hold, then the standing payment hold, then the catch-up
                // payment hold. Each is its own ledger row.
                let standing: Vec<Option<ReservationId>> =
                    vec![state.goods_reservation, state.payment_reservation];
                let catches: Vec<Option<ReservationId>> = vec![
                    catchup_goods.map(|hold| hold.id),
                    catchup_pay.map(|hold| hold.id),
                ];
                let recipients = [state.customer, state.provider];
                let causes = ["contract_supply_delivery", "contract_wage_payment"];
                let mut transfers = Vec::new();
                for index in 0..2 {
                    for id in [standing[index], catches[index]].into_iter().flatten() {
                        let hold = self.contract_state.remove(id)?;
                        require(
                            Some(hold.account)
                                == Some(if index == 0 {
                                    state.provider
                                } else {
                                    state.customer
                                }),
                        )?;
                        transfers.push(transfer_spec(&hold, recipients[index], causes[index]));
                    }
                }
                ledger.extend(transfers);
                let mut next_goods = None;
                if state.quantity_per_period != Quantity::ZERO
                    && provider_after >= state.quantity_per_period
                {
                    let id = *r
                        .reservation_ids
                        .get(cursor)
                        .ok_or(WorldError::InvalidReceipt)?;
                    cursor += 1;
                    let hold = Reservation {
                        id,
                        account: state.provider,
                        resource: state.resource,
                        quantity: state.quantity_per_period,
                        purpose: "contract_supply".into(),
                    };
                    ledger.push(hold_spec(&hold, "reserve"));
                    self.contract_state.insert(hold.clone())?;
                    expected.push(id);
                    next_goods = Some(hold);
                }
                let mut next_pay = None;
                if state.wage_per_period != Quantity::ZERO
                    && customer_after >= state.wage_per_period
                {
                    let id = *r
                        .reservation_ids
                        .get(cursor)
                        .ok_or(WorldError::InvalidReceipt)?;
                    let hold = Reservation {
                        id,
                        account: state.customer,
                        resource: state.payment_resource,
                        quantity: state.wage_per_period,
                        purpose: "contract_payment".into(),
                    };
                    ledger.push(hold_spec(&hold, "reserve"));
                    self.contract_state.insert(hold.clone())?;
                    expected.push(id);
                    next_pay = Some(hold);
                }
                let next_short = (state.quantity_per_period != Quantity::ZERO
                    && next_goods.is_none())
                    || (state.wage_per_period != Quantity::ZERO && next_pay.is_none());
                let next_failed =
                    next_short && state.late.is_none_or(|late| late.missed_limit == 0);
                if next_short {
                    for hold in [next_goods.take(), next_pay.take()].into_iter().flatten() {
                        let held = self.contract_state.remove(hold.id)?;
                        require(held == hold)?;
                        ledger.push(hold_spec(&held, "release"));
                    }
                }
                require(r.reservation_ids == expected)?;
                let mut events = vec![ContractEvent {
                    contract: *contract,
                    tick,
                    period,
                    kind: ContractEventKind::Settled,
                    cause: "contract_period_settled".into(),
                }];
                if next_failed {
                    events.push(ContractEvent {
                        contract: *contract,
                        tick,
                        period: period.checked_add(1).ok_or(WorldError::Overflow)?,
                        kind: ContractEventKind::Failed,
                        cause: "next_period_unfunded".into(),
                    });
                }
                let k = self
                    .contract_state
                    .contracts
                    .get_mut(contract)
                    .ok_or(WorldError::InvalidReceipt)?;
                k.last_paid_period = Some(period);
                k.next_period = period.checked_add(1).ok_or(WorldError::Overflow)?;
                k.arrears = 0;
                k.shortfalls.clear();
                k.goods_reservation = next_goods.map(|hold| hold.id);
                k.payment_reservation = next_pay.map(|hold| hold.id);
                if next_failed {
                    k.active = false;
                    k.failed = true;
                    k.failure_cause = Some("next_period_unfunded".into());
                }
                Ok(ContractOutcome {
                    accounts,
                    ledger,
                    event: None,
                    events,
                })
            }
            ContractCommand::CancelLocal { by, contract } => {
                let state = self
                    .contract_state
                    .contracts
                    .get(contract)
                    .cloned()
                    .ok_or(WorldError::InvalidReceipt)?;
                // Either live party may end local service, so replay checks only
                // the historical owner of whichever account `by` names.
                let party = if self.owner(state.customer, seq)? == *by {
                    state.customer
                } else {
                    state.provider
                };
                require(
                    r.contract == Some(*contract)
                        && r.shipment.is_none()
                        && state.route.is_none()
                        && (state.active || state.suspended)
                        && state.payment_account.is_none()
                        && state.pending_shipment.is_none()
                        && self.owner(party, seq)? == *by,
                )?;
                let mut ledger = Vec::new();
                let mut expected = Vec::new();
                let mut events = Vec::new();
                let mut cursor = self
                    .contract_state
                    .contracts
                    .get(contract)
                    .ok_or(WorldError::InvalidReceipt)?
                    .clone();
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
                        cause: "contract_cancelled".into(),
                    });
                }
                // Suspension already released the holds, so this loop is empty
                // there and the cancellation stays ledger-free.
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
                events.push(ContractEvent {
                    contract: *contract,
                    tick,
                    period: cursor.next_period,
                    kind: ContractEventKind::Cancelled,
                    cause: "contract_cancelled".into(),
                });
                Ok(ContractOutcome {
                    accounts: vec![state.customer, state.provider],
                    ledger,
                    event: None,
                    events,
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
                let probe_id = self.contract_state.claim()?;
                let probe = Reservation {
                    id: probe_id,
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
                settled.shortfalls.clear();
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
                // Only the provider defers.
                k.shortfalls.push(Shortfall {
                    periods: elapsed,
                    side: ShortSide::Provider,
                    cause: ShortCause::Deferral,
                });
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
        if status == ShipmentStatus::Lost {
            state.shortfalls = vec![Shortfall {
                periods: t.count,
                side: ShortSide::Provider,
                cause: ShortCause::LostShipment,
            }];
        }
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
        let boundary = self.world.contract_journal.bootstrap.ledger_boundary;
        let imported = &self.world.contract_journal.bootstrap.imported_local_holds;
        // An imported offer hold may carry a contract ledger cause. Exclude
        // only its receipt's exact rows, not other rows sharing that label.
        // This is closure partitioning, not authentication: mandatory whole-
        // World validation separately replays offers and rejects overlap with
        // contract/logistics receipt ids. This check alone cannot validate them.
        let offer_ledger: BTreeSet<_> = self
            .world
            .offer_receipts()
            .iter()
            .flat_map(|receipt| receipt.ledger_ids.iter().map(|id| id.0))
            .collect();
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
                    !(hold.purpose.starts_with("remote_contract_")
                        || is_local_hold_purpose(&hold.purpose))
                        || self.contract_state.reservations.get(id) == Some(hold)
                        || imported.get(id) == Some(hold)
                })
                // Local holds and deliveries are only meaningful inside a
                // receipt. `contract_supply` is also a real remote resume
                // purpose, but that hold is claimed by its own receipt too, so
                // requiring coverage does not ban it. Imported rows at or before
                // the bootstrap boundary are trusted opening state, not claims.
                && self.ledger.iter().all(|(id, entry)| {
                    !(is_local_ledger_cause(&entry.cause) && entry.id.0 > boundary)
                        || self.claimed_ledger.contains(id)
                        || offer_ledger.contains(id)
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
