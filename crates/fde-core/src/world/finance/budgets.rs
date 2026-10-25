//! Institutional budget lines, earmark commitments and configurable cancellation.
//!
//! A budget line is an authorization to spend, never a second wallet: it holds
//! no stock and writes no ledger row. A commitment turns part of a line into one
//! real Economy reservation; settlement releases it and transfers to a real
//! payee. Whether cancelling an earmark frees the ceiling again is faction policy
//! recorded on the line, not a universal rule, and every amount below is derived
//! from the records rather than from a stored flag or counter.

use std::collections::{BTreeMap, BTreeSet};

use fde_types::{OrganizationId, Quantity, ResourceId, Tick};
use serde::{Deserialize, Serialize};

use super::{FundingConsent, consent_matches, funding_org, marker};
use crate::economy::{
    AccountId, AccountOwner, Economy, LedgerEntry, LedgerId, LedgerMovement, ReservationId,
};
use crate::institutions::AuthorizationRequest;
use crate::world::logistics::{ensure, max_ownership_sequence, well_formed};
use crate::world::{LifecycleOperation, SplitOutcome, World, WorldError};

/// The only supported immutable line policy version.
pub const BUDGET_POLICY_VERSION: u32 = 1;
const RESERVATION_PREFIX: &str = "world_finance_budget:";

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(transparent)]
pub struct BudgetLineId(pub u64);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(transparent)]
pub struct BudgetCommitmentId(pub u64);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(transparent)]
pub struct BudgetCancellationId(pub u64);

/// Who decides whether a cancellation releases authorized headroom again or
/// consumes it. Configured per line; never inferred globally.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BudgetCancellationPolicy {
    RestoreHeadroom,
    RequireReauthorization,
    AuthorizedDecision,
}

