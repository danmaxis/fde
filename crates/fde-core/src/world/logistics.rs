//! Receipted dispatch, delay and arrival through Economy. Validation replays
//! shipping state and checks both directions of event/ledger coverage. Imported
//! bootstrap state is trusted for internal consistency, not authenticated.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Bound;

use fde_types::{Quantity, ResourceId, Tick};
use serde::{Deserialize, Serialize};

mod capacity_replay;
mod contract_replay;
use super::capacity::CAPACITY_PHASE_PREFIX;
use super::contracts::{CONTRACT_PHASE_PREFIX, ContractBootstrap, ContractReceipt};
use super::{RouteAvailability, World, WorldError};
use crate::economy::{
    AccountId, AccountOwner, CapacityClaim, CapacityPool, CapacityPoolId, DeliveryTrust, Economy,
    EconomyError, LedgerEntry, LedgerId, LedgerMovement, RiskExposure, RouteSummary, Shipment,
    ShipmentEvent, ShipmentEventId, ShipmentEventKind, ShipmentId, ShipmentStatus,
    TariffSettlement,
};
use crate::people::LifeState;
use contract_replay::ContractReplayState;

const PHASE_PREFIX: &str = "world_logistics_phase:";

/// An independent phase witness, not an authenticated receipt copy.
fn phase_marker(r: &LogisticsReceipt) -> Result<String, WorldError> {
    let phase = (
        r.sequence,
        r.tick,
        r.ownership_sequence,
        r.ledger_before,
        r.rules_revision,
    );
    serde_json::to_string(&phase)
        .map(|json| format!("{PHASE_PREFIX}{json}"))
        .map_err(|_| WorldError::InvalidReceipt)
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct RouteEvidence {
    pub route: RouteSummary,
    pub claims: Vec<CapacityClaim>,
    pub availability: RouteAvailability,
    pub expires_at: Tick,
}

/// `by` asserts control of the source and tariff payer; it is not authentication.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LogisticsCommand {
    Dispatch {
        by: AccountOwner,
        from: AccountId,
        to: AccountId,
        resource: ResourceId,
        quantity: Quantity,
        evidence: RouteEvidence,
        tariff: TariffSettlement,
    },
    Arrive {
        shipment: ShipmentId,
    },
    Delay {
        shipment: ShipmentId,
        new_arrival: Tick,
        cause: String,
    },
    Block {
        shipment: ShipmentId,
        cause: String,
    },
    Divert {
        by: AccountOwner,
        shipment: ShipmentId,
        to: AccountId,
        evidence: RouteEvidence,
        tariff: TariffSettlement,
    },
    ResumeDiverted {
        shipment: ShipmentId,
        cause: String,
    },
    Cancel {
        by: AccountOwner,
        shipment: ShipmentId,
        cause: String,
    },
    Lose {
        shipment: ShipmentId,
        cause: String,
    },
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct LogisticsInput {
    pub input_id: String,
    pub observed_at: Tick,
    pub source: String,
    pub proof: String,
    pub command: LogisticsCommand,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct LogisticsReceipt {
    pub sequence: u64,
    pub input: LogisticsInput,
    pub tick: Tick,
    pub shipment: ShipmentId,
    pub ledger_ids: Vec<LedgerId>,
    pub shipment_events: Vec<ShipmentEventId>,
    pub ownership_sequence: u64,
    /// Distinct touched accounts in ID order, with historical owners.
    pub parties: Vec<(AccountId, AccountOwner)>,
    pub rules_revision: u64,
    /// Ledger tail before execution, including ledger-free delay commands.
    pub ledger_before: u64,
    /// Independent ordering witness in the append-only institutional history.
    pub phase_history_index: usize,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LogisticsBootstrap {
    tick: Tick,
    rules_revision: u64,
    ledger_boundary: u64,
    event_boundary: u64,
    ownership_sequence: u64,
    shipments: BTreeMap<ShipmentId, Shipment>,
    delivery_trust: Vec<DeliveryTrust>,
    risk_exposures: Vec<RiskExposure>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LogisticsStore {
    bootstrap: LogisticsBootstrap,
    receipts: Vec<LogisticsReceipt>,
    /// ADR-0007: receipts a checkpoint folded into the baseline.
    #[serde(default, skip_serializing_if = "is_zero")]
    folded: u64,
    /// History index of the last folded logistics or contract phase marker.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_phase: Option<usize>,
}

pub(super) fn is_zero(count: &u64) -> bool {
    *count == 0
}

/// What one checkpoint took out of the contract journal and the logistics
/// store: the receipts, and the baselines they were replayed from.
pub(super) struct FoldedLogistics {
    pub(super) contract_receipts: Vec<ContractReceipt>,
    pub(super) logistics_receipts: Vec<LogisticsReceipt>,
    pub(super) contract_bootstrap: Option<ContractBootstrap>,
    pub(super) logistics_bootstrap: Option<LogisticsBootstrap>,
}

impl LogisticsStore {
    pub(super) fn bootstrap(economy: &Economy, tick: Tick, rules_revision: u64) -> Self {
        Self {
            bootstrap: LogisticsBootstrap {
                tick,
                rules_revision,
                ledger_boundary: economy.max_ledger_id().0,
                event_boundary: economy
                    .shipment_events
                    .iter()
                    .map(|e| e.id.0)
                    .max()
                    .unwrap_or(0),
                ownership_sequence: max_ownership_sequence(economy),
                shipments: economy.shipments.clone(),
                delivery_trust: economy.delivery_trust.clone(),
                risk_exposures: economy.risk_exposures.clone(),
            },
            receipts: Vec::new(),
            folded: 0,
            last_phase: None,
        }
    }
}

pub(super) fn max_ownership_sequence(economy: &Economy) -> u64 {
    economy
        .ownership_history
        .values()
        .flatten()
        .map(|e| e.sequence)
        .max()
        .unwrap_or(0)
}

pub(super) fn well_formed(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 256
        && text.trim() == text
        && !text.chars().any(char::is_control)
}

fn input_shape_ok(input: &LogisticsInput) -> bool {
    [&input.input_id, &input.source, &input.proof]
        .into_iter()
        .all(|t| well_formed(t))
        && match &input.command {
            LogisticsCommand::Delay { cause, .. }
            | LogisticsCommand::Block { cause, .. }
            | LogisticsCommand::ResumeDiverted { cause, .. }
            | LogisticsCommand::Cancel { cause, .. }
            | LogisticsCommand::Lose { cause, .. } => well_formed(cause),
            LogisticsCommand::Dispatch { quantity, .. } => *quantity > Quantity::ZERO,
            LogisticsCommand::Arrive { .. } | LogisticsCommand::Divert { .. } => true,
        }
}

pub(super) fn ensure(ok: bool, error: WorldError) -> Result<(), WorldError> {
    if ok { Ok(()) } else { Err(error) }
}

fn require(ok: bool) -> Result<(), WorldError> {
    ensure(ok, WorldError::InvalidReceipt)
}

pub(super) fn evidence_usable(evidence: &RouteEvidence, tick: Tick) -> bool {
    evidence.availability == RouteAvailability::Open && evidence.expires_at >= tick
}

fn is_active(status: ShipmentStatus) -> bool {
    matches!(
        status,
        ShipmentStatus::InTransit | ShipmentStatus::Blocked | ShipmentStatus::Diverted
    )
}

fn status_matches(status: ShipmentStatus, last: ShipmentEventKind) -> bool {
    use ShipmentEventKind as Kind;
    match status {
        ShipmentStatus::InTransit => {
            matches!(last, Kind::Dispatched | Kind::Resumed | Kind::Delayed)
        }
        ShipmentStatus::Blocked => last == Kind::Blocked,
        ShipmentStatus::Delivered => last == Kind::Arrived,
        ShipmentStatus::Lost => last == Kind::Lost,
        ShipmentStatus::Diverted => last == Kind::Diverted,
        ShipmentStatus::Cancelled => last == Kind::Cancelled,
    }
}

/// Mirrors Economy's delivery score without floating point.
fn record_delivery(
    trust: &mut Vec<DeliveryTrust>,
    provider: AccountId,
    customer: AccountId,
    success: bool,
) -> Option<()> {
    let index = trust
        .iter()
        .position(|t| t.provider == provider && t.customer == customer)
        .unwrap_or(trust.len());
    if index == trust.len() {
        trust.push(DeliveryTrust {
            provider,
            customer,
            successful: 0,
            failed: 0,
            score: 500,
        });
    }
    let entry = trust.get_mut(index)?;
    let count = if success {
        &mut entry.successful
    } else {
        &mut entry.failed
    };
    *count = count.checked_add(1)?;
    let total = entry.successful.checked_add(entry.failed)?;
    entry.score = u16::try_from(u128::from(entry.successful) * 1000 / u128::from(total)).ok()?;
    Some(())
}

fn created_by(world: &World, account: AccountId, sequence: u64) -> bool {
    world
        .economy
        .ownership_history
        .get(&account)
        .and_then(|h| h.first())
        .is_some_and(|event| event.sequence <= sequence)
}

const ACTIVE: [ShipmentStatus; 3] = [
    ShipmentStatus::InTransit,
    ShipmentStatus::Blocked,
    ShipmentStatus::Diverted,
];

fn exposure(
    world: &World,
    shipment: ShipmentId,
    route: &RouteSummary,
    sequence: u64,
) -> RiskExposure {
    RiskExposure {
        shipment,
        affected_accounts: world
            .economy
            .accounts
            .values()
            .filter(|a| {
                a.location.is_some_and(|l| route.locations.contains(&l))
                    && created_by(world, a.id, sequence)
            })
            .map(|a| a.id)
            .collect(),
        risk: route.risk,
        realized_loss: false,
    }
}

impl World {
    pub fn logistics_receipts(&self) -> &[LogisticsReceipt] {
        &self.logistics.receipts
    }

    /// Commandable in-transit shipments, in stable ID order. No mutation.
    pub fn due_shipments(&self) -> Vec<ShipmentId> {
        self.economy
            .shipments
            .values()
            .filter(|s| {
                s.contract.is_none()
                    && s.status == ShipmentStatus::InTransit
                    && s.arrival_at <= self.tick
            })
            .map(|s| s.id)
            .collect()
    }

    pub fn apply_logistics(
        &mut self,
        input: LogisticsInput,
    ) -> Result<LogisticsReceipt, WorldError> {
        if let Some(old) = self
            .logistics
            .receipts
            .iter()
            .find(|r| r.input.input_id == input.input_id)
        {
            return if old.input == input {
                Ok(old.clone())
            } else {
                Err(WorldError::ConflictingInput)
            };
        }
        // ADR-0007: a resend from before the checkpoint boundary can no
        // longer be answered from its receipt, so it is refused, never redone.
        if self
            .checkpoint
            .as_ref()
            .is_some_and(|record| input.observed_at <= record.through_tick)
        {
            return Err(WorldError::ConflictingInput);
        }
        self.transaction(|world| world.apply_logistics_inner(input))
    }

    fn apply_logistics_inner(
        &mut self,
        input: LogisticsInput,
    ) -> Result<LogisticsReceipt, WorldError> {
        ensure(
            input_shape_ok(&input) && input.observed_at == self.tick,
            WorldError::InvalidObservation,
        )?;
        let tick = self.tick;
        let sequence = u64::try_from(self.logistics.receipts.len())
            .ok()
            .and_then(|len| len.checked_add(self.logistics.folded))
            .and_then(|len| len.checked_add(1))
            .ok_or(WorldError::Overflow)?;
        let ledger_before = self.economy.max_ledger_id().0;
        let (ledger_len, event_len) = (
            self.economy.ledger.len(),
            self.economy.shipment_events.len(),
        );
        let (shipment, accounts) = match input.command.clone() {
            LogisticsCommand::Dispatch {
                by,
                from,
                to,
                resource,
                quantity,
                evidence,
                tariff,
            } => {
                ensure(evidence_usable(&evidence, tick), WorldError::InvalidRoute)?;
                self.ensure_controls(by, &[from, tariff.payer])?;
                let id = self
                    .economy
                    .dispatch_with_claims(
                        from,
                        to,
                        resource,
                        quantity,
                        evidence.route,
                        tariff,
                        evidence.claims,
                        tick,
                    )
                    .map_err(WorldError::Economy)?;
                (id, vec![from, to, tariff.payer, tariff.recipient])
            }
            LogisticsCommand::Arrive { shipment } => {
                let target = self.logistics_target(shipment)?;
                ensure(
                    target.status == ShipmentStatus::InTransit,
                    WorldError::Economy(EconomyError::InvalidState),
                )?;
                let accounts = vec![target.from, target.to];
                self.economy
                    .arrive(shipment, tick)
                    .map_err(WorldError::Economy)?;
                (shipment, accounts)
            }
            LogisticsCommand::Delay {
                shipment,
                new_arrival,
                cause,
            } => {
                let target = self.logistics_target(shipment)?;
                let accounts = vec![target.from, target.to];
                self.economy
                    .delay_shipment(shipment, new_arrival, tick, &cause)
                    .map_err(WorldError::Economy)?;
                (shipment, accounts)
            }
            LogisticsCommand::Block { shipment, cause } => {
                let target = self.logistics_target(shipment)?;
                let accounts = vec![target.from, target.to];
                self.economy
                    .block_shipment(shipment, tick, &cause)
                    .map_err(WorldError::Economy)?;
                (shipment, accounts)
            }
            LogisticsCommand::Divert {
                by,
                shipment,
                to,
                evidence,
                tariff,
            } => {
                let from = self.logistics_target(shipment)?.from;
                ensure(evidence_usable(&evidence, tick), WorldError::InvalidRoute)?;
                ensure(to != from, WorldError::Economy(EconomyError::SameAccount))?;
                self.ensure_controls(by, &[from, tariff.payer])?;
                self.economy
                    .divert_shipment_with_claims(
                        shipment,
                        to,
                        evidence.route,
                        tariff,
                        evidence.claims,
                        tick,
                    )
                    .map_err(WorldError::Economy)?;
                (shipment, vec![from, to, tariff.payer, tariff.recipient])
            }
            LogisticsCommand::ResumeDiverted { shipment, cause } => {
                let target = self.logistics_target(shipment)?;
                let accounts = vec![target.from, target.to];
                self.economy
                    .resume_diverted(shipment, tick, &cause)
                    .map_err(WorldError::Economy)?;
                (shipment, accounts)
            }
            LogisticsCommand::Cancel {
                by,
                shipment,
                cause,
            } => {
                let target = self.logistics_target(shipment)?;
                let accounts = vec![target.from, target.to];
                self.ensure_controls(by, &accounts[..1])?;
                self.economy
                    .cancel_shipment(shipment, tick, &cause)
                    .map_err(WorldError::Economy)?;
                (shipment, accounts)
            }
            LogisticsCommand::Lose { shipment, cause } => {
                let target = self.logistics_target(shipment)?;
                let accounts = vec![target.from, target.to];
                self.economy
                    .lose_shipment(shipment, tick, &cause)
                    .map_err(WorldError::Economy)?;
                (shipment, accounts)
            }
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
        let receipt = LogisticsReceipt {
            sequence,
            input,
            tick,
            shipment,
            ledger_ids: self.economy.ledger[ledger_len..]
                .iter()
                .map(|e| e.id)
                .collect(),
            shipment_events: self.economy.shipment_events[event_len..]
                .iter()
                .map(|e| e.id)
                .collect(),
            ownership_sequence: max_ownership_sequence(&self.economy),
            parties: parties.into_iter().collect(),
            rules_revision: self.rules_revision,
            ledger_before,
            phase_history_index: self.institutions.history.len(),
        };
        self.institutions.history.push(phase_marker(&receipt)?);
        self.logistics.receipts.push(receipt.clone());
        Ok(receipt)
    }

    fn logistics_target(&self, id: ShipmentId) -> Result<&Shipment, WorldError> {
        let shipment = self
            .economy
            .shipments
            .get(&id)
            .ok_or(WorldError::Economy(EconomyError::UnknownShipment))?;
        ensure(shipment.contract.is_none(), WorldError::InvalidReference)?;
        Ok(shipment)
    }

    pub(super) fn ensure_controls(
        &self,
        by: AccountOwner,
        accounts: &[AccountId],
    ) -> Result<(), WorldError> {
        for account in accounts {
            let owner = self
                .economy
                .account(*account)
                .map_err(WorldError::Economy)?
                .owner;
            ensure(
                owner == by && self.logistics_owner_is_active(owner),
                WorldError::InvalidReference,
            )?;
        }
        Ok(())
    }

    // Liveness gates new orders, not the arrival of goods already in transit.
    fn logistics_owner_is_active(&self, owner: AccountOwner) -> bool {
        match owner {
            AccountOwner::Person(id) => self
                .people
                .get(&id)
                .is_some_and(|p| p.life == LifeState::Alive),
            AccountOwner::Organization(id) => self
                .institutions
                .organizations
                .get(&id)
                .is_some_and(|o| !o.dissolved),
        }
    }

    pub(super) fn validate_logistics(&self) -> Result<(), WorldError> {
        self.validate_capacity_bootstrap()?;
        self.validate_logistics_bootstrap()?;
        self.validate_logistics_fold()?;
        self.replay_logistics(
            &self.logistics.receipts,
            self.contract_receipts(),
            self.capacity_receipts(),
        )?
        .finish()
    }

    /// ADR-0007: the folded counts, the last folded phase and the checkpoint
    /// boundary agree with each other and with the kept receipts.
    fn validate_logistics_fold(&self) -> Result<(), WorldError> {
        let store = &self.logistics;
        let folded = store.folded > 0 || self.contract_journal.folded > 0;
        let through = self.checkpoint.as_ref().map(|record| record.through_tick);
        let marker = |at: usize| {
            self.institutions.history.get(at).is_some_and(|entry| {
                entry.starts_with(PHASE_PREFIX) || entry.starts_with(CONTRACT_PHASE_PREFIX)
            })
        };
        ensure(
            folded == store.last_phase.is_some()
                && store.last_phase.is_none_or(marker)
                && (!folded
                    || through.is_some_and(|through| {
                        store.bootstrap.tick <= through
                            && self.contract_journal.bootstrap.tick <= through
                    }))
                && through.is_none_or(|through| {
                    store.receipts.first().is_none_or(|r| r.tick > through)
                        && self
                            .contract_receipts()
                            .first()
                            .is_none_or(|r| r.tick > through)
                }),
            WorldError::InvalidConfiguration,
        )
    }

    /// ADR-0007: move the baselines of the contract journal and the logistics
    /// store to `through` and take out the receipts they then cover. Both
    /// stores are replayed in one walk, so they move together.
    pub(super) fn fold_logistics(&mut self, through: Tick) -> Result<FoldedLogistics, WorldError> {
        let plain = self
            .logistics
            .receipts
            .partition_point(|receipt| receipt.tick <= through);
        let contracts = self
            .contract_journal
            .receipts
            .partition_point(|receipt| receipt.tick <= through);
        if plain == 0 && contracts == 0 {
            return Ok(FoldedLogistics {
                contract_receipts: Vec::new(),
                logistics_receipts: Vec::new(),
                contract_bootstrap: None,
                logistics_bootstrap: None,
            });
        }
        let replay = self.replay_logistics(
            &self.logistics.receipts[..plain],
            &self.contract_journal.receipts[..contracts],
            &[],
        )?;
        let floor = replay.floor;
        let last_phase = replay.phase_last;
        let (held_contracts, reservations, cursor) = replay.contract_state.into_baseline();
        let old = &self.contract_journal.bootstrap;
        // A hold no contract at the boundary answers for has no baseline form.
        ensure(
            reservations.keys().all(|id| {
                held_contracts.values().any(|contract| {
                    contract.goods_reservation == Some(*id)
                        || contract.payment_reservation == Some(*id)
                })
            }),
            WorldError::ConfigurationLocked,
        )?;
        let contract_bootstrap = ContractBootstrap {
            tick: through,
            rules_revision: floor.revision.max(old.rules_revision),
            ledger_boundary: old.ledger_boundary,
            contract_event_boundary: cursor,
            ownership_sequence: floor.ownership.max(old.ownership_sequence),
            contracts: held_contracts,
            reservations,
            imported_local_holds: old.imported_local_holds.clone(),
        };
        let logistics_bootstrap = LogisticsBootstrap {
            tick: through,
            rules_revision: floor.revision,
            ledger_boundary: self.logistics.bootstrap.ledger_boundary,
            event_boundary: floor.event,
            ownership_sequence: floor.ownership,
            shipments: replay.shipments,
            delivery_trust: replay.trust,
            risk_exposures: replay.exposures,
        };
        let count = |total: u64, rows: usize| {
            u64::try_from(rows)
                .ok()
                .and_then(|rows| total.checked_add(rows))
                .ok_or(WorldError::Overflow)
        };
        self.logistics.folded = count(self.logistics.folded, plain)?;
        self.contract_journal.folded = count(self.contract_journal.folded, contracts)?;
        self.logistics.last_phase = last_phase;
        Ok(FoldedLogistics {
            contract_receipts: self.contract_journal.receipts.drain(..contracts).collect(),
            logistics_receipts: self.logistics.receipts.drain(..plain).collect(),
            contract_bootstrap: Some(std::mem::replace(
                &mut self.contract_journal.bootstrap,
                contract_bootstrap,
            )),
            logistics_bootstrap: Some(std::mem::replace(
                &mut self.logistics.bootstrap,
                logistics_bootstrap,
            )),
        })
    }

    /// Rows the logistics store has folded so far.
    pub(super) fn logistics_folded(&self) -> u64 {
        self.logistics.folded
    }

    fn replay_logistics<'a>(
        &'a self,
        plain: &'a [LogisticsReceipt],
        contracts: &'a [ContractReceipt],
        pools: &'a [super::capacity::CapacityReceipt],
    ) -> Result<Replay<'a>, WorldError> {
        let mut replay = Replay::new(self);
        let mut plain = plain.iter().enumerate().peekable();
        let mut contracts = contracts.iter().enumerate().peekable();
        let mut pools = pools.iter().enumerate().peekable();
        loop {
            let heads = [
                plain.peek().map(|(_, r)| r.phase_history_index),
                contracts.peek().map(|(_, r)| r.phase_history_index),
                pools.peek().map(|(_, r)| r.phase_history_index),
            ];
            let Some((next, _)) = heads
                .iter()
                .enumerate()
                .filter_map(|(kind, at)| at.map(|at| (kind, at)))
                .min_by_key(|(_, at)| *at)
            else {
                break;
            };
            match next {
                0 => {
                    let (index, receipt) = plain.next().ok_or(WorldError::InvalidReceipt)?;
                    replay.receipt(index, receipt)?;
                }
                1 => {
                    let (index, receipt) = contracts.next().ok_or(WorldError::InvalidReceipt)?;
                    replay.contract_receipt(index, receipt)?;
                }
                _ => {
                    let (index, receipt) = pools.next().ok_or(WorldError::InvalidReceipt)?;
                    replay.capacity_receipt(index, receipt)?;
                }
            }
        }
        Ok(replay)
    }

    fn validate_logistics_bootstrap(&self) -> Result<(), WorldError> {
        let boot = &self.logistics.bootstrap;
        let economy = &self.economy;
        let first = self
            .rules_history
            .first()
            .ok_or(WorldError::InvalidConfiguration)?;
        let mut head: Vec<&ShipmentEvent> = economy
            .shipment_events
            .iter()
            .filter(|event| event.id.0 <= boot.event_boundary)
            .collect();
        head.sort_by_key(|event| event.id);
        let mut by_shipment = BTreeMap::<ShipmentId, Vec<&ShipmentEvent>>::new();
        for event in &head {
            by_shipment.entry(event.shipment).or_default().push(event);
        }
        let tariff_ledger: BTreeMap<&str, u64> = economy
            .ledger
            .iter()
            .filter(|e| e.operation == "transfer" && e.cause.starts_with("shipment_tariff:"))
            .map(|e| (e.cause.as_str(), e.id.0))
            .collect();
        let shipments_ok = by_shipment.keys().all(|id| boot.shipments.contains_key(id))
            && boot.shipments.iter().all(|(id, s)| {
                let events = by_shipment.get(id).map(Vec::as_slice).unwrap_or_default();
                s.id == *id
                    && s.dispatched_at <= boot.tick
                    && economy.accounts.contains_key(&s.from)
                    && economy.accounts.contains_key(&s.to)
                    && events
                        .first()
                        .is_some_and(|e| e.kind == ShipmentEventKind::Dispatched)
                    && events
                        .last()
                        .is_some_and(|e| status_matches(s.status, e.kind))
                    && s.tariffs.iter().enumerate().all(|(index, tariff)| {
                        let cause = format!("shipment_tariff:{}:{index}", id.0);
                        tariff.amount == Quantity::ZERO
                            || tariff_ledger
                                .get(cause.as_str())
                                .is_some_and(|ledger| *ledger <= boot.ledger_boundary)
                    })
            });
        ensure(
            boot.tick <= self.tick
                && (1..=self.rules_revision).contains(&boot.rules_revision)
                && self
                    .rule_snapshot(boot.rules_revision)
                    .is_ok_and(|s| s.captured_at <= boot.tick)
                && first.ledger_boundary <= boot.ledger_boundary
                // ADR-0007: a folded import boundary row was proven when it
                // left the ledger.
                && (boot.ledger_boundary == 0
                    || self.ledger_folded_through(boot.ledger_boundary)
                    || economy
                        .ledger
                        .iter()
                        .any(|e| e.id.0 == boot.ledger_boundary))
                && economy
                    .ledger
                    .iter()
                    .filter(|e| e.id.0 <= boot.ledger_boundary)
                    .all(|e| e.tick <= boot.tick)
                && head.last().map_or(0, |e| e.id.0) == boot.event_boundary
                && head.iter().all(|e| e.tick <= boot.tick)
                && boot.ownership_sequence <= max_ownership_sequence(economy)
                && shipments_ok
                && boot
                    .risk_exposures
                    .iter()
                    .all(|x| boot.shipments.contains_key(&x.shipment) && x.risk <= 1000)
                && boot.delivery_trust.iter().all(|t| {
                    t.provider != t.customer
                        && economy.accounts.contains_key(&t.provider)
                        && economy.accounts.contains_key(&t.customer)
                }),
            WorldError::InvalidConfiguration,
        )
    }
}

#[derive(Clone, Copy)]
struct Floor {
    tick: Tick,
    ownership: u64,
    ledger: u64,
    event: u64,
    revision: u64,
}

struct Spec {
    resource: ResourceId,
    quantity: Quantity,
    from: AccountId,
    to: Option<AccountId>,
    cause: String,
    operation: &'static str,
    movement: LedgerMovement,
}

impl Spec {
    fn matches(&self, entry: &LedgerEntry, tick: Tick) -> bool {
        entry.tick == tick
            && entry.resource == self.resource
            && entry.quantity == self.quantity
            && entry.from == Some(self.from)
            && entry.to == self.to
            && entry.cause == self.cause
            && entry.operation == self.operation
            && entry.movement == self.movement
    }
}

struct Outcome {
    accounts: Vec<AccountId>,
    ledger: Vec<Spec>,
    kind: ShipmentEventKind,
    cause: String,
}

struct Replay<'a> {
    world: &'a World,
    ledger: BTreeMap<u64, &'a LedgerEntry>,
    ledger_tail: u64,
    events: BTreeMap<u64, &'a ShipmentEvent>,
    ownership: Vec<(u64, Tick, u64)>,
    shipments: BTreeMap<ShipmentId, Shipment>,
    last_event: BTreeMap<ShipmentId, Tick>,
    trust: Vec<DeliveryTrust>,
    exposures: Vec<RiskExposure>,
    claimed_ledger: BTreeSet<u64>,
    claimed_events: BTreeSet<u64>,
    input_ids: BTreeSet<(bool, &'a str)>,
    contract_state: ContractReplayState,
    pools: BTreeMap<CapacityPoolId, CapacityPool>,
    capacity_ids: BTreeSet<&'a str>,
    capacity_phases: BTreeSet<usize>,
    phase_last: Option<usize>,
    phases: BTreeSet<usize>,
    floor: Floor,
}

impl<'a> Replay<'a> {
    fn new(world: &'a World) -> Self {
        let boot = &world.logistics.bootstrap;
        let economy = &world.economy;
        let mut last_event = BTreeMap::<ShipmentId, Tick>::new();
        for event in economy
            .shipment_events
            .iter()
            .filter(|e| e.id.0 <= boot.event_boundary)
        {
            let at = last_event.entry(event.shipment).or_insert(event.tick);
            *at = (*at).max(event.tick);
        }
        let mut ownership: Vec<(u64, Tick, u64)> = economy
            .ownership_history
            .values()
            .flatten()
            .map(|e| (e.sequence, e.tick, e.ledger_boundary.0))
            .collect();
        ownership.sort_unstable();
        Self {
            world,
            ledger: economy
                .ledger
                .iter()
                .filter(|e| e.id.0 > boot.ledger_boundary)
                .map(|e| (e.id.0, e))
                .collect(),
            ledger_tail: economy.max_ledger_id().0,
            events: economy
                .shipment_events
                .iter()
                .filter(|e| e.id.0 > boot.event_boundary)
                .map(|e| (e.id.0, e))
                .collect(),
            ownership,
            shipments: boot.shipments.clone(),
            last_event,
            trust: boot.delivery_trust.clone(),
            exposures: boot.risk_exposures.clone(),
            claimed_ledger: BTreeSet::new(),
            claimed_events: BTreeSet::new(),
            input_ids: BTreeSet::new(),
            contract_state: ContractReplayState::new(world),
            pools: world.capacity_journal.bootstrap_pools.clone(),
            capacity_ids: BTreeSet::new(),
            capacity_phases: BTreeSet::new(),
            phase_last: world.logistics.last_phase,
            phases: BTreeSet::new(),
            floor: Floor {
                tick: boot.tick,
                ownership: boot.ownership_sequence,
                ledger: boot.ledger_boundary,
                event: boot.event_boundary,
                revision: boot.rules_revision,
            },
        }
    }

    fn owner(&self, account: AccountId, sequence: u64) -> Result<AccountOwner, WorldError> {
        self.world
            .owner_at_sequence(account, sequence)
            .map_err(|_| WorldError::InvalidReceipt)
    }

    fn ownership_fits(&self, sequence: u64, tick: Tick, before: u64, after: u64) -> bool {
        let split = self.ownership.partition_point(|event| event.0 <= sequence);
        let earlier = split.checked_sub(1).and_then(|i| self.ownership.get(i));
        earlier.is_none_or(|e| e.1 <= tick && e.2 <= before)
            && self
                .ownership
                .get(split)
                .is_none_or(|e| e.1 >= tick && e.2 >= after)
    }

    fn route_fits(
        &self,
        route: &RouteSummary,
        resource: ResourceId,
        quantity: Quantity,
        except: Option<ShipmentId>,
    ) -> bool {
        self.shipments
            .values()
            .filter(|s| {
                Some(s.id) != except
                    && is_active(s.status)
                    && s.route == route.locations
                    && s.resource == resource
            })
            .try_fold(quantity.scaled(), |sum, s| {
                (s.route_capacity == route.capacity)
                    .then(|| sum.checked_add(s.quantity.scaled()))
                    .flatten()
            })
            .is_some_and(|load| load <= route.capacity.scaled())
    }

    fn claims_fit(&self, claims: &[CapacityClaim], except: Option<ShipmentId>) -> bool {
        let pools = &self.pools;
        // Duplicate claims are allowed when their combined load fits.
        let mut load = BTreeMap::new();
        for claim in claims {
            let valid = claim.normalized_quantity > Quantity::ZERO
                && pools
                    .get(&claim.pool)
                    .is_some_and(|pool| claim.unit_profile == pool.unit_profile);
            let slot = load.entry(claim.pool).or_insert(0_i64);
            match slot.checked_add(claim.normalized_quantity.scaled()) {
                Some(sum) if valid => *slot = sum,
                _ => return false,
            }
        }
        for held in self
            .shipments
            .values()
            .filter(|s| Some(s.id) != except && is_active(s.status))
            .flat_map(|s| &s.capacity_claims)
        {
            if let Some(slot) = load.get_mut(&held.pool) {
                match slot.checked_add(held.normalized_quantity.scaled()) {
                    Some(sum) => *slot = sum,
                    None => return false,
                }
            }
        }
        load.iter().all(|(id, sum)| {
            pools
                .get(id)
                .is_some_and(|pool| *sum <= pool.capacity.scaled())
        })
    }

    fn receipt(&mut self, index: usize, r: &'a LogisticsReceipt) -> Result<(), WorldError> {
        let world = self.world;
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
            .and_then(|i| i.checked_add(world.logistics.folded))
            .and_then(|i| i.checked_add(1));
        require(
            sequence == Some(r.sequence)
                && input_shape_ok(&r.input)
                && self.input_ids.insert((false, r.input.input_id.as_str()))
                && r.input.observed_at == r.tick
                && (floor.tick..=world.tick).contains(&r.tick)
                && (floor.revision..=world.rules_revision).contains(&r.rules_revision)
                && snapshot.captured_at <= r.tick
                && next_capture.is_none_or(|at| r.tick <= at)
                && (floor.ownership..=self.ownership.last().map_or(0, |e| e.0))
                    .contains(&r.ownership_sequence)
                && (floor.ledger..=self.ledger_tail).contains(&r.ledger_before),
        )?;
        let at = r.phase_history_index;
        require(
            self.phase_last.is_none_or(|last| at > last)
                && world.institutions.history.get(at) == Some(&phase_marker(r)?),
        )?;
        let out = self.command(r)?;
        let claimed: Vec<u64> = r.ledger_ids.iter().map(|id| id.0).collect();
        let after = claimed.last().copied().unwrap_or(r.ledger_before);
        require(
            claimed.len() == out.ledger.len()
                && claimed.first().is_none_or(|first| *first > r.ledger_before)
                && claimed.windows(2).all(|pair| pair[0] < pair[1])
                && claimed.iter().zip(&out.ledger).all(|(id, spec)| {
                    self.ledger
                        .get(id)
                        .is_some_and(|entry| spec.matches(entry, r.tick))
                })
                && (claimed.is_empty()
                    || self
                        .ledger
                        .range((Bound::Excluded(r.ledger_before), Bound::Included(after)))
                        .map(|(id, _)| *id)
                        .eq(claimed.iter().copied())),
        )?;
        let event_id = match r.shipment_events.as_slice() {
            [id] if id.0 > floor.event => id.0,
            _ => return Err(WorldError::InvalidReceipt),
        };
        let mut parties = BTreeMap::new();
        for account in &out.accounts {
            parties.insert(*account, self.owner(*account, r.ownership_sequence)?);
        }
        require(
            parties.into_iter().collect::<Vec<_>>() == r.parties
                && self.events.get(&event_id).is_some_and(|e| {
                    e.shipment == r.shipment
                        && e.tick == r.tick
                        && e.kind == out.kind
                        && e.cause == out.cause
                })
                && self.ownership_fits(r.ownership_sequence, r.tick, r.ledger_before, after),
        )?;
        self.claimed_ledger.extend(claimed.iter().copied());
        self.claimed_events.insert(event_id);
        self.floor = Floor {
            tick: r.tick,
            ownership: r.ownership_sequence,
            ledger: after,
            event: event_id,
            revision: r.rules_revision,
        };
        self.phase_last = Some(at);
        self.phases.insert(at);
        Ok(())
    }

    fn command(&mut self, r: &LogisticsReceipt) -> Result<Outcome, WorldError> {
        let world = self.world;
        let (tick, seq) = (r.tick, r.ownership_sequence);
        match &r.input.command {
            LogisticsCommand::Dispatch {
                by,
                from,
                to,
                resource,
                quantity,
                evidence,
                tariff,
            } => {
                let route = &evidence.route;
                let accounts = &world.economy.accounts;
                let arrival_at = tick
                    .checked_add(route.duration)
                    .ok_or(WorldError::InvalidReceipt)?;
                require(
                    evidence_usable(evidence, tick)
                        && from != to
                        && r.shipment.0 > self.shipments.keys().next_back().map_or(0, |id| id.0)
                        && route.locations.len() >= 2
                        && route.duration > 0
                        && route.capacity >= *quantity
                        && route.risk <= route.maximum_accepted_risk
                        && route.maximum_accepted_risk <= 1000
                        && accounts
                            .get(from)
                            .is_some_and(|a| a.location == route.locations.first().copied())
                        && accounts
                            .get(to)
                            .is_some_and(|a| a.location == route.locations.last().copied())
                        && self.route_fits(route, *resource, *quantity, None)
                        && self.claims_fit(&evidence.claims, None)
                        && self.owner(*from, seq)? == *by
                        && self.owner(tariff.payer, seq)? == *by,
                )?;
                self.shipments.insert(
                    r.shipment,
                    Shipment {
                        id: r.shipment,
                        from: *from,
                        to: *to,
                        resource: *resource,
                        quantity: *quantity,
                        tariffs: vec![*tariff],
                        dispatched_at: tick,
                        arrival_at,
                        route: route.locations.clone(),
                        route_risk: route.risk,
                        maximum_accepted_risk: route.maximum_accepted_risk,
                        route_capacity: route.capacity,
                        capacity_claims: evidence.claims.clone(),
                        contract: None,
                        contract_period: None,
                        contract_period_count: None,
                        escrow_reservation: None,
                        status: ShipmentStatus::InTransit,
                    },
                );
                self.exposures.push(exposure(world, r.shipment, route, seq));
                self.last_event.insert(r.shipment, tick);
                let mut ledger = Vec::new();
                if tariff.amount != Quantity::ZERO {
                    ledger.push(Spec {
                        resource: tariff.resource,
                        quantity: tariff.amount,
                        from: tariff.payer,
                        to: Some(tariff.recipient),
                        cause: format!("shipment_tariff:{}:0", r.shipment.0),
                        operation: "transfer",
                        movement: LedgerMovement::Transfer,
                    });
                }
                ledger.push(Spec {
                    resource: *resource,
                    quantity: *quantity,
                    from: *from,
                    to: Some(*from),
                    cause: "shipment_dispatch".into(),
                    operation: "dispatch",
                    movement: LedgerMovement::BucketMovement,
                });
                Ok(Outcome {
                    accounts: vec![*from, *to, tariff.payer, tariff.recipient],
                    ledger,
                    kind: ShipmentEventKind::Dispatched,
                    cause: "shipment_dispatched".into(),
                })
            }
            LogisticsCommand::Delay {
                shipment,
                new_arrival,
                cause,
            } => {
                let last = self.last_event.get(shipment).copied();
                let ship = self
                    .shipments
                    .get_mut(shipment)
                    .ok_or(WorldError::InvalidReceipt)?;
                require(
                    r.shipment == *shipment
                        && ship.contract.is_none()
                        && matches!(
                            ship.status,
                            ShipmentStatus::InTransit | ShipmentStatus::Blocked
                        )
                        && *new_arrival > ship.arrival_at
                        && *new_arrival > tick
                        && tick >= ship.dispatched_at
                        && last.is_none_or(|at| tick >= at),
                )?;
                ship.arrival_at = *new_arrival;
                ship.status = ShipmentStatus::InTransit;
                let accounts = vec![ship.from, ship.to];
                self.last_event.insert(*shipment, tick);
                Ok(Outcome {
                    accounts,
                    ledger: Vec::new(),
                    kind: ShipmentEventKind::Delayed,
                    cause: cause.clone(),
                })
            }
            LogisticsCommand::Arrive { shipment } => {
                let last = self.last_event.get(shipment).copied();
                let ship = self
                    .shipments
                    .get_mut(shipment)
                    .ok_or(WorldError::InvalidReceipt)?;
                require(
                    r.shipment == *shipment
                        && ship.contract.is_none()
                        && ship.status == ShipmentStatus::InTransit
                        && tick >= ship.arrival_at
                        && last.is_none_or(|at| tick >= at),
                )?;
                ship.status = ShipmentStatus::Delivered;
                let (from, to, resource, quantity) =
                    (ship.from, ship.to, ship.resource, ship.quantity);
                record_delivery(&mut self.trust, from, to, true)
                    .ok_or(WorldError::InvalidReceipt)?;
                self.last_event.insert(*shipment, tick);
                Ok(Outcome {
                    accounts: vec![from, to],
                    ledger: vec![Spec {
                        resource,
                        quantity,
                        from,
                        to: Some(to),
                        cause: "shipment_arrival".into(),
                        operation: "arrival",
                        movement: LedgerMovement::Transfer,
                    }],
                    kind: ShipmentEventKind::Arrived,
                    cause: "shipment_arrived".into(),
                })
            }
            LogisticsCommand::Block { shipment, cause } => {
                let s = self.advance(
                    r,
                    *shipment,
                    &[ShipmentStatus::InTransit],
                    ShipmentStatus::Blocked,
                )?;
                Ok(Outcome {
                    accounts: vec![s.from, s.to],
                    ledger: Vec::new(),
                    kind: ShipmentEventKind::Blocked,
                    cause: cause.clone(),
                })
            }
            LogisticsCommand::ResumeDiverted { shipment, cause } => {
                let s = self.advance(
                    r,
                    *shipment,
                    &[ShipmentStatus::Diverted],
                    ShipmentStatus::InTransit,
                )?;
                Ok(Outcome {
                    accounts: vec![s.from, s.to],
                    ledger: Vec::new(),
                    kind: ShipmentEventKind::Resumed,
                    cause: cause.clone(),
                })
            }
            LogisticsCommand::Cancel {
                by,
                shipment,
                cause,
            } => {
                let s = self.advance(r, *shipment, &ACTIVE, ShipmentStatus::Cancelled)?;
                require(self.owner(s.from, seq)? == *by)?;
                Ok(Outcome {
                    accounts: vec![s.from, s.to],
                    ledger: vec![Spec {
                        resource: s.resource,
                        quantity: s.quantity,
                        from: s.from,
                        to: Some(s.from),
                        cause: cause.clone(),
                        operation: "shipment_cancel",
                        movement: LedgerMovement::BucketMovement,
                    }],
                    kind: ShipmentEventKind::Cancelled,
                    cause: cause.clone(),
                })
            }
            LogisticsCommand::Lose { shipment, cause } => {
                let s = self.advance(r, *shipment, &ACTIVE, ShipmentStatus::Lost)?;
                record_delivery(&mut self.trust, s.from, s.to, false)
                    .ok_or(WorldError::InvalidReceipt)?;
                for x in self.exposures.iter_mut().filter(|x| x.shipment == s.id) {
                    x.realized_loss = true;
                }
                Ok(Outcome {
                    accounts: vec![s.from, s.to],
                    ledger: vec![Spec {
                        resource: s.resource,
                        quantity: s.quantity,
                        from: s.from,
                        to: None,
                        cause: cause.clone(),
                        operation: "loss",
                        movement: LedgerMovement::Sink,
                    }],
                    kind: ShipmentEventKind::Lost,
                    cause: cause.clone(),
                })
            }
            LogisticsCommand::Divert {
                by,
                shipment,
                to,
                evidence,
                tariff,
            } => {
                let route = &evidence.route;
                let arrival_at = tick
                    .checked_add(route.duration)
                    .ok_or(WorldError::InvalidReceipt)?;
                let last = self.last_event.get(shipment).copied();
                let old = self
                    .shipments
                    .get(shipment)
                    .ok_or(WorldError::InvalidReceipt)?;
                require(
                    r.shipment == *shipment
                        && old.contract.is_none()
                        && matches!(
                            old.status,
                            ShipmentStatus::InTransit | ShipmentStatus::Blocked
                        )
                        && evidence_usable(evidence, tick)
                        && *to != old.from
                        && tick >= old.dispatched_at
                        && last.is_none_or(|at| tick >= at)
                        && route.locations.len() >= 2
                        && route.duration > 0
                        && route.capacity >= old.quantity
                        && route.risk <= route.maximum_accepted_risk
                        && route.maximum_accepted_risk <= 1000
                        && route
                            .locations
                            .first()
                            .is_some_and(|l| old.route.contains(l))
                        && world
                            .economy
                            .accounts
                            .get(to)
                            .is_some_and(|a| a.location == route.locations.last().copied())
                        && self.route_fits(route, old.resource, old.quantity, Some(*shipment))
                        && self.claims_fit(&evidence.claims, Some(*shipment))
                        && self.owner(old.from, seq)? == *by
                        && self.owner(tariff.payer, seq)? == *by,
                )?;
                let (from, index) = (old.from, old.tariffs.len());
                let ship = self
                    .shipments
                    .get_mut(shipment)
                    .ok_or(WorldError::InvalidReceipt)?;
                ship.to = *to;
                ship.route = route.locations.clone();
                ship.arrival_at = arrival_at;
                ship.route_risk = route.risk;
                ship.maximum_accepted_risk = route.maximum_accepted_risk;
                ship.route_capacity = route.capacity;
                ship.capacity_claims = evidence.claims.clone();
                ship.tariffs.push(*tariff);
                ship.status = ShipmentStatus::Diverted;
                self.exposures.push(exposure(world, *shipment, route, seq));
                self.last_event.insert(*shipment, tick);
                let mut ledger = Vec::new();
                if tariff.amount != Quantity::ZERO {
                    ledger.push(Spec {
                        resource: tariff.resource,
                        quantity: tariff.amount,
                        from: tariff.payer,
                        to: Some(tariff.recipient),
                        cause: format!("shipment_tariff:{}:{index}", shipment.0),
                        operation: "transfer",
                        movement: LedgerMovement::Transfer,
                    });
                }
                Ok(Outcome {
                    accounts: vec![from, *to, tariff.payer, tariff.recipient],
                    ledger,
                    kind: ShipmentEventKind::Diverted,
                    cause: "shipment_diverted".into(),
                })
            }
        }
    }

    fn advance(
        &mut self,
        r: &LogisticsReceipt,
        id: ShipmentId,
        allowed: &[ShipmentStatus],
        next: ShipmentStatus,
    ) -> Result<Shipment, WorldError> {
        let last = self.last_event.get(&id).copied();
        let ship = self
            .shipments
            .get_mut(&id)
            .ok_or(WorldError::InvalidReceipt)?;
        require(
            r.shipment == id
                && ship.contract.is_none()
                && allowed.contains(&ship.status)
                && r.tick >= ship.dispatched_at
                && last.is_none_or(|at| r.tick >= at),
        )?;
        ship.status = next;
        let ship = ship.clone();
        self.last_event.insert(id, r.tick);
        Ok(ship)
    }

    fn finish(self) -> Result<(), WorldError> {
        self.finish_contracts()?;
        let economy = &self.world.economy;
        require(
            economy.shipments == self.shipments
                && self
                    .world
                    .institutions
                    .history
                    .iter()
                    .enumerate()
                    .all(|(i, h)| {
                        !(h.starts_with(PHASE_PREFIX) || h.starts_with(CONTRACT_PHASE_PREFIX))
                            // Markers of folded receipts end at the recorded
                            // phase; without a fold, markers before the first
                            // receipt belong to an imported history.
                            || match self.world.logistics.last_phase {
                                Some(last) => i <= last,
                                None => self.phases.first().is_none_or(|first| i < *first),
                            }
                            || self.phases.contains(&i)
                    })
                && economy.capacity_pools == self.pools
                && self
                    .world
                    .institutions
                    .history
                    .iter()
                    .enumerate()
                    .all(|(i, h)| {
                        !h.starts_with(CAPACITY_PHASE_PREFIX) || self.capacity_phases.contains(&i)
                    })
                && economy.delivery_trust == self.trust
                && economy.risk_exposures == self.exposures
                && self
                    .events
                    .keys()
                    .all(|id| self.claimed_events.contains(id))
                && self.ledger.iter().all(|(id, e)| {
                    self.claimed_ledger.contains(id)
                        || !(e.operation == "dispatch"
                            || e.operation == "arrival"
                            || e.operation == "shipment_cancel"
                            || e.operation == "loss"
                            || e.cause.starts_with("shipment_")
                            || (e.id.0 > self.world.contract_journal.bootstrap.ledger_boundary
                                && e.cause.starts_with("remote_contract_")))
                }),
        )
    }
}
