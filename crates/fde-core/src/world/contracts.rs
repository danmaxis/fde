//! Receipted recurring remote supply, sharing shipping replay with logistics.

use std::collections::BTreeMap;

use fde_types::{Quantity, ResourceId, Tick};
use serde::{Deserialize, Serialize};

use super::logistics::{ensure, evidence_usable, max_ownership_sequence, well_formed};
use super::{RouteEvidence, World, WorldError};
use crate::economy::{
    AccountId, AccountOwner, ContractId, Economy, EconomyError, LedgerId, Reservation,
    ReservationId, ShipmentEventId, ShipmentId, ShipmentStatus, SupplyContract,
};

pub(super) const CONTRACT_PHASE_PREFIX: &str = "world_contract_phase:";

#[derive(Serialize)]
struct ContractPhaseWitness<'a> {
    sequence: u64,
    tick: Tick,
    ownership_sequence: u64,
    ledger_before: u64,
    rules_revision: u64,
    contract: Option<ContractId>,
    shipment: Option<ShipmentId>,
    ledger_ids: &'a [LedgerId],
    shipment_events: &'a [ShipmentEventId],
    contract_event_start: usize,
    contract_event_count: usize,
    reservation_ids: &'a [ReservationId],
}

pub(super) fn contract_phase_marker(r: &ContractReceipt) -> Result<String, WorldError> {
    let witness = ContractPhaseWitness {
        sequence: r.sequence,
        tick: r.tick,
        ownership_sequence: r.ownership_sequence,
        ledger_before: r.ledger_before,
        rules_revision: r.rules_revision,
        contract: r.contract,
        shipment: r.shipment,
        ledger_ids: &r.ledger_ids,
        shipment_events: &r.shipment_events,
        contract_event_start: r.contract_event_start,
        contract_event_count: r.contract_event_count,
        reservation_ids: &r.reservation_ids,
    };
    serde_json::to_string(&witness)
        .map(|json| format!("{CONTRACT_PHASE_PREFIX}{json}"))
        .map_err(|_| WorldError::InvalidReceipt)
}

type ContractTail = (
    Option<ContractId>,
    Option<ShipmentId>,
    Vec<AccountId>,
    Vec<ReservationId>,
);

struct ContractTarget {
    contract: ContractId,
    from: AccountId,
    accounts: Vec<AccountId>,
    escrow: ReservationId,
}

impl ContractTarget {
    fn tail(self, shipment: ShipmentId, holds: Vec<ReservationId>) -> ContractTail {
        (Some(self.contract), Some(shipment), self.accounts, holds)
    }
}

