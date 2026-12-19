//! Receipted recurring remote supply, sharing shipping replay with logistics.

use std::collections::BTreeMap;

use fde_types::{Quantity, ResourceId, Tick};
use serde::{Deserialize, Serialize};

use super::logistics::{ensure, evidence_usable, max_ownership_sequence, well_formed};
use super::{RouteEvidence, World, WorldError};
use crate::economy::{
    AccountId, AccountOwner, ContractEventKind, ContractId, Economy, EconomyError, LateTerms,
    LedgerEntry, LedgerId, Reservation, ReservationId, ShipmentEventId, ShipmentId, ShipmentStatus,
    ShortSide, SupplyContract,
};
use std::collections::BTreeSet;

pub(super) const CONTRACT_PHASE_PREFIX: &str = "world_contract_phase:";

/// Reservation purposes Economy uses for local recurring contracts. Outside a
/// settled period only contract-referenced holds legitimately carry these
/// purposes, so an unreferenced one is either trusted imported opening state or
/// a forgery.
pub(super) const LOCAL_HOLD_PURPOSES: [&str; 4] = [
    "contract_supply",
    "contract_payment",
    "contract_catchup_supply",
    "contract_catchup_payment",
];

pub(super) fn is_local_hold_purpose(purpose: &str) -> bool {
    LOCAL_HOLD_PURPOSES.contains(&purpose)
}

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

fn reservation_ids(economy: &Economy) -> BTreeSet<ReservationId> {
    economy.reservations.keys().copied().collect()
}

/// First reservation id World may hand out after importing the bootstrap economy.
///
/// Economy allocates from one monotonic private counter and only `reserve`
/// advances it. Every `reserve` also appends exactly one `"reserve"` ledger row,
/// and every row past the bootstrap boundary is World-authored, so the counter
/// that was current at import is recoverable exactly: the final counter minus
/// the number of `"reserve"` rows added after the boundary. Economy only
/// requires the counter to exceed every surviving id, so a host may import an
/// economy whose counter is well ahead of its own journal; the anchor is that
/// real counter, never the ordinal of a `reserve` row.
pub(super) fn reservation_anchor(economy: &Economy, boundary: u64) -> Option<u64> {
    let after = u64::try_from(
        economy
            .ledger
            .iter()
            .filter(|entry| entry.id.0 > boundary && entry.operation == "reserve")
            .count(),
    )
    .ok()?;
    economy.next_reservation().0.checked_sub(after)
}

/// The reservation id the allocator handed out for ledger row `row`.
///
/// `row` must itself be a post-boundary `reserve` row. Its rank among all such
/// rows is the offset from `anchor`, because the counter advances by exactly one
/// for every `reserve` anywhere in the journal, whichever store authored it.
/// This reads allocation order out of the canonical ledger and never numbers a
/// row by its own ordinal, so a jumped imported counter stays valid.
pub(super) fn allocator_id(economy: &Economy, boundary: u64, anchor: u64, row: u64) -> Option<u64> {
    let rank = u64::try_from(
        economy
            .ledger
            .iter()
            .filter(|entry| {
                entry.id.0 > boundary && entry.id.0 <= row && entry.operation == "reserve"
            })
            .count(),
    )
    .ok()?;
    anchor.checked_add(rank)?.checked_sub(1)
}

