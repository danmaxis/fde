//! Voluntary standing grants and institutional budget authorizations.
//! Obligations and budget lines authorize, but never create balances. Frozen
//! consents reuse institutional authorization; finance phase witnesses preserve
//! the independent history linkage. This is consistency, not authentication.

use std::collections::{BTreeMap, BTreeSet};

use fde_types::{OrganizationId, Quantity, ResourceId, Tick};
use serde::{Deserialize, Deserializer, Serialize};

use super::logistics::{ensure, max_ownership_sequence, well_formed};
use super::{World, WorldError};
use crate::economy::{AccountId, AccountOwner, Economy, LedgerId, LedgerMovement};
use crate::institutions::{Authorization, AuthorizationRequest, Eligibility, Organization};

mod budgets;
pub(super) use budgets::BudgetWalk;
pub use budgets::{
    BudgetAuthorization, BudgetCancelRequest, BudgetCancellation, BudgetCancellationId,
    BudgetCancellationPolicy, BudgetCommitRequest, BudgetCommitment, BudgetCommitmentId,
    BudgetJournal, BudgetLine, BudgetLineId, BudgetLineView, BudgetSettlementReceipt,
    BudgetSettlementRequest,
};

const PHASE_PREFIX: &str = "world_finance_phase:";
const DEFERRED_CAUSE: &str = "insufficient_available";

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FundingObligationId(pub u64);

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FundingKind {
    Dotation,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct FundingRegistration {
    pub input_id: String,
    pub kind: FundingKind,
    pub source: AccountId,
    pub beneficiary: AccountId,
    pub resource: ResourceId,
    /// Both consent amounts authorize this quantity's raw scaled integer.
    pub amount_per_period: Quantity,
    pub period_ticks: u64,
    pub source_authorization: AuthorizationRequest,
    pub beneficiary_authorization: AuthorizationRequest,
    pub tick: Tick,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct FundingConsent {
    pub organization: Organization,
    pub eligibility: Vec<Eligibility>,
    pub decision: Authorization,
}

/// Stored registrations retain period 1; the read-only standing view derives
/// its current cursor from successful settlements, not from attempt counts.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct FundingObligation {
    pub id: FundingObligationId,
    pub registration: FundingRegistration,
    pub source: AccountOwner,
    pub beneficiary: AccountOwner,
    pub source_consent: FundingConsent,
    pub beneficiary_consent: FundingConsent,
    pub tick: Tick,
    pub ledger_boundary: u64,
    pub ownership_sequence: u64,
    pub rules_revision: u64,
    pub next_period: u64,
    pub phase_history_index: usize,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct FundingSettlementRequest {
    pub input_id: String,
    pub obligation: FundingObligationId,
    pub tick: Tick,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FundingOutcome {
    Settled { ledger_ids: Vec<LedgerId> },
    Deferred { cause: String, available: Quantity },
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct FundingSettlementReceipt {
    pub sequence: u64,
    pub input: FundingSettlementRequest,
    pub period: u64,
    pub due: Tick,
    pub tick: Tick,
    pub source: AccountId,
    pub beneficiary: AccountId,
    pub source_owner: AccountOwner,
    pub beneficiary_owner: AccountOwner,
    pub resource: ResourceId,
    pub amount: Quantity,
    pub ledger_before: u64,
    pub ownership_sequence: u64,
    pub rules_revision: u64,
    pub outcome: FundingOutcome,
    pub phase_history_index: usize,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct FinanceStore {
    obligations: Vec<FundingObligation>,
    receipts: Vec<FundingSettlementReceipt>,
    /// Absent only for genuine legacy saves that predate budget authorization.
    /// An explicit `null` is refused by `explicit_budget_journal`.
    #[serde(default, deserialize_with = "explicit_budget_journal")]
    budgets: Option<BudgetJournal>,
}

/// A World constructed in memory always carries the journal; only a legacy
/// snapshot decoded from wire can arrive with `None`.
impl Default for FinanceStore {
    fn default() -> Self {
        Self {
            obligations: Vec::new(),
            receipts: Vec::new(),
            budgets: Some(BudgetJournal::default()),
        }
    }
}

fn explicit_budget_journal<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<BudgetJournal>, D::Error> {
    BudgetJournal::deserialize(deserializer).map(Some)
}

impl FinanceStore {
    /// Resolve budget-journal presence for the declared schema version.
    ///
    /// A new World always carries an empty journal; a current snapshot without
    /// one is invalid rather than a trusted bootstrap. Genuine legacy saves
    /// (schema 1..=6) predate budgets and acquire an empty journal on migration.
    pub(super) fn prepare_budgets(&mut self, schema_version: u32) -> Result<(), WorldError> {
        if schema_version >= 7 && self.budgets.is_none() {
            return Err(WorldError::InvalidConfiguration);
        }
        if self.budgets.is_none() {
            self.budgets = Some(BudgetJournal::default());
        }
        Ok(())
    }
}

enum Phase<'a> {
    Registration(&'a FundingObligation),
    Settlement(&'a FundingSettlementReceipt),
    Budget(&'a BudgetLine),
    Commitment(&'a BudgetCommitment),
    BudgetSettlement(&'a BudgetSettlementReceipt),
    Cancellation(&'a BudgetCancellation),
}

fn marker<T: Serialize>(record: &T) -> Result<String, WorldError> {
    serde_json::to_string(record)
        .map(|json| format!("{PHASE_PREFIX}{json}"))
        .map_err(|_| WorldError::InvalidReceipt)
}

fn funding_org(owner: AccountOwner) -> Result<OrganizationId, WorldError> {
    match owner {
        AccountOwner::Organization(id) => Ok(id),
        AccountOwner::Person(_) => Err(WorldError::InvalidBinding),
    }
}

fn next_period(
    receipts: &[FundingSettlementReceipt],
    id: FundingObligationId,
) -> Result<u64, WorldError> {
    receipts
        .iter()
        .filter(|receipt| {
            receipt.input.obligation == id
                && matches!(receipt.outcome, FundingOutcome::Settled { .. })
        })
        .try_fold(1u64, |period, _| {
            period.checked_add(1).ok_or(WorldError::Overflow)
        })
}

fn due_at(registration: &FundingRegistration, period: u64) -> Result<Tick, WorldError> {
    let offset = period
        .checked_mul(registration.period_ticks)
        .ok_or(WorldError::Overflow)?;
    registration
        .tick
        .checked_add(offset)
        .ok_or(WorldError::Overflow)
}

fn registration_shape(economy: &Economy, r: &FundingRegistration) -> Result<(), WorldError> {
    ensure(
        well_formed(&r.input_id) && r.period_ticks > 0 && r.source != r.beneficiary,
        WorldError::InvalidBinding,
    )?;
    let amount =
        u64::try_from(r.amount_per_period.scaled()).map_err(|_| WorldError::InvalidBinding)?;
    ensure(
        amount > 0
            && r.source_authorization.amount == amount
            && r.beneficiary_authorization.amount == amount
            && r.source_authorization.tick == r.tick
            && r.beneficiary_authorization.tick == r.tick,
        WorldError::InvalidBinding,
    )?;
    economy
        .catalogue
        .validate_transfer(r.resource, r.amount_per_period)
        .map_err(|_| WorldError::InvalidBinding)?;
    let source = economy.account(r.source).map_err(WorldError::Economy)?;
    let beneficiary = economy
        .account(r.beneficiary)
        .map_err(WorldError::Economy)?;
    ensure(
        source.location == beneficiary.location,
        WorldError::InvalidBinding,
    )
}

fn consent_matches(consent: &FundingConsent, request: &AuthorizationRequest) -> bool {
    if consent.organization.dissolved || consent.organization.governance.validate().is_err() {
        return false;
    }
    let mut frozen = consent.organization.clone();
    frozen
        .authorize(request.clone(), &consent.eligibility)
        .is_ok_and(|decision| decision == consent.decision)
        && consent.decision.allowed
}

impl World {
    /// A derived view; immutable original registration results are kept for retries.
    pub fn funding_obligations(&self) -> Result<Vec<FundingObligation>, WorldError> {
        self.finance
            .obligations
            .iter()
            .map(|obligation| {
                Ok(FundingObligation {
                    next_period: next_period(&self.finance.receipts, obligation.id)?,
                    ..obligation.clone()
                })
            })
            .collect()
    }

    pub fn funding_receipts(&self) -> &[FundingSettlementReceipt] {
        &self.finance.receipts
    }

    pub fn register_funding(
        &mut self,
        request: FundingRegistration,
    ) -> Result<FundingObligation, WorldError> {
        if let Some(old) = self
            .finance
            .obligations
            .iter()
            .find(|record| record.registration.input_id == request.input_id)
        {
            return if old.registration == request {
                Ok(old.clone())
            } else {
                Err(WorldError::ConflictingInput)
            };
        }
        ensure(
            !self.finance_input_used(&request.input_id),
            WorldError::ConflictingInput,
        )?;
        self.transaction(|world| world.register_funding_inner(request))
    }

    /// Grants and every budget command share one finance input namespace, so a
    /// retry can never be answered by a different command family.
    pub(super) fn finance_input_used(&self, input_id: &str) -> bool {
        self.finance
            .obligations
            .iter()
            .any(|r| r.registration.input_id == input_id)
            || self
                .finance
                .receipts
                .iter()
                .any(|r| r.input.input_id == input_id)
            || self.finance.budgets.as_ref().is_some_and(|journal| {
                journal.budgets.iter().any(|r| r.input.input_id == input_id)
                    || journal
                        .commitments
                        .iter()
                        .any(|r| r.input.input_id == input_id)
                    || journal
                        .settlements
                        .iter()
                        .any(|r| r.input.input_id == input_id)
                    || journal
                        .cancellations
                        .iter()
                        .any(|r| r.input.input_id == input_id)
            })
    }

    fn register_funding_inner(
        &mut self,
        request: FundingRegistration,
    ) -> Result<FundingObligation, WorldError> {
        ensure(request.tick == self.tick, WorldError::RetrogradeTick)?;
        registration_shape(&self.economy, &request)?;
        ensure(
            self.funding_request_references(&request.source_authorization)
                && self.funding_request_references(&request.beneficiary_authorization),
            WorldError::InvalidReference,
        )?;
        let source = self
            .economy
            .account(request.source)
            .map_err(WorldError::Economy)?
            .owner;
        let beneficiary = self
            .economy
            .account(request.beneficiary)
            .map_err(WorldError::Economy)?
            .owner;
        ensure(
            funding_org(source)? != funding_org(beneficiary)?,
            WorldError::InvalidBinding,
        )?;
        let eligibility = self.eligibility();
        let source_consent = self.funding_consent(
            funding_org(source)?,
            &request.source_authorization,
            &eligibility,
        )?;
        let beneficiary_consent = self.funding_consent(
            funding_org(beneficiary)?,
            &request.beneficiary_authorization,
            &eligibility,
        )?;
        let id = u64::try_from(self.finance.obligations.len())
            .ok()
            .and_then(|n| n.checked_add(1))
            .ok_or(WorldError::Overflow)?;
        let record = FundingObligation {
            id: FundingObligationId(id),
            registration: request,
            source,
            beneficiary,
            source_consent,
            beneficiary_consent,
            tick: self.tick,
            ledger_boundary: self.economy.ledger.last().map_or(0, |e| e.id.0),
            ownership_sequence: max_ownership_sequence(&self.economy),
            rules_revision: self.rules_revision,
            next_period: 1,
            phase_history_index: self.institutions.history.len(),
        };
        self.institutions.history.push(marker(&record)?);
        self.finance.obligations.push(record.clone());
        Ok(record)
    }

    fn funding_consent(
        &self,
        org: OrganizationId,
        request: &AuthorizationRequest,
        eligibility: &[Eligibility],
    ) -> Result<FundingConsent, WorldError> {
        let organization = self
            .institutions
            .organizations
            .get(&org)
            .ok_or(WorldError::MissingOrganization(org))?
            .clone();
        ensure(!organization.dissolved, WorldError::InvalidReference)?;
        let mut authorizing = organization.clone();
        let decision = authorizing
            .authorize(request.clone(), eligibility)
            .map_err(WorldError::Institution)?;
        ensure(decision.allowed, WorldError::InvalidConfiguration)?;
        Ok(FundingConsent {
            organization,
            eligibility: eligibility.to_vec(),
            decision,
        })
    }

    pub fn settle_funding(
        &mut self,
        request: FundingSettlementRequest,
    ) -> Result<FundingSettlementReceipt, WorldError> {
        if let Some(old) = self
            .finance
            .receipts
            .iter()
            .find(|r| r.input.input_id == request.input_id)
        {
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
        self.transaction(|world| world.settle_funding_inner(request))
    }

    fn settle_funding_inner(
        &mut self,
        request: FundingSettlementRequest,
    ) -> Result<FundingSettlementReceipt, WorldError> {
        ensure(
            well_formed(&request.input_id) && request.tick == self.tick,
            WorldError::InvalidObservation,
        )?;
        let obligation = self
            .finance
            .obligations
            .iter()
            .find(|o| o.id == request.obligation)
            .ok_or(WorldError::InvalidReference)?;
        let registration = &obligation.registration;
        let period = next_period(&self.finance.receipts, obligation.id)?;
        let due = due_at(registration, period)?;
        ensure(request.tick >= due, WorldError::InvalidObservation)?;
        ensure(
            self.economy
                .account(registration.source)
                .map_err(WorldError::Economy)?
                .owner
                == obligation.source
                && self
                    .economy
                    .account(registration.beneficiary)
                    .map_err(WorldError::Economy)?
                    .owner
                    == obligation.beneficiary,
            WorldError::InvalidBinding,
        )?;
        for owner in [obligation.source, obligation.beneficiary] {
            ensure(
                self.institutions
                    .organizations
                    .get(&funding_org(owner)?)
                    .is_some_and(|org| !org.dissolved),
                WorldError::InvalidReference,
            )?;
        }
        let ledger_before = self.economy.ledger.last().map_or(0, |entry| entry.id.0);
        let ledger_len = self.economy.ledger.len();
        let available = self
            .economy
            .try_available(registration.source, registration.resource)
            .map_err(WorldError::Economy)?;
        let outcome = if available >= registration.amount_per_period {
            self.economy
                .transfer(
                    registration.source,
                    registration.beneficiary,
                    registration.resource,
                    registration.amount_per_period,
                    request.tick,
                )
                .map_err(WorldError::Economy)?;
            let id = self
                .economy
                .ledger
                .last()
                .ok_or(WorldError::InvalidReceipt)?
                .id;
            ensure(
                id.0 > ledger_before
                    && ledger_len.checked_add(1) == Some(self.economy.ledger.len()),
                WorldError::InvalidReceipt,
            )?;
            FundingOutcome::Settled {
                ledger_ids: vec![id],
            }
        } else {
            FundingOutcome::Deferred {
                cause: DEFERRED_CAUSE.into(),
                available,
            }
        };
        let sequence = u64::try_from(self.finance.receipts.len())
            .ok()
            .and_then(|n| n.checked_add(1))
            .ok_or(WorldError::Overflow)?;
        let receipt = FundingSettlementReceipt {
            sequence,
            input: request,
            period,
            due,
            tick: self.tick,
            source: registration.source,
            beneficiary: registration.beneficiary,
            source_owner: obligation.source,
            beneficiary_owner: obligation.beneficiary,
            resource: registration.resource,
            amount: registration.amount_per_period,
            ledger_before,
            ownership_sequence: max_ownership_sequence(&self.economy),
            rules_revision: self.rules_revision,
            outcome,
            phase_history_index: self.institutions.history.len(),
        };
        self.institutions.history.push(marker(&receipt)?);
        self.finance.receipts.push(receipt.clone());
        Ok(receipt)
    }

    pub(super) fn validate_finance(&self) -> Result<(), WorldError> {
        let journal = self
            .finance
            .budgets
            .as_ref()
            .ok_or(WorldError::InvalidConfiguration)?;
        ensure(
            self.finance
                .obligations
                .windows(2)
                .all(|p| p[0].phase_history_index < p[1].phase_history_index)
                && self
                    .finance
                    .receipts
                    .windows(2)
                    .all(|p| p[0].phase_history_index < p[1].phase_history_index)
                && journal
                    .budgets
                    .windows(2)
                    .all(|p| p[0].phase_history_index < p[1].phase_history_index)
                && journal
                    .commitments
                    .windows(2)
                    .all(|p| p[0].phase_history_index < p[1].phase_history_index)
                && journal
                    .settlements
                    .windows(2)
                    .all(|p| p[0].phase_history_index < p[1].phase_history_index)
                && journal
                    .cancellations
                    .windows(2)
                    .all(|p| p[0].phase_history_index < p[1].phase_history_index),
            WorldError::InvalidReceipt,
        )?;
        let mut ordered: Vec<_> = self
            .finance
            .obligations
            .iter()
            .map(|r| (r.phase_history_index, Phase::Registration(r)))
            .chain(
                self.finance
                    .receipts
                    .iter()
                    .map(|r| (r.phase_history_index, Phase::Settlement(r))),
            )
            .chain(
                journal
                    .budgets
                    .iter()
                    .map(|r| (r.phase_history_index, Phase::Budget(r))),
            )
            .chain(
                journal
                    .commitments
                    .iter()
                    .map(|r| (r.phase_history_index, Phase::Commitment(r))),
            )
            .chain(
                journal
                    .settlements
                    .iter()
                    .map(|r| (r.phase_history_index, Phase::BudgetSettlement(r))),
            )
            .chain(
                journal
                    .cancellations
                    .iter()
                    .map(|r| (r.phase_history_index, Phase::Cancellation(r))),
            )
            .collect();
        ordered.sort_by_key(|(phase, _)| *phase);
        let mut phases = BTreeSet::new();
        let mut inputs = BTreeSet::new();
        let mut used_ledger = BTreeSet::new();
        let mut settled = BTreeMap::new();
        let mut walk = BudgetWalk::default();
        let (mut registrations, mut receipts) = (0u64, 0u64);
        let (mut lines, mut commitments, mut settlements, mut cancellations) =
            (0u64, 0u64, 0u64, 0u64);
        let (mut previous_tick, mut previous_ledger, mut previous_ownership, mut previous_rules) =
            (Tick::ZERO, 0, 0, 0);
        for (phase, entry) in ordered {
            ensure(phases.insert(phase), WorldError::InvalidReceipt)?;
            let (tick, ledger, ownership, rules) = match entry {
                Phase::Registration(r) => {
                    registrations = registrations.checked_add(1).ok_or(WorldError::Overflow)?;
                    ensure(
                        r.id.0 == registrations
                            && r.next_period == 1
                            && inputs.insert(r.registration.input_id.as_str())
                            && self.institutions.history.get(phase) == Some(&marker(r)?),
                        WorldError::InvalidReceipt,
                    )?;
                    self.validate_funding_registration(r)?;
                    settled.insert(r.id, 0u64);
                    (
                        r.tick,
                        r.ledger_boundary,
                        r.ownership_sequence,
                        r.rules_revision,
                    )
                }
                Phase::Settlement(r) => {
                    receipts = receipts.checked_add(1).ok_or(WorldError::Overflow)?;
                    ensure(
                        r.sequence == receipts
                            && inputs.insert(r.input.input_id.as_str())
                            && self.institutions.history.get(phase) == Some(&marker(r)?),
                        WorldError::InvalidReceipt,
                    )?;
                    let after =
                        self.validate_funding_settlement(r, &mut settled, &mut used_ledger)?;
                    ensure(
                        r.ledger_before >= previous_ledger,
                        WorldError::InvalidReceipt,
                    )?;
                    (r.tick, after, r.ownership_sequence, r.rules_revision)
                }
                Phase::Budget(r) => {
                    lines = lines.checked_add(1).ok_or(WorldError::Overflow)?;
                    ensure(
                        r.id.0 == lines
                            && inputs.insert(r.input.input_id.as_str())
                            && self.institutions.history.get(phase) == Some(&marker(r)?),
                        WorldError::InvalidReceipt,
                    )?;
                    ensure(
                        r.ledger_boundary >= previous_ledger,
                        WorldError::InvalidReceipt,
                    )?;
                    walk.line(self, r, phase)?;
                    (
                        r.tick,
                        r.ledger_boundary,
                        r.ownership_sequence,
                        r.rules_revision,
                    )
                }
                Phase::Commitment(r) => {
                    commitments = commitments.checked_add(1).ok_or(WorldError::Overflow)?;
                    ensure(
                        r.id.0 == commitments
                            && inputs.insert(r.input.input_id.as_str())
                            && self.institutions.history.get(phase) == Some(&marker(r)?),
                        WorldError::InvalidReceipt,
                    )?;
                    ensure(
                        r.ledger_before >= previous_ledger,
                        WorldError::InvalidReceipt,
                    )?;
                    let after = walk.commitment(self, r, phase)?;
                    (r.tick, after.0, r.ownership_sequence, r.rules_revision)
                }
                Phase::BudgetSettlement(r) => {
                    settlements = settlements.checked_add(1).ok_or(WorldError::Overflow)?;
                    ensure(
                        r.sequence == settlements
                            && inputs.insert(r.input.input_id.as_str())
                            && self.institutions.history.get(phase) == Some(&marker(r)?),
                        WorldError::InvalidReceipt,
                    )?;
                    ensure(
                        r.ledger_before >= previous_ledger,
                        WorldError::InvalidReceipt,
                    )?;
                    let after = walk.settlement(self, r, phase)?;
                    (r.tick, after.0, r.ownership_sequence, r.rules_revision)
                }
                Phase::Cancellation(r) => {
                    cancellations = cancellations.checked_add(1).ok_or(WorldError::Overflow)?;
                    ensure(
                        r.id.0 == cancellations
                            && inputs.insert(r.input.input_id.as_str())
                            && self.institutions.history.get(phase) == Some(&marker(r)?),
                        WorldError::InvalidReceipt,
                    )?;
                    ensure(
                        r.ledger_before >= previous_ledger,
                        WorldError::InvalidReceipt,
                    )?;
                    let after = walk.cancellation(self, r, phase)?;
                    (r.tick, after.0, r.ownership_sequence, r.rules_revision)
                }
            };
            ensure(
                tick >= previous_tick
                    && tick <= self.tick
                    && ledger >= previous_ledger
                    && ownership >= previous_ownership
                    && rules >= previous_rules,
                WorldError::InvalidReceipt,
            )?;
            (
                previous_tick,
                previous_ledger,
                previous_ownership,
                previous_rules,
            ) = (tick, ledger, ownership, rules);
        }
        ensure(
            self.institutions
                .history
                .iter()
                .filter(|h| h.starts_with(PHASE_PREFIX))
                .count()
                == phases.len(),
            WorldError::InvalidReceipt,
        )?;
        ensure(
            walk.ledger_ids().is_disjoint(&used_ledger),
            WorldError::InvalidReceipt,
        )?;
        walk.finish(self)
    }

    fn funding_owners_fit(
        &self,
        source: (AccountId, AccountOwner),
        beneficiary: (AccountId, AccountOwner),
        sequence: u64,
        tick: Tick,
        before: u64,
        after: u64,
    ) -> Result<(), WorldError> {
        ensure(
            sequence <= max_ownership_sequence(&self.economy)
                && self.owner_at_sequence(source.0, sequence)? == source.1
                && self.owner_at_sequence(beneficiary.0, sequence)? == beneficiary.1,
            WorldError::InvalidBinding,
        )?;
        let events = self.economy.ownership_history.values().flatten();
        ensure(
            events
                .clone()
                .filter(|e| e.sequence <= sequence)
                .all(|e| e.tick <= tick && e.ledger_boundary.0 <= before)
                && events
                    .filter(|e| e.sequence > sequence)
                    .all(|e| e.tick >= tick && e.ledger_boundary.0 >= after),
            WorldError::InvalidBinding,
        )
    }

    fn funding_rules_fit(&self, revision: u64, tick: Tick) -> Result<(), WorldError> {
        let snapshot = self
            .rule_snapshot(revision)
            .map_err(|_| WorldError::InvalidReceipt)?;
        let next = revision
            .checked_add(1)
            .and_then(|r| self.rule_snapshot(r).ok());
        ensure(
            snapshot.captured_at <= tick && next.is_none_or(|s| tick <= s.captured_at),
            WorldError::InvalidReceipt,
        )
    }

    fn validate_funding_registration(&self, r: &FundingObligation) -> Result<(), WorldError> {
        let input = &r.registration;
        ensure(
            input.tick == r.tick
                && r.ledger_boundary <= self.economy.ledger.last().map_or(0, |e| e.id.0),
            WorldError::InvalidReceipt,
        )?;
        registration_shape(&self.economy, input)?;
        let source = funding_org(r.source)?;
        let beneficiary = funding_org(r.beneficiary)?;
        ensure(
            source != beneficiary
                && r.source_consent.organization.id == source
                && r.beneficiary_consent.organization.id == beneficiary
                && self.funding_request_references(&input.source_authorization)
                && self.funding_request_references(&input.beneficiary_authorization)
                && self.funding_consent_references(&r.source_consent)
                && self.funding_consent_references(&r.beneficiary_consent)
                && consent_matches(&r.source_consent, &input.source_authorization)
                && consent_matches(&r.beneficiary_consent, &input.beneficiary_authorization),
            WorldError::InvalidReceipt,
        )?;
        self.funding_owners_fit(
            (input.source, r.source),
            (input.beneficiary, r.beneficiary),
            r.ownership_sequence,
            r.tick,
            r.ledger_boundary,
            r.ledger_boundary,
        )?;
        self.funding_rules_fit(r.rules_revision, r.tick)
    }

    fn funding_request_references(&self, request: &AuthorizationRequest) -> bool {
        self.people.contains_key(&request.actor)
            && request
                .votes
                .iter()
                .all(|(id, _, _)| self.people.contains_key(id))
    }

    /// References must remain resolvable; historical availability is not
    /// replaced with the person's current life/custody state.
    fn funding_consent_references(&self, consent: &FundingConsent) -> bool {
        let org = &consent.organization;
        let mut people = BTreeSet::new();
        self.institutions.organizations.contains_key(&org.id)
            && consent.eligibility.iter().all(|e| {
                people.insert(e.person)
                    && self.people.contains_key(&e.person)
                    && e.member_of
                        .iter()
                        .all(|id| self.institutions.organizations.contains_key(id))
            })
            && org
                .members
                .iter()
                .all(|member| self.people.contains_key(&member.person))
            && org.offices.iter().all(|office| {
                office
                    .titular
                    .iter()
                    .chain(&office.acting)
                    .chain(&office.history)
                    .all(|assignment| self.people.contains_key(&assignment.person))
            })
            && org
                .board_weights
                .iter()
                .all(|(id, _)| self.people.contains_key(id))
            && org.relations.iter().all(|relation| {
                self.institutions
                    .organizations
                    .contains_key(&relation.target)
            })
    }

    fn validate_funding_settlement(
        &self,
        r: &FundingSettlementReceipt,
        settled: &mut BTreeMap<FundingObligationId, u64>,
        used: &mut BTreeSet<LedgerId>,
    ) -> Result<u64, WorldError> {
        let obligation = self
            .finance
            .obligations
            .iter()
            .find(|o| o.id == r.input.obligation)
            .ok_or(WorldError::InvalidReceipt)?;
        let input = &obligation.registration;
        let period = settled
            .get(&obligation.id)
            .ok_or(WorldError::InvalidReceipt)?
            .checked_add(1)
            .ok_or(WorldError::Overflow)?;
        ensure(
            obligation.phase_history_index < r.phase_history_index
                && r.period == period
                && r.due == due_at(input, period)?
                && r.tick >= r.due
                && r.input.tick == r.tick
                && well_formed(&r.input.input_id)
                && r.source == input.source
                && r.beneficiary == input.beneficiary
                && r.source_owner == obligation.source
                && r.beneficiary_owner == obligation.beneficiary
                && r.resource == input.resource
                && r.amount == input.amount_per_period
                && r.ledger_before <= self.economy.ledger.last().map_or(0, |e| e.id.0),
            WorldError::InvalidReceipt,
        )?;
        let after = match &r.outcome {
            FundingOutcome::Settled { ledger_ids } => {
                let [id] = ledger_ids.as_slice() else {
                    return Err(WorldError::InvalidReceipt);
                };
                ensure(
                    id.0 > r.ledger_before
                        && used.insert(*id)
                        && self
                            .economy
                            .ledger
                            .iter()
                            .filter(|e| e.id.0 > r.ledger_before && e.id.0 <= id.0)
                            .map(|e| e.id)
                            .eq(std::iter::once(*id)),
                    WorldError::InvalidReceipt,
                )?;
                let entry = self
                    .economy
                    .ledger
                    .iter()
                    .find(|e| e.id == *id)
                    .ok_or(WorldError::InvalidReceipt)?;
                ensure(
                    entry.tick == r.tick
                        && entry.from == Some(r.source)
                        && entry.to == Some(r.beneficiary)
                        && entry.resource == r.resource
                        && entry.quantity == r.amount
                        && entry.movement == LedgerMovement::Transfer
                        && entry.operation == "transfer"
                        && entry.cause == "transfer",
                    WorldError::InvalidReceipt,
                )?;
                settled.insert(obligation.id, period);
                id.0
            }
            FundingOutcome::Deferred { cause, available } => {
                ensure(
                    cause == DEFERRED_CAUSE && *available < r.amount,
                    WorldError::InvalidReceipt,
                )?;
                r.ledger_before
            }
        };
        self.funding_owners_fit(
            (r.source, r.source_owner),
            (r.beneficiary, r.beneficiary_owner),
            r.ownership_sequence,
            r.tick,
            r.ledger_before,
            after,
        )?;
        self.funding_rules_fit(r.rules_revision, r.tick)?;
        Ok(after)
    }
}
