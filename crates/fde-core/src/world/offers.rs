//! Receipted LOCAL one-off trade offers over the canonical Economy stores.
//!
//! Doc 05 §6 describes an offer (origin, units, price, validity) that becomes a
//! trade only after acceptance verifies both parties' ability to deliver/pay;
//! §7 keeps goods in region A unavailable in B, so this slice never invents
//! transit and rejects unequal account locations; §13 keeps the catalogue
//! scenario-owned, so only transferable stock is offered.
//!
//! The Economy already owns `make_offer`/`accept_offer`/`cancel_offer`/
//! `fail_offer` and their reservations and ledger rows. This module makes that
//! lifecycle reachable through the composed World with an append-only journal,
//! exact retry semantics and a replay that re-derives every branch from the
//! canonical ledger, allocators and ownership history.
//!
//! Declared boundaries (not hidden claims):
//! - Remote offer delivery (`accept_offer_shipped`) stays outside the World. A
//!   legacy shipped offer is imported history and can never be re-executed.
//! - `source`/`proof` are consistency provenance, not authentication.
//! - Zero amounts and zero prices are Economy-legal and are therefore legal
//!   here, including a zero-price gift. World adds no "fake content" ban.
//! - An imported open offer whose hold carries a different (Economy-legal)
//!   purpose is preserved, and its release cause is derived from the actual
//!   hold row instead of being forced to `trade_goods`.
//! - No tick driver expires offers: expiry is inclusive and only an explicit
//!   receipted command closes an offer.
//! - Detention is not guilt and does not freeze trade; custody-driven sale
//!   freezes remain an explicit scenario/host policy.
//! - When both current owners are inactive nobody may close the offer and the
//!   seller's hold stays reserved. There is no detached host override.

use std::collections::{BTreeMap, BTreeSet};

use fde_types::{Quantity, ResourceId, Tick};
use serde::{Deserialize, Serialize};

use super::contracts::{allocator_id, reservation_anchor};
use super::logistics::{ensure, max_ownership_sequence, well_formed};
use super::{World, WorldError};
use crate::economy::{
    AccountId, AccountOwner, Economy, LedgerEntry, LedgerId, LedgerMovement, OfferId, Reservation,
    ReservationId, TradeOffer,
};
use crate::people::LifeState;

pub(super) const OFFER_PHASE_PREFIX: &str = "world_offer_phase:";
pub(super) const TRADE_GOODS_PURPOSE: &str = "trade_goods";
pub(super) const TRADE_PAYMENT_PURPOSE: &str = "trade_payment";

/// Economy uses these purposes for the two holds an offer can own. Anything
/// matching the namespace is a trade hold, so an imported legal purpose is not
/// silently rewritten.
pub(super) fn is_trade_hold(purpose: &str) -> bool {
    purpose.starts_with("trade_")
}

pub(super) fn offer_phase_marker(r: &OfferReceipt) -> Result<String, WorldError> {
    serde_json::to_string(r)
        .map(|json| format!("{OFFER_PHASE_PREFIX}{json}"))
        .map_err(|_| WorldError::InvalidReceipt)
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum OfferCommand {
    /// `seller_by` asserts control of `seller` and is not authentication. The
    /// buyer is only checked for existence and liveness: proposal is not buyer
    /// consent and it never checks buyer funding.
    Make {
        seller_by: AccountOwner,
        seller: AccountId,
        buyer: AccountId,
        good: ResourceId,
        amount: Quantity,
        payment: ResourceId,
        price: Quantity,
        expires: Tick,
    },
    /// Buyer acceptance. Both parties must be current and live; the payment
    /// must already be available, because a same-resource trade can never fund
    /// its own incoming goods.
    Accept {
        buyer_by: AccountOwner,
        offer: OfferId,
    },
    /// Offeror revocation. Only the current live seller may cancel, even when
    /// the buyer is already dead or dissolved.
    Cancel { by: AccountOwner, offer: OfferId },
    /// Party-declared failure. Either current live party may record it; the
    /// counterparty may be inactive, but there is no detached host override
    /// when neither party is live.
    Fail {
        by: AccountOwner,
        offer: OfferId,
        cause: String,
    },
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OfferInput {
    pub input_id: String,
    pub observed_at: Tick,
    pub source: String,
    pub proof: String,
    pub command: OfferCommand,
}

/// The offer terms live in `input.command` and in `Economy.offers`; the receipt
/// never duplicates them. `parties` is an attribution witness that replay
/// re-derives from ownership history, exactly like logistics and contracts.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OfferReceipt {
    pub sequence: u64,
    pub input: OfferInput,
    pub tick: Tick,
    pub rules_revision: u64,
    pub ownership_sequence: u64,
    pub ledger_before: u64,
    pub phase_history_index: usize,
    pub offer: OfferId,
    /// `[seller, buyer]` owners at `ownership_sequence`.
    pub parties: Vec<(AccountId, AccountOwner)>,
    pub ledger_ids: Vec<LedgerId>,
    pub reservation_ids: Vec<ReservationId>,
}

/// `TradeOffer` and `Reservation` are Economy value types that stay permissive
/// in Economy. The World journal embeds them, so it decodes them through strict
/// local mirrors: a silently dropped unknown key would otherwise leave the
/// derived phase marker byte-identical to the genuine one.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TradeOfferWire {
    id: OfferId,
    seller: AccountId,
    buyer: AccountId,
    good: ResourceId,
    amount: Quantity,
    payment: ResourceId,
    price: Quantity,
    expires: Tick,
    reservation: Option<ReservationId>,
    completed: bool,
    cancelled: bool,
    failed: bool,
    failure_cause: Option<String>,
    shipment: Option<crate::economy::ShipmentId>,
}