/// Are the recorded imported holds consistent with the canonical allocation
/// evidence, without assuming `ReservationId(n)` is the n-th `reserve` row?
///
/// An imported counter may have skipped ids, so the journal cannot number its
/// own allocations. What it can still say is order: ids are assigned from the
/// monotonic counter, so allocation order is journal order, and every imported
/// hold must be matched to a distinct pre-boundary `reserve` row of its exact
/// account, resource, quantity and purpose, in ascending id order. Release and
/// settlement rows carry the hold's shape but not its id, so the shape's
/// outstanding count through the bootstrap boundary is the canonical way to tell a
/// still-held allocation from a released one, and no more holds of one shape may
/// be claimed than are still outstanding at the boundary.
///
/// This is consistency with trusted imported state, not authentication: a
/// pre-bootstrap id label that the journal never recorded cannot be
/// distinguished from another of the same shape. Ids at or above the anchor are
/// post-bootstrap allocations and are rejected outright.
fn imported_allocations_consistent(
    economy: &Economy,
    boundary: u64,
    anchor: u64,
    holds: &BTreeMap<ReservationId, Reservation>,
) -> bool {
    let matches = |entry: &LedgerEntry, hold: &Reservation| {
        entry.from == Some(hold.account)
            && entry.resource == hold.resource
            && entry.quantity == hold.quantity
            && entry.cause == hold.purpose
    };
    let rows: Vec<&LedgerEntry> = economy
        .ledger
        .iter()
        .filter(|entry| entry.id.0 <= boundary && entry.operation == "reserve")
        .collect();
    let mut next = 0;
    for hold in holds.values() {
        if hold.id.0 >= anchor {
            return false;
        }
        let Some(offset) = rows[next..].iter().position(|entry| matches(entry, hold)) else {
            return false;
        };
        next += offset + 1;
    }
    // A shape may be claimed by at most as many holds as the journal still has
    // outstanding: releasing an imported allocation must not free its shape for
    // a second, later hold.
    let mut claimed = BTreeMap::new();
    for hold in holds.values() {
        *claimed.entry(shape(hold)).or_insert(0i64) += 1;
    }
    claimed
        .into_iter()
        .all(|((account, resource, quantity, purpose), count)| {
            let hold = Reservation {
                id: ReservationId(0),
                account,
                resource,
                quantity,
                purpose,
            };
            let mut outstanding = 0i64;
            for entry in economy
                .ledger
                .iter()
                .filter(|entry| entry.id.0 <= boundary && matches(entry, &hold))
            {
                match entry.operation.as_str() {
                    "reserve" => outstanding += 1,
                    "release" | "settlement" => outstanding -= 1,
                    _ => {}
                }
            }
            outstanding >= count
        })
}

fn shape(hold: &Reservation) -> (AccountId, ResourceId, Quantity, String) {
    (
        hold.account,
        hold.resource,
        hold.quantity,
        hold.purpose.clone(),
    )
}

