//! The obligations ledger: a receipted record of who owes whom.
//!
//! Recording, defaulting or forgiving a debt authorizes nothing and moves no
//! balance; only a payment does, as a real ledger transfer claimed by exactly
//! one receipt. Core treats every kind of obligation alike and validates
//! invariants only: who may bind, pay, declare default or forgive is decided
//! here by account ownership, while when and why belong to the host. Stored
//! figures are never trusted: validation re-derives them from terms and
//! receipts.

use std::collections::{BTreeMap, BTreeSet};

use fde_types::{Quantity, ResourceId, Tick};
use serde::{Deserialize, Serialize};

use super::logistics::{ensure, max_ownership_sequence, well_formed};
use super::split::AvailableSweep;
use super::{World, WorldError};
use crate::economy::{AccountId, AccountOwner, LedgerId, LedgerMovement};
use crate::people::LifeState;

const PPM: i128 = 1_000_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ObligationId(pub u64);

/// A label for policy and reporting. Core treats every kind identically.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObligationKind {
    Wage,
    Loan,
    Tax,
    Supply,
    Other,
}

/// Simple late interest: `rate_ppm` of the outstanding principal for each whole
/// `period_ticks` elapsed after the due tick, never compounded, rounded down to
/// the resource's precision.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InterestRule {
    pub rate_ppm: u32,
    pub period_ticks: u64,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObligationTerms {
    pub kind: ObligationKind,
    pub debtor: AccountId,
    pub creditor: AccountId,
    pub resource: ResourceId,
    pub principal: Quantity,
    pub due_at: Tick,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interest: Option<InterestRule>,
    pub cause: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObligationStatus {
    Open,
    /// Declared late by the creditor. Still owed, still accruing, still payable.
    Defaulted,
    Settled,
    WrittenOff,
}

impl ObligationStatus {
    fn closed(self) -> bool {
        matches!(self, Self::Settled | Self::WrittenOff)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Obligation {
    pub id: ObligationId,
    pub terms: ObligationTerms,
    /// Owners when the debt was created. The debt follows its accounts.
    pub debtor_owner: AccountOwner,
    pub creditor_owner: AccountOwner,
    pub created_at: Tick,
    pub status: ObligationStatus,
    pub principal_outstanding: Quantity,
    pub interest_outstanding: Quantity,
    /// Whole interest periods already added to `interest_outstanding`.
    pub periods_accrued: u64,
}

/// What is owed at a tick, including interest not yet added to the record.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ObligationOwed {
    pub principal: Quantity,
    pub interest: Quantity,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ObligationCommand {
    /// The debtor binds itself. `by` must own the debtor account.
    Create {
        by: AccountOwner,
        terms: ObligationTerms,
    },
    /// Pays `min(amount, owed)`, interest first. `by` must own the debtor account.
    Pay {
        by: AccountOwner,
        obligation: ObligationId,
        amount: Quantity,
    },
    /// The creditor declares a late debt in default.
    Default {
        by: AccountOwner,
        obligation: ObligationId,
    },
    /// The creditor forgives what is owed.
    WriteOff {
        by: AccountOwner,
        obligation: ObligationId,
    },
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObligationInput {
    pub input_id: String,
    pub observed_at: Tick,
    pub source: String,
    pub proof: String,
    pub command: ObligationCommand,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ObligationOutcome {
    Created,
    Paid {
        principal: Quantity,
        interest: Quantity,
    },
    /// The debtor could not cover the payment; nothing moved.
    Short {
        available: Quantity,
    },
    Defaulted,
    WrittenOff {
        principal: Quantity,
        interest: Quantity,
    },
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObligationReceipt {
    pub sequence: u64,
    pub input: ObligationInput,
    pub tick: Tick,
    pub obligation: ObligationId,
    pub outcome: ObligationOutcome,
    /// The one transfer row of a payment; empty otherwise.
    pub ledger_ids: Vec<LedgerId>,
    pub ledger_before: u64,
    pub ownership_sequence: u64,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ObligationStore {
    obligations: Vec<Obligation>,
    receipts: Vec<ObligationReceipt>,
}

impl ObligationStore {
    pub(super) fn is_empty(&self) -> bool {
        self.obligations.is_empty() && self.receipts.is_empty()
    }

    pub(super) fn ledger_ids(&self) -> impl Iterator<Item = u64> + '_ {
        self.receipts
            .iter()
            .flat_map(|receipt| receipt.ledger_ids.iter().map(|id| id.0))
    }
}

fn quantity(scaled: i128) -> Result<Quantity, WorldError> {
    i64::try_from(scaled)
        .ok()
        .and_then(Quantity::from_scaled)
        .ok_or(WorldError::Overflow)
}

/// Adds the interest of every whole period elapsed up to `tick`.
fn accrue(record: &mut Obligation, tick: Tick, step: i128) -> Result<(), WorldError> {
    let Some(rule) = record.terms.interest else {
        return Ok(());
    };
    if record.status.closed() {
        return Ok(());
    }
    let late = tick.get().saturating_sub(record.terms.due_at.get());
    let periods = late / rule.period_ticks;
    let new = periods.saturating_sub(record.periods_accrued);
    if new == 0 {
        return Ok(());
    }
    let per_period = i128::from(record.principal_outstanding.scaled())
        .checked_mul(i128::from(rule.rate_ppm))
        .ok_or(WorldError::Overflow)?
        / PPM
        / step
        * step;
    let added = per_period
        .checked_mul(i128::from(new))
        .ok_or(WorldError::Overflow)?;
    record.interest_outstanding = quantity(
        i128::from(record.interest_outstanding.scaled())
            .checked_add(added)
            .ok_or(WorldError::Overflow)?,
    )?;
    record.periods_accrued = periods;
    Ok(())
}

/// The one transition both the live command and validation replay run.
/// `available` is what the debtor account holds of the resource.
fn transition(
    record: &mut Obligation,
    command: &ObligationCommand,
    tick: Tick,
    step: i128,
    available: Quantity,
) -> Result<ObligationOutcome, WorldError> {
    ensure(!record.status.closed(), WorldError::InvalidReference)?;
    accrue(record, tick, step)?;
    let (principal, interest) = (record.principal_outstanding, record.interest_outstanding);
    match command {
        ObligationCommand::Create { .. } => Err(WorldError::InvalidReceipt),
        ObligationCommand::Pay { amount, .. } => {
            ensure(
                *amount > Quantity::ZERO && i128::from(amount.scaled()) % step == 0,
                WorldError::InvalidBinding,
            )?;
            let owed = i128::from(principal.scaled()) + i128::from(interest.scaled());
            let paying = i128::from(amount.scaled()).min(owed);
            if i128::from(available.scaled()) < paying {
                return Ok(ObligationOutcome::Short { available });
            }
            let to_interest = paying.min(i128::from(interest.scaled()));
            let to_principal = paying - to_interest;
            record.interest_outstanding = quantity(i128::from(interest.scaled()) - to_interest)?;
            record.principal_outstanding = quantity(i128::from(principal.scaled()) - to_principal)?;
            if paying == owed {
                record.status = ObligationStatus::Settled;
            }
            Ok(ObligationOutcome::Paid {
                principal: quantity(to_principal)?,
                interest: quantity(to_interest)?,
            })
        }
        ObligationCommand::Default { .. } => {
            ensure(
                record.status == ObligationStatus::Open && tick > record.terms.due_at,
                WorldError::InvalidReference,
            )?;
            record.status = ObligationStatus::Defaulted;
            Ok(ObligationOutcome::Defaulted)
        }
        ObligationCommand::WriteOff { .. } => {
            record.principal_outstanding = Quantity::ZERO;
            record.interest_outstanding = Quantity::ZERO;
            record.status = ObligationStatus::WrittenOff;
            Ok(ObligationOutcome::WrittenOff {
                principal,
                interest,
            })
        }
    }
}

fn input_shape_ok(input: &ObligationInput) -> bool {
    [&input.input_id, &input.source, &input.proof]
        .into_iter()
        .all(|text| well_formed(text))
}

impl World {
    pub fn obligations(&self) -> &[Obligation] {
        &self.obligation_journal.obligations
    }

    pub fn obligation_receipts(&self) -> &[ObligationReceipt] {
        &self.obligation_journal.receipts
    }

    /// Principal and interest owed at `tick`, without changing the record.
    pub fn obligation_owed(
        &self,
        id: ObligationId,
        tick: Tick,
    ) -> Result<ObligationOwed, WorldError> {
        let mut record = self.obligation(id)?.clone();
        let step = self.obligation_step(record.terms.resource)?;
        accrue(&mut record, tick, step)?;
        Ok(ObligationOwed {
            principal: record.principal_outstanding,
            interest: record.interest_outstanding,
        })
    }

    fn obligation(&self, id: ObligationId) -> Result<&Obligation, WorldError> {
        id.0.checked_sub(1)
            .and_then(|index| usize::try_from(index).ok())
            .and_then(|index| self.obligation_journal.obligations.get(index))
            .ok_or(WorldError::InvalidReference)
    }

    /// The smallest amount the resource can express, in scaled units.
    fn obligation_step(&self, resource: ResourceId) -> Result<i128, WorldError> {
        let precision = self
            .economy
            .catalogue
            .get(resource)
            .ok_or(WorldError::InvalidBinding)?
            .precision;
        3u32.checked_sub(u32::from(precision))
            .and_then(|exponent| 10i128.checked_pow(exponent))
            .ok_or(WorldError::InvalidBinding)
    }

    fn obligation_party_present(&self, owner: AccountOwner) -> bool {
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

    fn obligation_terms_ok(&self, terms: &ObligationTerms) -> Result<(), WorldError> {
        ensure(
            well_formed(&terms.cause)
                && terms.debtor != terms.creditor
                && terms.principal > Quantity::ZERO
                && terms.due_at >= self.tick
                && terms.interest.is_none_or(|rule| {
                    (1..=1_000_000).contains(&rule.rate_ppm) && rule.period_ticks > 0
                }),
            WorldError::InvalidBinding,
        )?;
        self.economy
            .catalogue
            .validate_transfer(terms.resource, terms.principal)
            .map_err(|_| WorldError::InvalidBinding)
    }

    /// Apply one obligation command. An identical resend returns the stored
    /// receipt and changes nothing; a different payload under the same
    /// `input_id` is `ConflictingInput`.
    pub fn apply_obligation(
        &mut self,
        input: ObligationInput,
    ) -> Result<ObligationReceipt, WorldError> {
        if let Some(previous) = self
            .obligation_journal
            .receipts
            .iter()
            .find(|previous| previous.input.input_id == input.input_id)
        {
            return if previous.input == input {
                Ok(previous.clone())
            } else {
                Err(WorldError::ConflictingInput)
            };
        }
        self.transaction(|world| world.apply_obligation_inner(input))
    }

    fn apply_obligation_inner(
        &mut self,
        input: ObligationInput,
    ) -> Result<ObligationReceipt, WorldError> {
        ensure(
            input_shape_ok(&input) && input.observed_at == self.tick,
            WorldError::InvalidObservation,
        )?;
        let tick = self.tick;
        let ledger_before = self.economy.ledger.last().map_or(0, |entry| entry.id.0);
        let mut ledger_ids = Vec::new();
        let (id, outcome) = match &input.command {
            ObligationCommand::Create { by, terms } => {
                self.obligation_terms_ok(terms)?;
                let debtor = self
                    .economy
                    .account(terms.debtor)
                    .map_err(WorldError::Economy)?
                    .owner;
                let creditor = self
                    .economy
                    .account(terms.creditor)
                    .map_err(WorldError::Economy)?
                    .owner;
                ensure(
                    debtor == *by && debtor != creditor && self.obligation_party_present(debtor),
                    WorldError::InvalidBinding,
                )?;
                let id = u64::try_from(self.obligation_journal.obligations.len())
                    .ok()
                    .and_then(|count| count.checked_add(1))
                    .map(ObligationId)
                    .ok_or(WorldError::Overflow)?;
                self.obligation_journal.obligations.push(Obligation {
                    id,
                    terms: terms.clone(),
                    debtor_owner: debtor,
                    creditor_owner: creditor,
                    created_at: tick,
                    status: ObligationStatus::Open,
                    principal_outstanding: terms.principal,
                    interest_outstanding: Quantity::ZERO,
                    periods_accrued: 0,
                });
                (id, ObligationOutcome::Created)
            }
            ObligationCommand::Pay { by, obligation, .. }
            | ObligationCommand::Default { by, obligation }
            | ObligationCommand::WriteOff { by, obligation } => {
                let mut record = self.obligation(*obligation)?.clone();
                let terms = record.terms.clone();
                let acting = match input.command {
                    ObligationCommand::Pay { .. } => terms.debtor,
                    _ => terms.creditor,
                };
                let owner = self
                    .economy
                    .account(acting)
                    .map_err(WorldError::Economy)?
                    .owner;
                ensure(
                    owner == *by && self.obligation_party_present(owner),
                    WorldError::InvalidBinding,
                )?;
                let step = self.obligation_step(terms.resource)?;
                let available = self
                    .economy
                    .try_available(terms.debtor, terms.resource)
                    .map_err(WorldError::Economy)?;
                let outcome = transition(&mut record, &input.command, tick, step, available)?;
                if let ObligationOutcome::Paid {
                    principal,
                    interest,
                } = outcome
                {
                    let amount =
                        quantity(i128::from(principal.scaled()) + i128::from(interest.scaled()))?;
                    let rows = self.economy.ledger.len();
                    self.economy
                        .transfer(terms.debtor, terms.creditor, terms.resource, amount, tick)
                        .map_err(WorldError::Economy)?;
                    ensure(
                        rows.checked_add(1) == Some(self.economy.ledger.len()),
                        WorldError::InvalidReceipt,
                    )?;
                    ledger_ids.push(
                        self.economy
                            .ledger
                            .last()
                            .ok_or(WorldError::InvalidReceipt)?
                            .id,
                    );
                }
                let index = usize::try_from(obligation.0 - 1).map_err(|_| WorldError::Overflow)?;
                self.obligation_journal.obligations[index] = record;
                (*obligation, outcome)
            }
        };
        let sequence = u64::try_from(self.obligation_journal.receipts.len())
            .ok()
            .and_then(|count| count.checked_add(1))
            .ok_or(WorldError::Overflow)?;
        let receipt = ObligationReceipt {
            sequence,
            input,
            tick,
            obligation: id,
            outcome,
            ledger_ids,
            ledger_before,
            ownership_sequence: max_ownership_sequence(&self.economy),
        };
        self.obligation_journal.receipts.push(receipt.clone());
        Ok(receipt)
    }

    /// Replays every receipt from the terms: the stored records, each outcome
    /// and each payment row must be exactly what the commands produce.
    pub(super) fn validate_obligations(&self) -> Result<(), WorldError> {
        let store = &self.obligation_journal;
        if store.is_empty() {
            return Ok(());
        }
        let invalid = WorldError::InvalidReceipt;
        let ledger = &self.economy.ledger;
        let tail = ledger.iter().map(|entry| entry.id.0).max().unwrap_or(0);
        let top_ownership = max_ownership_sequence(&self.economy);
        let mut records: Vec<Obligation> = Vec::new();
        let mut sweep = AvailableSweep::new(self);
        let mut inputs = BTreeSet::new();
        let mut claimed = BTreeSet::new();
        let mut steps = BTreeMap::new();
        let (mut last_tick, mut last_ledger, mut last_ownership) = (Tick::ZERO, 0u64, 0u64);
        for (index, receipt) in store.receipts.iter().enumerate() {
            let sequence = u64::try_from(index).ok().and_then(|n| n.checked_add(1));
            ensure(
                sequence == Some(receipt.sequence)
                    && input_shape_ok(&receipt.input)
                    && inputs.insert(receipt.input.input_id.as_str())
                    && receipt.input.observed_at == receipt.tick
                    && (last_tick..=self.tick).contains(&receipt.tick)
                    && (last_ledger..=tail).contains(&receipt.ledger_before)
                    && (last_ownership..=top_ownership).contains(&receipt.ownership_sequence),
                invalid.clone(),
            )?;
            let owner_then = |account| self.owner_at_sequence(account, receipt.ownership_sequence);
            let outcome = match &receipt.input.command {
                ObligationCommand::Create { by, terms } => {
                    let id = u64::try_from(records.len())
                        .ok()
                        .and_then(|count| count.checked_add(1))
                        .map(ObligationId);
                    let (debtor, creditor) =
                        (owner_then(terms.debtor)?, owner_then(terms.creditor)?);
                    ensure(
                        id == Some(receipt.obligation)
                            && debtor == *by
                            && debtor != creditor
                            && well_formed(&terms.cause)
                            && terms.debtor != terms.creditor
                            && terms.principal > Quantity::ZERO
                            && terms.due_at >= receipt.tick
                            && terms.interest.is_none_or(|rule| {
                                (1..=1_000_000).contains(&rule.rate_ppm) && rule.period_ticks > 0
                            })
                            && self
                                .economy
                                .catalogue
                                .validate_transfer(terms.resource, terms.principal)
                                .is_ok(),
                        invalid.clone(),
                    )?;
                    records.push(Obligation {
                        id: receipt.obligation,
                        terms: terms.clone(),
                        debtor_owner: debtor,
                        creditor_owner: creditor,
                        created_at: receipt.tick,
                        status: ObligationStatus::Open,
                        principal_outstanding: terms.principal,
                        interest_outstanding: Quantity::ZERO,
                        periods_accrued: 0,
                    });
                    ObligationOutcome::Created
                }
                command @ (ObligationCommand::Pay { by, obligation, .. }
                | ObligationCommand::Default { by, obligation }
                | ObligationCommand::WriteOff { by, obligation }) => {
                    let record = obligation
                        .0
                        .checked_sub(1)
                        .and_then(|at| usize::try_from(at).ok())
                        .and_then(|at| records.get_mut(at))
                        .ok_or(invalid.clone())?;
                    let terms = record.terms.clone();
                    let acting = match command {
                        ObligationCommand::Pay { .. } => terms.debtor,
                        _ => terms.creditor,
                    };
                    ensure(
                        *obligation == receipt.obligation && owner_then(acting)? == *by,
                        invalid.clone(),
                    )?;
                    let step = match steps.get(&terms.resource) {
                        Some(step) => *step,
                        None => {
                            let step = self.obligation_step(terms.resource)?;
                            steps.insert(terms.resource, step);
                            step
                        }
                    };
                    let available = sweep
                        .available_at(self, terms.debtor, receipt.ledger_before)?
                        .into_iter()
                        .find(|(resource, _)| *resource == terms.resource)
                        .map_or(Quantity::ZERO, |(_, amount)| amount);
                    let outcome = transition(record, command, receipt.tick, step, available)
                        .map_err(|_| invalid.clone())?;
                    if let ObligationOutcome::Paid {
                        principal,
                        interest,
                    } = outcome
                    {
                        let amount = quantity(
                            i128::from(principal.scaled()) + i128::from(interest.scaled()),
                        )?;
                        let row = match receipt.ledger_ids.as_slice() {
                            [id] => ledger
                                .binary_search_by_key(id, |entry| entry.id)
                                .ok()
                                .map(|at| &ledger[at])
                                .or_else(|| ledger.iter().find(|entry| entry.id == *id)),
                            _ => None,
                        }
                        .ok_or(invalid.clone())?;
                        ensure(
                            row.id.0 > receipt.ledger_before
                                && claimed.insert(row.id)
                                && row.movement == LedgerMovement::Transfer
                                && row.operation == "transfer"
                                && row.tick == receipt.tick
                                && row.from == Some(terms.debtor)
                                && row.to == Some(terms.creditor)
                                && row.resource == terms.resource
                                && row.quantity == amount,
                            invalid.clone(),
                        )?;
                    }
                    outcome
                }
            };
            ensure(
                outcome == receipt.outcome
                    && (matches!(outcome, ObligationOutcome::Paid { .. })
                        || receipt.ledger_ids.is_empty()),
                invalid.clone(),
            )?;
            last_tick = receipt.tick;
            last_ledger = receipt
                .ledger_ids
                .last()
                .map_or(receipt.ledger_before, |id| id.0);
            last_ownership = receipt.ownership_sequence;
        }
        ensure(records == store.obligations, invalid)
    }
}