impl From<TradeOfferWire> for TradeOffer {
    fn from(w: TradeOfferWire) -> Self {
        Self {
            id: w.id,
            seller: w.seller,
            buyer: w.buyer,
            good: w.good,
            amount: w.amount,
            payment: w.payment,
            price: w.price,
            expires: w.expires,
            reservation: w.reservation,
            completed: w.completed,
            cancelled: w.cancelled,
            failed: w.failed,
            failure_cause: w.failure_cause,
            shipment: w.shipment,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReservationWire {
    id: ReservationId,
    account: AccountId,
    resource: ResourceId,
    quantity: Quantity,
    purpose: String,
}

impl From<ReservationWire> for Reservation {
    fn from(w: ReservationWire) -> Self {
        Self {
            id: w.id,
            account: w.account,
            resource: w.resource,
            quantity: w.quantity,
            purpose: w.purpose,
        }
    }
}

fn strict_offers<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<BTreeMap<OfferId, TradeOffer>, D::Error> {
    BTreeMap::<OfferId, TradeOfferWire>::deserialize(d)
        .map(|map| map.into_iter().map(|(id, w)| (id, w.into())).collect())
}

fn strict_reservations<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<BTreeMap<ReservationId, Reservation>, D::Error> {
    BTreeMap::<ReservationId, ReservationWire>::deserialize(d)
        .map(|map| map.into_iter().map(|(id, w)| (id, w.into())).collect())
}

/// Imported baseline is trusted opening state, not authenticated history. It
/// records every imported offer whatever its status, the holds of the open ones
/// and the unreferenced trade-purpose holds, so nothing later needs an id-shape
/// exemption.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct OfferBootstrap {
    pub(super) tick: Tick,
    pub(super) rules_revision: u64,
    pub(super) ledger_boundary: u64,
    pub(super) ownership_sequence: u64,
    #[serde(deserialize_with = "strict_offers")]
    pub(super) offers: BTreeMap<OfferId, TradeOffer>,
    #[serde(deserialize_with = "strict_reservations")]
    pub(super) open_holds: BTreeMap<ReservationId, Reservation>,
    #[serde(deserialize_with = "strict_reservations")]
    pub(super) imported_trade_holds: BTreeMap<ReservationId, Reservation>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct OfferStore {
    pub(super) bootstrap: OfferBootstrap,
    pub(super) receipts: Vec<OfferReceipt>,
}

impl OfferStore {
    pub(super) fn bootstrap(economy: &Economy, tick: Tick, rules_revision: u64) -> Self {
        let mut open_holds = BTreeMap::new();
        for offer in economy.offers.values() {
            if offer.completed || offer.cancelled || offer.failed {
                continue;
            }
            if let Some(hold) = offer.reservation
                && let Some(reservation) = economy.reservations.get(&hold)
            {
                open_holds.insert(hold, reservation.clone());
            }
        }
        let imported_trade_holds = economy
            .reservations
            .iter()
            .filter(|(id, hold)| is_trade_hold(&hold.purpose) && !open_holds.contains_key(id))
            .map(|(id, hold)| (*id, hold.clone()))
            .collect();
        Self {
            bootstrap: OfferBootstrap {
                tick,
                rules_revision,
                ledger_boundary: economy.ledger.iter().map(|e| e.id.0).max().unwrap_or(0),
                ownership_sequence: max_ownership_sequence(economy),
                offers: economy.offers.clone(),
                open_holds,
                imported_trade_holds,
            },
            receipts: Vec::new(),
        }
    }
}

fn offer_input_shape_ok(input: &OfferInput) -> bool {
    [&input.input_id, &input.source, &input.proof]
        .into_iter()
        .all(|text| well_formed(text))
        && match &input.command {
            OfferCommand::Fail { cause, .. } => well_formed(cause),
            OfferCommand::Make { .. }
            | OfferCommand::Accept { .. }
            | OfferCommand::Cancel { .. } => true,
        }
}

fn open(offer: &TradeOffer) -> bool {
    !offer.completed && !offer.cancelled && !offer.failed
}

/// One exact expected ledger row for an accepted offer command.
struct Row {
    resource: ResourceId,
    quantity: Quantity,
    from: Option<AccountId>,
    to: Option<AccountId>,
    cause: String,
    operation: &'static str,
    movement: LedgerMovement,
}

impl Row {
    fn reserve(account: AccountId, resource: ResourceId, quantity: Quantity, cause: &str) -> Self {
        Self {
            resource,
            quantity,
            from: Some(account),
            to: Some(account),
            cause: cause.into(),
            operation: "reserve",
            movement: LedgerMovement::BucketMovement,
        }
    }

    fn release(account: AccountId, resource: ResourceId, quantity: Quantity, cause: &str) -> Self {
        Self {
            resource,
            quantity,
            from: Some(account),
            to: Some(account),
            cause: cause.into(),
            operation: "release",
            movement: LedgerMovement::BucketMovement,
        }
    }

    fn transfer(
        from: AccountId,
        to: AccountId,
        resource: ResourceId,
        quantity: Quantity,
        cause: &str,
    ) -> Self {
        Self {
            resource,
            quantity,
            from: Some(from),
            to: Some(to),
            cause: cause.into(),
            operation: "reserved_transfer",
            movement: LedgerMovement::Transfer,
        }
    }

    fn matches(&self, entry: &LedgerEntry, tick: Tick) -> bool {
        entry.tick == tick
            && entry.resource == self.resource
            && entry.quantity == self.quantity
            && entry.from == self.from
            && entry.to == self.to
            && entry.cause == self.cause
            && entry.operation == self.operation
            && entry.movement == self.movement
    }
}

/// Ownership position of one account must fall in the same ownership window as
/// the receipt's tick and ledger span, so an arbitrary later epoch cannot sign
/// an earlier receipt and a dissolved predecessor cannot sign a later one.
fn ownership_fits(
    world: &World,
    account: AccountId,
    sequence: u64,
    tick: Tick,
    before: u64,
    after: u64,
) -> Result<bool, WorldError> {
    let history = world
        .economy
        .ownership_history(account)
        .map_err(WorldError::Economy)?;
    let split = history.partition_point(|event| event.sequence <= sequence);
    let earlier = split.checked_sub(1).and_then(|index| history.get(index));
    Ok(
        earlier.is_none_or(|event| event.tick <= tick && event.ledger_boundary.0 <= before)
            && history
                .get(split)
                .is_none_or(|event| event.tick >= tick && event.ledger_boundary.0 >= after),
    )
}

/// Replay-only liveness at the moment a receipt was recorded.
///
/// A person's death tick is historical, so a death at another tick can be
/// checked exactly. A death at the receipt's own tick is ordered by comparing
/// the receipt's `world_offer_phase:` marker with the death's
/// `world_status_phase:` marker in the shared append-only history — never by
/// `at >= tick`, which would let a receipt signed after the death slip
/// through. An organization's `dissolved` flag is only current state:
/// demanding it undissolved would retroactively invalidate receipts made while
/// the organization was operating, so replay checks existence only.
fn owner_existed_at(
    world: &World,
    owner: AccountOwner,
    offer_phase: usize,
    tick: Tick,
) -> Result<bool, WorldError> {
    match owner {
        AccountOwner::Person(id) => world.person_alive_at_offer(id, offer_phase, tick),
        AccountOwner::Organization(id) => Ok(world.institutions.organizations.contains_key(&id)),
    }
}

/// Ledger ids already owned by another World store. Offer rows are ordinary
/// reserve/release/reserved_transfer rows, so without this guard a forged
/// receipt could borrow a contract, logistics or production row of identical
/// shape.
fn foreign_ledger_ids(world: &World) -> BTreeSet<u64> {
    let mut ids = BTreeSet::new();
    for receipt in &world.receipts {
        ids.extend(receipt.ledger_ids.iter().map(|id| id.0));
    }
    for receipt in world.travel_receipts() {
        ids.extend(receipt.ledger_ids.iter().map(|id| id.0));
    }
    for receipt in world.operation_receipts() {
        ids.extend(receipt.ledger_ids.iter().map(|id| id.0));
    }
    for receipt in world.funding_receipts() {
        if let super::FundingOutcome::Settled { ledger_ids } = &receipt.outcome {
            ids.extend(ledger_ids.iter().map(|id| id.0));
        }
    }
    for commitment in world.budget_commitments() {
        ids.insert(commitment.reserve_ledger.0);
    }
    for settlement in world.budget_settlements() {
        ids.insert(settlement.release_ledger.0);
        ids.insert(settlement.transfer_ledger.0);
    }
    for cancellation in world.budget_cancellations() {
        ids.insert(cancellation.released_ledger.0);
    }
    for receipt in world.case_cost_receipts() {
        ids.insert(receipt.ledger_id.0);
    }
    for receipt in world.logistics_receipts() {
        ids.extend(receipt.ledger_ids.iter().map(|id| id.0));
    }
    for receipt in world.contract_receipts() {
        ids.extend(receipt.ledger_ids.iter().map(|id| id.0));
    }
    for receipt in world.production_receipts() {
        ids.extend(receipt.ledger_ids.iter().map(|id| id.0));
    }
    ids
}

/// Holdings an offer receipt must name, resolved against the allocator once the
/// receipt's rows are known.
#[derive(Clone, Copy)]
enum HoldRef {
    Existing(ReservationId),
    Fresh,
}

/// State change scheduled by one replayed command.
enum Change {
    Make {
        offer: OfferId,
        seller: AccountId,
        buyer: AccountId,
        good: ResourceId,
        amount: Quantity,
        payment: ResourceId,
        price: Quantity,
        expires: Tick,
    },
    Accept {
        offer: OfferId,
    },
    Cancel {
        offer: OfferId,
    },
    Fail {
        offer: OfferId,
        cause: String,
    },
}

struct Plan {
    rows: Vec<Row>,
    holds: Vec<HoldRef>,
    change: Change,
}

struct Replay<'a> {
    world: &'a World,
    ledger_boundary: u64,
    reservation_anchor: Option<u64>,
    offers: BTreeMap<OfferId, TradeOffer>,
    holds: BTreeMap<ReservationId, Reservation>,
    imported: BTreeMap<ReservationId, Reservation>,
    claimed: BTreeSet<u64>,
    foreign: BTreeSet<u64>,
    allocated: BTreeSet<u64>,
    phases: BTreeSet<usize>,
    input_ids: BTreeSet<String>,
    trade_purposes: BTreeSet<String>,
    /// The offer allocator position after every replayed `Make`. `None` until a
    /// `Make` forces the derived starting position.
    next_offer_position: Option<u64>,
    last_phase: Option<usize>,
    last_tick: Tick,
    last_ledger: u64,
    last_ownership: u64,
    last_rules: u64,
    ledger_tail: u64,
}

impl<'a> Replay<'a> {
    fn new(world: &'a World) -> Self {
        let boot = &world.offer_journal.bootstrap;
        let mut allocated = BTreeSet::new();
        allocated.extend(boot.open_holds.keys().map(|id| id.0));
        allocated.extend(boot.imported_trade_holds.keys().map(|id| id.0));
        Self {
            world,
            ledger_boundary: boot.ledger_boundary,
            reservation_anchor: reservation_anchor(&world.economy, boot.ledger_boundary),
            offers: boot.offers.clone(),
            holds: boot.open_holds.clone(),
            imported: boot.imported_trade_holds.clone(),
            claimed: BTreeSet::new(),
            foreign: foreign_ledger_ids(world),
            allocated,
            phases: BTreeSet::new(),
            input_ids: BTreeSet::new(),
            // Collect only causes actually authored by replayed offer receipts,
            // not purposes found in imported opening holds.
            trade_purposes: BTreeSet::new(),
            next_offer_position: None,
            last_phase: None,
            last_tick: boot.tick,
            last_ledger: boot.ledger_boundary,
            last_ownership: boot.ownership_sequence,
            last_rules: boot.rules_revision,
            ledger_tail: world
                .economy
                .ledger
                .iter()
                .map(|e| e.id.0)
                .max()
                .unwrap_or(0),
        }
    }

    /// Economy advances its offer counter once per `make_offer` and nothing else
    /// in the World can create an offer, so the imported position is the current
    /// allocator minus the journal's `Make` commands — never `max(id)+1`, which a
    /// legal imported gap invalidates.
    fn allocator_start(&self) -> Result<u64, WorldError> {
        let makes = self
            .world
            .offer_journal
            .receipts
            .iter()
            .filter(|receipt| matches!(receipt.input.command, OfferCommand::Make { .. }))
            .count();
        let boot = &self.world.offer_journal.bootstrap;
        let start = u64::try_from(makes)
            .ok()
            .and_then(|count| self.world.economy.next_offer().0.checked_sub(count))
            .ok_or(WorldError::InvalidReceipt)?;
        ensure(
            start >= 1 && boot.offers.keys().next_back().is_none_or(|id| start > id.0),
            WorldError::InvalidReceipt,
        )?;
        Ok(start)
    }

    fn available_at(
        &self,
        account: AccountId,
        boundary: u64,
    ) -> Result<Vec<(ResourceId, Quantity)>, WorldError> {
        self.world
            .ledger_available_at(&[account], boundary)
            .map_err(|_| WorldError::InvalidReceipt)
    }

    fn funded(
        &self,
        account: AccountId,
        resource: ResourceId,
        amount: Quantity,
        boundary: u64,
    ) -> Result<bool, WorldError> {
        let available = self.available_at(account, boundary)?;
        Ok(available
            .iter()
            .find(|(candidate, _)| *candidate == resource)
            .map_or(Quantity::ZERO, |(_, held)| *held)
            >= amount)
    }

    fn owner_at(&self, account: AccountId, sequence: u64) -> Result<AccountOwner, WorldError> {
        self.world
            .owner_at_sequence(account, sequence)
            .map_err(|_| WorldError::InvalidReceipt)
    }

    fn offer_state(&self, id: OfferId) -> Result<TradeOffer, WorldError> {
        self.offers
            .get(&id)
            .cloned()
            .ok_or(WorldError::InvalidReceipt)
    }

    fn hold_state(&self, id: ReservationId) -> Result<Reservation, WorldError> {
        self.holds
            .get(&id)
            .cloned()
            .ok_or(WorldError::InvalidReceipt)
    }

    fn receipt(&mut self, index: usize, r: &OfferReceipt) -> Result<(), WorldError> {
        let world = self.world;
        let boot = &world.offer_journal.bootstrap;
        let snapshot = world
            .rule_snapshot(r.rules_revision)
            .map_err(|_| WorldError::InvalidReceipt)?;
        let next_capture = r
            .rules_revision
            .checked_add(1)
            .and_then(|next| world.rule_snapshot(next).ok())
            .map(|next| next.captured_at);
        let sequence = u64::try_from(index).ok().and_then(|n| n.checked_add(1));
        // A retry is resolved by `input_id`, so the journal must hold each one
        // at most once; two canonical-marker-coherent receipts sharing an id
        // would make that retry ambiguous.
        ensure(
            self.input_ids.insert(r.input.input_id.clone()),
            WorldError::InvalidReceipt,
        )?;
        ensure(
            sequence == Some(r.sequence)
                && offer_input_shape_ok(&r.input)
                && r.input.observed_at == r.tick
                && (self.last_tick..=world.tick).contains(&r.tick)
                && (self.last_rules.max(boot.rules_revision)..=world.rules_revision)
                    .contains(&r.rules_revision)
                && snapshot.captured_at <= r.tick
                && next_capture.is_none_or(|at| r.tick <= at)
                && (self.last_ownership.max(boot.ownership_sequence)
                    ..=max_ownership_sequence(&world.economy))
                    .contains(&r.ownership_sequence)
                && (self.last_ledger.max(boot.ledger_boundary)..=self.ledger_tail)
                    .contains(&r.ledger_before)
                && self.last_phase.is_none_or(|at| r.phase_history_index > at)
                && world.institutions.history.get(r.phase_history_index)
                    == Some(&offer_phase_marker(r)?),
            WorldError::InvalidReceipt,
        )?;
        let plan = self.plan(r)?;
        let fresh = self.verify_ledger(r, &plan)?;
        for row in &plan.rows {
            self.trade_purposes.insert(row.cause.clone());
        }
        self.commit(r, plan, &fresh)?;
        self.last_phase = Some(r.phase_history_index);
        self.last_tick = r.tick;
        self.last_ledger = r.ledger_ids.last().map_or(r.ledger_before, |id| id.0);
        self.last_ownership = r.ownership_sequence;
        self.last_rules = r.rules_revision;
        self.phases.insert(r.phase_history_index);
        Ok(())
    }

    fn plan(&self, r: &OfferReceipt) -> Result<Plan, WorldError> {
        let tick = r.tick;
        match &r.input.command {
            OfferCommand::Make {
                seller_by,
                seller,
                buyer,
                good,
                amount,
                payment,
                price,
                expires,
            } => {
                let position = match self.next_offer_position {
                    Some(position) => position,
                    None => self.allocator_start()?,
                };
                let offer = OfferId(position);
                ensure(
                    offer.0 != 0 && !self.offers.contains_key(&offer),
                    WorldError::InvalidReceipt,
                )?;
                let seller_account = self
                    .world
                    .economy
                    .account(*seller)
                    .map_err(|_| WorldError::InvalidReceipt)?;
                let buyer_account = self
                    .world
                    .economy
                    .account(*buyer)
                    .map_err(|_| WorldError::InvalidReceipt)?;
                let seller_owner = self.owner_at(*seller, r.ownership_sequence)?;
                let buyer_owner = self.owner_at(*buyer, r.ownership_sequence)?;
                ensure(
                    *seller != *buyer
                        && seller_owner == *seller_by
                        && owner_existed_at(self.world, seller_owner, r.phase_history_index, tick)?
                        && owner_existed_at(self.world, buyer_owner, r.phase_history_index, tick)?
                        && seller_account.location == buyer_account.location
                        && tick <= *expires,
                    WorldError::InvalidReceipt,
                )?;
                // Only stock the seller already holds can back a proposal.
                ensure(
                    self.funded(*seller, *good, *amount, r.ledger_before)?,
                    WorldError::InvalidReceipt,
                )?;
                Ok(Plan {
                    rows: vec![Row::reserve(*seller, *good, *amount, TRADE_GOODS_PURPOSE)],
                    holds: vec![HoldRef::Fresh],
                    change: Change::Make {
                        offer,
                        seller: *seller,
                        buyer: *buyer,
                        good: *good,
                        amount: *amount,
                        payment: *payment,
                        price: *price,
                        expires: *expires,
                    },
                })
            }
            OfferCommand::Accept { buyer_by, offer } => {
                let state = self.offer_state(*offer)?;
                ensure(open(&state), WorldError::InvalidReceipt)?;
                let goods = state.reservation.ok_or(WorldError::InvalidReceipt)?;
                let hold = self.hold_state(goods)?;
                let seller_account = self
                    .world
                    .economy
                    .account(state.seller)
                    .map_err(|_| WorldError::InvalidReceipt)?;
                let buyer_account = self
                    .world
                    .economy
                    .account(state.buyer)
                    .map_err(|_| WorldError::InvalidReceipt)?;
                let buyer_owner = self.owner_at(state.buyer, r.ownership_sequence)?;
                let seller_owner = self.owner_at(state.seller, r.ownership_sequence)?;
                ensure(
                    buyer_owner == *buyer_by
                        && owner_existed_at(
                            self.world,
                            seller_owner,
                            r.phase_history_index,
                            r.tick,
                        )?
                        && owner_existed_at(
                            self.world,
                            buyer_owner,
                            r.phase_history_index,
                            r.tick,
                        )?
                        && seller_account.location == buyer_account.location
                        && r.tick <= state.expires,
                    WorldError::InvalidReceipt,
                )?;
                // The payment is prefunded: incoming goods are never spendable
                // for their own purchase, so this is checked before any
                // reciprocal transfer in the canonical call order.
                ensure(
                    self.funded(state.buyer, state.payment, state.price, r.ledger_before)?,
                    WorldError::InvalidReceipt,
                )?;
                ensure(
                    hold.account == state.seller
                        && hold.resource == state.good
                        && hold.quantity == state.amount,
                    WorldError::InvalidReceipt,
                )?;
                Ok(Plan {
                    rows: vec![
                        Row::reserve(
                            state.buyer,
                            state.payment,
                            state.price,
                            TRADE_PAYMENT_PURPOSE,
                        ),
                        Row::transfer(
                            state.seller,
                            state.buyer,
                            state.good,
                            state.amount,
                            TRADE_GOODS_PURPOSE,
                        ),
                        Row::transfer(
                            state.buyer,
                            state.seller,
                            state.payment,
                            state.price,
                            TRADE_PAYMENT_PURPOSE,
                        ),
                    ],
                    holds: vec![HoldRef::Existing(goods), HoldRef::Fresh],
                    change: Change::Accept { offer: *offer },
                })
            }
            OfferCommand::Cancel { by, offer } => {
                let state = self.offer_state(*offer)?;
                ensure(open(&state), WorldError::InvalidReceipt)?;
                let goods = state.reservation.ok_or(WorldError::InvalidReceipt)?;
                let hold = self.hold_state(goods)?;
                ensure(
                    self.owner_at(state.seller, r.ownership_sequence)? == *by
                        && owner_existed_at(self.world, *by, r.phase_history_index, r.tick)?,
                    WorldError::InvalidReceipt,
                )?;
                Ok(Plan {
                    rows: vec![Row::release(
                        hold.account,
                        hold.resource,
                        hold.quantity,
                        &hold.purpose,
                    )],
                    holds: vec![HoldRef::Existing(goods)],
                    change: Change::Cancel { offer: *offer },
                })
            }
            OfferCommand::Fail { by, offer, cause } => {
                let state = self.offer_state(*offer)?;
                ensure(open(&state), WorldError::InvalidReceipt)?;
                let goods = state.reservation.ok_or(WorldError::InvalidReceipt)?;
                let hold = self.hold_state(goods)?;
                let seller_owner = self.owner_at(state.seller, r.ownership_sequence)?;
                let buyer_owner = self.owner_at(state.buyer, r.ownership_sequence)?;
                ensure(
                    (*by == seller_owner || *by == buyer_owner)
                        && owner_existed_at(self.world, *by, r.phase_history_index, r.tick)?,
                    WorldError::InvalidReceipt,
                )?;
                Ok(Plan {
                    rows: vec![Row::release(
                        hold.account,
                        hold.resource,
                        hold.quantity,
                        &hold.purpose,
                    )],
                    holds: vec![HoldRef::Existing(goods)],
                    change: Change::Fail {
                        offer: *offer,
                        cause: cause.clone(),
                    },
                })
            }
        }
    }

    /// Verify the exact ledger window, the re-derived attribution and the
    /// allocator identity of every new hold. Returns the fresh hold ids in
    /// allocation order.
    fn verify_ledger(
        &mut self,
        r: &OfferReceipt,
        plan: &Plan,
    ) -> Result<Vec<ReservationId>, WorldError> {
        let claimed: Vec<u64> = r.ledger_ids.iter().map(|id| id.0).collect();
        let after = claimed.last().copied().unwrap_or(r.ledger_before);
        let entries: Vec<&LedgerEntry> = self
            .world
            .economy
            .ledger
            .iter()
            .filter(|entry| entry.id.0 > r.ledger_before && entry.id.0 <= after)
            .collect();
        ensure(
            claimed.len() == plan.rows.len()
                && claimed.iter().all(|id| *id > r.ledger_before)
                && claimed.windows(2).all(|pair| pair[0] < pair[1])
                && entries.len() == plan.rows.len()
                && entries
                    .iter()
                    .map(|entry| entry.id.0)
                    .eq(claimed.iter().copied())
                && entries
                    .iter()
                    .zip(&plan.rows)
                    .all(|(entry, row)| row.matches(entry, r.tick))
                && claimed
                    .iter()
                    .all(|id| !self.claimed.contains(id) && !self.foreign.contains(id)),
            WorldError::InvalidReceipt,
        )?;
        // Both party accounts must be attributed inside the same ownership
        // window and the recorded parties must be the re-derived ones.
        let state = match &plan.change {
            Change::Make { seller, buyer, .. } => (*seller, *buyer),
            Change::Accept { offer } | Change::Cancel { offer } | Change::Fail { offer, .. } => {
                let state = self.offer_state(*offer)?;
                (state.seller, state.buyer)
            }
        };
        let mut parties = Vec::with_capacity(2);
        for account in [state.0, state.1] {
            ensure(
                ownership_fits(
                    self.world,
                    account,
                    r.ownership_sequence,
                    r.tick,
                    r.ledger_before,
                    after,
                )?,
                WorldError::InvalidReceipt,
            )?;
            parties.push((account, self.owner_at(account, r.ownership_sequence)?));
        }
        ensure(r.parties == parties, WorldError::InvalidReceipt)?;
        // Every reserve row is one allocator allocation. Its id is read from the
        // canonical rank of post-boundary `reserve` rows, never from the row's
        // own ordinal, and it must be new.
        let anchor = self.reservation_anchor.ok_or(WorldError::InvalidReceipt)?;
        let mut fresh = Vec::new();
        for (id, row) in claimed.iter().zip(&plan.rows) {
            if row.operation != "reserve" {
                continue;
            }
            let allocated = allocator_id(&self.world.economy, self.ledger_boundary, anchor, *id)
                .ok_or(WorldError::InvalidReceipt)?;
            ensure(
                allocated != 0 && self.allocated.insert(allocated),
                WorldError::InvalidReceipt,
            )?;
            fresh.push(ReservationId(allocated));
        }
        let expected = plan
            .holds
            .iter()
            .filter(|hold| matches!(hold, HoldRef::Fresh))
            .count();
        ensure(expected == fresh.len(), WorldError::InvalidReceipt)?;
        let mut recorded = Vec::with_capacity(plan.holds.len());
        let mut fresh = fresh.into_iter();
        for hold in &plan.holds {
            recorded.push(match hold {
                HoldRef::Existing(id) => *id,
                HoldRef::Fresh => fresh.next().ok_or(WorldError::InvalidReceipt)?,
            });
        }
        ensure(r.reservation_ids == recorded, WorldError::InvalidReceipt)?;
        for id in &claimed {
            self.claimed.insert(*id);
        }
        Ok(recorded)
    }

    fn commit(
        &mut self,
        r: &OfferReceipt,
        plan: Plan,
        holds: &[ReservationId],
    ) -> Result<(), WorldError> {
        match plan.change {
            Change::Make {
                offer,
                seller,
                buyer,
                good,
                amount,
                payment,
                price,
                expires,
            } => {
                ensure(r.offer == offer, WorldError::InvalidReceipt)?;
                let hold = *holds.first().ok_or(WorldError::InvalidReceipt)?;
                self.offers.insert(
                    offer,
                    TradeOffer {
                        id: offer,
                        seller,
                        buyer,
                        good,
                        amount,
                        payment,
                        price,
                        expires,
                        reservation: Some(hold),
                        completed: false,
                        cancelled: false,
                        failed: false,
                        failure_cause: None,
                        shipment: None,
                    },
                );
                self.holds.insert(
                    hold,
                    Reservation {
                        id: hold,
                        account: seller,
                        resource: good,
                        quantity: amount,
                        purpose: TRADE_GOODS_PURPOSE.into(),
                    },
                );
                self.next_offer_position = offer
                    .0
                    .checked_add(1)
                    .ok_or(WorldError::InvalidReceipt)
                    .map(Some)?;
            }
            Change::Accept { offer } => {
                ensure(r.offer == offer, WorldError::InvalidReceipt)?;
                let state = self
                    .offers
                    .get_mut(&offer)
                    .ok_or(WorldError::InvalidReceipt)?;
                let goods = state.reservation.ok_or(WorldError::InvalidReceipt)?;
                state.completed = true;
                state.reservation = None;
                ensure(
                    self.holds.remove(&goods).is_some(),
                    WorldError::InvalidReceipt,
                )?;
            }
            Change::Cancel { offer } => {
                ensure(r.offer == offer, WorldError::InvalidReceipt)?;
                let state = self
                    .offers
                    .get_mut(&offer)
                    .ok_or(WorldError::InvalidReceipt)?;
                let goods = state.reservation.ok_or(WorldError::InvalidReceipt)?;
                state.cancelled = true;
                state.reservation = None;
                ensure(
                    self.holds.remove(&goods).is_some(),
                    WorldError::InvalidReceipt,
                )?;
            }
            Change::Fail { offer, cause } => {
                ensure(r.offer == offer, WorldError::InvalidReceipt)?;
                let state = self
                    .offers
                    .get_mut(&offer)
                    .ok_or(WorldError::InvalidReceipt)?;
                let goods = state.reservation.ok_or(WorldError::InvalidReceipt)?;
                state.failed = true;
                state.failure_cause = Some(cause);
                state.reservation = None;
                ensure(
                    self.holds.remove(&goods).is_some(),
                    WorldError::InvalidReceipt,
                )?;
            }
        }
        Ok(())
    }

    fn finish(self) -> Result<(), WorldError> {
        let boot = &self.world.offer_journal.bootstrap;
        // With a `Make`, replay must have walked the allocator to exactly
        // Economy's position: too few leaves it short and too many overshoots,
        // and both mean an unreceipted or forged offer id.
        let allocator_ok = match self.next_offer_position {
            Some(position) => self.world.economy.next_offer().0 == position,
            None => true,
        };
        ensure(
            // Every runtime offer is receipted and every bootstrap offer is
            // still exactly the imported record.
            self.offers == self.world.economy.offers
                && allocator_ok
                // Every replayed open hold still exists exactly...
                && self.holds.iter().all(|(id, hold)| {
                    self.world.economy.reservations.get(id) == Some(hold)
                })
                // ...and every surviving trade hold is either a replayed open
                // hold or an unchanged imported opening hold.
                && self.world.economy.reservations.iter().all(|(id, hold)| {
                    !is_trade_hold(&hold.purpose)
                        || self.holds.get(id) == Some(hold)
                        || self.imported.get(id) == Some(hold)
                })
                // Every post-boundary trade ledger row is claimed. The closure
                // is keyed on the operation as well as the cause, because a
                // recipe may legally use `trade_goods` as its source and that
                // produces a `production` row with the same cause.
                // A released imported hold may also share a contract cause.
                // Exclude only exact foreign receipt ids. Mandatory whole-World
                // validation replays those stores separately; these declarations
                // are not authentication or sufficient standalone validation.
                && self.world.economy.ledger.iter().all(|entry| {
                    !(entry.id.0 > boot.ledger_boundary
                        && matches!(
                            entry.operation.as_str(),
                            "reserve" | "release" | "reserved_transfer"
                        )
                        && (is_trade_hold(&entry.cause)
                            || self.trade_purposes.contains(&entry.cause)))
                        || self.claimed.contains(&entry.id.0)
                        || self.foreign.contains(&entry.id.0)
                })
                && self.claimed.is_disjoint(&self.foreign)
                // Orphan phase markers are rejected even with no receipts.
                && self.world.institutions.history.iter().enumerate().all(
                    |(index, entry)| {
                        !entry.starts_with(OFFER_PHASE_PREFIX) || self.phases.contains(&index)
                    }
                ),
            WorldError::InvalidReceipt,
        )
    }
}

/// Are the recorded imported holds consistent with the canonical allocation
/// evidence, without assuming `ReservationId(n)` is the n-th `reserve` row?
///
/// An imported counter may have skipped ids, so the journal cannot number its
/// own allocations. What it can still say is order and shape: ids are assigned
/// from the monotonic counter, so allocation order is journal order, each hold
/// must match a distinct pre-boundary `reserve` row of its exact account,
/// resource, quantity and purpose, and no shape may be claimed by more holds
/// than remain outstanding at the boundary.
///
/// Every count is taken from rows at or before the boundary. A later,
/// same-shape row must not inflate the outstanding count and resurrect a
/// released imported hold.
fn imported_holds_consistent(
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
    let mut claimed = BTreeMap::new();
    for hold in holds.values() {
        let key = (
            hold.account,
            hold.resource,
            hold.quantity,
            hold.purpose.clone(),
        );
        *claimed.entry(key).or_insert(0i64) += 1;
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

impl World {
    pub fn offer_receipts(&self) -> &[OfferReceipt] {
        &self.offer_journal.receipts
    }

    /// Exact retry first, before any clock check, so a reloaded client can
    /// replay a command at a later tick and receive the frozen receipt.
    pub fn apply_offer(&mut self, input: OfferInput) -> Result<OfferReceipt, WorldError> {
        if let Some(old) = self
            .offer_journal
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
        self.transaction(|world| world.apply_offer_inner(input))
    }

    fn owner_active(&self, owner: AccountOwner) -> bool {
        match owner {
            AccountOwner::Person(id) => self
                .people
                .get(&id)
                .is_some_and(|person| person.life == LifeState::Alive),
            AccountOwner::Organization(id) => self
                .institutions
                .organizations
                .get(&id)
                .is_some_and(|organization| !organization.dissolved),
        }
    }

    fn offer_target(&self, id: OfferId) -> Result<TradeOffer, WorldError> {
        self.economy
            .offers
            .get(&id)
            .cloned()
            .ok_or(WorldError::InvalidReference)
    }

    fn require_open_offer(&self, offer: &TradeOffer) -> Result<(), WorldError> {
        ensure(
            open(offer),
            WorldError::Economy(crate::economy::EconomyError::InvalidState),
        )
    }

    fn apply_offer_inner(&mut self, input: OfferInput) -> Result<OfferReceipt, WorldError> {
        ensure(
            offer_input_shape_ok(&input) && input.observed_at == self.tick,
            WorldError::InvalidObservation,
        )?;
        let tick = self.tick;
        let sequence = u64::try_from(self.offer_journal.receipts.len())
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
        let ownership_sequence = max_ownership_sequence(&self.economy);
        let ledger_len = self.economy.ledger.len();
        // Both allocators are read before the Economy call: acceptance allocates
        // and consumes a payment hold in one call, so neither the surviving map
        // nor a row ordinal can recover its id afterwards.
        let reservation_anchor = self.economy.next_reservation().0;
        let offer_anchor = self.economy.next_offer().0;
        let (offer, seller, buyer, rows, reservation_ids) = match input.command.clone() {
            OfferCommand::Make {
                seller_by,
                seller,
                buyer,
                good,
                amount,
                payment,
                price,
                expires,
            } => {
                ensure(tick <= expires, WorldError::InvalidObservation)?;
                // Seller control is proven; the buyer is only required to exist
                // and to have a live current owner. Proposal is not consent, and
                // it never checks or reserves buyer funds.
                self.ensure_controls(seller_by, &[seller])?;
                let seller_account = self.economy.account(seller).map_err(WorldError::Economy)?;
                let buyer_account = self.economy.account(buyer).map_err(WorldError::Economy)?;
                ensure(
                    self.owner_active(buyer_account.owner),
                    WorldError::InvalidReference,
                )?;
                ensure(
                    seller_account.location == buyer_account.location,
                    WorldError::InvalidReference,
                )?;
                let id = self
                    .economy
                    .make_offer(seller, buyer, good, amount, payment, price, expires, tick)
                    .map_err(WorldError::Economy)?;
                let state = self.offer_target(id)?;
                let hold = state.reservation.ok_or(WorldError::InvalidReceipt)?;
                ensure(
                    id == OfferId(offer_anchor)
                        && hold == ReservationId(reservation_anchor)
                        && self.economy.next_reservation().0
                            == reservation_anchor
                                .checked_add(1)
                                .ok_or(WorldError::Overflow)?,
                    WorldError::InvalidReceipt,
                )?;
                (
                    id,
                    seller,
                    buyer,
                    vec![Row::reserve(seller, good, amount, TRADE_GOODS_PURPOSE)],
                    vec![hold],
                )
            }
            OfferCommand::Accept { buyer_by, offer } => {
                let state = self.offer_target(offer)?;
                self.require_open_offer(&state)?;
                ensure(
                    tick <= state.expires,
                    WorldError::Economy(crate::economy::EconomyError::InvalidState),
                )?;
                self.ensure_controls(buyer_by, &[state.buyer])?;
                let seller_owner = self
                    .economy
                    .account(state.seller)
                    .map_err(WorldError::Economy)?
                    .owner;
                ensure(
                    self.owner_active(seller_owner),
                    WorldError::InvalidReference,
                )?;
                let goods = state.reservation.ok_or(WorldError::InvalidReceipt)?;
                let hold = self
                    .economy
                    .reservations
                    .get(&goods)
                    .cloned()
                    .ok_or(WorldError::InvalidReceipt)?;
                ensure(
                    hold.account == state.seller
                        && hold.resource == state.good
                        && hold.quantity == state.amount,
                    WorldError::InvalidReceipt,
                )?;
                self.economy
                    .accept_offer(offer, tick)
                    .map_err(WorldError::Economy)?;
                let payment = ReservationId(reservation_anchor);
                ensure(
                    self.economy.next_reservation().0
                        == reservation_anchor
                            .checked_add(1)
                            .ok_or(WorldError::Overflow)?,
                    WorldError::InvalidReceipt,
                )?;
                (
                    offer,
                    state.seller,
                    state.buyer,
                    vec![
                        Row::reserve(
                            state.buyer,
                            state.payment,
                            state.price,
                            TRADE_PAYMENT_PURPOSE,
                        ),
                        Row::transfer(
                            state.seller,
                            state.buyer,
                            state.good,
                            state.amount,
                            TRADE_GOODS_PURPOSE,
                        ),
                        Row::transfer(
                            state.buyer,
                            state.seller,
                            state.payment,
                            state.price,
                            TRADE_PAYMENT_PURPOSE,
                        ),
                    ],
                    vec![goods, payment],
                )
            }
            OfferCommand::Cancel { by, offer } => {
                let state = self.offer_target(offer)?;
                self.require_open_offer(&state)?;
                // Revocation belongs to the offeror only: the hold is entirely
                // the seller's, and a buyer who cannot pay has `Fail`.
                self.ensure_controls(by, &[state.seller])?;
                let goods = state.reservation.ok_or(WorldError::InvalidReceipt)?;
                let hold = self
                    .economy
                    .reservations
                    .get(&goods)
                    .cloned()
                    .ok_or(WorldError::InvalidReceipt)?;
                self.economy
                    .cancel_offer(offer, tick)
                    .map_err(WorldError::Economy)?;
                ensure(
                    self.economy.next_reservation().0 == reservation_anchor,
                    WorldError::InvalidReceipt,
                )?;
                (
                    offer,
                    state.seller,
                    state.buyer,
                    vec![Row::release(
                        hold.account,
                        hold.resource,
                        hold.quantity,
                        &hold.purpose,
                    )],
                    vec![goods],
                )
            }
            OfferCommand::Fail { by, offer, cause } => {
                let state = self.offer_target(offer)?;
                self.require_open_offer(&state)?;
                // Either current live party may record the failure; the other
                // party may already be dead or dissolved. There is deliberately
                // no detached host override when neither party is live.
                let seller_owner = self
                    .economy
                    .account(state.seller)
                    .map_err(WorldError::Economy)?
                    .owner;
                let buyer_owner = self
                    .economy
                    .account(state.buyer)
                    .map_err(WorldError::Economy)?
                    .owner;
                let party = if seller_owner == by {
                    state.seller
                } else {
                    ensure(buyer_owner == by, WorldError::InvalidReference)?;
                    state.buyer
                };
                self.ensure_controls(by, &[party])?;
                let goods = state.reservation.ok_or(WorldError::InvalidReceipt)?;
                let hold = self
                    .economy
                    .reservations
                    .get(&goods)
                    .cloned()
                    .ok_or(WorldError::InvalidReceipt)?;
                self.economy
                    .fail_offer(offer, tick, &cause)
                    .map_err(WorldError::Economy)?;
                ensure(
                    self.economy.next_reservation().0 == reservation_anchor,
                    WorldError::InvalidReceipt,
                )?;
                (
                    offer,
                    state.seller,
                    state.buyer,
                    vec![Row::release(
                        hold.account,
                        hold.resource,
                        hold.quantity,
                        &hold.purpose,
                    )],
                    vec![goods],
                )
            }
        };
        let added = self
            .economy
            .ledger
            .get(ledger_len..)
            .ok_or(WorldError::InvalidReceipt)?;
        ensure(
            added.len() == rows.len()
                && added
                    .iter()
                    .zip(&rows)
                    .all(|(entry, row)| row.matches(entry, tick)),
            WorldError::InvalidReceipt,
        )?;
        let ledger_ids: Vec<LedgerId> = added.iter().map(|entry| entry.id).collect();
        let after = ledger_ids.last().map_or(ledger_before, |id| id.0);
        let mut parties = Vec::with_capacity(2);
        for account in [seller, buyer] {
            ensure(
                ownership_fits(
                    self,
                    account,
                    ownership_sequence,
                    tick,
                    ledger_before,
                    after,
                )?,
                WorldError::InvalidReference,
            )?;
            parties.push((
                account,
                self.owner_at_sequence(account, ownership_sequence)?,
            ));
        }
        let receipt = OfferReceipt {
            sequence,
            input,
            tick,
            rules_revision: self.rules_revision,
            ownership_sequence,
            ledger_before,
            phase_history_index: self.institutions.history.len(),
            offer,
            parties,
            ledger_ids,
            reservation_ids,
        };
        self.institutions
            .history
            .push(offer_phase_marker(&receipt)?);
        self.offer_journal.receipts.push(receipt.clone());
        Ok(receipt)
    }

    pub(super) fn validate_offers(&self) -> Result<(), WorldError> {
        self.validate_offers_bootstrap()?;
        let mut replay = Replay::new(self);
        for (index, receipt) in self.offer_journal.receipts.iter().enumerate() {
            replay.receipt(index, receipt)?;
        }
        replay.finish()
    }

    fn validate_offers_bootstrap(&self) -> Result<(), WorldError> {
        let boot = &self.offer_journal.bootstrap;
        let economy = &self.economy;
        let tail = economy.ledger.iter().map(|e| e.id.0).max().unwrap_or(0);
        // A hold cannot be claimed by two lifecycles at import either.
        let mut foreign_holds = BTreeSet::new();
        foreign_holds.extend(self.contract_journal.bootstrap.reservations.keys().copied());
        foreign_holds.extend(
            self.contract_journal
                .bootstrap
                .imported_local_holds
                .keys()
                .copied(),
        );
        foreign_holds.extend(
            economy
                .shipments
                .values()
                .filter_map(|shipment| shipment.escrow_reservation),
        );
        for contract in economy.contracts.values() {
            foreign_holds.extend(
                [contract.goods_reservation, contract.payment_reservation]
                    .into_iter()
                    .flatten(),
            );
        }
        let open_offers: BTreeMap<OfferId, TradeOffer> = boot
            .offers
            .iter()
            .filter(|(_, offer)| open(offer))
            .map(|(id, offer)| (*id, offer.clone()))
            .collect();
        let expected_open_holds: BTreeSet<ReservationId> = open_offers
            .values()
            .filter_map(|offer| offer.reservation)
            .collect();
        ensure(
            boot.tick <= self.tick
                && (1..=self.rules_revision).contains(&boot.rules_revision)
                && self
                    .rule_snapshot(boot.rules_revision)
                    .is_ok_and(|snapshot| snapshot.captured_at <= boot.tick)
                && boot.ledger_boundary <= tail
                && economy
                    .ledger
                    .iter()
                    .filter(|entry| entry.id.0 <= boot.ledger_boundary)
                    .all(|entry| entry.tick <= boot.tick)
                && boot.ownership_sequence <= max_ownership_sequence(economy)
                // Offer terms are immutable once Economy created them, so the
                // bootstrap can be checked against the surviving record even
                // after receipts legitimately changed its status.
                && boot.offers.iter().all(|(id, offer)| {
                    *id == offer.id
                        && economy.offers.get(id).is_some_and(|current| {
                            current.id == offer.id
                                && current.seller == offer.seller
                                && current.buyer == offer.buyer
                                && current.good == offer.good
                                && current.amount == offer.amount
                                && current.payment == offer.payment
                                && current.price == offer.price
                                && current.expires == offer.expires
                                // A still-open imported offer keeps exactly the
                                // imported hold; only a receipt may detach it.
                                && (!open(current)
                                    || current.reservation == offer.reservation)
                        })
                })
                && expected_open_holds
                    == boot.open_holds.keys().copied().collect::<BTreeSet<_>>()
                // An imported open offer keeps a hold of its own shape, and a
                // legal non-`trade_goods` purpose is preserved rather than
                // banned: replay derives the release cause from the actual row.
                && open_offers.iter().all(|(_, offer)| {
                    let Some(hold) = offer.reservation else {
                        return false;
                    };
                    boot.open_holds.get(&hold).is_some_and(|reservation| {
                        reservation.id == hold
                            && reservation.account == offer.seller
                            && reservation.resource == offer.good
                            && reservation.quantity == offer.amount
                    }) && !foreign_holds.contains(&hold)
                })
                // Unreferenced imported trade holds are opening state, not a
                // journal claim, and no receipt can name them, so they must
                // still exist unchanged. They are additionally proved against
                // the immutable pre-boundary allocation evidence below, never by
                // an exemption for a purpose or id shape.
                && boot.imported_trade_holds.iter().all(|(id, hold)| {
                    *id == hold.id
                        && is_trade_hold(&hold.purpose)
                        && economy.reservations.get(id) == Some(hold)
                        && !expected_open_holds.contains(id)
                        && !foreign_holds.contains(id)
                })
                && reservation_anchor(economy, boot.ledger_boundary).is_some_and(|anchor| {
                    let mut holds = boot.open_holds.clone();
                    holds.extend(boot.imported_trade_holds.clone());
                    holds.len() == boot.open_holds.len() + boot.imported_trade_holds.len()
                        && imported_holds_consistent(
                            economy,
                            boot.ledger_boundary,
                            anchor,
                            &holds,
                        )
                }),
            WorldError::InvalidConfiguration,
        )
    }
}

#[cfg(test)]
mod ledger_binding_tests {
    use super::*;
    use crate::{
        institutions::Institutions,
        justice::{Justice, LegalProfile},
        people::{ActionTemplateConfig, DecisionConfig, Individual},
        resources::{Catalogue, ResourceDefinition},
    };
    use fde_types::PersonId;

    #[test]
    fn verify_ledger_rejects_nonexistent_declared_release_id() {
        let (seller_owner, buyer_owner) = (
            AccountOwner::Person(PersonId(1)),
            AccountOwner::Person(PersonId(2)),
        );
        let resource = ResourceId(1);
        let amount = Quantity::from_scaled(1).unwrap();
        let mut catalogue = Catalogue::new(1);
        let mut goods = ResourceDefinition::stock(resource, "goods", "goods", "unit");
        goods.transferable = true;
        catalogue.insert(goods).unwrap();
        let mut economy = Economy::new(catalogue);
        let seller = economy.create_account(seller_owner, None).unwrap();
        let buyer = economy.create_account(buyer_owner, None).unwrap();
        economy
            .initialize(seller, resource, amount, "stock")
            .unwrap();
        let offer = economy
            .make_offer(
                seller,
                buyer,
                resource,
                amount,
                resource,
                Quantity::ZERO,
                Tick::new(10),
                Tick::ZERO,
            )
            .unwrap();
        let mut world = World::new(
            Tick::ZERO,
            BTreeMap::from([
                (PersonId(1), Individual::new(PersonId(1), "seller")),
                (PersonId(2), Individual::new(PersonId(2), "buyer")),
            ]),
            economy,
            Institutions::new([]).unwrap(),
            Justice::new(LegalProfile::default()).unwrap(),
            ActionTemplateConfig {
                version: 1,
                templates: vec![],
            },
            DecisionConfig::default(),
        )
        .unwrap();
        let receipt = world
            .apply_offer(OfferInput {
                input_id: "cancel".into(),
                observed_at: Tick::ZERO,
                source: "host".into(),
                proof: "proof-cancel".into(),
                command: OfferCommand::Cancel {
                    by: seller_owner,
                    offer,
                },
            })
            .unwrap();
        world.validate().unwrap();
        let restored: World =
            serde_json::from_value(serde_json::to_value(&world).unwrap()).unwrap();
        assert_eq!(restored, world, "honest whole-World control");
        let restored_economy: Economy =
            serde_json::from_value(serde_json::to_value(&world.economy).unwrap()).unwrap();
        assert_eq!(restored_economy, world.economy);

        let mut replay = Replay::new(&world);
        let plan = replay.plan(&receipt).unwrap();
        assert_eq!(
            replay.verify_ledger(&receipt, &plan),
            Ok(receipt.reservation_ids.clone())
        );

        let mut forged = receipt.clone();
        forged.ledger_ids = vec![LedgerId(receipt.ledger_ids[0].0 + 1)];
        assert!(forged.ledger_ids[0].0 > world.economy.ledger.last().unwrap().id.0);
        let mut replay = Replay::new(&world);
        let plan = replay.plan(&forged).unwrap();
        // Isolate this function's obligation: the real window still has one
        // correctly shaped release, but its id is not the declared id. Whole-
        // World closure rejects this simple forgery independently, so this is
        // a local verifier regression, not evidence of a whole-World exploit.
        assert_eq!(
            replay.verify_ledger(&forged, &plan),
            Err(WorldError::InvalidReceipt)
        );
    }
}