/// Reservation ids allocated by one Economy call, in allocation order.
///
/// A local settle consumes the standing holds, reserves catch-up holds, transfers
/// everything and then reserves the next-period holds. Some allocations are
/// consumed again in the same call: catch-up holds are transferred away and a
/// next-period hold that cannot be funded is reserved then released. Those ids
/// never survive in the reservation map, so they must be enumerated from the
/// allocator itself.
///
/// `anchor` is the counter value read from Economy immediately before the call.
/// Since Economy hands out consecutive ids and every allocation appends exactly
/// one `"reserve"` row, the rows the call appended name every id in order, and
/// the counter afterwards must have advanced by exactly that many.
fn touched_reservations(
    economy: &Economy,
    anchor: u64,
    before: &BTreeSet<ReservationId>,
    ledger_len: usize,
) -> Result<Vec<ReservationId>, WorldError> {
    let after = reservation_ids(economy);
    let fresh = economy
        .ledger
        .get(ledger_len..)
        .ok_or(WorldError::InvalidReceipt)?;
    let mut next = anchor;
    let mut allocated = Vec::new();
    for _ in fresh.iter().filter(|entry| entry.operation == "reserve") {
        let id = ReservationId(next);
        next = next.checked_add(1).ok_or(WorldError::Overflow)?;
        // An id that already existed cannot have been handed out again.
        ensure(!before.contains(&id), WorldError::InvalidReceipt)?;
        allocated.push(id);
    }
    // The counter is canonical state: it must have advanced by exactly the
    // allocations this call appended, or the derivation is not the allocator.
    ensure(
        economy.next_reservation().0 == next,
        WorldError::InvalidReceipt,
    )?;
    let mut ids: Vec<ReservationId> = before.difference(&after).copied().collect();
    // Consumed holds predate every id allocated in this call, so the standing
    // component stays strictly ascending ahead of the allocations.
    ensure(
        allocated
            .first()
            .is_none_or(|first| ids.iter().all(|id| id < first))
            && ids.iter().zip(ids.iter().skip(1)).all(|(a, b)| a < b)
            && allocated
                .iter()
                .zip(allocated.iter().skip(1))
                .all(|(a, b)| a < b),
        WorldError::InvalidReceipt,
    )?;
    // Every hold that survives the settle must be one of those allocations, and
    // no hold may be both kept and re-created.
    ensure(
        after
            .difference(before)
            .all(|id| allocated.binary_search(id).is_ok()),
        WorldError::InvalidReceipt,
    )?;
    ids.extend(allocated);
    Ok(ids)
}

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
        /// The terms the contract's debts are born with when it ends.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        late: Option<LateTerms>,
    },
    /// Co-located recurring supply. No route, escrow or shipment participates:
    /// the provider's goods and the customer's funds are held locally each
    /// period. Either per-period amount may be zero, never both.
    CreateLocal {
        customer_by: AccountOwner,
        provider_by: AccountOwner,
        customer: AccountId,
        provider: AccountId,
        resource: ResourceId,
        payment_resource: ResourceId,
        quantity_per_period: Quantity,
        wage_per_period: Quantity,
        period_ticks: u64,
        /// The terms the contract's debts are born with when it ends.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        late: Option<LateTerms>,
    },
    /// Settle one due local period, or record the uncovered periods as arrears.
    /// No `by`: like `DispatchPeriod` this asserts that both owners are active.
    SettleLocalPeriod {
        contract: ContractId,
    },
    /// End future local service by either current live party. Earned arrears and
    /// payment history survive; suspension already released the standing holds.
    CancelLocal {
        by: AccountOwner,
        contract: ContractId,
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

/// The command ends a contract for good.
fn ends(command: &ContractCommand) -> bool {
    matches!(
        command,
        ContractCommand::CancelLocal { .. }
            | ContractCommand::Cancel { .. }
            | ContractCommand::Fail { .. }
    )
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
pub struct ContractBootstrap {
    pub(super) tick: Tick,
    pub(super) rules_revision: u64,
    pub(super) ledger_boundary: u64,
    pub(super) contract_event_boundary: usize,
    pub(super) ownership_sequence: u64,
    pub(super) contracts: BTreeMap<ContractId, SupplyContract>,
    pub(super) reservations: BTreeMap<ReservationId, Reservation>,
    /// Local-purpose holds that exist in the imported economy without any
    /// contract referencing them.
    ///
    /// A host may hand World an economy whose own local supply or payment holds
    /// are already reserved. No receipt can explain those holds because they
    /// predate the contract journal, so the baseline records them explicitly
    /// instead of inferring an exemption from their purpose or id shape. Replay
    /// then requires every unreceipted local-purpose hold in the final economy
    /// to be one of these exact holds, and a hold forged after import is by
    /// construction absent. Absent in older stores; those simply recorded none,
    /// which is the previously enforced behaviour.
    #[serde(default)]
    pub(super) imported_local_holds: BTreeMap<ReservationId, Reservation>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ContractStore {
    pub(super) bootstrap: ContractBootstrap,
    pub(super) receipts: Vec<ContractReceipt>,
    /// ADR-0007: receipts a checkpoint folded into the baseline.
    #[serde(default, skip_serializing_if = "super::logistics::is_zero")]
    pub(super) folded: u64,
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
        // Local-purpose holds the imported economy owns but no contract refers to.
        // They cannot be explained by a World receipt, so the baseline records
        // them at import time instead of exempting a purpose or id shape later.
        let imported_local_holds = economy
            .reservations
            .iter()
            .filter(|(id, hold)| {
                is_local_hold_purpose(&hold.purpose) && !reservations.contains_key(id)
            })
            .map(|(id, hold)| (*id, hold.clone()))
            .collect();
        Self {
            bootstrap: ContractBootstrap {
                tick,
                rules_revision,
                ledger_boundary: economy.max_ledger_id().0,
                contract_event_boundary: economy.contract_events.len(),
                ownership_sequence: max_ownership_sequence(economy),
                contracts: economy.contracts.clone(),
                reservations,
                imported_local_holds,
            },
            receipts: Vec::new(),
            folded: 0,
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

    /// Local (non-shipping) contracts with a due settlement period, in stable
    /// id order. This query does not reserve or settle anything.
    pub fn due_local_contract_periods(&self) -> Vec<ContractId> {
        self.economy
            .contracts
            .values()
            .filter(|contract| {
                contract.active
                    && !contract.suspended
                    && contract.route.is_none()
                    && self
                        .tick
                        .get()
                        .checked_div(contract.period_ticks)
                        .is_some_and(|period| {
                            contract.last_paid_period != Some(period)
                                && period >= contract.next_period
                        })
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
        // ADR-0007: a resend from before the checkpoint boundary can no
        // longer be answered from its receipt, so it is refused, never redone.
        if self
            .checkpoint
            .as_ref()
            .is_some_and(|record| input.observed_at <= record.through_tick)
        {
            return Err(WorldError::ConflictingInput);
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
            .and_then(|len| len.checked_add(self.contract_journal.folded))
            .and_then(|len| len.checked_add(1))
            .ok_or(WorldError::Overflow)?;
        let ledger_before = self.economy.max_ledger_id().0;
        let (ledger_len, event_len, contract_event_len) = (
            self.economy.ledger.len(),
            self.economy.shipment_events.len(),
            self.economy.contract_events.len(),
        );
        // Contracts that charge a penalty the moment a period is missed, with
        // what was on record before this command.
        let watched: BTreeMap<ContractId, Vec<crate::economy::Shortfall>> = self
            .economy
            .contracts
            .iter()
            .filter(|(_, bound)| {
                bound
                    .late
                    .and_then(|late| late.penalties)
                    .is_some_and(|sums| sums.due == crate::economy::PenaltyDue::AtFault)
            })
            .map(|(id, bound)| (*id, bound.shortfalls.clone()))
            .collect();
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
                late,
            } => {
                ensure(evidence_usable(&evidence, tick), WorldError::InvalidRoute)?;
                self.late_terms_ok(
                    late,
                    [
                        (resource, quantity_per_period),
                        (payment_resource, wage_per_period),
                    ],
                )?;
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
                self.economy
                    .set_contract_late_terms(id, late)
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
                self.late_terms_ok(
                    late,
                    [
                        (resource, quantity_per_period),
                        (payment_resource, wage_per_period),
                    ],
                )?;
                // Economy accepts a contract with no holds at all; that would be
                // a receipted agreement with no real economic content.
                ensure(
                    quantity_per_period > Quantity::ZERO || wage_per_period > Quantity::ZERO,
                    WorldError::Economy(EconomyError::InvalidPlan),
                )?;
                self.ensure_controls(customer_by, &[customer])?;
                self.ensure_controls(provider_by, &[provider])?;
                let id = self
                    .economy
                    .create_contract(
                        customer,
                        provider,
                        resource,
                        payment_resource,
                        quantity_per_period,
                        wage_per_period,
                        period_ticks,
                        tick,
                    )
                    .map_err(WorldError::Economy)?;
                self.economy
                    .set_contract_late_terms(id, late)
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
                (Some(id), None, vec![customer, provider], ids)
            }
            ContractCommand::SettleLocalPeriod { contract } => {
                let bound = self
                    .economy
                    .contracts
                    .get(&contract)
                    .ok_or(WorldError::InvalidReference)?;
                ensure(
                    bound.route.is_none()
                        && bound.active
                        && !bound.suspended
                        && bound.pending_shipment.is_none(),
                    WorldError::Economy(EconomyError::InvalidState),
                )?;
                let accounts = vec![bound.customer, bound.provider];
                // Settlement is automatic and carries no `by`; it still requires
                // both owners to be currently active, like remote dispatch.
                for account in &accounts {
                    let owner = self
                        .economy
                        .account(*account)
                        .map_err(WorldError::Economy)?
                        .owner;
                    self.ensure_controls(owner, std::slice::from_ref(account))?;
                }
                let event_len = self.economy.contract_events.len();
                let ledger_len = self.economy.ledger.len();
                let before = reservation_ids(&self.economy);
                // The allocator anchor must be read before the call: settlement
                // consumes some ids it allocates in the same call, so neither the
                // surviving map nor the ledger row count can recover them.
                let anchor = self.economy.next_reservation().0;
                let settled = self
                    .economy
                    .settle_contract_period(contract, tick)
                    .map_err(WorldError::Economy)?;
                // `Ok(false)` covers three different outcomes. Only the arrears
                // branch changes state, and it appends exactly one event; the
                // already-paid and not-yet-due branches are no-ops and must not
                // consume a receipt.
                // At a declared limit of missed periods the arrears event is
                // followed by the failure.
                let fresh = self
                    .economy
                    .contract_events
                    .get(event_len..)
                    .unwrap_or_default();
                let arrears = fresh.first().is_some_and(|event| {
                    event.contract == contract && event.kind == ContractEventKind::Arrears
                }) && match fresh.get(1) {
                    None => true,
                    Some(event) => {
                        fresh.len() == 2
                            && event.contract == contract
                            && event.kind == ContractEventKind::Failed
                    }
                };
                ensure(
                    settled != arrears,
                    WorldError::Economy(EconomyError::InvalidState),
                )?;
                let ids = touched_reservations(&self.economy, anchor, &before, ledger_len)?;
                (Some(contract), None, accounts, ids)
            }
            ContractCommand::CancelLocal { by, contract } => {
                let bound = self
                    .economy
                    .contracts
                    .get(&contract)
                    .ok_or(WorldError::InvalidReference)?;
                // Remote controls keep their own route guard; this arm is the
                // only authority over local contracts and works on active or
                // suspended service.
                ensure(bound.route.is_none(), WorldError::InvalidReference)?;
                ensure(
                    bound.active || bound.suspended,
                    WorldError::Economy(EconomyError::InvalidState),
                )?;
                let accounts = vec![bound.customer, bound.provider];
                // Either current live party may stop future service. Requiring
                // the provider would freeze the line once the provider died.
                let customer_owner = self
                    .economy
                    .account(bound.customer)
                    .map_err(WorldError::Economy)?
                    .owner;
                let party = if customer_owner == by {
                    bound.customer
                } else {
                    bound.provider
                };
                self.ensure_controls(by, &[party])?;
                let holds: Vec<ReservationId> =
                    [bound.goods_reservation, bound.payment_reservation]
                        .into_iter()
                        .flatten()
                        .collect();
                let active = bound.active;
                let due = active
                    && tick
                        .get()
                        .checked_div(bound.period_ticks)
                        .is_some_and(|period| period >= bound.next_period);
                // Uncovered active periods become arrears before the holds go;
                // suspension already released them and accrues nothing.
                if due {
                    self.economy
                        .defer_contract_period(contract, tick, "contract_cancelled")
                        .map_err(WorldError::Economy)?;
                }
                self.economy
                    .cancel_contract(contract, tick)
                    .map_err(WorldError::Economy)?;
                (Some(contract), None, accounts, holds)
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
                // Only the provider defers.
                self.economy
                    .defer_contract_period_by(contract, tick, &cause, Some(ShortSide::Provider))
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
        if let Some(id) = contract
            && let Some(before) = watched.get(&id)
        {
            self.create_fault_penalty(id, before, sequence)?;
        }
        // What a side missed and never made up is owed from here on.
        let fell = |contract: ContractId| {
            matches!(input.command, ContractCommand::SettleLocalPeriod { .. })
                && self
                    .economy
                    .contracts
                    .get(&contract)
                    .is_some_and(|bound| bound.failed)
        };
        if let Some(ended) = contract.filter(|id| ends(&input.command) || fell(*id)) {
            self.create_contract_debts(ended)?;
        }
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

    /// Declared late terms can make a debt in each resource a side owes.
    fn late_terms_ok(
        &self,
        late: Option<LateTerms>,
        sides: [(ResourceId, Quantity); 2],
    ) -> Result<(), WorldError> {
        let Some(late) = late else { return Ok(()) };
        let fee_ok = late.late_fee == Quantity::ZERO
            || sides.iter().all(|(resource, each)| {
                *each == Quantity::ZERO
                    || self
                        .economy
                        .catalogue
                        .validate_transfer(*resource, late.late_fee)
                        .is_ok()
            });
        ensure(late.is_sound() && fee_ok, WorldError::InvalidBinding)
    }

    /// The tick at which a recorded command ended `contract`.
    pub(super) fn contract_ended_at(&self, contract: ContractId) -> Option<Tick> {
        let of = |receipt: &&ContractReceipt| receipt.contract == Some(contract);
        let receipts = &self.contract_journal.receipts;
        receipts
            .iter()
            .filter(of)
            .find(|receipt| ends(&receipt.input.command))
            // A local contract that failed at settlement ended with its
            // last settlement: none can follow a failure.
            .or_else(|| {
                receipts.iter().filter(of).rfind(|receipt| {
                    matches!(
                        receipt.input.command,
                        ContractCommand::SettleLocalPeriod { .. }
                    ) && self
                        .economy
                        .contracts
                        .get(&contract)
                        .is_some_and(|bound| bound.failed)
                })
            })
            .map(|receipt| receipt.tick)
    }

    pub(super) fn validate_contracts(&self) -> Result<(), WorldError> {
        self.validate_contract_debts()?;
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
                // ADR-0007: evidence at or before a folded import boundary
                // was proven when its rows left the ledger.
                && (boot.ledger_boundary == 0
                    || self.ledger_folded_through(boot.ledger_boundary)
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
                    .all(|(id, reservation)| referenced(*id) && *id == reservation.id)
                // Imported unreferenced local holds are opening state, so they
                // must still exist unchanged and must not be a place a contract
                // also claims: one hold cannot be both journaled and imported.
                // Each also needs canonical allocation provenance. An imported
                // counter may be ahead of the journal, so ids cannot be numbered
                // from `reserve` rows; what the journal still proves is order and
                // shape. Every recorded hold must match a distinct pre-boundary
                // `reserve` row of its exact account, resource, quantity and
                // purpose, in ascending id order, no id may be a post-import
                // allocation, and one shape may not be claimed by more holds
                // than remain outstanding after its releases and settlements.
                && boot.imported_local_holds.iter().all(|(id, hold)| {
                    *id == hold.id
                        && is_local_hold_purpose(&hold.purpose)
                        && !referenced(*id)
                        && economy.reservations.get(id) == Some(hold)
                })
                && (self.ledger_folded_through(boot.ledger_boundary)
                    || reservation_anchor(economy, boot.ledger_boundary).is_some_and(|anchor| {
                        imported_allocations_consistent(
                            economy,
                            boot.ledger_boundary,
                            anchor,
                            &boot.imported_local_holds,
                        )
                    })),
            WorldError::InvalidConfiguration,
        )
    }
}