pub(super) fn contract_input_shape_ok(input: &ContractInput) -> bool {
    [&input.input_id, &input.source, &input.proof]
        .into_iter()
        .all(|text| well_formed(text))
        && match &input.command {
            ContractCommand::Block { cause, .. }
            | ContractCommand::Delay { cause, .. }
            | ContractCommand::CancelShipment { cause, .. }
            | ContractCommand::Suspend { cause, .. }
            | ContractCommand::DeferPeriod { cause, .. }
            | ContractCommand::Fail { cause, .. }
            | ContractCommand::Lose { cause, .. } => well_formed(cause),
            _ => true,
        }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ContractCommand {
    CreateRemote {
        customer_by: AccountOwner,
        provider_by: AccountOwner,
        customer: AccountId,
        provider: AccountId,
        escrow: AccountId,
        resource: ResourceId,
        payment_resource: ResourceId,
        quantity_per_period: Quantity,
        wage_per_period: Quantity,
        period_ticks: u64,
        evidence: RouteEvidence,
    },
    DispatchPeriod {
        contract: ContractId,
        evidence: RouteEvidence,
    },
    Arrive {
        shipment: ShipmentId,
    },
    Block {
        shipment: ShipmentId,
        cause: String,
    },
    Delay {
        shipment: ShipmentId,
        new_arrival: Tick,
        cause: String,
    },
    CancelShipment {
        by: AccountOwner,
        shipment: ShipmentId,
        cause: String,
    },
    /// Suspend a remote contract: release its standing holds and cancel any
    /// pending shipment, preserving the agreed terms and the earned arrears.
    Suspend {
        by: AccountOwner,
        contract: ContractId,
        cause: String,
    },
    /// Resume a suspended remote contract by re-reserving its one-period goods
    /// and wage against the currently available balances.
    Resume {
        by: AccountOwner,
        contract: ContractId,
    },
    /// Convert elapsed, uncovered periods into arrears and release standing
    /// holds, keeping the remote contract active.
    DeferPeriod {
        by: AccountOwner,
        contract: ContractId,
        cause: String,
    },
    /// Stop future supply without deleting earned arrears or payment history.
    Cancel {
        by: AccountOwner,
        contract: ContractId,
    },
    Fail {
        by: AccountOwner,
        contract: ContractId,
        cause: String,
    },
    Lose {
        shipment: ShipmentId,
        cause: String,
    },
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ContractInput {
    pub input_id: String,
    pub observed_at: Tick,
    pub source: String,
    pub proof: String,
    pub command: ContractCommand,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ContractReceipt {
    pub sequence: u64,
    pub input: ContractInput,
    pub tick: Tick,
    pub contract: Option<ContractId>,
    pub shipment: Option<ShipmentId>,
    pub ledger_ids: Vec<LedgerId>,
    pub shipment_events: Vec<ShipmentEventId>,
    pub contract_event_start: usize,
    pub contract_event_count: usize,
    /// Created standing holds, dispatched escrow, or consumed arrival escrow.
    pub reservation_ids: Vec<ReservationId>,
    pub ownership_sequence: u64,
    pub parties: Vec<(AccountId, AccountOwner)>,
    pub rules_revision: u64,
    pub ledger_before: u64,
    pub phase_history_index: usize,
}

/// Imported baseline is trusted state, not authenticated historical evidence.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ContractBootstrap {
    pub(super) tick: Tick,
    pub(super) rules_revision: u64,
    pub(super) ledger_boundary: u64,
    pub(super) contract_event_boundary: usize,
    pub(super) ownership_sequence: u64,
    pub(super) contracts: BTreeMap<ContractId, SupplyContract>,
    pub(super) reservations: BTreeMap<ReservationId, Reservation>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ContractStore {
    pub(super) bootstrap: ContractBootstrap,
    pub(super) receipts: Vec<ContractReceipt>,
}

impl ContractStore {
    pub(super) fn bootstrap(economy: &Economy, tick: Tick, rules_revision: u64) -> Self {
        let mut reservations = BTreeMap::new();
        for contract in economy.contracts.values() {
            for held in [contract.goods_reservation, contract.payment_reservation]
                .into_iter()
                .flatten()
            {
                if let Some(reservation) = economy.reservations.get(&held) {
                    reservations.insert(held, reservation.clone());
                }
            }
        }
        Self {
            bootstrap: ContractBootstrap {
                tick,
                rules_revision,
                ledger_boundary: economy.ledger.iter().map(|e| e.id.0).max().unwrap_or(0),
                contract_event_boundary: economy.contract_events.len(),
                ownership_sequence: max_ownership_sequence(economy),
                contracts: economy.contracts.clone(),
                reservations,
            },
            receipts: Vec::new(),
        }
    }
}

impl World {
    pub fn contract_receipts(&self) -> &[ContractReceipt] {
        &self.contract_journal.receipts
    }

    fn contract_target(&self, shipment: ShipmentId) -> Result<ContractTarget, WorldError> {
        const MISSING: WorldError = WorldError::InvalidReference;
        let economy = &self.economy;
        let ship = economy
            .shipments
            .get(&shipment)
            .ok_or(WorldError::Economy(EconomyError::UnknownShipment))?;
        let escrow = ship.escrow_reservation.ok_or(MISSING)?;
        let bound = economy
            .contracts
            .get(&ship.contract.ok_or(MISSING)?)
            .ok_or(MISSING)?;
        ensure(
            bound.pending_shipment == Some(shipment) && bound.payment_reservation == Some(escrow),
            WorldError::Economy(EconomyError::InvalidState),
        )?;
        let payer = economy.reservations.get(&escrow).ok_or(MISSING)?.account;
        Ok(ContractTarget {
            contract: bound.id,
            from: ship.from,
            accounts: vec![ship.from, ship.to, payer],
            escrow,
        })
    }

    /// Remote contracts due for dispatch. This query does not reserve capacity.
    pub fn due_contract_periods(&self) -> Vec<ContractId> {
        self.economy
            .contracts
            .values()
            .filter(|contract| {
                contract.active
                    && !contract.suspended
                    && contract.route.is_some()
                    && contract.pending_shipment.is_none()
                    && self
                        .tick
                        .get()
                        .checked_div(contract.period_ticks)
                        .is_some_and(|period| period >= contract.next_period)
            })
            .map(|contract| contract.id)
            .collect()
    }

    pub fn due_contract_arrivals(&self) -> Vec<ShipmentId> {
        self.economy
            .shipments
            .values()
            .filter(|shipment| {
                shipment.contract.is_some()
                    && shipment.status == ShipmentStatus::InTransit
                    && shipment.arrival_at <= self.tick
            })
            .map(|shipment| shipment.id)
            .collect()
    }

    pub fn apply_contract(&mut self, input: ContractInput) -> Result<ContractReceipt, WorldError> {
        if let Some(old) = self
            .contract_journal
            .receipts
            .iter()
            .find(|receipt| receipt.input.input_id == input.input_id)
        {
            return if old.input == input {
                Ok(old.clone())
            } else {
                Err(WorldError::ConflictingInput)
            };
        }
        self.transaction(|world| world.apply_contract_inner(input))
    }

    fn apply_contract_inner(
        &mut self,
        input: ContractInput,
    ) -> Result<ContractReceipt, WorldError> {
        ensure(
            contract_input_shape_ok(&input) && input.observed_at == self.tick,
            WorldError::InvalidObservation,
        )?;
        let tick = self.tick;
        let sequence = u64::try_from(self.contract_journal.receipts.len())
            .ok()
            .and_then(|len| len.checked_add(1))
            .ok_or(WorldError::Overflow)?;
        let ledger_before = self
            .economy
            .ledger
            .iter()
            .map(|e| e.id.0)
            .max()
            .unwrap_or(0);
        let (ledger_len, event_len, contract_event_len) = (
            self.economy.ledger.len(),
            self.economy.shipment_events.len(),
            self.economy.contract_events.len(),
        );
        let (contract, shipment, accounts, reservation_ids) = match input.command.clone() {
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
                ensure(evidence_usable(&evidence, tick), WorldError::InvalidRoute)?;
                self.ensure_controls(customer_by, &[customer, escrow])?;
                self.ensure_controls(provider_by, &[provider])?;
                let id = self
                    .economy
                    .create_remote_contract_with_claims(
                        customer,
                        provider,
                        escrow,
                        resource,
                        payment_resource,
                        quantity_per_period,
                        wage_per_period,
                        period_ticks,
                        evidence.route,
                        evidence.claims,
                        tick,
                    )
                    .map_err(WorldError::Economy)?;
                let created = self
                    .economy
                    .contracts
                    .get(&id)
                    .ok_or(WorldError::InvalidReference)?;
                let ids = [created.goods_reservation, created.payment_reservation]
                    .into_iter()
                    .flatten()
                    .collect();
                (Some(id), None, vec![customer, provider, escrow], ids)
            }
            ContractCommand::DispatchPeriod { contract, evidence } => {
                ensure(evidence_usable(&evidence, tick), WorldError::InvalidRoute)?;
                let bound = self
                    .economy
                    .contracts
                    .get(&contract)
                    .ok_or(WorldError::InvalidReference)?;
                ensure(
                    bound.active && !bound.suspended && bound.pending_shipment.is_none(),
                    WorldError::Economy(EconomyError::InvalidState),
                )?;
                ensure(
                    bound.route.as_ref() == Some(&evidence.route)
                        && bound.capacity_claims == evidence.claims,
                    WorldError::InvalidRoute,
                )?;
                let accounts = vec![
                    bound.provider,
                    bound.customer,
                    bound.payment_account.ok_or(WorldError::InvalidReference)?,
                ];
                for account in &accounts {
                    let owner = self
                        .economy
                        .account(*account)
                        .map_err(WorldError::Economy)?
                        .owner;
                    self.ensure_controls(owner, std::slice::from_ref(account))?;
                }
                let id = self
                    .economy
                    .dispatch_remote_contract_period(contract, tick)
                    .map_err(WorldError::Economy)?;
                let reservation = self
                    .economy
                    .shipments
                    .get(&id)
                    .ok_or(WorldError::InvalidReference)?
                    .escrow_reservation;
                (
                    Some(contract),
                    Some(id),
                    accounts,
                    reservation.into_iter().collect(),
                )
            }
            ContractCommand::Arrive { shipment } => {
                let target = self
                    .economy
                    .shipments
                    .get(&shipment)
                    .ok_or(WorldError::Economy(EconomyError::UnknownShipment))?;
                ensure(target.contract.is_some(), WorldError::InvalidReference)?;
                ensure(
                    target.status == ShipmentStatus::InTransit,
                    WorldError::Economy(EconomyError::InvalidState),
                )?;
                let escrow = target
                    .escrow_reservation
                    .ok_or(WorldError::InvalidReference)?;
                let held = self
                    .economy
                    .reservations
                    .get(&escrow)
                    .ok_or(WorldError::InvalidReference)?;
                let (accounts, contract) =
                    (vec![target.from, target.to, held.account], target.contract);
                self.economy
                    .arrive(shipment, tick)
                    .map_err(WorldError::Economy)?;
                (contract, Some(shipment), accounts, vec![escrow])
            }
            ContractCommand::Block { shipment, cause } => {
                let target = self.contract_target(shipment)?;
                self.economy
                    .block_shipment(shipment, tick, &cause)
                    .map_err(WorldError::Economy)?;
                target.tail(shipment, vec![])
            }
            ContractCommand::Delay {
                shipment,
                new_arrival,
                cause,
            } => {
                let target = self.contract_target(shipment)?;
                self.economy
                    .delay_shipment(shipment, new_arrival, tick, &cause)
                    .map_err(WorldError::Economy)?;
                target.tail(shipment, vec![])
            }
            ContractCommand::CancelShipment {
                by,
                shipment,
                cause,
            } => {
                let target = self.contract_target(shipment)?;
                self.ensure_controls(by, &[target.from])?;
                let escrow = vec![target.escrow];
                self.economy
                    .cancel_shipment(shipment, tick, &cause)
                    .map_err(WorldError::Economy)?;
                target.tail(shipment, escrow)
            }
            ContractCommand::Lose { shipment, cause } => {
                let target = self.contract_target(shipment)?;
                let escrow = vec![target.escrow];
                self.economy
                    .lose_shipment(shipment, tick, &cause)
                    .map_err(WorldError::Economy)?;
                target.tail(shipment, escrow)
            }
            ContractCommand::Suspend {
                by,
                contract,
                cause,
            } => {
                let (provider, customer, escrow, pending) = {
                    let bound = self
                        .economy
                        .contracts
                        .get(&contract)
                        .ok_or(WorldError::InvalidReference)?;
                    // Whole-contract controls remain a remote-contract
                    // authority; local contracts use their own Economy surface.
                    ensure(bound.route.is_some(), WorldError::InvalidReference)?;
                    ensure(
                        bound.active && !bound.suspended,
                        WorldError::Economy(EconomyError::InvalidState),
                    )?;
                    (
                        bound.provider,
                        bound.customer,
                        bound.payment_account.ok_or(WorldError::InvalidReference)?,
                        bound.pending_shipment,
                    )
                };
                self.ensure_controls(by, &[provider])?;
                let accounts = vec![provider, customer, escrow];
                // Suspension must not erase periods already earned. Cancel any
                // pending cargo first, then convert every still-uncovered due
                // period into arrears before withdrawing the line.
                let mut consumed = Vec::new();
                if let Some(shipment) = pending {
                    let escrow_hold = self
                        .economy
                        .shipments
                        .get(&shipment)
                        .and_then(|ship| ship.escrow_reservation)
                        .ok_or(WorldError::InvalidReference)?;
                    self.economy
                        .cancel_shipment(shipment, tick, &cause)
                        .map_err(WorldError::Economy)?;
                    consumed.push(escrow_hold);
                }
                // Cancellation rewrote `next_period`, `arrears` and the holds,
                // so the deferral decision reads the refreshed contract.
                let bound = self
                    .economy
                    .contracts
                    .get(&contract)
                    .ok_or(WorldError::InvalidReference)?;
                let period = tick
                    .get()
                    .checked_div(bound.period_ticks)
                    .ok_or(WorldError::Overflow)?;
                let due = period >= bound.next_period;
                let holds: Vec<ReservationId> =
                    [bound.goods_reservation, bound.payment_reservation]
                        .into_iter()
                        .flatten()
                        .collect();
                if due {
                    self.economy
                        .defer_contract_period(contract, tick, &cause)
                        .map_err(WorldError::Economy)?;
                }
                // `defer_contract_period` releases the holds itself; otherwise
                // `suspend_contract` does. Either way they are consumed once,
                // goods before payment, after any pending escrow.
                consumed.extend(holds);
                self.economy
                    .suspend_contract(contract, tick, &cause)
                    .map_err(WorldError::Economy)?;
                (Some(contract), pending, accounts, consumed)
            }
            ContractCommand::Resume { by, contract } => {
                let bound = self
                    .economy
                    .contracts
                    .get(&contract)
                    .ok_or(WorldError::InvalidReference)?;
                ensure(bound.route.is_some(), WorldError::InvalidReference)?;
                ensure(
                    bound.suspended && !bound.active,
                    WorldError::Economy(EconomyError::InvalidState),
                )?;
                self.ensure_controls(by, &[bound.provider])?;
                let accounts = vec![
                    bound.provider,
                    bound.customer,
                    bound.payment_account.ok_or(WorldError::InvalidReference)?,
                ];
                self.economy
                    .resume_contract(contract, tick)
                    .map_err(WorldError::Economy)?;
                let resumed = self
                    .economy
                    .contracts
                    .get(&contract)
                    .ok_or(WorldError::InvalidReference)?;
                let held: Vec<ReservationId> =
                    [resumed.goods_reservation, resumed.payment_reservation]
                        .into_iter()
                        .flatten()
                        .collect();
                (Some(contract), None, accounts, held)
            }
            ContractCommand::DeferPeriod {
                by,
                contract,
                cause,
            } => {
                let bound = self
                    .economy
                    .contracts
                    .get(&contract)
                    .ok_or(WorldError::InvalidReference)?;
                ensure(bound.route.is_some(), WorldError::InvalidReference)?;
                ensure(
                    bound.active && !bound.suspended && bound.pending_shipment.is_none(),
                    WorldError::Economy(EconomyError::InvalidState),
                )?;
                self.ensure_controls(by, &[bound.provider])?;
                let accounts = vec![
                    bound.provider,
                    bound.customer,
                    bound.payment_account.ok_or(WorldError::InvalidReference)?,
                ];
                let holds: Vec<ReservationId> =
                    [bound.goods_reservation, bound.payment_reservation]
                        .into_iter()
                        .flatten()
                        .collect();
                self.economy
                    .defer_contract_period(contract, tick, &cause)
                    .map_err(WorldError::Economy)?;
                (Some(contract), None, accounts, holds)
            }
            ContractCommand::Cancel { by, contract } => {
                self.terminal_contract(by, contract, "contract_cancelled", false)?
            }
            ContractCommand::Fail {
                by,
                contract,
                cause,
            } => self.terminal_contract(by, contract, &cause, true)?,
        };
        let mut parties = BTreeMap::new();
        for account in accounts {
            parties.insert(
                account,
                self.economy
                    .account(account)
                    .map_err(WorldError::Economy)?
                    .owner,
            );
        }
        let receipt = ContractReceipt {
            sequence,
            input,
            tick,
            contract,
            shipment,
            ledger_ids: self.economy.ledger[ledger_len..]
                .iter()
                .map(|entry| entry.id)
                .collect(),
            shipment_events: self.economy.shipment_events[event_len..]
                .iter()
                .map(|event| event.id)
                .collect(),
            contract_event_start: contract_event_len,
            contract_event_count: self.economy.contract_events.len() - contract_event_len,
            reservation_ids,
            ownership_sequence: max_ownership_sequence(&self.economy),
            parties: parties.into_iter().collect(),
            rules_revision: self.rules_revision,
            ledger_before,
            phase_history_index: self.institutions.history.len(),
        };
        self.institutions
            .history
            .push(contract_phase_marker(&receipt)?);
        self.contract_journal.receipts.push(receipt.clone());
        Ok(receipt)
    }

    fn terminal_contract(
        &mut self,
        by: AccountOwner,
        contract: ContractId,
        cause: &str,
        fail: bool,
    ) -> Result<ContractTail, WorldError> {
        let tick = self.tick;
        let (provider, customer, escrow, pending) = {
            let bound = self
                .economy
                .contracts
                .get(&contract)
                .ok_or(WorldError::InvalidReference)?;
            ensure(bound.route.is_some(), WorldError::InvalidReference)?;
            ensure(
                bound.active || bound.suspended,
                WorldError::Economy(EconomyError::InvalidState),
            )?;
            (
                bound.provider,
                bound.customer,
                bound.payment_account.ok_or(WorldError::InvalidReference)?,
                bound.pending_shipment,
            )
        };
        self.ensure_controls(by, &[provider])?;
        let mut consumed = Vec::new();
        if let Some(shipment) = pending {
            let escrow_hold = self
                .economy
                .shipments
                .get(&shipment)
                .and_then(|ship| ship.escrow_reservation)
                .ok_or(WorldError::InvalidReference)?;
            self.economy
                .cancel_shipment(shipment, tick, cause)
                .map_err(WorldError::Economy)?;
            consumed.push(escrow_hold);
        }
        // Cancellation rewrote the cursor and holds; suspended intervals do not
        // accrue, but every uncovered period earned while active remains owed.
        let bound = self
            .economy
            .contracts
            .get(&contract)
            .ok_or(WorldError::InvalidReference)?;
        let period = tick
            .get()
            .checked_div(bound.period_ticks)
            .ok_or(WorldError::Overflow)?;
        let due = bound.active && period >= bound.next_period;
        let holds: Vec<ReservationId> = [bound.goods_reservation, bound.payment_reservation]
            .into_iter()
            .flatten()
            .collect();
        if due {
            self.economy
                .defer_contract_period(contract, tick, cause)
                .map_err(WorldError::Economy)?;
        }
        consumed.extend(holds);
        let terminal = if fail {
            self.economy.fail_contract(contract, tick, cause)
        } else {
            self.economy.cancel_contract(contract, tick)
        };
        terminal.map_err(WorldError::Economy)?;
        Ok((
            Some(contract),
            pending,
            vec![provider, customer, escrow],
            consumed,
        ))
    }

    pub(super) fn validate_contracts(&self) -> Result<(), WorldError> {
        let boot = &self.contract_journal.bootstrap;
        let economy = &self.economy;
        let referenced = |id: ReservationId| {
            boot.contracts.values().any(|contract| {
                contract.goods_reservation == Some(id) || contract.payment_reservation == Some(id)
            })
        };
        ensure(
            boot.tick <= self.tick
                && (1..=self.rules_revision).contains(&boot.rules_revision)
                && self
                    .rule_snapshot(boot.rules_revision)
                    .is_ok_and(|snapshot| snapshot.captured_at <= boot.tick)
                && boot.ownership_sequence <= max_ownership_sequence(economy)
                && (boot.ledger_boundary == 0
                    || economy
                        .ledger
                        .iter()
                        .any(|entry| entry.id.0 == boot.ledger_boundary))
                && economy
                    .ledger
                    .iter()
                    .filter(|entry| entry.id.0 <= boot.ledger_boundary)
                    .all(|entry| entry.tick <= boot.tick)
                && economy
                    .contract_events
                    .get(..boot.contract_event_boundary)
                    .is_some_and(|events| events.iter().all(|event| event.tick <= boot.tick))
                && boot
                    .contracts
                    .keys()
                    .all(|id| economy.contracts.contains_key(id))
                && boot
                    .reservations
                    .iter()
                    .all(|(id, reservation)| referenced(*id) && *id == reservation.id),
            WorldError::InvalidConfiguration,
        )
    }
}