/// Planning only. Never a wallet, never stock, never an implicit competence.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct BudgetAuthorization {
    pub input_id: String,
    pub organization: OrganizationId,
    /// Must be owned by `organization` when the line is authorized.
    pub account: AccountId,
    pub resource: ResourceId,
    pub limit: Quantity,
    /// Free text. Descriptive only: it never authorizes and never restricts.
    pub purpose: String,
    /// The only enforceable payee restriction. `None` means unrestricted.
    pub payee: Option<AccountId>,
    /// Only [`BUDGET_POLICY_VERSION`] is accepted.
    pub policy_version: u32,
    pub cancellation_policy: BudgetCancellationPolicy,
    pub valid_from: Tick,
    pub valid_until: Option<Tick>,
    /// Must authorize exactly `limit`, at the authorizing tick.
    pub authorization: AuthorizationRequest,
    pub tick: Tick,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct BudgetLine {
    pub id: BudgetLineId,
    /// Immutable: an identical replay must present these exact terms.
    pub input: BudgetAuthorization,
    pub owner: AccountOwner,
    /// Frozen governance evidence; the same shape grants already retain.
    pub consent: FundingConsent,
    pub tick: Tick,
    pub ledger_boundary: u64,
    pub ownership_sequence: u64,
    pub rules_revision: u64,
    pub phase_history_index: usize,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct BudgetCommitRequest {
    pub input_id: String,
    pub line: BudgetLineId,
    pub payee: AccountId,
    pub amount: Quantity,
    pub tick: Tick,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct BudgetCommitment {
    pub id: BudgetCommitmentId,
    pub input: BudgetCommitRequest,
    pub owner: AccountOwner,
    pub payee_owner: AccountOwner,
    pub reservation: ReservationId,
    /// The single reserve row this commitment created.
    pub reserve_ledger: LedgerId,
    pub ledger_before: u64,
    pub tick: Tick,
    pub ownership_sequence: u64,
    pub rules_revision: u64,
    pub phase_history_index: usize,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct BudgetSettlementRequest {
    pub input_id: String,
    pub commitment: BudgetCommitmentId,
    pub tick: Tick,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct BudgetSettlementReceipt {
    pub sequence: u64,
    pub input: BudgetSettlementRequest,
    pub line: BudgetLineId,
    pub commitment: BudgetCommitmentId,
    pub account: AccountId,
    pub payee: AccountId,
    pub owner: AccountOwner,
    pub payee_owner: AccountOwner,
    pub resource: ResourceId,
    pub amount: Quantity,
    pub reservation: ReservationId,
    pub ledger_before: u64,
    /// Bucket movement back to `available`, always before the transfer.
    pub release_ledger: LedgerId,
    /// Real payment to the declared counterparty.
    pub transfer_ledger: LedgerId,
    pub tick: Tick,
    pub ownership_sequence: u64,
    pub rules_revision: u64,
    pub phase_history_index: usize,
}

/// Cancellation is the only terminal transition that does not pay a payee, so
/// it must be authorized by the organization that owns the stock *now*.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct BudgetCancelRequest {
    pub input_id: String,
    /// The current owner organization whose governance authorizes this command.
    pub organization: OrganizationId,
    pub commitment: BudgetCommitmentId,
    pub cause: String,
    /// Zero amount, local scope, at the canonical tick.
    pub authorization: AuthorizationRequest,
    /// Must agree with the line policy; the choice itself under
    /// `AuthorizedDecision`.
    pub restore_headroom: bool,
    pub tick: Tick,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct BudgetCancellation {
    pub id: BudgetCancellationId,
    pub input: BudgetCancelRequest,
    pub line: BudgetLineId,
    pub account: AccountId,
    pub resource: ResourceId,
    pub amount: Quantity,
    pub reservation: ReservationId,
    /// The single release row this cancellation created.
    pub released_ledger: LedgerId,
    pub ledger_before: u64,
    /// Current owner at cancellation; may differ from `commitment_owner`.
    pub owner: AccountOwner,
    pub commitment_owner: AccountOwner,
    /// Current-owner governance evidence.
    pub consent: FundingConsent,
    pub tick: Tick,
    pub ownership_sequence: u64,
    pub rules_revision: u64,
    pub phase_history_index: usize,
}

/// Derived headroom. Never stored: no flag and no counter authorizes spending.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct BudgetLineView {
    pub line: BudgetLine,
    pub outstanding: Quantity,
    pub spent: Quantity,
    pub remaining: Quantity,
}

/// Typed journal of one immutable line policy version. `deny_unknown_fields`
/// keeps a silently renamed field from erasing a witness.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BudgetJournal {
    pub(super) budgets: Vec<BudgetLine>,
    pub(super) commitments: Vec<BudgetCommitment>,
    pub(super) settlements: Vec<BudgetSettlementReceipt>,
    pub(super) cancellations: Vec<BudgetCancellation>,
}

fn reservation_purpose(line: BudgetLineId, commitment: BudgetCommitmentId) -> String {
    format!("{RESERVATION_PREFIX}{}:{}", line.0, commitment.0)
}

pub(super) fn is_budget_reservation(purpose: &str) -> bool {
    purpose.starts_with(RESERVATION_PREFIX)
}

fn line_shape(economy: &Economy, r: &BudgetAuthorization) -> Result<(), WorldError> {
    ensure(
        well_formed(&r.input_id)
            && well_formed(&r.purpose)
            && r.policy_version == BUDGET_POLICY_VERSION
            && r.limit > Quantity::ZERO
            && r.payee != Some(r.account)
            && r.valid_until.is_none_or(|until| until >= r.valid_from),
        WorldError::InvalidBinding,
    )?;
    let amount = u64::try_from(r.limit.scaled()).map_err(|_| WorldError::InvalidBinding)?;
    ensure(
        r.authorization.amount == amount && r.authorization.tick == r.tick,
        WorldError::InvalidBinding,
    )?;
    economy
        .catalogue
        .validate_transfer(r.resource, r.limit)
        .map_err(|_| WorldError::InvalidBinding)?;
    economy.account(r.account).map_err(WorldError::Economy)?;
    if let Some(payee) = r.payee {
        economy.account(payee).map_err(WorldError::Economy)?;
    }
    Ok(())
}

pub(super) fn cancel_flag_matches(policy: BudgetCancellationPolicy, restore: bool) -> bool {
    match policy {
        BudgetCancellationPolicy::RestoreHeadroom => restore,
        BudgetCancellationPolicy::RequireReauthorization => !restore,
        BudgetCancellationPolicy::AuthorizedDecision => true,
    }
}

/// The single actual ledger row between `before` (exclusive) and `id`
/// (inclusive). Unused ID gaps are legal; intervening rows are not.
fn sole_row(world: &World, before: u64, id: LedgerId) -> Result<&LedgerEntry, WorldError> {
    ensure(id.0 > before, WorldError::InvalidReceipt)?;
    let mut rows = world
        .economy
        .ledger
        .iter()
        .filter(|entry| entry.id.0 > before && entry.id.0 <= id.0);
    let row = rows.next().ok_or(WorldError::InvalidReceipt)?;
    ensure(rows.next().is_none(), WorldError::InvalidReceipt)?;
    ensure(row.id == id, WorldError::InvalidReceipt)?;
    Ok(row)
}

fn same_place(world: &World, left: AccountId, right: AccountId) -> Result<(), WorldError> {
    let a = world.economy.account(left).map_err(WorldError::Economy)?;
    let b = world.economy.account(right).map_err(WorldError::Economy)?;
    ensure(a.location == b.location, WorldError::InvalidBinding)
}

impl World {
    fn budget_journal(&self) -> Result<&BudgetJournal, WorldError> {
        self.finance
            .budgets
            .as_ref()
            .ok_or(WorldError::InvalidConfiguration)
    }

    fn budget_journal_mut(&mut self) -> Result<&mut BudgetJournal, WorldError> {
        self.finance
            .budgets
            .as_mut()
            .ok_or(WorldError::InvalidConfiguration)
    }

    fn budget_commitment_is_terminal(&self, id: BudgetCommitmentId) -> bool {
        self.finance.budgets.as_ref().is_some_and(|journal| {
            journal.settlements.iter().any(|r| r.commitment == id)
                || journal
                    .cancellations
                    .iter()
                    .any(|r| r.input.commitment == id)
        })
    }

    /// A derived view; original registration results stay immutable for retries.
    pub fn budget_lines(&self) -> Result<Vec<BudgetLineView>, WorldError> {
        let journal = self.budget_journal()?;
        let mut views = Vec::with_capacity(journal.budgets.len());
        for line in &journal.budgets {
            let (mut spent, mut outstanding, mut burned) =
                (Quantity::ZERO, Quantity::ZERO, Quantity::ZERO);
            for commitment in journal
                .commitments
                .iter()
                .filter(|record| record.input.line == line.id)
            {
                let amount = commitment.input.amount;
                if journal
                    .settlements
                    .iter()
                    .any(|record| record.commitment == commitment.id)
                {
                    spent = spent.checked_add(amount).ok_or(WorldError::Overflow)?;
                } else if let Some(cancelled) = journal
                    .cancellations
                    .iter()
                    .find(|record| record.input.commitment == commitment.id)
                {
                    if !cancelled.input.restore_headroom {
                        burned = burned.checked_add(amount).ok_or(WorldError::Overflow)?;
                    }
                } else {
                    outstanding = outstanding
                        .checked_add(amount)
                        .ok_or(WorldError::Overflow)?;
                }
            }
            let used = spent
                .checked_add(outstanding)
                .and_then(|total| total.checked_add(burned))
                .ok_or(WorldError::Overflow)?;
            let remaining = line
                .input
                .limit
                .checked_sub(used)
                .ok_or(WorldError::InvalidConfiguration)?;
            views.push(BudgetLineView {
                line: line.clone(),
                outstanding,
                spent,
                remaining,
            });
        }
        Ok(views)
    }

    pub fn budget_commitments(&self) -> &[BudgetCommitment] {
        self.finance
            .budgets
            .as_ref()
            .map_or(&[], |journal| journal.commitments.as_slice())
    }

    pub fn budget_settlements(&self) -> &[BudgetSettlementReceipt] {
        self.finance
            .budgets
            .as_ref()
            .map_or(&[], |journal| journal.settlements.as_slice())
    }

    pub fn budget_cancellations(&self) -> &[BudgetCancellation] {
        self.finance
            .budgets
            .as_ref()
            .map_or(&[], |journal| journal.cancellations.as_slice())
    }

    pub fn authorize_budget(
        &mut self,
        request: BudgetAuthorization,
    ) -> Result<BudgetLine, WorldError> {
        if let Some(old) = self.budget_journal().ok().and_then(|journal| {
            journal
                .budgets
                .iter()
                .find(|r| r.input.input_id == request.input_id)
        }) {
            return if old.input == request {
                Ok(old.clone())
            } else {
                Err(WorldError::ConflictingInput)
            };
        }
        ensure(
            !self.finance_input_used(&request.input_id),
            WorldError::ConflictingInput,
        )?;
        self.transaction(|world| world.authorize_budget_inner(request))
    }

    fn authorize_budget_inner(
        &mut self,
        request: BudgetAuthorization,
    ) -> Result<BudgetLine, WorldError> {
        ensure(request.tick == self.tick, WorldError::RetrogradeTick)?;
        line_shape(&self.economy, &request)?;
        ensure(
            self.funding_request_references(&request.authorization),
            WorldError::InvalidReference,
        )?;
        let account = self
            .economy
            .account(request.account)
            .map_err(WorldError::Economy)?;
        ensure(
            account.owner == AccountOwner::Organization(request.organization),
            WorldError::InvalidBinding,
        )?;
        let owner = account.owner;
        let eligibility = self.eligibility();
        let consent =
            self.funding_consent(request.organization, &request.authorization, &eligibility)?;
        let id = u64::try_from(self.budget_journal()?.budgets.len())
            .ok()
            .and_then(|n| n.checked_add(1))
            .map(BudgetLineId)
            .ok_or(WorldError::Overflow)?;
        let line = BudgetLine {
            id,
            input: request,
            owner,
            consent,
            tick: self.tick,
            ledger_boundary: self.economy.ledger.last().map_or(0, |entry| entry.id.0),
            ownership_sequence: max_ownership_sequence(&self.economy),
            rules_revision: self.rules_revision,
            phase_history_index: self.institutions.history.len(),
        };
        self.institutions.history.push(marker(&line)?);
        self.budget_journal_mut()?.budgets.push(line.clone());
        Ok(line)
    }

    pub fn commit_budget_expense(
        &mut self,
        request: BudgetCommitRequest,
    ) -> Result<BudgetCommitment, WorldError> {
        if let Some(old) = self.budget_journal().ok().and_then(|journal| {
            journal
                .commitments
                .iter()
                .find(|r| r.input.input_id == request.input_id)
        }) {
            return if old.input == request {
                Ok(old.clone())
            } else {
                Err(WorldError::ConflictingInput)
            };
        }
        ensure(
            !self.finance_input_used(&request.input_id),
            WorldError::ConflictingInput,
        )?;
        self.transaction(|world| world.commit_budget_inner(request))
    }

    fn commit_budget_inner(
        &mut self,
        request: BudgetCommitRequest,
    ) -> Result<BudgetCommitment, WorldError> {
        ensure(
            well_formed(&request.input_id) && request.tick == self.tick,
            WorldError::InvalidObservation,
        )?;
        let line = self
            .budget_journal()?
            .budgets
            .iter()
            .find(|line| line.id == request.line)
            .cloned()
            .ok_or(WorldError::InvalidReference)?;
        // The window gates new commitments only; outstanding ones stay payable.
        ensure(
            request.tick >= line.input.valid_from
                && line
                    .input
                    .valid_until
                    .is_none_or(|until| request.tick <= until),
            WorldError::InvalidObservation,
        )?;
        ensure(
            request.amount > Quantity::ZERO,
            WorldError::InvalidObservation,
        )?;
        ensure(
            request.payee != line.input.account
                && line.input.payee.is_none_or(|payee| payee == request.payee),
            WorldError::InvalidBinding,
        )?;
        let payee_owner = self
            .economy
            .account(request.payee)
            .map_err(WorldError::Economy)?
            .owner;
        same_place(self, line.input.account, request.payee)?;
        let account = self
            .economy
            .account(line.input.account)
            .map_err(WorldError::Economy)?;
        ensure(account.owner == line.owner, WorldError::InvalidBinding)?;
        let owner = account.owner;
        // Derived ceiling over the records that already exist. `remaining`
        // already accounts for spent, outstanding *and* burned authorization.
        let view = self
            .budget_lines()?
            .into_iter()
            .find(|view| view.line.id == line.id)
            .ok_or(WorldError::InvalidReference)?;
        ensure(
            view.remaining.checked_sub(request.amount).is_some(),
            WorldError::InvalidConfiguration,
        )?;

        let id = u64::try_from(self.budget_journal()?.commitments.len())
            .ok()
            .and_then(|n| n.checked_add(1))
            .map(BudgetCommitmentId)
            .ok_or(WorldError::Overflow)?;
        let purpose = reservation_purpose(line.id, id);
        let ledger_before = self.economy.ledger.last().map_or(0, |entry| entry.id.0);
        let ledger_len = self.economy.ledger.len();
        let reservation = self
            .economy
            .reserve(
                line.input.account,
                line.input.resource,
                request.amount,
                &purpose,
                request.tick,
            )
            .map_err(WorldError::Economy)?;
        let reserve_ledger = self
            .economy
            .ledger
            .last()
            .ok_or(WorldError::InvalidReceipt)?
            .id;
        ensure(
            reserve_ledger.0 > ledger_before
                && ledger_len.checked_add(1) == Some(self.economy.ledger.len()),
            WorldError::InvalidReceipt,
        )?;
        let record = BudgetCommitment {
            id,
            input: request,
            owner,
            payee_owner,
            reservation,
            reserve_ledger,
            ledger_before,
            tick: self.tick,
            ownership_sequence: max_ownership_sequence(&self.economy),
            rules_revision: self.rules_revision,
            phase_history_index: self.institutions.history.len(),
        };
        self.institutions.history.push(marker(&record)?);
        self.budget_journal_mut()?.commitments.push(record.clone());
        Ok(record)
    }

    fn budget_binding(
        &self,
        id: BudgetCommitmentId,
    ) -> Result<(BudgetCommitment, BudgetLine), WorldError> {
        let journal = self.budget_journal()?;
        let commitment = journal
            .commitments
            .iter()
            .find(|record| record.id == id)
            .cloned()
            .ok_or(WorldError::InvalidReference)?;
        let line = journal
            .budgets
            .iter()
            .find(|line| line.id == commitment.input.line)
            .cloned()
            .ok_or(WorldError::InvalidReference)?;
        Ok((commitment, line))
    }

    /// Cancellation follows proven account novation, including mixed chains of
    /// splits and mergers. This does not transfer the original spending authority.
    fn budget_novation_allows(
        &self,
        account: AccountId,
        from: (AccountOwner, u64),
        to: (AccountOwner, u64),
        release: LedgerId,
    ) -> bool {
        if from.1 > to.1 {
            return false;
        }
        let Some(events) = self.economy.ownership_history.get(&account) else {
            return false;
        };
        let mut owner = from.0;
        for event in events
            .iter()
            .filter(|event| event.sequence > from.1 && event.sequence <= to.1)
        {
            if event.previous_owner != Some(owner) || event.ledger_boundary >= release {
                return false;
            }
            let lifecycle = self.lifecycle_journal.iter().any(|entry| {
                let cause = match entry.operation {
                    LifecycleOperation::Merge => "world_merge",
                    LifecycleOperation::Dissolve => "world_dissolve",
                };
                event.cause == cause
                    && entry.tick == event.tick
                    && entry.ledger_boundary == event.ledger_boundary.0
                    && entry.old_owners.contains(&(account, owner))
                    && entry.new_owner == event.new_owner
            });
            let split = self.split_receipts.iter().any(|receipt| {
                event.cause == "world_split"
                    && receipt.outcome == SplitOutcome::Split
                    && receipt.request.tick == event.tick
                    && receipt.ledger_boundary == event.ledger_boundary.0
                    && receipt.old_owners.contains(&(account, owner))
                    && event.new_owner == AccountOwner::Organization(receipt.request.target)
            });
            if !lifecycle && !split {
                return false;
            }
            owner = event.new_owner;
        }
        owner == to.0
    }

    pub fn settle_budget_expense(
        &mut self,
        request: BudgetSettlementRequest,
    ) -> Result<BudgetSettlementReceipt, WorldError> {
        if let Some(old) = self.budget_journal().ok().and_then(|journal| {
            journal
                .settlements
                .iter()
                .find(|r| r.input.input_id == request.input_id)
        }) {
            return if old.input == request {
                Ok(old.clone())
            } else {
                Err(WorldError::ConflictingInput)
            };
        }
        ensure(
            !self.finance_input_used(&request.input_id),
            WorldError::ConflictingInput,
        )?;
        self.transaction(|world| world.settle_budget_inner(request))
    }

    fn settle_budget_inner(
        &mut self,
        request: BudgetSettlementRequest,
    ) -> Result<BudgetSettlementReceipt, WorldError> {
        ensure(
            well_formed(&request.input_id) && request.tick == self.tick,
            WorldError::InvalidObservation,
        )?;
        let (commitment, line) = self.budget_binding(request.commitment)?;
        ensure(
            !self.budget_commitment_is_terminal(commitment.id),
            WorldError::ConflictingInput,
        )?;
        ensure(request.tick >= commitment.tick, WorldError::RetrogradeTick)?;
        // Standing commitments stay bound to their recorded owner: a lifecycle
        // successor must re-authorize rather than inherit spending authority.
        ensure(
            self.economy
                .account(line.input.account)
                .map_err(WorldError::Economy)?
                .owner
                == commitment.owner
                && self
                    .economy
                    .account(commitment.input.payee)
                    .map_err(WorldError::Economy)?
                    .owner
                    == commitment.payee_owner,
            WorldError::InvalidBinding,
        )?;
        same_place(self, line.input.account, commitment.input.payee)?;
        let ledger_before = self.economy.ledger.last().map_or(0, |entry| entry.id.0);
        self.economy
            .release(commitment.reservation, request.tick)
            .map_err(WorldError::Economy)?;
        let release_ledger = self
            .economy
            .ledger
            .last()
            .ok_or(WorldError::InvalidReceipt)?
            .id;
        self.economy
            .transfer(
                line.input.account,
                commitment.input.payee,
                line.input.resource,
                commitment.input.amount,
                request.tick,
            )
            .map_err(WorldError::Economy)?;
        let transfer_ledger = self
            .economy
            .ledger
            .last()
            .ok_or(WorldError::InvalidReceipt)?
            .id;
        ensure(
            release_ledger.0 > ledger_before && transfer_ledger.0 > release_ledger.0,
            WorldError::InvalidReceipt,
        )?;
        let sequence = u64::try_from(self.budget_journal()?.settlements.len())
            .ok()
            .and_then(|n| n.checked_add(1))
            .ok_or(WorldError::Overflow)?;
        let receipt = BudgetSettlementReceipt {
            sequence,
            input: request,
            line: line.id,
            commitment: commitment.id,
            account: line.input.account,
            payee: commitment.input.payee,
            owner: commitment.owner,
            payee_owner: commitment.payee_owner,
            resource: line.input.resource,
            amount: commitment.input.amount,
            reservation: commitment.reservation,
            ledger_before,
            release_ledger,
            transfer_ledger,
            tick: self.tick,
            ownership_sequence: max_ownership_sequence(&self.economy),
            rules_revision: self.rules_revision,
            phase_history_index: self.institutions.history.len(),
        };
        self.institutions.history.push(marker(&receipt)?);
        self.budget_journal_mut()?.settlements.push(receipt.clone());
        Ok(receipt)
    }

    pub fn cancel_budget_commitment(
        &mut self,
        request: BudgetCancelRequest,
    ) -> Result<BudgetCancellation, WorldError> {
        if let Some(old) = self.budget_journal().ok().and_then(|journal| {
            journal
                .cancellations
                .iter()
                .find(|r| r.input.input_id == request.input_id)
        }) {
            return if old.input == request {
                Ok(old.clone())
            } else {
                Err(WorldError::ConflictingInput)
            };
        }
        ensure(
            !self.finance_input_used(&request.input_id),
            WorldError::ConflictingInput,
        )?;
        self.transaction(|world| world.cancel_budget_inner(request))
    }

    fn cancel_budget_inner(
        &mut self,
        request: BudgetCancelRequest,
    ) -> Result<BudgetCancellation, WorldError> {
        ensure(
            well_formed(&request.input_id)
                && well_formed(&request.cause)
                && request.tick == self.tick,
            WorldError::InvalidObservation,
        )?;
        // A cancellation spends nothing, so its authorization is a zero-cost
        // local command and never an amount-bearing appropriation.
        ensure(
            request.authorization.amount == 0
                && request.authorization.local_scope
                && request.authorization.tick == self.tick,
            WorldError::InvalidConfiguration,
        )?;
        let (commitment, line) = self.budget_binding(request.commitment)?;
        ensure(
            !self.budget_commitment_is_terminal(commitment.id),
            WorldError::ConflictingInput,
        )?;
        ensure(request.tick >= commitment.tick, WorldError::RetrogradeTick)?;
        ensure(
            cancel_flag_matches(line.input.cancellation_policy, request.restore_headroom),
            WorldError::InvalidConfiguration,
        )?;
        ensure(
            self.funding_request_references(&request.authorization),
            WorldError::InvalidReference,
        )?;
        // Control follows the stock as it is owned now, never a historical owner.
        self.ensure_controls(
            AccountOwner::Organization(request.organization),
            &[line.input.account],
        )?;
        let owner = self
            .economy
            .account(line.input.account)
            .map_err(WorldError::Economy)?
            .owner;
        ensure(
            funding_org(owner)? == request.organization,
            WorldError::InvalidBinding,
        )?;
        let eligibility = self.eligibility();
        let consent =
            self.funding_consent(request.organization, &request.authorization, &eligibility)?;
        let ledger_before = self.economy.ledger.last().map_or(0, |entry| entry.id.0);
        self.economy
            .release(commitment.reservation, request.tick)
            .map_err(WorldError::Economy)?;
        let released_ledger = self
            .economy
            .ledger
            .last()
            .ok_or(WorldError::InvalidReceipt)?
            .id;
        ensure(
            released_ledger.0 > ledger_before,
            WorldError::InvalidReceipt,
        )?;
        // A successor may cancel only if World history really novated
        // this exact account; the dissolved owner never regains control.
        ensure(
            owner == commitment.owner
                || self.budget_novation_allows(
                    line.input.account,
                    (commitment.owner, commitment.ownership_sequence),
                    (owner, max_ownership_sequence(&self.economy)),
                    released_ledger,
                ),
            WorldError::InvalidBinding,
        )?;
        let id = u64::try_from(self.budget_journal()?.cancellations.len())
            .ok()
            .and_then(|n| n.checked_add(1))
            .map(BudgetCancellationId)
            .ok_or(WorldError::Overflow)?;
        let record = BudgetCancellation {
            id,
            input: request,
            line: line.id,
            account: line.input.account,
            resource: line.input.resource,
            amount: commitment.input.amount,
            reservation: commitment.reservation,
            released_ledger,
            ledger_before,
            owner,
            commitment_owner: commitment.owner,
            consent,
            tick: self.tick,
            ownership_sequence: max_ownership_sequence(&self.economy),
            rules_revision: self.rules_revision,
            phase_history_index: self.institutions.history.len(),
        };
        self.institutions.history.push(marker(&record)?);
        self.budget_journal_mut()?
            .cancellations
            .push(record.clone());
        Ok(record)
    }
}

/// The immutable facts a terminal record is checked against, captured when the
/// commitment's own phase is visited.
#[derive(Clone, Copy, Debug)]
struct CommitmentFacts {
    line: BudgetLineId,
    phase: usize,
    account: AccountId,
    resource: ResourceId,
    amount: Quantity,
    payee: AccountId,
    payee_owner: AccountOwner,
    owner: AccountOwner,
    ownership_sequence: u64,
    reservation: ReservationId,
    tick: Tick,
    policy: BudgetCancellationPolicy,
}

/// Derived per-line ceiling state, advanced only in phase order.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct LineState {
    spent: Quantity,
    outstanding: Quantity,
    burned: Quantity,
}

impl LineState {
    fn used(&self) -> Option<Quantity> {
        self.spent
            .checked_add(self.outstanding)
            .and_then(|total| total.checked_add(self.burned))
    }
}

/// Ingress walk over the budget journal. Every amount is derived from the
/// records already visited, so a ceiling is never evaluated against future rows.
#[derive(Debug, Default)]
pub(in crate::world) struct BudgetWalk {
    lines: BTreeMap<BudgetLineId, LineState>,
    line_phase: BTreeMap<BudgetLineId, usize>,
    facts: BTreeMap<BudgetCommitmentId, CommitmentFacts>,
    terminal: BTreeSet<BudgetCommitmentId>,
    outstanding: BTreeMap<BudgetCommitmentId, ReservationId>,
    used_reservations: BTreeSet<ReservationId>,
    used_ledger: BTreeSet<LedgerId>,
}

impl BudgetWalk {
    pub(super) fn line(
        &mut self,
        world: &World,
        r: &BudgetLine,
        phase: usize,
    ) -> Result<(), WorldError> {
        line_shape(&world.economy, &r.input)?;
        ensure(
            r.input.tick == r.tick
                && r.ledger_boundary <= world.economy.ledger.last().map_or(0, |entry| entry.id.0)
                && r.owner == AccountOwner::Organization(r.input.organization)
                && world.funding_request_references(&r.input.authorization)
                && world.funding_consent_references(&r.consent)
                && r.consent.organization.id == r.input.organization
                && consent_matches(&r.consent, &r.input.authorization),
            WorldError::InvalidReceipt,
        )?;
        world.funding_owners_fit(
            (r.input.account, r.owner),
            (r.input.account, r.owner),
            r.ownership_sequence,
            r.tick,
            r.ledger_boundary,
            r.ledger_boundary,
        )?;
        world.funding_rules_fit(r.rules_revision, r.tick)?;
        ensure(
            self.lines.insert(r.id, LineState::default()).is_none()
                && self.line_phase.insert(r.id, phase).is_none(),
            WorldError::InvalidReceipt,
        )
    }

    pub(super) fn commitment(
        &mut self,
        world: &World,
        r: &BudgetCommitment,
        phase: usize,
    ) -> Result<LedgerId, WorldError> {
        let journal = world.budget_journal()?;
        let definition = journal
            .budgets
            .iter()
            .find(|candidate| candidate.id == r.input.line)
            .ok_or(WorldError::InvalidReceipt)?;
        let line_phase = *self
            .line_phase
            .get(&r.input.line)
            .ok_or(WorldError::InvalidReceipt)?;
        let mut state = *self
            .lines
            .get(&r.input.line)
            .ok_or(WorldError::InvalidReceipt)?;
        ensure(
            line_phase < phase
                && r.owner == definition.owner
                && well_formed(&r.input.input_id)
                && r.input.tick == r.tick
                && r.input.amount > Quantity::ZERO
                && r.input.payee != definition.input.account
                && definition
                    .input
                    .payee
                    .is_none_or(|payee| payee == r.input.payee)
                && r.tick >= definition.input.valid_from
                && definition
                    .input
                    .valid_until
                    .is_none_or(|until| r.tick <= until)
                && r.ledger_before <= world.economy.ledger.last().map_or(0, |entry| entry.id.0)
                && !self.facts.contains_key(&r.id),
            WorldError::InvalidReceipt,
        )?;
        same_place(world, definition.input.account, r.input.payee)?;
        let purpose = reservation_purpose(r.input.line, r.id);
        let row = sole_row(world, r.ledger_before, r.reserve_ledger)?;
        ensure(
            row.tick == r.tick
                && row.from == Some(definition.input.account)
                && row.to == Some(definition.input.account)
                && row.resource == definition.input.resource
                && row.quantity == r.input.amount
                && row.movement == LedgerMovement::BucketMovement
                && row.operation == "reserve"
                && row.cause == purpose
                && self.used_ledger.insert(r.reserve_ledger),
            WorldError::InvalidReceipt,
        )?;
        // Ceiling over the phases already visited, with this commitment added.
        ensure(
            state
                .used()
                .and_then(|used| used.checked_add(r.input.amount))
                .is_some_and(|next| next <= definition.input.limit),
            WorldError::InvalidReceipt,
        )?;
        state.outstanding = state
            .outstanding
            .checked_add(r.input.amount)
            .ok_or(WorldError::Overflow)?;
        self.lines.insert(r.input.line, state);
        world.funding_owners_fit(
            (definition.input.account, r.owner),
            (r.input.payee, r.payee_owner),
            r.ownership_sequence,
            r.tick,
            r.ledger_before,
            r.reserve_ledger.0,
        )?;
        world.funding_rules_fit(r.rules_revision, r.tick)?;
        self.facts.insert(
            r.id,
            CommitmentFacts {
                line: r.input.line,
                phase,
                account: definition.input.account,
                resource: definition.input.resource,
                amount: r.input.amount,
                payee: r.input.payee,
                payee_owner: r.payee_owner,
                owner: r.owner,
                ownership_sequence: r.ownership_sequence,
                reservation: r.reservation,
                tick: r.tick,
                policy: definition.input.cancellation_policy,
            },
        );
        self.outstanding.insert(r.id, r.reservation);
        ensure(
            self.used_reservations.insert(r.reservation),
            WorldError::InvalidReceipt,
        )?;
        Ok(r.reserve_ledger)
    }

    pub(super) fn settlement(
        &mut self,
        world: &World,
        r: &BudgetSettlementReceipt,
        phase: usize,
    ) -> Result<LedgerId, WorldError> {
        let facts = self.terminal_binding(r.input.commitment, r.line, phase)?;
        ensure(
            r.tick == r.input.tick
                && r.tick >= facts.tick
                && r.account == facts.account
                && r.resource == facts.resource
                && r.amount == facts.amount
                && r.payee == facts.payee
                && r.payee_owner == facts.payee_owner
                && r.owner == facts.owner
                && r.reservation == facts.reservation
                && r.ledger_before <= world.economy.ledger.last().map_or(0, |entry| entry.id.0)
                && well_formed(&r.input.input_id),
            WorldError::InvalidReceipt,
        )?;
        let release = sole_row(world, r.ledger_before, r.release_ledger)?;
        ensure(
            release.tick == r.tick
                && release.from == Some(r.account)
                && release.to == Some(r.account)
                && release.resource == r.resource
                && release.quantity == r.amount
                && release.movement == LedgerMovement::BucketMovement
                && release.operation == "release"
                && release.cause == reservation_purpose(r.line, r.input.commitment)
                && self.used_ledger.insert(r.release_ledger),
            WorldError::InvalidReceipt,
        )?;
        let transfer = sole_row(world, r.release_ledger.0, r.transfer_ledger)?;
        ensure(
            transfer.tick == r.tick
                && transfer.from == Some(r.account)
                && transfer.to == Some(r.payee)
                && transfer.resource == r.resource
                && transfer.quantity == r.amount
                && transfer.movement == LedgerMovement::Transfer
                && transfer.operation == "transfer"
                && self.used_ledger.insert(r.transfer_ledger),
            WorldError::InvalidReceipt,
        )?;
        let state = self
            .lines
            .get_mut(&r.line)
            .ok_or(WorldError::InvalidReceipt)?;
        state.outstanding = state
            .outstanding
            .checked_sub(r.amount)
            .ok_or(WorldError::InvalidReceipt)?;
        state.spent = state
            .spent
            .checked_add(r.amount)
            .ok_or(WorldError::Overflow)?;
        self.outstanding.remove(&r.input.commitment);
        self.terminal.insert(r.input.commitment);
        world.funding_owners_fit(
            (r.account, r.owner),
            (r.payee, r.payee_owner),
            r.ownership_sequence,
            r.tick,
            r.ledger_before,
            r.transfer_ledger.0,
        )?;
        world.funding_rules_fit(r.rules_revision, r.tick)?;
        Ok(r.transfer_ledger)
    }

    pub(super) fn cancellation(
        &mut self,
        world: &World,
        r: &BudgetCancellation,
        phase: usize,
    ) -> Result<LedgerId, WorldError> {
        let facts = self.terminal_binding(r.input.commitment, r.line, phase)?;
        ensure(
            r.tick == r.input.tick
                && r.tick >= facts.tick
                && r.account == facts.account
                && r.resource == facts.resource
                && r.amount == facts.amount
                && r.reservation == facts.reservation
                && r.commitment_owner == facts.owner
                && r.ledger_before <= world.economy.ledger.last().map_or(0, |entry| entry.id.0)
                && well_formed(&r.input.input_id)
                && well_formed(&r.input.cause)
                && r.input.authorization.amount == 0
                && r.input.authorization.local_scope
                && r.input.authorization.tick == r.tick
                && cancel_flag_matches(facts.policy, r.input.restore_headroom)
                && world.funding_request_references(&r.input.authorization)
                && world.funding_consent_references(&r.consent)
                && funding_org(r.owner).is_ok_and(|org| org == r.input.organization)
                && r.consent.organization.id == r.input.organization
                && consent_matches(&r.consent, &r.input.authorization),
            WorldError::InvalidReceipt,
        )?;
        // Current ownership is re-derived; a successor only qualifies through a
        // validated World novation of this exact account.
        ensure(
            r.owner == r.commitment_owner
                || world.budget_novation_allows(
                    r.account,
                    (r.commitment_owner, facts.ownership_sequence),
                    (r.owner, r.ownership_sequence),
                    r.released_ledger,
                ),
            WorldError::InvalidReceipt,
        )?;
        let release = sole_row(world, r.ledger_before, r.released_ledger)?;
        ensure(
            release.tick == r.tick
                && release.from == Some(r.account)
                && release.to == Some(r.account)
                && release.resource == r.resource
                && release.quantity == r.amount
                && release.movement == LedgerMovement::BucketMovement
                && release.operation == "release"
                && release.cause == reservation_purpose(r.line, r.input.commitment)
                && self.used_ledger.insert(r.released_ledger),
            WorldError::InvalidReceipt,
        )?;
        let state = self
            .lines
            .get_mut(&r.line)
            .ok_or(WorldError::InvalidReceipt)?;
        state.outstanding = state
            .outstanding
            .checked_sub(r.amount)
            .ok_or(WorldError::InvalidReceipt)?;
        if !r.input.restore_headroom {
            state.burned = state
                .burned
                .checked_add(r.amount)
                .ok_or(WorldError::Overflow)?;
        }
        self.outstanding.remove(&r.input.commitment);
        self.terminal.insert(r.input.commitment);
        world.funding_owners_fit(
            (r.account, r.owner),
            (r.account, r.owner),
            r.ownership_sequence,
            r.tick,
            r.ledger_before,
            r.released_ledger.0,
        )?;
        world.funding_rules_fit(r.rules_revision, r.tick)?;
        Ok(r.released_ledger)
    }

    /// Shared prologue for the two terminal records: one terminal per
    /// commitment, at a later phase, against a still-outstanding commitment.
    fn terminal_binding(
        &mut self,
        commitment: BudgetCommitmentId,
        line: BudgetLineId,
        phase: usize,
    ) -> Result<CommitmentFacts, WorldError> {
        ensure(
            !self.terminal.contains(&commitment),
            WorldError::InvalidReceipt,
        )?;
        let facts = *self
            .facts
            .get(&commitment)
            .ok_or(WorldError::InvalidReceipt)?;
        ensure(
            facts.line == line && facts.phase < phase && self.outstanding.contains_key(&commitment),
            WorldError::InvalidReceipt,
        )?;
        Ok(facts)
    }

    /// Ledger rows already claimed by budget records. Callers must keep these
    /// disjoint from grant-settlement rows: one row explains one fact.
    pub(super) fn ledger_ids(&self) -> &BTreeSet<LedgerId> {
        &self.used_ledger
    }

    /// Every outstanding commitment must own exactly the real finance
    /// reservations, with matching identity, and nothing else may hold one.
    pub(super) fn finish(&self, world: &World) -> Result<(), WorldError> {
        let referenced: BTreeSet<_> = self.outstanding.values().copied().collect();
        ensure(
            referenced.len() == self.outstanding.len()
                && referenced.is_subset(&self.used_reservations),
            WorldError::InvalidReceipt,
        )?;
        let actual: BTreeSet<_> = world
            .economy
            .reservations
            .values()
            .filter(|reservation| is_budget_reservation(&reservation.purpose))
            .map(|reservation| reservation.id)
            .collect();
        ensure(referenced == actual, WorldError::InvalidReceipt)?;
        for (commitment, reservation) in &self.outstanding {
            let facts = self
                .facts
                .get(commitment)
                .ok_or(WorldError::InvalidReceipt)?;
            let held = world
                .economy
                .reservations
                .get(reservation)
                .ok_or(WorldError::InvalidReceipt)?;
            ensure(
                held.account == facts.account
                    && held.resource == facts.resource
                    && held.quantity == facts.amount
                    && held.purpose == reservation_purpose(facts.line, *commitment),
                WorldError::InvalidReceipt,
            )?;
        }
        Ok(())
    }
}
