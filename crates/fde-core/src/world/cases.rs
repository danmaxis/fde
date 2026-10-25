//! Atomic composition of legal workflow, real legal costs, offices and orders.
use std::collections::{BTreeMap, BTreeSet};

use fde_types::{OrganizationId, PersonId, Tick};
use serde::{Deserialize, Serialize};

use super::{LifeChange, StatusObservation, World, WorldError};
use crate::{
    economy::{AccountId, AccountOwner, LedgerId, LedgerMovement},
    institutions::{
        AppealRestorationRequest, AssignmentEndReason, Eligibility, RestorationConflictPolicy,
    },
    justice::{
        CapabilityConfirmation, CaseStage, ExecutionConfirmation, Finding, JusticeEffect,
        LegalCase, OrderAction,
    },
    people::{LegalStatus, LifeState},
};

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CaseCostReceipt {
    pub effect_index: usize,
    pub case_id: String,
    pub authority: OrganizationId,
    pub stage: CaseStage,
    pub account: AccountId,
    pub ledger_id: LedgerId,
    pub settled_at: Tick,
    #[serde(default)]
    pub authority_sequence: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum AssignmentLinkState {
    Suspended,
    GuiltyEnded,
    Restored,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct CaseAssignmentLink {
    case_id: String,
    organization: OrganizationId,
    office: fde_types::OfficeId,
    person: PersonId,
    started: Tick,
    associated_at: Tick,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "explicit_association_phase"
    )]
    association_phase: Option<CaseAssociationPhase>,
    finding_effect_index: Option<usize>,
    state: AssignmentLinkState,
    restoration: Option<AssignmentRestoration>,
}

/// An association's position in the existing transformation timeline, not a
/// new input log. Legacy links without this witness retain tick-bounded checks.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
struct CaseAssociationPhase {
    lifecycle_sequence: u64,
    existing_split_receipts: u64,
}

fn explicit_association_phase<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<CaseAssociationPhase>, D::Error> {
    CaseAssociationPhase::deserialize(deserializer).map(Some)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum RestorationKind {
    InitialInnocence,
    AppealReversal,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct AssignmentRestoration {
    effect_index: usize,
    at: Tick,
    kind: RestorationKind,
    input_id: Option<String>,
    replacement_started: Option<Tick>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize, Ord, PartialOrd)]
struct CaseFindingKey {
    case_id: String,
    effect_index: usize,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize, Ord, PartialOrd)]
struct CaseOfficeKey {
    case_id: String,
    organization: OrganizationId,
    office: fde_types::OfficeId,
    person: PersonId,
    started: Tick,
    associated_at: Tick,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "explicit_association_phase"
    )]
    association_phase: Option<CaseAssociationPhase>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct OrderInputRecord {
    input: OrderExecutionInput,
    executed: bool,
    #[serde(default)]
    executor: Option<OrganizationId>,
    #[serde(default)]
    authority_sequence: u64,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct LegalAccountBinding {
    authority: OrganizationId,
    stage: CaseStage,
    resource: fde_types::ResourceId,
    account: AccountId,
    #[serde(default)]
    authority_sequence: u64,
    #[serde(default)]
    ownership_sequence: u64,
    #[serde(default)]
    ledger_boundary: u64,
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
enum CaseAuthorityUseKey {
    Filing {
        case_id: String,
        index: usize,
    },
    Finding {
        case_id: String,
        effect_index: usize,
        filing_index: usize,
    },
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
struct CaseAuthorityUse {
    key: CaseAuthorityUseKey,
    authority: OrganizationId,
    competency: crate::justice::Competency,
    jurisdiction: String,
    lifecycle_sequence: u64,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct CaseCostSettlementAudit {
    effect_index: usize,
    ledger_id: LedgerId,
    account: AccountId,
    settled_at: Tick,
    authority_sequence: u64,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct OrderAuthorityAudit {
    order_id: u64,
    issuer: OrganizationId,
    jurisdiction: String,
    lifecycle_sequence: u64,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct OrderExecutionAuthorityAudit {
    input_id: String,
    order_id: u64,
    executor: OrganizationId,
    jurisdiction: String,
    lifecycle_sequence: u64,
}

/// Private, validated World-only linkage. Justice effects themselves are never
/// supplied by callers; this state proves their one-time World application.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(super) struct PrivateWorldCaseState {
    authority_accounts: Vec<LegalAccountBinding>,
    cost_receipts: Vec<CaseCostReceipt>,
    #[serde(default)]
    cost_settlement_audit: Vec<CaseCostSettlementAudit>,
    effect_cursor: usize,
    assignments: Vec<CaseAssignmentLink>,
    pending_restoration: BTreeSet<CaseFindingKey>,
    order_inputs: BTreeMap<String, OrderInputRecord>,
    #[serde(default)]
    order_authority_sequences: BTreeMap<u64, u64>,
    #[serde(default)]
    order_authority_audits: Vec<OrderAuthorityAudit>,
    #[serde(default)]
    order_execution_authority_audits: Vec<OrderExecutionAuthorityAudit>,
    #[serde(default)]
    case_authority_uses: Vec<CaseAuthorityUse>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct OrderExecutionInput {
    pub input_id: String,
    pub order_id: u64,
    pub target: PersonId,
    pub action: OrderAction,
    pub observed_at: Tick,
    pub confirmation: WorldConfirmation,
    pub source: String,
    pub proof: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorldConfirmation {
    Pending,
    Rejected,
    Confirmed,
}

fn legal_stage_order(stage: CaseStage) -> u8 {
    match stage {
        CaseStage::Investigating => 0,
        CaseStage::Hearing => 1,
        CaseStage::Appeal => 2,
        _ => 3,
    }
}

fn competency_for_transition(
    from: CaseStage,
    to: CaseStage,
) -> Result<crate::justice::Competency, WorldError> {
    use crate::justice::Competency;
    match (to, from) {
        (CaseStage::Reported, CaseStage::Observed)
        | (CaseStage::Investigating, CaseStage::Reported)
        | (
            CaseStage::InsufficientEvidence | CaseStage::Archived,
            CaseStage::Investigating | CaseStage::Reported,
        ) => Ok(Competency::Investigate),
        (CaseStage::Accused, CaseStage::Investigating) => Ok(Competency::Prosecute),
        (CaseStage::Hearing, CaseStage::Accused | CaseStage::Appeal)
        | (
            CaseStage::Finalized,
            CaseStage::Convicted
            | CaseStage::Acquitted
            | CaseStage::Archived
            | CaseStage::InsufficientEvidence,
        ) => Ok(Competency::Judge),
        (CaseStage::Appeal, CaseStage::Convicted | CaseStage::Acquitted) => Ok(Competency::Appeal),
        _ => Err(WorldError::InvalidCase),
    }
}

fn binding_competency(stage: CaseStage) -> Result<crate::justice::Competency, WorldError> {
    use crate::justice::Competency;
    match stage {
        CaseStage::Investigating => Ok(Competency::Investigate),
        CaseStage::Hearing => Ok(Competency::Judge),
        CaseStage::Appeal => Ok(Competency::Appeal),
        _ => Err(WorldError::InvalidBinding),
    }
}

fn case_office_key(link: &CaseAssignmentLink) -> CaseOfficeKey {
    CaseOfficeKey {
        case_id: link.case_id.clone(),
        organization: link.organization,
        office: link.office,
        person: link.person,
        started: link.started,
        associated_at: link.associated_at,
        association_phase: link.association_phase,
    }
}

fn encode_world_event<T: Serialize>(kind: &str, value: &T) -> Result<String, WorldError> {
    serde_json::to_string(value)
        .map(|payload| format!("{kind}:{payload}"))
        .map_err(|_| WorldError::InvalidCase)
}

impl World {
    pub(super) fn legal_binding_witnesses(
        &self,
    ) -> Vec<(OrganizationId, u8, fde_types::ResourceId, AccountId)> {
        let mut witnesses: Vec<_> = self
            .cases
            .authority_accounts
            .iter()
            .map(|binding| {
                (
                    binding.authority,
                    legal_stage_order(binding.stage),
                    binding.resource,
                    binding.account,
                )
            })
            .collect();
        witnesses.sort();
        witnesses
    }

    pub(super) fn legal_order_input_ids(&self) -> BTreeSet<String> {
        self.cases.order_inputs.keys().cloned().collect()
    }

    /// Seed World-owned provenance for legal records already present in the
    /// input stores supplied to `World::new`. This is deliberately separate
    /// from deserialization: arbitrary snapshots cannot obtain missing audit
    /// metadata merely by passing through a migration helper.
    pub(super) fn initialize_case_authority_history(&mut self) -> Result<(), WorldError> {
        if !self.justice.effects.is_empty()
            || !self.cases.cost_receipts.is_empty()
            || !self.cases.cost_settlement_audit.is_empty()
            || !self.cases.case_authority_uses.is_empty()
            || !self.cases.order_authority_sequences.is_empty()
            || !self.cases.order_authority_audits.is_empty()
            || !self.cases.order_execution_authority_audits.is_empty()
            || self.justice.history.iter().any(|event| {
                event.starts_with("world_case_authority_use:")
                    || event.starts_with("world_order_authority:")
                    || event.starts_with("world_order_execution_authority:")
                    || event.starts_with("world_case_cost_settled:")
                    || event.starts_with("world_legal_account_bound:")
            })
        {
            return Err(WorldError::InvalidCase);
        }
        for (case_id, case) in &self.justice.cases {
            for (index, filing) in case.filings.iter().enumerate() {
                let competency = if filing.note == "finding" {
                    crate::justice::Competency::Judge
                } else {
                    let from = index
                        .checked_sub(1)
                        .map(|prior| case.filings[prior].stage)
                        .unwrap_or(CaseStage::Observed);
                    competency_for_transition(from, filing.stage)?
                };
                let active = self
                    .institutions
                    .organizations
                    .get(&filing.authority)
                    .is_some_and(|org| !org.dissolved);
                if !active
                    || !self.justice.authorities.iter().any(|grant| {
                        grant.organization == filing.authority
                            && grant.competencies.contains(&competency)
                            && grant.jurisdictions.contains(&case.jurisdiction)
                    })
                {
                    return Err(WorldError::InvalidCase);
                }
                let use_record = CaseAuthorityUse {
                    key: CaseAuthorityUseKey::Filing {
                        case_id: case_id.clone(),
                        index,
                    },
                    authority: filing.authority,
                    competency,
                    jurisdiction: case.jurisdiction.clone(),
                    lifecycle_sequence: 0,
                };
                self.justice
                    .history
                    .push(encode_world_event("world_case_authority_use", &use_record)?);
                self.cases.case_authority_uses.push(use_record);
            }
        }
        self.cases
            .case_authority_uses
            .sort_by(|a, b| a.key.cmp(&b.key));
        for order in &self.justice.orders {
            let active = self
                .institutions
                .organizations
                .get(&order.issuer)
                .is_some_and(|org| !org.dissolved);
            if order.executed
                || !active
                || !self.justice.authorities.iter().any(|grant| {
                    grant.organization == order.issuer
                        && grant
                            .competencies
                            .contains(&crate::justice::Competency::IssueOrder)
                        && grant.jurisdictions.contains(&order.jurisdiction)
                })
            {
                return Err(WorldError::InvalidLegalOrder);
            }
            self.cases.order_authority_sequences.insert(order.id, 0);
            let audit = OrderAuthorityAudit {
                order_id: order.id,
                issuer: order.issuer,
                jurisdiction: order.jurisdiction.clone(),
                lifecycle_sequence: 0,
            };
            self.justice
                .history
                .push(encode_world_event("world_order_authority", &audit)?);
            self.cases.order_authority_audits.push(audit);
        }
        Ok(())
    }

    /// Upgrade a schema-v1 snapshot whose legal authority timing is
    /// unambiguous. Version 1 had no lifecycle-sequence audit, so legal uses
    /// can be reconstructed only when no lifecycle transformation occurred.
    pub(super) fn migrate_legacy_legal_history(&mut self) -> Result<(), WorldError> {
        let marker_prefixes = [
            "world_case_authority_use:",
            "world_order_authority:",
            "world_order_execution_authority:",
            "world_case_cost_settled:",
            "world_legal_account_bound:",
        ];
        let has_markers = self.justice.history.iter().any(|event| {
            marker_prefixes
                .iter()
                .any(|prefix| event.starts_with(prefix))
        });
        let has_new_metadata = !self.cases.cost_settlement_audit.is_empty()
            || !self.cases.case_authority_uses.is_empty()
            || !self.cases.order_authority_sequences.is_empty()
            || !self.cases.order_authority_audits.is_empty()
            || !self.cases.order_execution_authority_audits.is_empty()
            || !self.justice.authority_scopes.is_empty()
            || self.cases.authority_accounts.iter().any(|binding| {
                binding.authority_sequence != 0
                    || binding.ownership_sequence != 0
                    || binding.ledger_boundary != 0
            })
            || self
                .cases
                .cost_receipts
                .iter()
                .any(|receipt| receipt.authority_sequence != 0)
            || self
                .cases
                .order_inputs
                .values()
                .any(|record| record.executor.is_some() || record.authority_sequence != 0)
            || self
                .lifecycle_journal
                .iter()
                .any(|entry| !entry.authority_successions.is_empty());
        if has_markers || has_new_metadata {
            return Err(WorldError::InvalidLegalOrder);
        }

        let has_legal_records = self
            .justice
            .cases
            .values()
            .any(|case| !case.filings.is_empty())
            || !self.justice.orders.is_empty()
            || !self.justice.effects.is_empty()
            || !self.cases.authority_accounts.is_empty()
            || !self.cases.cost_receipts.is_empty()
            || !self.cases.assignments.is_empty()
            || !self.cases.order_inputs.is_empty();
        if !self.lifecycle_journal.is_empty() && has_legal_records {
            return Err(WorldError::InvalidLegalOrder);
        }
        if !self.justice.authority_scopes.is_empty() {
            return Err(WorldError::InvalidLegalOrder);
        }
        if !has_legal_records {
            return Ok(());
        }

        // V1 predates scoped grants. A legal history without lifecycle changes
        // can therefore be reconstructed only from active original grants.
        for (case_id, case) in &self.justice.cases {
            for (index, filing) in case.filings.iter().enumerate() {
                let competency = if filing.note == "finding" {
                    crate::justice::Competency::Judge
                } else {
                    let from = index
                        .checked_sub(1)
                        .map(|prior| case.filings[prior].stage)
                        .unwrap_or(CaseStage::Observed);
                    competency_for_transition(from, filing.stage)?
                };
                if !self
                    .institutions
                    .organizations
                    .get(&filing.authority)
                    .is_some_and(|org| !org.dissolved)
                    || !self.justice.authorities.iter().any(|grant| {
                        grant.organization == filing.authority
                            && grant.competencies.contains(&competency)
                            && grant.jurisdictions.contains(&case.jurisdiction)
                    })
                {
                    return Err(WorldError::InvalidCase);
                }
                let record = CaseAuthorityUse {
                    key: CaseAuthorityUseKey::Filing {
                        case_id: case_id.clone(),
                        index,
                    },
                    authority: filing.authority,
                    competency,
                    jurisdiction: case.jurisdiction.clone(),
                    lifecycle_sequence: 0,
                };
                self.justice
                    .history
                    .push(encode_world_event("world_case_authority_use", &record)?);
                self.cases.case_authority_uses.push(record);
            }
        }
        for (effect_index, effect) in self.justice.effects.iter().enumerate() {
            if let JusticeEffect::LegalFinding { case_id, .. } = effect {
                let case = self
                    .justice
                    .cases
                    .get(case_id)
                    .ok_or(WorldError::InvalidCase)?;
                let ordinal = self.justice.effects[..effect_index]
                    .iter()
                    .filter(|prior| {
                        matches!(prior, JusticeEffect::LegalFinding { case_id: prior_case, .. } if prior_case == case_id)
                    })
                    .count();
                let filing_index = case
                    .filings
                    .iter()
                    .enumerate()
                    .filter(|(_, filing)| filing.note == "finding")
                    .nth(ordinal)
                    .map(|(index, _)| index)
                    .ok_or(WorldError::InvalidCase)?;
                let filing = &case.filings[filing_index];
                if !self
                    .institutions
                    .organizations
                    .get(&filing.authority)
                    .is_some_and(|org| !org.dissolved)
                    || !self.justice.authorities.iter().any(|grant| {
                        grant.organization == filing.authority
                            && grant
                                .competencies
                                .contains(&crate::justice::Competency::Judge)
                            && grant.jurisdictions.contains(&case.jurisdiction)
                    })
                {
                    return Err(WorldError::InvalidCase);
                }
                let record = CaseAuthorityUse {
                    key: CaseAuthorityUseKey::Finding {
                        case_id: case_id.clone(),
                        effect_index,
                        filing_index,
                    },
                    authority: filing.authority,
                    competency: crate::justice::Competency::Judge,
                    jurisdiction: case.jurisdiction.clone(),
                    lifecycle_sequence: 0,
                };
                self.justice
                    .history
                    .push(encode_world_event("world_case_authority_use", &record)?);
                self.cases.case_authority_uses.push(record);
            }
        }
        self.cases
            .case_authority_uses
            .sort_by(|a, b| a.key.cmp(&b.key));

        for binding in &mut self.cases.authority_accounts {
            let competency = binding_competency(binding.stage)?;
            let cost = match binding.stage {
                CaseStage::Investigating => self.justice.profile.investigation_cost,
                CaseStage::Hearing => self.justice.profile.hearing_cost,
                CaseStage::Appeal => self.justice.profile.appeal_cost,
                _ => return Err(WorldError::InvalidBinding),
            };
            let organization_active = self
                .institutions
                .organizations
                .get(&binding.authority)
                .is_some_and(|org| !org.dissolved);
            if !organization_active
                || cost.amount == fde_types::Quantity::ZERO
                || cost.resource != binding.resource
                || !self.justice.authorities.iter().any(|grant| {
                    grant.organization == binding.authority
                        && grant.competencies.contains(&competency)
                })
            {
                return Err(WorldError::InvalidBinding);
            }
            let ownership = self
                .economy
                .ownership_history(binding.account)
                .map_err(WorldError::Economy)?;
            if ownership.len() != 1
                || ownership[0].new_owner != AccountOwner::Organization(binding.authority)
                || self
                    .economy
                    .account(binding.account)
                    .map_err(WorldError::Economy)?
                    .owner
                    != AccountOwner::Organization(binding.authority)
            {
                return Err(WorldError::InvalidBinding);
            }
            let earliest_receipt = self
                .cases
                .cost_receipts
                .iter()
                .filter(|receipt| {
                    receipt.authority == binding.authority
                        && receipt.stage == binding.stage
                        && receipt.account == binding.account
                })
                .map(|receipt| receipt.ledger_id.0)
                .min();
            binding.authority_sequence = 0;
            binding.ownership_sequence = ownership[0].sequence;
            binding.ledger_boundary = earliest_receipt
                .and_then(|id| id.checked_sub(1))
                .unwrap_or(ownership[0].ledger_boundary.0);
        }
        for binding in &self.cases.authority_accounts {
            self.justice
                .history
                .push(encode_world_event("world_legal_account_bound", binding)?);
        }

        let mut receipt_effects = BTreeSet::new();
        let mut receipt_ledgers = BTreeSet::new();
        let mut receipts = self.cases.cost_receipts.clone();
        receipts.sort_by_key(|receipt| receipt.effect_index);
        for receipt in &mut receipts {
            let effect = self
                .justice
                .effects
                .get(receipt.effect_index)
                .ok_or(WorldError::InvalidCase)?;
            let (case_id, authority, stage, resource, amount) = match effect {
                JusticeEffect::CaseCostIntent {
                    case_id,
                    authority,
                    stage,
                    resource,
                    amount,
                } => (case_id, authority, stage, resource, amount),
                _ => return Err(WorldError::InvalidCase),
            };
            if receipt.case_id != *case_id
                || receipt.authority != *authority
                || receipt.stage != *stage
                || !self.cases.authority_accounts.iter().any(|binding| {
                    binding.authority == *authority
                        && binding.stage == *stage
                        && binding.resource == *resource
                        && binding.account == receipt.account
                })
                || !receipt_effects.insert(receipt.effect_index)
                || !receipt_ledgers.insert(receipt.ledger_id)
            {
                return Err(WorldError::InvalidCase);
            }
            let matches: Vec<_> = self
                .economy
                .ledger
                .iter()
                .filter(|entry| {
                    entry.from == Some(receipt.account)
                        && entry.to.is_none()
                        && entry.resource == *resource
                        && entry.quantity == *amount
                        && entry.tick == receipt.settled_at
                        && entry.movement == LedgerMovement::Sink
                        && entry.operation == "consume"
                })
                .collect();
            if matches.len() != 1
                || matches[0].id != receipt.ledger_id
                || self
                    .economy
                    .owner_at_ledger(receipt.account, receipt.ledger_id)
                    .map_err(WorldError::Economy)?
                    != AccountOwner::Organization(receipt.authority)
            {
                return Err(WorldError::InvalidCase);
            }
            receipt.authority_sequence = 0;
            let audit = CaseCostSettlementAudit {
                effect_index: receipt.effect_index,
                ledger_id: receipt.ledger_id,
                account: receipt.account,
                settled_at: receipt.settled_at,
                authority_sequence: 0,
            };
            self.justice
                .history
                .push(encode_world_event("world_case_cost_settled", &audit)?);
            self.cases.cost_settlement_audit.push(audit);
        }
        self.cases.cost_receipts = receipts;
        for (index, effect) in self.justice.effects.iter().enumerate() {
            if let JusticeEffect::CaseCostIntent { amount, .. } = effect
                && *amount != fde_types::Quantity::ZERO
                && !receipt_effects.contains(&index)
            {
                return Err(WorldError::InvalidCase);
            }
        }
        if !self.justice.effects.is_empty()
            && self.cases.effect_cursor != self.justice.effects.len()
        {
            return Err(WorldError::InvalidCase);
        }

        if self
            .cases
            .order_inputs
            .values()
            .any(|record| !record.executed)
        {
            // V1 did not retain the executor for deferred/rejected input, so
            // inventing an actor would make historical authority unverifiable.
            return Err(WorldError::InvalidLegalOrder);
        }
        for order in &self.justice.orders {
            if !self
                .institutions
                .organizations
                .get(&order.issuer)
                .is_some_and(|org| !org.dissolved)
                || !self.justice.authorities.iter().any(|grant| {
                    grant.organization == order.issuer
                        && grant
                            .competencies
                            .contains(&crate::justice::Competency::IssueOrder)
                        && grant.jurisdictions.contains(&order.jurisdiction)
                })
            {
                return Err(WorldError::InvalidLegalOrder);
            }
            let sequence = 0;
            self.cases
                .order_authority_sequences
                .insert(order.id, sequence);
            let audit = OrderAuthorityAudit {
                order_id: order.id,
                issuer: order.issuer,
                jurisdiction: order.jurisdiction.clone(),
                lifecycle_sequence: sequence,
            };
            self.justice
                .history
                .push(encode_world_event("world_order_authority", &audit)?);
            self.cases.order_authority_audits.push(audit);
        }
        for (input_id, record) in &mut self.cases.order_inputs {
            let order = self
                .justice
                .orders
                .iter()
                .find(|order| order.id == record.input.order_id)
                .ok_or(WorldError::InvalidLegalOrder)?;
            let executor = order.executor.ok_or(WorldError::InvalidLegalOrder)?;
            if !self
                .institutions
                .organizations
                .get(&executor)
                .is_some_and(|org| !org.dissolved)
                || !self.justice.authorities.iter().any(|grant| {
                    grant.organization == executor
                        && grant
                            .competencies
                            .contains(&crate::justice::Competency::ExecuteOrder)
                        && grant.jurisdictions.contains(&order.jurisdiction)
                })
            {
                return Err(WorldError::InvalidLegalOrder);
            }
            record.executor = Some(executor);
            record.authority_sequence = 0;
            let audit = OrderExecutionAuthorityAudit {
                input_id: input_id.clone(),
                order_id: order.id,
                executor,
                jurisdiction: order.jurisdiction.clone(),
                lifecycle_sequence: 0,
            };
            self.justice.history.push(encode_world_event(
                "world_order_execution_authority",
                &audit,
            )?);
            self.cases.order_execution_authority_audits.push(audit);
        }
        self.cases
            .order_execution_authority_audits
            .sort_by(|a, b| a.input_id.cmp(&b.input_id));
        Ok(())
    }

    /// Resolve an immutable historical case-office key through the ordered
    /// lifecycle journal and applied splits. The link/audit identity itself is never rewritten.
    fn resolve_case_office(
        &self,
        organization: OrganizationId,
        office: fde_types::OfficeId,
    ) -> Result<(OrganizationId, fde_types::OfficeId), WorldError> {
        Ok(self.office_location_after(organization, office, (0, 0)))
    }

    fn current_case_association_phase(&self) -> Result<CaseAssociationPhase, WorldError> {
        Ok(CaseAssociationPhase {
            lifecycle_sequence: self.current_authority_sequence(),
            existing_split_receipts: u64::try_from(self.split_receipts.len())
                .map_err(|_| WorldError::Overflow)?,
        })
    }

    /// Rewind the final office to its association, checking the original pair
    /// rather than merely finding its current successor. This also detects
    /// claims to offices (including cloned governing offices) not yet created.
    fn case_office_existed_at_association(&self, link: &CaseAssignmentLink) -> bool {
        enum Hop<'a> {
            Journal(&'a super::LifecycleJournalEntry),
            Split(&'a super::SplitReceipt),
        }
        let mut hops: Vec<_> = self
            .lifecycle_journal
            .iter()
            .map(|entry| ((entry.sequence, 0usize), entry.tick, Hop::Journal(entry)))
            .collect();
        hops.extend(
            self.split_receipts
                .iter()
                .enumerate()
                .filter(|(_, receipt)| receipt.outcome == super::SplitOutcome::Split)
                .map(|(index, receipt)| {
                    (
                        (receipt.lifecycle_sequence, index.saturating_add(1)),
                        receipt.request.tick,
                        Hop::Split(receipt),
                    )
                }),
        );
        hops.sort_by_key(|(key, _, _)| *key);
        let phase = if let Some(phase) = link.association_phase {
            let Ok(floor) = usize::try_from(phase.existing_split_receipts) else {
                return false;
            };
            if !self.authority_sequence_matches_tick(phase.lifecycle_sequence, link.associated_at)
                || floor > self.split_receipts.len()
                || self.split_receipts[..floor].iter().any(|receipt| {
                    receipt.request.tick > link.associated_at
                        || receipt.lifecycle_sequence > phase.lifecycle_sequence
                })
                || self.split_receipts[floor..].iter().any(|receipt| {
                    receipt.request.tick < link.associated_at
                        || receipt.lifecycle_sequence < phase.lifecycle_sequence
                })
            {
                return false;
            }
            Some((phase.lifecycle_sequence, floor))
        } else {
            None
        };
        let claimed = (link.organization, link.office);
        let Ok(mut location) = self.resolve_case_office(link.organization, link.office) else {
            return false;
        };
        for (key, tick, hop) in hops.into_iter().rev() {
            if let Some(phase) = phase {
                if key <= phase {
                    continue;
                }
            } else {
                if tick < link.associated_at {
                    continue;
                }
                // Without an old phase witness either side of a same-tick
                // operation is possible, but never an owner at another tick.
                if tick == link.associated_at && location == claimed {
                    return true;
                }
            }
            match hop {
                Hop::Journal(entry) if location.0 == entry.successor => {
                    if let Some((old, _)) = entry
                        .office_remaps
                        .iter()
                        .find(|(_, new)| *new == location.1)
                    {
                        location = (entry.source, *old);
                    }
                }
                Hop::Split(receipt) if location.0 == receipt.request.target => {
                    if receipt.request.target_office_id == Some(location.1) {
                        return false; // the office did not exist before this split
                    }
                    if receipt.request.offices.contains(&location.1) {
                        location.0 = receipt.request.source;
                    }
                }
                _ => {}
            }
        }
        location == claimed
    }

    /// Accounts the legal workflow depends on: bound authority cost accounts
    /// and accounts that already received settled case costs. Read-only helper
    /// for World operations that must not re-own such accounts.
    pub(super) fn legal_account_references(&self) -> BTreeSet<AccountId> {
        self.cases
            .authority_accounts
            .iter()
            .map(|binding| binding.account)
            .chain(
                self.cases
                    .cost_receipts
                    .iter()
                    .map(|receipt| receipt.account),
            )
            .collect()
    }

    pub fn case_cost_receipts(&self) -> &[CaseCostReceipt] {
        &self.cases.cost_receipts
    }

    pub fn queued_cases(&self) -> &[String] {
        &self.justice.queue
    }

    pub fn bind_legal_account(
        &mut self,
        authority: OrganizationId,
        stage: CaseStage,
        resource: fde_types::ResourceId,
        account: AccountId,
    ) -> Result<(), WorldError> {
        self.transaction(|candidate| {
            let economic_account = candidate
                .economy
                .account(account)
                .map_err(WorldError::Economy)?;
            let (competency, configured) = match stage {
                CaseStage::Investigating => (
                    crate::justice::Competency::Investigate,
                    candidate.justice.profile.investigation_cost,
                ),
                CaseStage::Hearing => (
                    crate::justice::Competency::Judge,
                    candidate.justice.profile.hearing_cost,
                ),
                CaseStage::Appeal => (
                    crate::justice::Competency::Appeal,
                    candidate.justice.profile.appeal_cost,
                ),
                _ => return Err(WorldError::InvalidBinding),
            };
            let authority_sequence = candidate.current_authority_sequence();
            let ownership_sequence = candidate
                .economy
                .ownership_history
                .values()
                .flat_map(|events| events.iter().map(|event| event.sequence))
                .max()
                .unwrap_or(0);
            let ledger_boundary = candidate
                .economy
                .ledger
                .last()
                .map_or(0, |entry| entry.id.0);
            let has_scope = candidate.has_current_competency_authority(authority, competency);
            if economic_account.owner != AccountOwner::Organization(authority)
                || candidate
                    .institutions
                    .organizations
                    .get(&authority)
                    .is_none_or(|organization| organization.dissolved)
                || configured.amount == fde_types::Quantity::ZERO
                || configured.resource != resource
                || !has_scope
                || candidate.cases.authority_accounts.iter().any(|binding| {
                    binding.authority == authority
                        && binding.stage == stage
                        && binding.resource == resource
                })
            {
                return Err(WorldError::InvalidBinding);
            }
            candidate
                .cases
                .authority_accounts
                .push(LegalAccountBinding {
                    authority,
                    stage,
                    resource,
                    account,
                    authority_sequence,
                    ownership_sequence,
                    ledger_boundary,
                });
            candidate.cases.authority_accounts.sort_by_key(|binding| {
                (
                    binding.authority,
                    legal_stage_order(binding.stage),
                    binding.resource,
                )
            });
            let binding = candidate
                .cases
                .authority_accounts
                .iter()
                .find(|binding| {
                    binding.authority == authority
                        && binding.stage == stage
                        && binding.resource == resource
                })
                .ok_or(WorldError::InvalidBinding)?;
            candidate
                .justice
                .history
                .push(encode_world_event("world_legal_account_bound", binding)?);
            Ok(())
        })
    }

    pub fn enqueue_case(&mut self, case: LegalCase) -> Result<(), WorldError> {
        self.transaction(|candidate| {
            if case.opened > candidate.tick
                || !candidate.people.contains_key(&case.subject)
                || candidate.people[&case.subject].life != LifeState::Alive
            {
                return Err(WorldError::InvalidCase);
            }
            candidate
                .justice
                .enqueue(case.clone())
                .map_err(|_| WorldError::InvalidCase)?;
            Ok(())
        })
    }

    /// Explicitly bind this case to pre-existing custody-suspended offices.
    /// Case creation alone never infers which pending case caused an old arrest.
    pub fn associate_case_offices(
        &mut self,
        case_id: &str,
        organization: OrganizationId,
        offices: &[fde_types::OfficeId],
    ) -> Result<(), WorldError> {
        self.transaction(|candidate| {
            let case = candidate
                .justice
                .cases
                .get(case_id)
                .ok_or(WorldError::InvalidCase)?;
            if offices.is_empty()
                || offices.windows(2).any(|pair| pair[0] >= pair[1])
                || case.opened > candidate.tick
                || !candidate.status_was_detained_at(case.subject, candidate.tick)
            {
                return Err(WorldError::InvalidCase);
            }
            let org = candidate
                .institutions
                .organizations
                .get(&organization)
                .ok_or(WorldError::MissingOrganization(organization))?;
            for office_id in offices {
                let (resolved_organization, resolved_office) =
                    candidate.resolve_case_office(organization, *office_id)?;
                let office = org
                    .offices
                    .iter()
                    .find(|office| office.id == *office_id)
                    .ok_or(WorldError::InvalidReference)?;
                let assignment = office
                    .titular
                    .iter()
                    .find(|assignment| {
                        assignment.person == case.subject
                            && assignment.end.is_none()
                            && assignment.suspended
                    })
                    .ok_or(WorldError::InvalidCase)?;
                let link = CaseAssignmentLink {
                    case_id: case_id.to_owned(),
                    organization,
                    office: *office_id,
                    person: case.subject,
                    started: assignment.start,
                    associated_at: candidate.tick,
                    association_phase: Some(candidate.current_case_association_phase()?),
                    finding_effect_index: None,
                    state: AssignmentLinkState::Suspended,
                    restoration: None,
                };
                let key = case_office_key(&link);
                let already_linked = candidate.cases.assignments.iter().any(|existing| {
                    candidate
                        .resolve_case_office(existing.organization, existing.office)
                        .is_ok_and(|(existing_org, existing_office)| {
                            existing_org == resolved_organization
                                && existing_office == resolved_office
                                && existing.person == case.subject
                                && existing.started == assignment.start
                                && (existing.case_id == case_id
                                    || existing.state != AssignmentLinkState::Restored)
                        })
                });
                if already_linked {
                    return Err(WorldError::InvalidCase);
                }
                candidate
                    .justice
                    .history
                    .push(encode_world_event("world_case_office_associated", &key)?);
                candidate.cases.assignments.push(link);
            }
            candidate.sort_case_office_links();
            Ok(())
        })
    }

    pub fn add_case_evidence(
        &mut self,
        case_id: &str,
        evidence: crate::justice::Evidence,
    ) -> Result<(), WorldError> {
        self.transaction(|candidate| {
            if evidence.tick > candidate.tick
                || evidence
                    .source
                    .is_some_and(|source| !candidate.people.contains_key(&source))
            {
                return Err(WorldError::InvalidCase);
            }
            candidate
                .justice
                .add_evidence(case_id, evidence)
                .map_err(|_| WorldError::InvalidCase)
        })
    }

    pub fn transition_case(
        &mut self,
        case_id: &str,
        to: CaseStage,
        authority: OrganizationId,
    ) -> Result<(), WorldError> {
        self.transaction(|candidate| {
            let case = candidate
                .justice
                .cases
                .get(case_id)
                .ok_or(WorldError::InvalidCase)?;
            if case.opened > candidate.tick {
                return Err(WorldError::InvalidCase);
            }
            let from = case.stage;
            let jurisdiction = case.jurisdiction.clone();
            let competency = competency_for_transition(from, to)?;
            let lifecycle_sequence = candidate.current_authority_sequence();
            if !candidate.has_current_operational_authority(authority, competency, &jurisdiction) {
                return Err(WorldError::InvalidCase);
            }
            if to == CaseStage::Investigating || to == CaseStage::Hearing {
                candidate.require_legal_staff(authority, to, case_id)?;
            }
            candidate
                .justice
                .transition(case_id, to, authority, candidate.tick)
                .map_err(|_| WorldError::InvalidCase)?;
            let filing_index = candidate.justice.cases[case_id]
                .filings
                .len()
                .checked_sub(1)
                .ok_or(WorldError::InvalidCase)?;
            let authority_use = CaseAuthorityUse {
                key: CaseAuthorityUseKey::Filing {
                    case_id: case_id.to_owned(),
                    index: filing_index,
                },
                authority,
                competency,
                jurisdiction,
                lifecycle_sequence,
            };
            candidate.justice.history.push(encode_world_event(
                "world_case_authority_use",
                &authority_use,
            )?);
            candidate.cases.case_authority_uses.push(authority_use);
            candidate
                .cases
                .case_authority_uses
                .sort_by(|a, b| a.key.cmp(&b.key));
            candidate.apply_case_effects()
        })
    }

    pub fn record_case_finding(
        &mut self,
        case_id: &str,
        authority: OrganizationId,
        finding: Finding,
    ) -> Result<(), WorldError> {
        self.transaction(|candidate| {
            candidate.require_legal_staff(authority, CaseStage::Hearing, case_id)?;
            let case = candidate
                .justice
                .cases
                .get(case_id)
                .ok_or(WorldError::InvalidCase)?;
            let subject = case.subject;
            let jurisdiction = case.jurisdiction.clone();
            let lifecycle_sequence = candidate.current_authority_sequence();
            if !candidate.has_current_operational_authority(
                authority,
                crate::justice::Competency::Judge,
                &jurisdiction,
            ) {
                return Err(WorldError::InvalidCase);
            }
            candidate
                .justice
                .record_finding(case_id, authority, finding, candidate.tick)
                .map_err(|_| WorldError::InvalidCase)?;
            let finding_filing_index = candidate.justice.cases[case_id]
                .filings
                .len()
                .checked_sub(1)
                .ok_or(WorldError::InvalidCase)?;
            let finding_filing_use = CaseAuthorityUse {
                key: CaseAuthorityUseKey::Filing {
                    case_id: case_id.to_owned(),
                    index: finding_filing_index,
                },
                authority,
                competency: crate::justice::Competency::Judge,
                jurisdiction: jurisdiction.clone(),
                lifecycle_sequence,
            };
            candidate.justice.history.push(encode_world_event(
                "world_case_authority_use",
                &finding_filing_use,
            )?);
            candidate
                .cases
                .case_authority_uses
                .push(finding_filing_use);
            candidate.apply_case_effects()?;
            let effect_index = candidate
                .justice
                .effects
                .iter()
                .enumerate()
                .rev()
                .find_map(|(index, effect)| matches!(effect,
                    JusticeEffect::LegalFinding { case_id: found_case, subject: found_subject, finding: found_finding, tick, .. }
                    if found_case == case_id && *found_subject == subject && *found_finding == finding && *tick == candidate.tick
                ).then_some(index))
                .ok_or(WorldError::InvalidCase)?;
            let finding_use = CaseAuthorityUse {
                key: CaseAuthorityUseKey::Finding {
                    case_id: case_id.to_owned(),
                    effect_index,
                    filing_index: finding_filing_index,
                },
                authority,
                competency: crate::justice::Competency::Judge,
                jurisdiction,
                lifecycle_sequence,
            };
            candidate.justice.history.push(encode_world_event(
                "world_case_authority_use",
                &finding_use,
            )?);
            candidate.cases.case_authority_uses.push(finding_use);
            candidate.cases.case_authority_uses.sort_by(|a, b| a.key.cmp(&b.key));
            if !matches!(
                candidate.people[&subject].legal_status,
                LegalStatus::Detained { .. }
            ) {
                let status = match finding {
                    Finding::Guilty => LegalStatus::Convicted { at: candidate.tick },
                    Finding::Innocent => LegalStatus::Acquitted { at: candidate.tick },
                };
                candidate
                    .people
                    .get_mut(&subject)
                    .unwrap()
                    .set_legal_status(status, candidate.tick)
                    .map_err(WorldError::People)?;
            }
            Ok(())
        })
    }

    pub fn restore_case_after_appeal(
        &mut self,
        case_id: &str,
        conflict_policy: RestorationConflictPolicy,
    ) -> Result<(), WorldError> {
        self.transaction(|candidate| {
            let receipt = candidate
                .justice
                .appeal_restoration_receipt(case_id)
                .map_err(|_| WorldError::InvalidCase)?;
            let subject = receipt.subject();
            let finding_effect_index = candidate.justice.effects.iter().position(|effect| matches!(effect,
                JusticeEffect::LegalFinding { case_id: found_case, subject: found_subject, finding: Finding::Innocent, tick, .. }
                if found_case == case_id && *found_subject == subject && *tick == receipt.finding_tick()
            )).ok_or(WorldError::InvalidCase)?;
            if candidate.people.get(&subject).is_none_or(|person| {
                person.life != LifeState::Alive
                    || matches!(person.legal_status, LegalStatus::Detained { .. })
            }) {
                return Err(WorldError::InvalidCase);
            }
            let mut by_org: BTreeMap<OrganizationId, Vec<fde_types::OfficeId>> = BTreeMap::new();
            for link in candidate.cases.assignments.iter().filter(|link| {
                link.case_id == case_id
                    && link.person == subject
                    && link.state == AssignmentLinkState::GuiltyEnded
            }) {
                let (organization, office) = candidate.resolve_case_office(link.organization, link.office)?;
                by_org
                    .entry(organization)
                    .or_default()
                    .push(office);
            }
            if by_org.is_empty() {
                return Err(WorldError::InvalidCase);
            }
            let eligibility = candidate
                .legal_eligibility()
                .into_iter()
                .find(|item| item.person == subject)
                .ok_or(WorldError::InvalidCase)?;
            for (org_id, mut offices) in by_org {
                offices.sort();
                offices.dedup();
                let request = AppealRestorationRequest {
                    person: subject,
                    offices: offices.clone(),
                    receipt: receipt.clone(),
                    tick: candidate.tick,
                    eligibility: eligibility.clone(),
                    conflict_policy,
                };
                candidate
                    .institutions
                    .organizations
                    .get_mut(&org_id)
                    .ok_or(WorldError::InvalidReference)?
                    .restore_after_appeal(&request)
                    .map_err(WorldError::Institution)?;
                let resolved_links: Vec<_> = candidate.cases.assignments.iter().filter(|link| {
                    link.case_id == case_id
                        && link.person == subject
                        && link.state == AssignmentLinkState::GuiltyEnded
                }).filter_map(|link| {
                    candidate.resolve_case_office(link.organization, link.office).ok()
                        .filter(|(organization, office)| *organization == org_id && offices.contains(office))
                        .map(|_| case_office_key(link))
                }).collect();
                for link in candidate.cases.assignments.iter_mut().filter(|link| resolved_links.contains(&case_office_key(link))) {
                    link.state = AssignmentLinkState::Restored;
                    link.restoration = Some(AssignmentRestoration {
                        effect_index: finding_effect_index,
                        at: candidate.tick,
                        kind: RestorationKind::AppealReversal,
                        input_id: None,
                        replacement_started: Some(candidate.tick),
                    });
                    candidate.justice.history.push(encode_world_event("world_case_office_restored", &(case_office_key(link), link.restoration.clone().expect("set above")))?);
                }
            }
            candidate.sort_case_office_links();
            Ok(())
        })
    }

    fn require_legal_staff(
        &self,
        authority: OrganizationId,
        stage: CaseStage,
        case_id: &str,
    ) -> Result<(), WorldError> {
        let organization = self
            .institutions
            .organizations
            .get(&authority)
            .ok_or(WorldError::MissingOrganization(authority))?;
        let declared = organization
            .capacities
            .iter()
            .find(|(name, _)| name == "legal_staff")
            .map_or(0, |(_, capacity)| *capacity);
        // Stage caps remain separate; all stages draw on the same people.
        let raw_idle = self.idle_personnel(authority);
        let same_stage = self.legal_slots(authority, Some(stage), Some(case_id));
        let other_held = self.legal_slots(authority, None, Some(case_id));
        if declared == 0 || same_stage >= declared || other_held >= raw_idle {
            return Err(WorldError::InvalidCase);
        }
        Ok(())
    }

    /// One anonymous slot per ongoing Investigating/Hearing case. Other stages
    /// reserve nothing; excluding the advancing case prevents double counting.
    pub(super) fn legal_slots(
        &self,
        authority: OrganizationId,
        stage: Option<CaseStage>,
        except: Option<&str>,
    ) -> u64 {
        self.justice
            .cases
            .values()
            .filter(|case| except.is_none_or(|id| case.id != id))
            .filter(|case| {
                matches!(case.stage, CaseStage::Investigating | CaseStage::Hearing)
                    && stage.is_none_or(|wanted| case.stage == wanted)
            })
            .filter(|case| {
                case.filings.last().is_some_and(|filing| {
                    filing.stage == case.stage && filing.authority == authority
                })
            })
            .count() as u64
    }

    fn apply_case_effects(&mut self) -> Result<(), WorldError> {
        let start = self.cases.effect_cursor;
        if start > self.justice.effects.len() {
            return Err(WorldError::InvalidCase);
        }
        for index in start..self.justice.effects.len() {
            let effect = self.justice.effects[index].clone();
            match effect {
                JusticeEffect::CaseCostIntent {
                    case_id,
                    authority,
                    stage,
                    resource,
                    amount,
                } => {
                    let account = self
                        .cases
                        .authority_accounts
                        .iter()
                        .find(|binding| {
                            binding.authority == authority
                                && binding.stage == stage
                                && binding.resource == resource
                        })
                        .map(|binding| binding.account)
                        .ok_or(WorldError::InvalidBinding)?;
                    if amount != fde_types::Quantity::ZERO {
                        let authority_sequence = self.current_authority_sequence();
                        let binding = self
                            .cases
                            .authority_accounts
                            .iter()
                            .find(|binding| {
                                binding.authority == authority
                                    && binding.stage == stage
                                    && binding.resource == resource
                            })
                            .ok_or(WorldError::InvalidBinding)?;
                        if binding.authority_sequence > authority_sequence
                            || self
                                .institutions
                                .organizations
                                .get(&authority)
                                .is_none_or(|org| org.dissolved)
                            || !self
                                .authority_scopes_at(authority_sequence)?
                                .iter()
                                .any(|scope| {
                                    scope.organization == authority
                                        && binding_competency(stage)
                                            .is_ok_and(|competency| scope.competency == competency)
                                })
                        {
                            return Err(WorldError::InvalidBinding);
                        }
                        self.economy
                            .consume(account, resource, amount, self.tick)
                            .map_err(WorldError::Economy)?;
                        let ledger = self.economy.ledger.last().ok_or(WorldError::InvalidCase)?;
                        let receipt = CaseCostReceipt {
                            effect_index: index,
                            case_id,
                            authority,
                            stage,
                            account,
                            ledger_id: ledger.id,
                            settled_at: self.tick,
                            authority_sequence,
                        };
                        self.cases
                            .cost_settlement_audit
                            .push(CaseCostSettlementAudit {
                                effect_index: receipt.effect_index,
                                ledger_id: receipt.ledger_id,
                                account: receipt.account,
                                settled_at: receipt.settled_at,
                                authority_sequence: receipt.authority_sequence,
                            });
                        self.justice.history.push(encode_world_event(
                            "world_case_cost_settled",
                            &self
                                .cases
                                .cost_settlement_audit
                                .last()
                                .ok_or(WorldError::InvalidCase)?,
                        )?);
                        self.cases.cost_receipts.push(receipt);
                    }
                }
                JusticeEffect::LegalFinding {
                    case_id,
                    subject,
                    finding,
                    ..
                } => {
                    self.apply_finding_to_offices(&case_id, subject, finding, index, None)?;
                }
                _ => {}
            }
            self.cases.effect_cursor = index + 1;
        }
        Ok(())
    }

    fn apply_finding_to_offices(
        &mut self,
        case_id: &str,
        subject: PersonId,
        finding: Finding,
        effect_index: usize,
        release_input: Option<&str>,
    ) -> Result<(), WorldError> {
        let alive = self
            .people
            .get(&subject)
            .is_some_and(|person| person.life == LifeState::Alive);
        if !alive {
            return Ok(());
        }
        let eligibility = self.legal_eligibility();
        if finding == Finding::Guilty {
            // A direct guilty finding links currently active titular service to
            // this exact finding effect. Pre-existing suspended service must
            // have been explicitly associated by associate_case_offices.
            for organization in self.institutions.organizations.values() {
                for office in &organization.offices {
                    if office
                        .titular
                        .iter()
                        .any(|a| a.person == subject && a.end.is_none() && !a.suspended)
                    {
                        if self.cases.assignments.iter().any(|link| {
                            link.case_id == case_id
                                && link.organization == organization.id
                                && link.office == office.id
                                && link.person == subject
                        }) {
                            continue;
                        }
                        let assignment = office
                            .titular
                            .iter()
                            .find(|a| a.person == subject && a.end.is_none())
                            .expect("active holder selected");
                        let link = CaseAssignmentLink {
                            case_id: case_id.into(),
                            organization: organization.id,
                            office: office.id,
                            person: subject,
                            started: assignment.start,
                            associated_at: self.tick,
                            association_phase: Some(self.current_case_association_phase()?),
                            finding_effect_index: Some(effect_index),
                            state: AssignmentLinkState::Suspended,
                            restoration: None,
                        };
                        self.justice.history.push(encode_world_event(
                            "world_case_office_associated",
                            &case_office_key(&link),
                        )?);
                        self.cases.assignments.push(link);
                    }
                }
            }
            let mut by_org = BTreeMap::<OrganizationId, Vec<fde_types::OfficeId>>::new();
            for link in self.cases.assignments.iter_mut().filter(|link| {
                link.case_id == case_id
                    && link.person == subject
                    && link.state == AssignmentLinkState::Suspended
            }) {
                link.finding_effect_index = Some(effect_index);
            }
            for link in self.cases.assignments.iter().filter(|link| {
                link.case_id == case_id
                    && link.person == subject
                    && link.state == AssignmentLinkState::Suspended
            }) {
                let (organization, office) =
                    self.resolve_case_office(link.organization, link.office)?;
                by_org.entry(organization).or_default().push(office);
            }
            for (org_id, mut offices) in by_org {
                offices.sort();
                offices.dedup();
                let org = self
                    .institutions
                    .organizations
                    .get_mut(&org_id)
                    .ok_or(WorldError::InvalidReference)?;
                if org.offices.iter().any(|office| {
                    offices.contains(&office.id)
                        && office
                            .titular
                            .iter()
                            .any(|a| a.person == subject && a.end.is_none() && !a.suspended)
                }) {
                    org.suspend(subject, self.tick, &eligibility)
                        .map_err(WorldError::Institution)?;
                }
                org.resolve_suspension_for_offices(
                    subject,
                    crate::institutions::Finding::Guilty,
                    self.tick,
                    &eligibility,
                    &offices,
                )
                .map_err(WorldError::Institution)?;
                let resolved_links: Vec<_> = self
                    .cases
                    .assignments
                    .iter()
                    .filter(|link| {
                        link.case_id == case_id
                            && link.person == subject
                            && link.state == AssignmentLinkState::Suspended
                    })
                    .filter_map(|link| {
                        self.resolve_case_office(link.organization, link.office)
                            .ok()
                            .filter(|(organization, office)| {
                                *organization == org_id && offices.contains(office)
                            })
                            .map(|_| case_office_key(link))
                    })
                    .collect();
                for link in self
                    .cases
                    .assignments
                    .iter_mut()
                    .filter(|link| resolved_links.contains(&case_office_key(link)))
                {
                    link.state = AssignmentLinkState::GuiltyEnded;
                }
            }
        } else {
            let mut linked_orgs = BTreeMap::<OrganizationId, Vec<fde_types::OfficeId>>::new();
            for link in self.cases.assignments.iter().filter(|link| {
                link.case_id == case_id
                    && link.person == subject
                    && link.state == AssignmentLinkState::Suspended
            }) {
                let (organization, office) =
                    self.resolve_case_office(link.organization, link.office)?;
                linked_orgs.entry(organization).or_default().push(office);
            }
            for link in self.cases.assignments.iter_mut().filter(|link| {
                link.case_id == case_id
                    && link.person == subject
                    && link.state == AssignmentLinkState::Suspended
            }) {
                link.finding_effect_index = Some(effect_index);
            }
            if matches!(
                self.people[&subject].legal_status,
                LegalStatus::Detained { .. }
            ) {
                if !linked_orgs.is_empty() {
                    let pending = CaseFindingKey {
                        case_id: case_id.to_owned(),
                        effect_index,
                    };
                    self.cases.pending_restoration.insert(pending.clone());
                    self.justice
                        .history
                        .push(encode_world_event("world_restoration_pending", &pending)?);
                }
                return Ok(());
            }
            for (org_id, mut offices) in linked_orgs {
                offices.sort();
                offices.dedup();
                let org = self
                    .institutions
                    .organizations
                    .get_mut(&org_id)
                    .ok_or(WorldError::InvalidReference)?;
                org.resolve_suspension_for_offices(
                    subject,
                    crate::institutions::Finding::Innocent,
                    self.tick,
                    &eligibility,
                    &offices,
                )
                .map_err(WorldError::Institution)?;
                let resolved_links: Vec<_> = self
                    .cases
                    .assignments
                    .iter()
                    .filter(|link| {
                        link.case_id == case_id
                            && link.person == subject
                            && link.state == AssignmentLinkState::Suspended
                    })
                    .filter_map(|link| {
                        self.resolve_case_office(link.organization, link.office)
                            .ok()
                            .filter(|(organization, office)| {
                                *organization == org_id && offices.contains(office)
                            })
                            .map(|_| case_office_key(link))
                    })
                    .collect();
                for link in self
                    .cases
                    .assignments
                    .iter_mut()
                    .filter(|link| resolved_links.contains(&case_office_key(link)))
                {
                    link.state = AssignmentLinkState::Restored;
                    link.restoration = Some(AssignmentRestoration {
                        effect_index,
                        at: self.tick,
                        kind: RestorationKind::InitialInnocence,
                        input_id: release_input.map(str::to_owned),
                        replacement_started: None,
                    });
                    self.justice.history.push(encode_world_event(
                        "world_case_office_restored",
                        &(
                            case_office_key(link),
                            link.restoration.clone().expect("just assigned"),
                        ),
                    )?);
                }
            }
            if let Some(input_id) = release_input {
                self.cases.pending_restoration.remove(&CaseFindingKey {
                    case_id: case_id.to_owned(),
                    effect_index,
                });
                self.justice.history.push(encode_world_event(
                    "world_restoration_completed",
                    &(
                        CaseFindingKey {
                            case_id: case_id.to_owned(),
                            effect_index,
                        },
                        input_id,
                        self.tick,
                    ),
                )?);
            }
        }
        self.sort_case_office_links();
        Ok(())
    }

    pub(super) fn restore_pending_case_assignments(
        &mut self,
        subject: PersonId,
        release_input: &str,
    ) -> Result<(), WorldError> {
        let cases: Vec<_> = self
            .cases
            .pending_restoration
            .iter()
            .filter(|key| {
                self.justice.cases.get(&key.case_id).is_some_and(|case| {
                    case.subject == subject && case.outcome == Some(Finding::Innocent)
                })
            })
            .cloned()
            .collect();
        for key in cases {
            self.apply_finding_to_offices(
                &key.case_id,
                subject,
                Finding::Innocent,
                key.effect_index,
                Some(release_input),
            )?;
        }
        Ok(())
    }

    fn sort_case_office_links(&mut self) {
        self.cases.assignments.sort_by_key(|link| {
            (
                link.case_id.clone(),
                link.organization,
                link.office,
                link.person,
                link.started,
            )
        });
    }

    fn legal_eligibility(&self) -> Vec<Eligibility> {
        self.people
            .values()
            .map(|person| Eligibility {
                person: person.id,
                alive: person.life == LifeState::Alive,
                in_custody: matches!(person.legal_status, LegalStatus::Detained { .. }),
                skills: self
                    .actors
                    .get(&person.id)
                    .map(|actor| {
                        actor
                            .skills
                            .iter()
                            .filter(|(_, level)| **level > 0)
                            .map(|(skill, _)| skill.clone())
                            .collect()
                    })
                    .unwrap_or_default(),
                support: person
                    .relations
                    .membership
                    .map(|org| (i32::from(person.reputation(org)) + 100) / 2)
                    .unwrap_or(0),
                member_of: person.relations.membership.into_iter().collect(),
            })
            .collect()
    }

    pub fn issue_legal_order(
        &mut self,
        issuer: OrganizationId,
        target: PersonId,
        action: OrderAction,
        jurisdiction: &str,
        expiry: Option<Tick>,
    ) -> Result<u64, WorldError> {
        self.transaction(|candidate| {
            if !candidate.people.contains_key(&target) {
                return Err(WorldError::MissingPerson(target));
            }
            let lifecycle_sequence = candidate.current_authority_sequence();
            if !candidate.has_current_operational_authority(
                issuer,
                crate::justice::Competency::IssueOrder,
                jurisdiction,
            ) {
                return Err(WorldError::InvalidLegalOrder);
            }
            let order = candidate
                .justice
                .issue_order(issuer, target, action, jurisdiction, candidate.tick, expiry)
                .map_err(|_| WorldError::InvalidLegalOrder)?;
            candidate
                .cases
                .order_authority_sequences
                .insert(order.id, lifecycle_sequence);
            let audit = OrderAuthorityAudit {
                order_id: order.id,
                issuer: order.issuer,
                jurisdiction: order.jurisdiction.clone(),
                lifecycle_sequence,
            };
            candidate
                .justice
                .history
                .push(encode_world_event("world_order_authority", &audit)?);
            candidate.cases.order_authority_audits.push(audit);
            Ok(order.id)
        })
    }

    pub fn execute_legal_order(
        &mut self,
        input: OrderExecutionInput,
        executor: OrganizationId,
    ) -> Result<bool, WorldError> {
        if let Some(old) = self.cases.order_inputs.get(&input.input_id) {
            return if old.input == input {
                Ok(false)
            } else {
                Err(WorldError::ConflictingInput)
            };
        }
        // An id already used by a recorded native confirmation is taken
        // (mirror of the native side's legal-order-id rejection).
        if self
            .native_confirmations
            .iter()
            .any(|receipt| receipt.input.input_id == input.input_id)
        {
            return Err(WorldError::ConflictingInput);
        }
        self.transaction(|candidate| {
            if input.input_id.trim().is_empty()
                || input.source.trim().is_empty()
                || input.proof.trim().is_empty()
                || input.observed_at != candidate.tick
            {
                return Err(WorldError::InvalidLegalOrder);
            }
            let order = candidate
                .justice
                .orders
                .iter()
                .find(|order| order.id == input.order_id)
                .cloned()
                .ok_or(WorldError::InvalidLegalOrder)?;
            if order.target != input.target
                || order.action != input.action
                || order.issued > input.observed_at
            {
                return Err(WorldError::InvalidLegalOrder);
            }
            let lifecycle_sequence = candidate.current_authority_sequence();
            if !candidate.has_current_operational_authority(
                executor,
                crate::justice::Competency::ExecuteOrder,
                &order.jurisdiction,
            ) {
                return Err(WorldError::InvalidLegalOrder);
            }
            let input_id = input.input_id.clone();
            if input.confirmation != WorldConfirmation::Confirmed {
                candidate.cases.order_inputs.insert(
                    input.input_id.clone(),
                    OrderInputRecord {
                        input,
                        executed: false,
                        executor: Some(executor),
                        authority_sequence: lifecycle_sequence,
                    },
                );
                let audit = OrderExecutionAuthorityAudit {
                    input_id: input_id.clone(),
                    order_id: order.id,
                    executor,
                    jurisdiction: order.jurisdiction.clone(),
                    lifecycle_sequence,
                };
                candidate.justice.history.push(encode_world_event(
                    "world_order_execution_authority",
                    &audit,
                )?);
                candidate.cases.order_execution_authority_audits.push(audit);
                candidate
                    .cases
                    .order_execution_authority_audits
                    .sort_by(|a, b| a.input_id.cmp(&b.input_id));
                return Ok(false);
            }
            let capability = CapabilityConfirmation::verified(
                order.id,
                order.target,
                order.action,
                input.observed_at,
                input.proof.clone(),
            )
            .map_err(|_| WorldError::InvalidLegalOrder)?;
            candidate
                .justice
                .confirm_execution(
                    &order,
                    executor,
                    ExecutionConfirmation::Confirmed,
                    candidate.tick,
                    Some(&capability),
                )
                .map_err(|_| WorldError::InvalidLegalOrder)?;
            if order.action == OrderAction::Custody {
                candidate.apply_status_inner(StatusObservation {
                    input_id: format!("legal-order:{}", input.input_id),
                    subject: order.target,
                    observed_at: candidate.tick,
                    change: LifeChange::Detained,
                    source: input.source.clone(),
                    proof: input.proof.clone(),
                })?;
            }
            candidate.cases.order_inputs.insert(
                input.input_id.clone(),
                OrderInputRecord {
                    input,
                    executed: true,
                    executor: Some(executor),
                    authority_sequence: lifecycle_sequence,
                },
            );
            let audit = OrderExecutionAuthorityAudit {
                input_id,
                order_id: order.id,
                executor,
                jurisdiction: order.jurisdiction.clone(),
                lifecycle_sequence,
            };
            candidate.justice.history.push(encode_world_event(
                "world_order_execution_authority",
                &audit,
            )?);
            candidate.cases.order_execution_authority_audits.push(audit);
            candidate
                .cases
                .order_execution_authority_audits
                .sort_by(|a, b| a.input_id.cmp(&b.input_id));
            candidate.apply_case_effects()?;
            Ok(true)
        })
    }

    pub(super) fn validate_cases(&self) -> Result<(), WorldError> {
        if self.cases.effect_cursor != self.justice.effects.len()
            || self
                .cases
                .cost_receipts
                .windows(2)
                .any(|pair| pair[0].effect_index >= pair[1].effect_index)
            || self
                .cases
                .cost_settlement_audit
                .windows(2)
                .any(|pair| pair[0].effect_index >= pair[1].effect_index)
            || self.cases.cost_settlement_audit.len() != self.cases.cost_receipts.len()
        {
            return Err(WorldError::InvalidCase);
        }
        let cost_markers = self
            .justice
            .history
            .iter()
            .filter_map(|event| event.strip_prefix("world_case_cost_settled:"))
            .map(|payload| {
                serde_json::from_str::<CaseCostSettlementAudit>(payload)
                    .map_err(|_| WorldError::InvalidCase)
            })
            .collect::<Result<Vec<_>, _>>()?;
        if cost_markers != self.cases.cost_settlement_audit {
            return Err(WorldError::InvalidCase);
        }
        for receipt in &self.cases.cost_receipts {
            if self
                .cases
                .cost_settlement_audit
                .iter()
                .filter(|audit| {
                    audit.effect_index == receipt.effect_index
                        && audit.ledger_id == receipt.ledger_id
                        && audit.account == receipt.account
                        && audit.settled_at == receipt.settled_at
                        && audit.authority_sequence == receipt.authority_sequence
                })
                .count()
                != 1
            {
                return Err(WorldError::InvalidCase);
            }
        }
        for binding in &self.cases.authority_accounts {
            let (competency, cost) = match binding.stage {
                CaseStage::Investigating => (
                    crate::justice::Competency::Investigate,
                    self.justice.profile.investigation_cost,
                ),
                CaseStage::Hearing => (
                    crate::justice::Competency::Judge,
                    self.justice.profile.hearing_cost,
                ),
                CaseStage::Appeal => (
                    crate::justice::Competency::Appeal,
                    self.justice.profile.appeal_cost,
                ),
                _ => return Err(WorldError::InvalidBinding),
            };
            if !self
                .institutions
                .organizations
                .contains_key(&binding.authority)
                || binding.authority_sequence > self.current_authority_sequence()
                || !self.binding_matches_authority_sequence(
                    binding.authority_sequence,
                    (
                        binding.authority,
                        legal_stage_order(binding.stage),
                        binding.resource,
                        binding.account,
                    ),
                )
                || binding.ownership_sequence
                    > self
                        .economy
                        .ownership_history
                        .values()
                        .flat_map(|events| events.iter().map(|event| event.sequence))
                        .max()
                        .unwrap_or(0)
                || binding.ledger_boundary
                    > self.economy.ledger.last().map_or(0, |entry| entry.id.0)
                || self.owner_at_sequence(binding.account, binding.ownership_sequence)?
                    != AccountOwner::Organization(binding.authority)
                || {
                    let account = self
                        .economy
                        .account(binding.account)
                        .map_err(WorldError::Economy)?;
                    let boundary = self.economy.ledger.last().map_or(0, |entry| entry.id.0);
                    account.owner != AccountOwner::Organization(binding.authority)
                        && !self.lifecycle_novation_allows(
                            binding.account,
                            AccountOwner::Organization(binding.authority),
                            account.owner,
                            LedgerId(boundary.checked_add(1).ok_or(WorldError::InvalidBinding)?),
                        )
                }
                || cost.amount == fde_types::Quantity::ZERO
                || cost.resource != binding.resource
                || !self
                    .authority_scopes_at(binding.authority_sequence)?
                    .iter()
                    .any(|scope| {
                        scope.organization == binding.authority && scope.competency == competency
                    })
                || self
                    .cases
                    .authority_accounts
                    .iter()
                    .filter(|other| {
                        other.authority == binding.authority
                            && other.stage == binding.stage
                            && other.resource == binding.resource
                    })
                    .count()
                    != 1
            {
                return Err(WorldError::InvalidBinding);
            }
        }
        let mut binding_events = Vec::new();
        for event in &self.justice.history {
            if let Some(payload) = event.strip_prefix("world_legal_account_bound:") {
                binding_events.push(
                    serde_json::from_str::<LegalAccountBinding>(payload)
                        .map_err(|_| WorldError::InvalidBinding)?,
                );
            }
        }
        if binding_events.len() != self.cases.authority_accounts.len()
            || self.cases.authority_accounts.iter().any(|binding| {
                binding_events
                    .iter()
                    .filter(|event| *event == binding)
                    .count()
                    != 1
            })
        {
            return Err(WorldError::InvalidBinding);
        }
        if self.cases.authority_accounts.windows(2).any(|pair| {
            (
                pair[0].authority,
                legal_stage_order(pair[0].stage),
                pair[0].resource,
            ) >= (
                pair[1].authority,
                legal_stage_order(pair[1].stage),
                pair[1].resource,
            )
        }) {
            return Err(WorldError::InvalidBinding);
        }
        for authority in &self.justice.authorities {
            if !self
                .institutions
                .organizations
                .contains_key(&authority.organization)
            {
                return Err(WorldError::InvalidReference);
            }
        }
        for case in self.justice.cases.values() {
            if case.opened > self.tick
                || case.stage_since > self.tick
                || case.evidence.iter().any(|e| {
                    e.tick > self.tick
                        || e.source
                            .is_some_and(|source| !self.people.contains_key(&source))
                })
                || case.filings.iter().any(|filing| {
                    filing.tick > self.tick
                        || !self
                            .institutions
                            .organizations
                            .contains_key(&filing.authority)
                })
            {
                return Err(WorldError::InvalidCase);
            }
        }
        for order in &self.justice.orders {
            if order.issued > self.tick
                || order.executed_at.is_some_and(|at| at > self.tick)
                || !self.people.contains_key(&order.target)
                || !self.institutions.organizations.contains_key(&order.issuer)
                || order.executor.is_some_and(|executor| {
                    !self.institutions.organizations.contains_key(&executor)
                })
            {
                return Err(WorldError::InvalidLegalOrder);
            }
        }
        let mut receipt_indices = BTreeSet::new();
        let mut receipt_ledgers = BTreeSet::new();
        for receipt in &self.cases.cost_receipts {
            let effect = self
                .justice
                .effects
                .get(receipt.effect_index)
                .ok_or(WorldError::InvalidCase)?;
            let (case_id, authority, stage, resource, amount) = match effect {
                JusticeEffect::CaseCostIntent {
                    case_id,
                    authority,
                    stage,
                    resource,
                    amount,
                } => (case_id, authority, stage, resource, amount),
                _ => return Err(WorldError::InvalidCase),
            };
            let entry = self
                .economy
                .ledger
                .iter()
                .find(|entry| entry.id == receipt.ledger_id)
                .ok_or(WorldError::InvalidCase)?;
            if !receipt_indices.insert(receipt.effect_index)
                || !receipt_ledgers.insert(receipt.ledger_id)
                || receipt.effect_index >= self.cases.effect_cursor
                || receipt.case_id != *case_id
                || receipt.authority != *authority
                || receipt.stage != *stage
                || !self.cases.authority_accounts.iter().any(|binding| {
                    binding.authority == *authority
                        && binding.stage == *stage
                        && binding.resource == *resource
                        && binding.account == receipt.account
                        && binding.authority_sequence <= receipt.authority_sequence
                        && binding.ledger_boundary < receipt.ledger_id.0
                })
                || entry.from != Some(receipt.account)
                || entry.to.is_some()
                || entry.resource != *resource
                || entry.quantity != *amount
                || entry.tick != receipt.settled_at
                || entry.tick > self.tick
                || entry.movement != LedgerMovement::Sink
                || entry.operation != "consume"
                || self
                    .economy
                    .owner_at_ledger(receipt.account, receipt.ledger_id)
                    .map_err(WorldError::Economy)?
                    != AccountOwner::Organization(receipt.authority)
                || receipt.authority_sequence > self.current_authority_sequence()
                || !self.effect_index_matches_authority_sequence(
                    receipt.authority_sequence,
                    receipt.effect_index,
                )
                || !self
                    .authority_sequence_matches_tick(receipt.authority_sequence, receipt.settled_at)
                || !self.has_operational_authority_at(
                    receipt.authority,
                    binding_competency(receipt.stage)?,
                    self.justice
                        .cases
                        .get(&receipt.case_id)
                        .ok_or(WorldError::InvalidCase)?
                        .jurisdiction
                        .as_str(),
                    receipt.authority_sequence,
                )
            {
                return Err(WorldError::InvalidCase);
            }
        }
        for (index, effect) in self.justice.effects.iter().enumerate() {
            if index < self.cases.effect_cursor {
                if let JusticeEffect::CaseCostIntent { amount, .. } = effect
                    && *amount != fde_types::Quantity::ZERO
                    && !receipt_indices.contains(&index)
                {
                    return Err(WorldError::InvalidCase);
                }
            } else if matches!(effect, JusticeEffect::CaseCostIntent { amount, .. } if *amount == fde_types::Quantity::ZERO)
            {
                continue;
            }
        }
        if self
            .cases
            .case_authority_uses
            .windows(2)
            .any(|pair| pair[0].key >= pair[1].key)
        {
            return Err(WorldError::InvalidCase);
        }
        let mut expected_case_uses = BTreeSet::new();
        for (case_id, case) in &self.justice.cases {
            for index in 0..case.filings.len() {
                expected_case_uses.insert(CaseAuthorityUseKey::Filing {
                    case_id: case_id.clone(),
                    index,
                });
            }
        }
        for (effect_index, effect) in self.justice.effects.iter().enumerate() {
            if let JusticeEffect::LegalFinding { case_id, .. } = effect {
                let case = self
                    .justice
                    .cases
                    .get(case_id)
                    .ok_or(WorldError::InvalidCase)?;
                let filing_index = case
                    .filings
                    .iter()
                    .enumerate()
                    .filter(|(_, filing)| filing.note == "finding")
                    .nth(
                        self.justice.effects[..effect_index]
                            .iter()
                            .filter(|prior| {
                                matches!(prior, JusticeEffect::LegalFinding { case_id: prior_case, .. } if prior_case == case_id)
                            })
                            .count(),
                    )
                    .map(|(index, _)| index)
                    .ok_or(WorldError::InvalidCase)?;
                expected_case_uses.insert(CaseAuthorityUseKey::Finding {
                    case_id: case_id.clone(),
                    effect_index,
                    filing_index,
                });
            }
        }
        let actual_case_uses: BTreeSet<_> = self
            .cases
            .case_authority_uses
            .iter()
            .map(|record| record.key.clone())
            .collect();
        if actual_case_uses != expected_case_uses {
            return Err(WorldError::InvalidCase);
        }
        let mut case_use_markers = self
            .justice
            .history
            .iter()
            .filter_map(|event| event.strip_prefix("world_case_authority_use:"))
            .map(|payload| {
                serde_json::from_str::<CaseAuthorityUse>(payload)
                    .map_err(|_| WorldError::InvalidCase)
            })
            .collect::<Result<Vec<_>, _>>()?;
        case_use_markers.sort_by(|a, b| a.key.cmp(&b.key));
        if case_use_markers != self.cases.case_authority_uses {
            return Err(WorldError::InvalidCase);
        }
        for record in &self.cases.case_authority_uses {
            if record.lifecycle_sequence > self.current_authority_sequence() {
                return Err(WorldError::InvalidCase);
            }
            let phase_matches = match &record.key {
                CaseAuthorityUseKey::Filing { case_id, index } => self
                    .filing_index_matches_authority_sequence(
                        record.lifecycle_sequence,
                        case_id,
                        *index,
                    ),
                CaseAuthorityUseKey::Finding {
                    case_id,
                    effect_index,
                    filing_index,
                } => {
                    self.filing_index_matches_authority_sequence(
                        record.lifecycle_sequence,
                        case_id,
                        *filing_index,
                    ) && self.effect_index_matches_authority_sequence(
                        record.lifecycle_sequence,
                        *effect_index,
                    )
                }
            };
            let (expected_authority, expected_competency, expected_jurisdiction, use_tick) =
                match &record.key {
                    CaseAuthorityUseKey::Filing { case_id, index } => {
                        let case = self
                            .justice
                            .cases
                            .get(case_id)
                            .ok_or(WorldError::InvalidCase)?;
                        let filing = case.filings.get(*index).ok_or(WorldError::InvalidCase)?;
                        let competency = if filing.note == "finding" {
                            crate::justice::Competency::Judge
                        } else {
                            let from = index
                                .checked_sub(1)
                                .map(|prior| case.filings[prior].stage)
                                .unwrap_or(CaseStage::Observed);
                            competency_for_transition(from, filing.stage)?
                        };
                        (
                            filing.authority,
                            competency,
                            case.jurisdiction.as_str(),
                            filing.tick,
                        )
                    }
                    CaseAuthorityUseKey::Finding {
                        case_id,
                        effect_index,
                        filing_index,
                    } => {
                        let case = self
                            .justice
                            .cases
                            .get(case_id)
                            .ok_or(WorldError::InvalidCase)?;
                        let finding_filing = case
                            .filings
                            .get(*filing_index)
                            .ok_or(WorldError::InvalidCase)?;
                        if finding_filing.note != "finding"
                            || !matches!(self.justice.effects.get(*effect_index), Some(JusticeEffect::LegalFinding { case_id: effect_case, subject, finding, tick, .. }) if effect_case == case_id && *subject == case.subject && *tick == finding_filing.tick && finding_filing.stage == match finding { Finding::Guilty => CaseStage::Convicted, Finding::Innocent => CaseStage::Acquitted })
                        {
                            return Err(WorldError::InvalidCase);
                        }
                        (
                            finding_filing.authority,
                            crate::justice::Competency::Judge,
                            case.jurisdiction.as_str(),
                            finding_filing.tick,
                        )
                    }
                };
            if record.authority != expected_authority
                || record.competency != expected_competency
                || record.jurisdiction != expected_jurisdiction
                || !phase_matches
                || !self.authority_sequence_matches_tick(record.lifecycle_sequence, use_tick)
                || !self.has_operational_authority_at(
                    record.authority,
                    record.competency,
                    &record.jurisdiction,
                    record.lifecycle_sequence,
                )
            {
                return Err(WorldError::InvalidCase);
            }
        }
        if self.cases.order_authority_sequences.len() != self.justice.orders.len() {
            return Err(WorldError::InvalidLegalOrder);
        }
        let order_authority_markers = self
            .justice
            .history
            .iter()
            .filter_map(|event| event.strip_prefix("world_order_authority:"))
            .map(|payload| {
                serde_json::from_str::<OrderAuthorityAudit>(payload)
                    .map_err(|_| WorldError::InvalidLegalOrder)
            })
            .collect::<Result<Vec<_>, _>>()?;
        if order_authority_markers != self.cases.order_authority_audits
            || self.cases.order_authority_audits.len() != self.justice.orders.len()
            || self
                .cases
                .order_authority_audits
                .windows(2)
                .any(|pair| pair[0].order_id >= pair[1].order_id)
        {
            return Err(WorldError::InvalidLegalOrder);
        }
        for order in &self.justice.orders {
            let sequence = *self
                .cases
                .order_authority_sequences
                .get(&order.id)
                .ok_or(WorldError::InvalidLegalOrder)?;
            let audit = self
                .cases
                .order_authority_audits
                .iter()
                .find(|audit| audit.order_id == order.id)
                .ok_or(WorldError::InvalidLegalOrder)?;
            if audit.issuer != order.issuer
                || audit.jurisdiction != order.jurisdiction
                || audit.lifecycle_sequence != sequence
                || !self.order_id_matches_authority_sequence(sequence, order.id)
                || !self.authority_sequence_matches_tick(sequence, order.issued)
                || !self.has_operational_authority_at(
                    order.issuer,
                    crate::justice::Competency::IssueOrder,
                    &order.jurisdiction,
                    sequence,
                )
            {
                return Err(WorldError::InvalidLegalOrder);
            }
        }
        let mut execution_markers = self
            .justice
            .history
            .iter()
            .filter_map(|event| event.strip_prefix("world_order_execution_authority:"))
            .map(|payload| {
                serde_json::from_str::<OrderExecutionAuthorityAudit>(payload)
                    .map_err(|_| WorldError::InvalidLegalOrder)
            })
            .collect::<Result<Vec<_>, _>>()?;
        execution_markers.sort_by(|a, b| a.input_id.cmp(&b.input_id));
        if execution_markers != self.cases.order_execution_authority_audits
            || self
                .cases
                .order_execution_authority_audits
                .windows(2)
                .any(|pair| pair[0].input_id >= pair[1].input_id)
            || self.cases.order_execution_authority_audits.len() != self.cases.order_inputs.len()
        {
            return Err(WorldError::InvalidLegalOrder);
        }
        if self.cases.assignments.windows(2).any(|pair| {
            (
                pair[0].case_id.as_str(),
                pair[0].organization,
                pair[0].office,
                pair[0].person,
                pair[0].started,
            ) >= (
                pair[1].case_id.as_str(),
                pair[1].organization,
                pair[1].office,
                pair[1].person,
                pair[1].started,
            )
        }) {
            return Err(WorldError::InvalidCase);
        }
        let mut association_events = BTreeSet::new();
        let mut restoration_events = Vec::new();
        let mut pending_events = BTreeSet::new();
        let mut completed_restorations = BTreeSet::new();
        for event in &self.justice.history {
            if let Some(payload) = event.strip_prefix("world_case_office_associated:") {
                association_events.insert(
                    serde_json::from_str::<CaseOfficeKey>(payload)
                        .map_err(|_| WorldError::InvalidCase)?,
                );
            } else if let Some(payload) = event.strip_prefix("world_case_office_restored:") {
                restoration_events.push(
                    serde_json::from_str::<(CaseOfficeKey, AssignmentRestoration)>(payload)
                        .map_err(|_| WorldError::InvalidCase)?,
                );
            } else if let Some(payload) = event.strip_prefix("world_restoration_pending:") {
                pending_events.insert(
                    serde_json::from_str::<CaseFindingKey>(payload)
                        .map_err(|_| WorldError::InvalidCase)?,
                );
            } else if let Some(payload) = event.strip_prefix("world_restoration_completed:") {
                let (key, _input_id, _tick): (CaseFindingKey, String, Tick) =
                    serde_json::from_str(payload).map_err(|_| WorldError::InvalidCase)?;
                completed_restorations.insert(key);
            }
        }
        let expected_associations: BTreeSet<_> =
            self.cases.assignments.iter().map(case_office_key).collect();
        if association_events != expected_associations {
            return Err(WorldError::InvalidCase);
        }
        let expected_restorations: Vec<_> = self
            .cases
            .assignments
            .iter()
            .filter_map(|link| {
                link.restoration
                    .as_ref()
                    .map(|restoration| (case_office_key(link), restoration.clone()))
            })
            .collect();
        if restoration_events.len() != expected_restorations.len()
            || expected_restorations.iter().any(|expected| {
                restoration_events
                    .iter()
                    .filter(|actual| *actual == expected)
                    .count()
                    != 1
            })
        {
            return Err(WorldError::InvalidCase);
        }
        let unresolved: BTreeSet<_> = pending_events
            .difference(&completed_restorations)
            .cloned()
            .collect();
        if unresolved != self.cases.pending_restoration
            || completed_restorations
                .iter()
                .any(|key| !pending_events.contains(key))
        {
            return Err(WorldError::InvalidCase);
        }
        for link in &self.cases.assignments {
            let case = self
                .justice
                .cases
                .get(&link.case_id)
                .ok_or(WorldError::InvalidCase)?;
            if case.subject != link.person {
                return Err(WorldError::InvalidCase);
            }
            let (resolved_org, resolved_office) =
                self.resolve_case_office(link.organization, link.office)?;
            let org = self
                .institutions
                .organizations
                .get(&resolved_org)
                .ok_or(WorldError::InvalidReference)?;
            let office = org
                .offices
                .iter()
                .find(|office| office.id == resolved_office)
                .ok_or(WorldError::InvalidReference)?;
            let assignment = office
                .titular
                .iter()
                .chain(&office.history)
                .find(|assignment| {
                    assignment.person == link.person && assignment.start == link.started
                })
                .ok_or(WorldError::InvalidCase)?;
            if link.associated_at > self.tick
                || link.started > link.associated_at
                || case.opened > link.associated_at
                || !self.case_office_existed_at_association(link)
            {
                return Err(WorldError::InvalidCase);
            }
            if let Some(effect_index) = link.finding_effect_index {
                let expected_finding = match link.state {
                    AssignmentLinkState::GuiltyEnded => Finding::Guilty,
                    AssignmentLinkState::Restored
                        if link.restoration.as_ref().is_some_and(|restoration| {
                            restoration.kind == RestorationKind::AppealReversal
                        }) =>
                    {
                        Finding::Guilty
                    }
                    AssignmentLinkState::Restored | AssignmentLinkState::Suspended => {
                        Finding::Innocent
                    }
                };
                if !matches!(self.justice.effects.get(effect_index), Some(JusticeEffect::LegalFinding { case_id: effect_case, subject, finding, tick, .. })
                    if effect_case == &link.case_id && *subject == link.person && *finding == expected_finding && *tick <= self.tick)
                {
                    return Err(WorldError::InvalidCase);
                }
            }
            let valid = match link.state {
                AssignmentLinkState::Suspended => {
                    assignment.person == link.person
                        && link.finding_effect_index.is_none_or(|index| matches!(self.justice.effects.get(index), Some(JusticeEffect::LegalFinding { case_id, subject, finding: Finding::Innocent, .. }) if case_id == &link.case_id && *subject == link.person))
                }
                AssignmentLinkState::GuiltyEnded => {
                    assignment.end_reason == Some(AssignmentEndReason::GuiltyFinding)
                        && link.finding_effect_index.is_some_and(|index| matches!(self.justice.effects.get(index), Some(JusticeEffect::LegalFinding { case_id, subject, finding: Finding::Guilty, tick, .. }) if case_id == &link.case_id && *subject == link.person && assignment.end == Some(*tick)))
                        && link.restoration.is_none()
                }
                AssignmentLinkState::Restored => {
                    let Some(restoration) = &link.restoration else { return Err(WorldError::InvalidCase) };
                    let exact_finding = matches!(self.justice.effects.get(restoration.effect_index), Some(JusticeEffect::LegalFinding { case_id, subject, finding: Finding::Innocent, tick, .. }) if case_id == &link.case_id && *subject == link.person && *tick <= restoration.at);
                    let appeal_valid = restoration.kind != RestorationKind::AppealReversal || (assignment.end_reason == Some(AssignmentEndReason::GuiltyFinding)
                        && case.filings.iter().position(|filing| filing.stage == CaseStage::Appeal).is_some_and(|appeal_at| case.filings.iter().enumerate().any(|(i, filing)| i < appeal_at && filing.stage == CaseStage::Convicted)));
                    let release_valid = restoration.input_id.as_ref().is_none_or(|input_id| self.status_observation(input_id).is_some_and(|observation| observation.subject == link.person && observation.change == LifeChange::Released && observation.observed_at == restoration.at));
                    let replacement_valid = restoration.replacement_started.is_none_or(|started| started == restoration.at && office.titular.iter().chain(&office.history).any(|candidate| candidate.person == link.person && candidate.start == started));
                    exact_finding && appeal_valid && release_valid && replacement_valid && assignment.person == link.person
                }
            };
            if !valid {
                return Err(WorldError::InvalidCase);
            }
        }
        for pending in &self.cases.pending_restoration {
            if !self
                .justice
                .cases
                .get(&pending.case_id)
                .is_some_and(|case| case.outcome == Some(Finding::Innocent))
            {
                return Err(WorldError::InvalidCase);
            }
        }
        let mut seen_ids = BTreeSet::new();
        let mut executed_orders = BTreeSet::new();
        for (id, record) in &self.cases.order_inputs {
            let input = &record.input;
            if id != &input.input_id
                || id.trim().is_empty()
                || !seen_ids.insert(id)
                || input.source.trim().is_empty()
                || input.proof.trim().is_empty()
                || input.observed_at > self.tick
                || (record.executed != (input.confirmation == WorldConfirmation::Confirmed))
                || record.executor.is_none()
                || record.authority_sequence > self.current_authority_sequence()
            {
                return Err(WorldError::InvalidLegalOrder);
            }
            let order = self
                .justice
                .orders
                .iter()
                .find(|order| order.id == input.order_id)
                .ok_or(WorldError::InvalidLegalOrder)?;
            let operation_audit = self
                .cases
                .order_execution_authority_audits
                .iter()
                .find(|audit| audit.input_id == *id)
                .ok_or(WorldError::InvalidLegalOrder)?;
            if order.target != input.target
                || order.action != input.action
                || order.issued > input.observed_at
                || operation_audit.order_id != order.id
                || Some(operation_audit.executor) != record.executor
                || operation_audit.jurisdiction != order.jurisdiction
                || operation_audit.lifecycle_sequence != record.authority_sequence
                || !self
                    .input_id_matches_authority_sequence(record.authority_sequence, &input.input_id)
                || !self
                    .authority_sequence_matches_tick(record.authority_sequence, input.observed_at)
                || (record.executed
                    && (!order.executed
                        || order.executed_at != Some(input.observed_at)
                        || order.executor != record.executor))
                || !self.has_operational_authority_at(
                    record.executor.ok_or(WorldError::InvalidLegalOrder)?,
                    crate::justice::Competency::ExecuteOrder,
                    &order.jurisdiction,
                    record.authority_sequence,
                )
            {
                return Err(WorldError::InvalidLegalOrder);
            }
            if record.executed {
                if !executed_orders.insert(order.id) {
                    return Err(WorldError::InvalidLegalOrder);
                }
                let effect_matches = self.justice.effects.iter().any(|effect| match effect {
                    JusticeEffect::PhysicalCustodyIntent {
                        order_id,
                        subject,
                        proof_id,
                    } => {
                        *order_id == order.id
                            && *subject == input.target
                            && proof_id == &input.proof
                    }
                    JusticeEffect::VirtualRestriction {
                        order_id,
                        subject,
                        expiry,
                    } => {
                        *order_id == order.id && *subject == input.target && *expiry == order.expiry
                    }
                    JusticeEffect::OtherOrderExecuted {
                        order_id,
                        subject,
                        action,
                        proof_id,
                    } => {
                        *order_id == order.id
                            && *subject == input.target
                            && *action == input.action
                            && proof_id == &input.proof
                    }
                    _ => false,
                });
                if !effect_matches {
                    return Err(WorldError::InvalidLegalOrder);
                }
                if input.action == OrderAction::Custody {
                    let status = self
                        .status_observation(&format!("legal-order:{id}"))
                        .ok_or(WorldError::InvalidLegalOrder)?;
                    if status.subject != input.target
                        || status.observed_at != input.observed_at
                        || status.change != LifeChange::Detained
                        || status.source != input.source
                        || status.proof != input.proof
                    {
                        return Err(WorldError::InvalidLegalOrder);
                    }
                }
            }
        }
        if self
            .justice
            .orders
            .iter()
            .any(|order| order.executed != executed_orders.contains(&order.id))
        {
            return Err(WorldError::InvalidLegalOrder);
        }
        Ok(())
    }
}
