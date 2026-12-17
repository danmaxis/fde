//! Scenario-configured legal workflow. Findings and effect confirmations are explicit inputs.
use fde_types::{OfficeId, OrganizationId, PersonId, Quantity, Tick};
use serde::{Deserialize, Deserializer, Serialize, de::Error as _};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Competency {
    Investigate,
    Prosecute,
    Judge,
    Appeal,
    IssueOrder,
    ExecuteOrder,
    ResolveConflict,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct AuthorityGrant {
    pub organization: OrganizationId,
    pub competencies: Vec<Competency>,
    pub jurisdictions: Vec<String>,
}

/// A single competency/jurisdiction authorization pair.
///
/// Unlike [`AuthorityGrant`], this does not grant the Cartesian product of
/// multiple competencies and jurisdictions. World uses these entries for
/// explicitly scoped operational authority while retaining original grants as
/// historical evidence.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub struct AuthorityScope {
    pub organization: OrganizationId,
    pub competency: Competency,
    pub jurisdiction: String,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaseStage {
    Observed,
    Reported,
    Investigating,
    InsufficientEvidence,
    Archived,
    Accused,
    Hearing,
    Convicted,
    Acquitted,
    Appeal,
    Finalized,
    /// Closed without a verdict: nobody is left who can decide it. Neither
    /// guilt nor innocence; the filings before it are kept.
    Lapsed,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Evidence {
    pub id: String,
    pub allegation: String,
    pub polarity: EvidencePolarity,
    pub origin: String,
    pub source: Option<PersonId>,
    pub reliability: u8,
    pub accessible: bool,
    pub admissible: bool,
    pub tick: Tick,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidencePolarity {
    Inculpatory,
    Exculpatory,
    Neutral,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Filing {
    pub stage: CaseStage,
    pub authority: OrganizationId,
    pub tick: Tick,
    pub note: String,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct LegalCase {
    pub id: String,
    pub subject: PersonId,
    pub jurisdiction: String,
    pub allegation: String,
    pub stage: CaseStage,
    pub opened: Tick,
    pub stage_since: Tick,
    pub appeal_pending: bool,
    pub deadline: Option<Tick>,
    pub evidence: Vec<Evidence>,
    pub filings: Vec<Filing>,
    pub outcome: Option<Finding>,
    pub reputation_delta: i32,
}
impl LegalCase {
    pub fn new(
        id: impl Into<String>,
        subject: PersonId,
        jurisdiction: impl Into<String>,
        stage: CaseStage,
        tick: Tick,
    ) -> Self {
        let id = id.into();
        Self {
            id: id.clone(),
            subject,
            jurisdiction: jurisdiction.into(),
            allegation: id,
            stage,
            opened: tick,
            stage_since: tick,
            appeal_pending: false,
            deadline: None,
            evidence: vec![],
            filings: vec![],
            outcome: None,
            reputation_delta: 0,
        }
    }
}
fn valid_case_transition(from: CaseStage, to: CaseStage) -> bool {
    matches!(
        (from, to),
        (CaseStage::Observed, CaseStage::Reported)
            | (
                CaseStage::Reported,
                CaseStage::Investigating | CaseStage::InsufficientEvidence | CaseStage::Archived
            )
            | (
                CaseStage::Investigating,
                CaseStage::InsufficientEvidence | CaseStage::Archived | CaseStage::Accused
            )
            | (CaseStage::Accused, CaseStage::Hearing)
            | (
                CaseStage::Hearing,
                CaseStage::Convicted | CaseStage::Acquitted
            )
            | (
                CaseStage::Convicted | CaseStage::Acquitted,
                CaseStage::Appeal
            )
            | (CaseStage::Appeal, CaseStage::Hearing)
            | (
                CaseStage::Observed
                    | CaseStage::Reported
                    | CaseStage::Investigating
                    | CaseStage::Accused
                    | CaseStage::Hearing,
                CaseStage::Lapsed
            )
            | (
                CaseStage::Convicted
                    | CaseStage::Acquitted
                    | CaseStage::Archived
                    | CaseStage::InsufficientEvidence,
                CaseStage::Finalized
            )
    )
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Finding {
    Guilty,
    Innocent,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AppealRestorationReceipt {
    case_id: String,
    subject: PersonId,
    finding_tick: Tick,
    profile_version: u32,
}
impl AppealRestorationReceipt {
    pub fn case_id(&self) -> &str {
        &self.case_id
    }
    pub fn subject(&self) -> PersonId {
        self.subject
    }
    pub fn finding_tick(&self) -> Tick {
        self.finding_tick
    }
    pub fn profile_version(&self) -> u32 {
        self.profile_version
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct LegalCost {
    pub resource: fde_types::ResourceId,
    pub amount: Quantity,
}
impl Default for LegalCost {
    fn default() -> Self {
        Self {
            resource: fde_types::ResourceId(0),
            amount: Quantity::ZERO,
        }
    }
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct LegalProfile {
    pub version: u32,
    pub minimum_evidence: u32,
    pub minimum_reliability: u8,
    pub maximum_evidence_age: u64,
    pub maximum_capability_age: u64,
    pub conflict_cost_per_power: Quantity,
    pub investigation_cost: LegalCost,
    pub hearing_cost: LegalCost,
    pub appeal_cost: LegalCost,
    pub decision: DecisionPolicy,
    pub investigation_capacity: u32,
    pub hearing_duration: u64,
    pub appeal_duration: u64,
    pub virtual_restrictions_allowed: bool,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecisionPolicy {
    HumanFindingRequired,
    Preponderance,
    ClearAndConvincing,
}
impl Default for LegalProfile {
    fn default() -> Self {
        Self {
            version: 1,
            minimum_evidence: 1,
            minimum_reliability: 50,
            maximum_evidence_age: 1_000,
            maximum_capability_age: 2,
            conflict_cost_per_power: Quantity::from_scaled(1_000).expect("constant is valid"),
            investigation_cost: LegalCost::default(),
            hearing_cost: LegalCost::default(),
            appeal_cost: LegalCost::default(),
            decision: DecisionPolicy::HumanFindingRequired,
            investigation_capacity: 8,
            hearing_duration: 1,
            appeal_duration: 2,
            virtual_restrictions_allowed: true,
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrderAction {
    Custody,
    VirtualRestriction,
    Seizure,
    Protection,
    /// Death as a penalty: executing the order kills its target.
    Death,
    /// Expulsion: executing the order ends its target's membership of their
    /// organization. The person stays in the world, unfactioned.
    Exile,
    /// Servitude for a debt: the order names the debtor and stands while
    /// the debt is worked off. It lets the executor put the debtor to work
    /// for an employer and garnish what they hold.
    Servitude,
    /// A court's order to dissolve an organization. It names the
    /// organization and stands in for that organization's own consent.
    Dissolution,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConflictType {
    Commercial,
    Institutional,
    Legal,
    Territorial,
    Logistic,
    Armed,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConflictOutcome {
    FirstPrevails,
    SecondPrevails,
    Stalemate,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StrategicConflict {
    pub id: String,
    pub first: OrganizationId,
    pub second: OrganizationId,
    pub kind: ConflictType,
    pub jurisdiction: String,
    pub opened: Tick,
    pub resolved_at: Option<Tick>,
    pub outcome: Option<ConflictOutcome>,
    pub history: Vec<String>,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StrategicCost {
    pub first: Quantity,
    pub second: Quantity,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ConflictResolution {
    pub outcome: ConflictOutcome,
    pub cost: StrategicCost,
    pub capability_required: bool,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct OpenConflictRequest {
    pub id: String,
    pub first: OrganizationId,
    pub second: OrganizationId,
    pub kind: ConflictType,
    pub jurisdiction: String,
    pub actor: OrganizationId,
    pub tick: Tick,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct LegalOrder {
    pub id: u64,
    pub issuer: OrganizationId,
    pub target: PersonId,
    pub action: OrderAction,
    pub jurisdiction: String,
    pub issued: Tick,
    pub expiry: Option<Tick>,
    pub executed: bool,
    pub executed_at: Option<Tick>,
    pub executor: Option<OrganizationId>,
    pub virtual_only: bool,
    /// A seizure order against an organization: it reaches the
    /// organization's accounts, not those of `target`, the member it was
    /// served on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub against: Option<OrganizationId>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExecutionConfirmation {
    Pending,
    Rejected,
    Confirmed,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CapabilityConfirmation {
    order_id: u64,
    target: PersonId,
    action: OrderAction,
    observed_at: Tick,
    proof_id: String,
}
impl CapabilityConfirmation {
    /// Host-only assertion: call only after validating the provider receipt.
    pub fn verified(
        order_id: u64,
        target: PersonId,
        action: OrderAction,
        observed_at: Tick,
        proof_id: impl Into<String>,
    ) -> Result<Self, String> {
        let proof_id = proof_id.into();
        if proof_id.is_empty() {
            return Err("verified capability requires a proof id".into());
        }
        Ok(Self {
            order_id,
            target,
            action,
            observed_at,
            proof_id,
        })
    }
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum JusticeEffect {
    LegalFinding {
        case_id: String,
        subject: PersonId,
        finding: Finding,
        tick: Tick,
        profile_version: u32,
    },
    PhysicalCustodyIntent {
        order_id: u64,
        subject: PersonId,
        proof_id: String,
    },
    VirtualRestriction {
        order_id: u64,
        subject: PersonId,
        expiry: Option<Tick>,
    },
    OtherOrderExecuted {
        order_id: u64,
        subject: PersonId,
        action: OrderAction,
        proof_id: String,
    },
    CaseCostIntent {
        case_id: String,
        authority: OrganizationId,
        stage: CaseStage,
        resource: fde_types::ResourceId,
        amount: Quantity,
    },
    /// The case was closed as lapsed, with no verdict: whatever it held
    /// over its subject is let go.
    CaseLapsed {
        case_id: String,
        subject: PersonId,
        tick: Tick,
    },
}
/// One person's work on one case.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Investigation {
    pub authority: OrganizationId,
    /// The office of the authority they investigate from.
    pub office: OfficeId,
    pub person: PersonId,
    pub taken: Tick,
    /// When their work is done; the case goes to no accusation before.
    pub until: Tick,
    /// When they were off the case, done with it or not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<Tick>,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Justice {
    pub profile: LegalProfile,
    pub authorities: Vec<AuthorityGrant>,
    pub authority_scopes: Vec<AuthorityScope>,
    pub cases: BTreeMap<String, LegalCase>,
    pub orders: Vec<LegalOrder>,
    pub history: Vec<String>,
    pub reputation: BTreeMap<PersonId, i32>,
    pub queue: Vec<String>,
    pub processing: Vec<String>,
    pub effects: Vec<JusticeEffect>,
    pub conflicts: BTreeMap<String, StrategicConflict>,
    pub next_order: u64,
    /// By case, who was put on it, in order; only the last may still be.
    /// A case investigated by unnamed staff is not here.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub investigations: BTreeMap<String, Vec<Investigation>>,
}
#[derive(Deserialize)]
struct JusticeWire {
    profile: LegalProfile,
    authorities: Vec<AuthorityGrant>,
    #[serde(default)]
    authority_scopes: Vec<AuthorityScope>,
    cases: BTreeMap<String, LegalCase>,
    orders: Vec<LegalOrder>,
    history: Vec<String>,
    reputation: BTreeMap<PersonId, i32>,
    queue: Vec<String>,
    processing: Vec<String>,
    effects: Vec<JusticeEffect>,
    conflicts: BTreeMap<String, StrategicConflict>,
    next_order: u64,
    #[serde(default)]
    investigations: BTreeMap<String, Vec<Investigation>>,
}
impl<'de> Deserialize<'de> for Justice {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let w = JusticeWire::deserialize(d)?;
        let s = Self {
            profile: w.profile,
            authorities: w.authorities,
            authority_scopes: w.authority_scopes,
            cases: w.cases,
            orders: w.orders,
            history: w.history,
            reputation: w.reputation,
            queue: w.queue,
            processing: w.processing,
            effects: w.effects,
            conflicts: w.conflicts,
            next_order: w.next_order,
            investigations: w.investigations,
        };
        s.validate().map_err(D::Error::custom)?;
        Ok(s)
    }
}
impl Justice {
    pub fn new(profile: LegalProfile) -> Result<Self, String> {
        if profile.version != 1
            || profile.minimum_evidence == 0
            || profile.minimum_reliability > 100
            || profile.conflict_cost_per_power == Quantity::ZERO
        {
            return Err("invalid legal profile".into());
        }
        Ok(Self {
            profile,
            authorities: vec![],
            authority_scopes: vec![],
            cases: BTreeMap::new(),
            orders: vec![],
            history: vec![],
            reputation: BTreeMap::new(),
            queue: vec![],
            processing: vec![],
            effects: vec![],
            conflicts: BTreeMap::new(),
            next_order: 1,
            investigations: BTreeMap::new(),
        })
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.profile.version != 1
            || self.profile.minimum_evidence == 0
            || self.profile.minimum_reliability > 100
            || self.profile.conflict_cost_per_power == Quantity::ZERO
        {
            return Err("invalid legal profile".into());
        }
        if self.processing.len() > self.profile.investigation_capacity as usize {
            return Err("processing capacity".into());
        }
        self.validate_investigations()?;
        if self.next_order == 0 {
            return Err("invalid next-order counter".into());
        }
        if self.queue.windows(2).any(|w| w[0] >= w[1])
            || self.processing.windows(2).any(|w| w[0] >= w[1])
            || self
                .processing
                .iter()
                .any(|id| !self.queue.contains(id) || !self.cases.contains_key(id))
            || self.queue.iter().any(|id| !self.cases.contains_key(id))
        {
            return Err("invalid case queue references/order".into());
        }
        if self
            .authorities
            .windows(2)
            .any(|w| w[0].organization >= w[1].organization)
            || self.authorities.iter().any(|a| {
                a.competencies.is_empty()
                    || a.jurisdictions.is_empty()
                    || a.competencies.windows(2).any(|w| w[0] >= w[1])
                    || a.jurisdictions.windows(2).any(|w| w[0] >= w[1])
            })
        {
            return Err("invalid authority grants".into());
        }
        if self
            .authority_scopes
            .iter()
            .any(|scope| scope.jurisdiction.trim().is_empty())
            || self
                .authority_scopes
                .windows(2)
                .any(|pair| pair[0] >= pair[1])
        {
            return Err("invalid authority scopes".into());
        }
        if self.orders.windows(2).any(|w| w[0].id >= w[1].id)
            || self.orders.iter().any(|o| {
                o.id == 0
                    || o.jurisdiction.is_empty()
                    || o.virtual_only != (o.action == OrderAction::VirtualRestriction)
                    || (o.against.is_some()
                        && !matches!(o.action, OrderAction::Seizure | OrderAction::Dissolution))
                    || (o.against.is_none() && o.action == OrderAction::Dissolution)
                    || o.expiry.is_some_and(|expiry| expiry < o.issued)
                    || o.executed != o.executed_at.is_some()
                    || o.executed != o.executor.is_some()
                    || o.executed_at.is_some_and(|at| {
                        at < o.issued || o.expiry.is_some_and(|expiry| at > expiry)
                    })
                    || o.executor.is_some_and(|executor| {
                        !self.has_authority(executor, Competency::ExecuteOrder, &o.jurisdiction)
                    })
                    || !self.has_authority(o.issuer, Competency::IssueOrder, &o.jurisdiction)
            })
            || self.orders.last().is_some_and(|o| self.next_order <= o.id)
        {
            return Err("invalid order history".into());
        }
        if self.reputation.values().any(|v| !(-100..=100).contains(v)) {
            return Err("invalid reputation".into());
        }
        for (id, c) in &self.cases {
            let last = c.filings.last();
            let expected_stage = match c.stage {
                CaseStage::Observed => None,
                _ => Some(c.stage),
            };
            if id != &c.id
                || id.is_empty()
                || c.jurisdiction.is_empty()
                || c.allegation.is_empty()
                || c.evidence.windows(2).any(|w| w[0].id >= w[1].id)
                || c.stage_since < c.opened
                || c.deadline.is_some_and(|deadline| {
                    deadline < c.opened
                        || (!matches!(c.stage, CaseStage::Archived | CaseStage::Lapsed)
                            && deadline < c.stage_since)
                })
                || c.evidence.iter().any(|e| {
                    e.id.is_empty()
                        || e.allegation.is_empty()
                        || e.origin.is_empty()
                        || e.reliability > 100
                        || e.tick < c.opened
                })
                || c.filings.windows(2).any(|w| w[0].tick > w[1].tick)
                || c.filings
                    .windows(2)
                    .any(|w| !valid_case_transition(w[0].stage, w[1].stage))
                || c.filings
                    .first()
                    .is_some_and(|f| !valid_case_transition(CaseStage::Observed, f.stage))
                || c.filings.iter().any(|f| f.stage == CaseStage::Observed)
                || c.filings.iter().any(|f| {
                    f.tick < c.opened
                        || f.tick > c.stage_since
                        || f.note.trim().is_empty()
                        || !self.has_authority(
                            f.authority,
                            match f.stage {
                                CaseStage::Observed
                                | CaseStage::Reported
                                | CaseStage::Investigating
                                | CaseStage::InsufficientEvidence
                                | CaseStage::Archived => Competency::Investigate,
                                CaseStage::Accused => Competency::Prosecute,
                                CaseStage::Appeal => Competency::Appeal,
                                CaseStage::Hearing
                                | CaseStage::Convicted
                                | CaseStage::Acquitted
                                | CaseStage::Finalized
                                | CaseStage::Lapsed => Competency::Judge,
                            },
                            &c.jurisdiction,
                        )
                })
                || expected_stage.is_some_and(|stage| last.is_none_or(|f| f.stage != stage))
                || (c.stage != CaseStage::Observed && last.is_none_or(|f| f.tick != c.stage_since))
                || (c.stage == CaseStage::Observed
                    && (!c.filings.is_empty() || c.stage_since != c.opened))
                || (c.stage == CaseStage::Convicted && c.outcome != Some(Finding::Guilty))
                || (c.stage == CaseStage::Acquitted && c.outcome != Some(Finding::Innocent))
                || (matches!(
                    c.stage,
                    CaseStage::Appeal | CaseStage::Convicted | CaseStage::Acquitted
                ) && c.outcome.is_none())
                || (c.outcome.is_some()
                    && !matches!(
                        c.stage,
                        CaseStage::Hearing
                            | CaseStage::Appeal
                            | CaseStage::Convicted
                            | CaseStage::Acquitted
                            | CaseStage::Finalized
                    ))
                || (c.stage == CaseStage::Hearing && c.outcome.is_some() && !c.appeal_pending)
                || (c.stage == CaseStage::Appeal && !c.appeal_pending)
                || (c.stage == CaseStage::Appeal
                    && !matches!(
                        c.filings.iter().rev().nth(1).map(|f| f.stage),
                        Some(CaseStage::Convicted | CaseStage::Acquitted)
                    ))
                || (c.appeal_pending
                    && c.stage != CaseStage::Appeal
                    && !(c.stage == CaseStage::Hearing
                        && c.filings
                            .iter()
                            .rev()
                            .nth(1)
                            .is_some_and(|f| f.stage == CaseStage::Appeal)))
                || (c.stage == CaseStage::Finalized
                    && last.is_none_or(|f| {
                        f.stage != CaseStage::Finalized
                            || !matches!(
                                c.filings.iter().rev().nth(1).map(|f| f.stage),
                                Some(
                                    CaseStage::Convicted
                                        | CaseStage::Acquitted
                                        | CaseStage::Archived
                                        | CaseStage::InsufficientEvidence
                                )
                            )
                    }))
                || (c.stage == CaseStage::Finalized
                    && matches!(
                        c.filings.iter().rev().nth(1).map(|f| f.stage),
                        Some(CaseStage::Convicted)
                    )
                    && c.outcome != Some(Finding::Guilty))
                || (c.stage == CaseStage::Finalized
                    && matches!(
                        c.filings.iter().rev().nth(1).map(|f| f.stage),
                        Some(CaseStage::Acquitted)
                    )
                    && c.outcome != Some(Finding::Innocent))
                || (c.stage == CaseStage::Finalized
                    && matches!(
                        c.filings.iter().rev().nth(1).map(|f| f.stage),
                        Some(CaseStage::Archived | CaseStage::InsufficientEvidence)
                    )
                    && c.outcome.is_some())
                || (matches!(
                    c.stage,
                    CaseStage::Observed | CaseStage::Reported | CaseStage::Investigating
                ) && !self.queue.contains(id))
                || (matches!(
                    c.stage,
                    CaseStage::InsufficientEvidence
                        | CaseStage::Archived
                        | CaseStage::Accused
                        | CaseStage::Hearing
                        | CaseStage::Convicted
                        | CaseStage::Acquitted
                        | CaseStage::Appeal
                        | CaseStage::Finalized
                        | CaseStage::Lapsed
                ) && self.queue.contains(id))
                || (c.stage == CaseStage::Investigating && !self.processing.contains(id))
                || (self.processing.contains(id)
                    && !matches!(
                        c.stage,
                        CaseStage::Observed | CaseStage::Reported | CaseStage::Investigating
                    ))
            {
                return Err("invalid case".into());
            }
        }
        for effect in &self.effects {
            match effect {
                JusticeEffect::LegalFinding {
                    case_id,
                    subject,
                    finding,
                    tick,
                    profile_version,
                } => {
                    let case = self
                        .cases
                        .get(case_id)
                        .ok_or("finding effect references missing case")?;
                    if case.subject != *subject
                        || *profile_version != self.profile.version
                        || !case.filings.iter().any(|f| {
                            f.tick == *tick
                                && ((f.stage == CaseStage::Convicted
                                    && *finding == Finding::Guilty)
                                    || (f.stage == CaseStage::Acquitted
                                        && *finding == Finding::Innocent))
                        })
                    {
                        return Err("finding effect has no matching case filing".into());
                    }
                }
                JusticeEffect::PhysicalCustodyIntent {
                    order_id,
                    subject,
                    proof_id,
                } => {
                    if proof_id.is_empty()
                        || !self.orders.iter().any(|o| {
                            o.id == *order_id
                                && o.executed
                                && o.action == OrderAction::Custody
                                && o.target == *subject
                        })
                    {
                        return Err("custody effect lacks executed canonical order".into());
                    }
                }
                JusticeEffect::VirtualRestriction {
                    order_id,
                    subject,
                    expiry,
                } => {
                    if !self.profile.virtual_restrictions_allowed
                        || !self.orders.iter().any(|o| {
                            o.id == *order_id
                                && o.executed
                                && o.action == OrderAction::VirtualRestriction
                                && o.target == *subject
                                && o.expiry == *expiry
                        })
                    {
                        return Err("virtual effect lacks authorized order".into());
                    }
                }
                JusticeEffect::OtherOrderExecuted {
                    order_id,
                    subject,
                    action,
                    proof_id,
                } => {
                    if proof_id.is_empty()
                        || !self.orders.iter().any(|o| {
                            o.id == *order_id
                                && o.executed
                                && o.action == *action
                                && o.target == *subject
                        })
                    {
                        return Err("order effect lacks executed canonical order".into());
                    }
                }
                JusticeEffect::CaseCostIntent {
                    case_id,
                    authority,
                    stage,
                    resource,
                    amount,
                } => {
                    let expected = match stage {
                        CaseStage::Investigating => self.profile.investigation_cost,
                        CaseStage::Hearing => self.profile.hearing_cost,
                        CaseStage::Appeal => self.profile.appeal_cost,
                        _ => return Err("cost intent uses non-costed stage".into()),
                    };
                    if amount == &Quantity::ZERO
                        || *resource != expected.resource
                        || *amount != expected.amount
                        || !self.cases.get(case_id).is_some_and(|c| {
                            c.filings
                                .iter()
                                .any(|f| f.authority == *authority && f.stage == *stage)
                        })
                    {
                        return Err("cost intent lacks matching case stage".into());
                    }
                }
                JusticeEffect::CaseLapsed {
                    case_id,
                    subject,
                    tick,
                } => {
                    if !self.cases.get(case_id).is_some_and(|case| {
                        case.subject == *subject
                            && case.stage == CaseStage::Lapsed
                            && case
                                .filings
                                .last()
                                .is_some_and(|f| f.stage == CaseStage::Lapsed && f.tick == *tick)
                    }) {
                        return Err("lapse effect has no matching lapsed case".into());
                    }
                }
            }
        }
        for case in self.cases.values() {
            for filing in &case.filings {
                let finding = match filing.stage {
                    CaseStage::Convicted => Some(Finding::Guilty),
                    CaseStage::Acquitted => Some(Finding::Innocent),
                    _ => None,
                };
                if let Some(finding) = finding {
                    let count=self.effects.iter().filter(|effect|matches!(effect,JusticeEffect::LegalFinding{case_id,subject,finding:actual,tick,..} if case_id==&case.id&&*subject==case.subject&&*actual==finding&&*tick==filing.tick)).count();
                    if count != 1 {
                        return Err("finding filing/effect cardinality mismatch".into());
                    }
                }
            }
        }
        for case in self.cases.values() {
            let lapses = self
                .effects
                .iter()
                .filter(|effect| {
                    matches!(effect, JusticeEffect::CaseLapsed { case_id, .. } if case_id == &case.id)
                })
                .count();
            if lapses != usize::from(case.stage == CaseStage::Lapsed) {
                return Err("lapsed case/effect cardinality mismatch".into());
            }
        }
        for order in &self.orders {
            let effect_count = self
                .effects
                .iter()
                .filter(|effect| match effect {
                    JusticeEffect::PhysicalCustodyIntent { order_id, .. }
                    | JusticeEffect::VirtualRestriction { order_id, .. }
                    | JusticeEffect::OtherOrderExecuted { order_id, .. } => *order_id == order.id,
                    _ => false,
                })
                .count();
            if effect_count != usize::from(order.executed) {
                return Err("order execution/effect mismatch".into());
            }
        }
        if self.history.iter().any(|event| event.trim().is_empty()) {
            return Err("empty justice history event".into());
        }
        for (id, c) in &self.conflicts {
            if id != &c.id
                || id.is_empty()
                || c.first == c.second
                || c.jurisdiction.is_empty()
                || c.resolved_at.is_some() != c.outcome.is_some()
                || c.resolved_at.is_some_and(|tick| tick < c.opened)
                || c.history.first() != Some(&format!("opened:{}", c.opened.get()))
                || c.history.iter().any(|event| event.trim().is_empty())
                || (c.resolved_at.is_none() && c.history.len() != 1)
                || c.resolved_at.is_some_and(|tick| {
                    c.history.last().is_none_or(|event| {
                        !event.starts_with(&format!("resolved:{}:", tick.get()))
                    })
                })
            {
                return Err("invalid strategic conflict".into());
            }
        }
        Ok(())
    }
    pub fn register_authority(&mut self, mut a: AuthorityGrant) -> Result<(), String> {
        a.competencies.sort();
        a.competencies.dedup();
        a.jurisdictions.sort();
        a.jurisdictions.dedup();
        if a.jurisdictions.is_empty()
            || a.competencies.is_empty()
            || self
                .authorities
                .iter()
                .any(|x| x.organization == a.organization)
        {
            return Err("invalid authority".into());
        }
        self.authorities.push(a);
        self.authorities.sort_by_key(|x| x.organization);
        Ok(())
    }
    pub fn register_authority_scope(&mut self, scope: AuthorityScope) -> Result<(), String> {
        if scope.jurisdiction.trim().is_empty() || self.authority_scopes.contains(&scope) {
            return Err("invalid or duplicate authority scope".into());
        }
        self.authority_scopes.push(scope);
        self.authority_scopes.sort();
        Ok(())
    }
    pub(crate) fn has_authority(
        &self,
        id: OrganizationId,
        competency: Competency,
        jurisdiction: &str,
    ) -> bool {
        self.authorities.iter().any(|grant| {
            grant.organization == id
                && grant.competencies.contains(&competency)
                && grant
                    .jurisdictions
                    .iter()
                    .any(|scope| scope == jurisdiction)
        }) || self.authority_scopes.iter().any(|scope| {
            scope.organization == id
                && scope.competency == competency
                && scope.jurisdiction == jurisdiction
        })
    }
    fn authorize(&self, id: OrganizationId, c: Competency, j: &str) -> Result<(), String> {
        if self.has_authority(id, c, j) {
            Ok(())
        } else {
            Err("no competency or jurisdiction".into())
        }
    }
    pub fn enqueue(&mut self, c: LegalCase) -> Result<(), String> {
        if self.cases.contains_key(&c.id) {
            return Err("duplicate case".into());
        }
        if c.id.is_empty()
            || c.jurisdiction.is_empty()
            || c.allegation.is_empty()
            || c.stage != CaseStage::Observed
        {
            return Err("invalid initial case".into());
        }
        let mut next = self.clone();
        next.queue.push(c.id.clone());
        next.queue.sort();
        next.history.push(format!("observed:{}", c.id));
        next.cases.insert(c.id.clone(), c);
        next.validate()?;
        *self = next;
        Ok(())
    }
    pub fn set_deadline(&mut self, id: &str, deadline: Tick, now: Tick) -> Result<(), String> {
        let case = self.cases.get_mut(id).ok_or("unknown case")?;
        if deadline < case.opened || deadline < now || now < case.stage_since {
            return Err("invalid or elapsed case deadline".into());
        }
        case.deadline = Some(deadline);
        Ok(())
    }
    pub fn appeal_restoration_receipt(&self, id: &str) -> Result<AppealRestorationReceipt, String> {
        let case = self.cases.get(id).ok_or("unknown case")?;
        if case.outcome != Some(Finding::Innocent)
            || !matches!(case.stage, CaseStage::Acquitted | CaseStage::Finalized)
        {
            return Err("case has no effective innocent outcome".into());
        }
        let acquitted = case
            .filings
            .iter()
            .rposition(|filing| filing.stage == CaseStage::Acquitted)
            .ok_or("no acquittal filing")?;
        let appeal = case.filings[..acquitted]
            .iter()
            .rposition(|filing| filing.stage == CaseStage::Appeal)
            .ok_or("innocent outcome did not follow an appeal")?;
        if !case.filings[..appeal]
            .iter()
            .any(|filing| filing.stage == CaseStage::Convicted)
        {
            return Err("appeal did not reverse a prior guilty finding".into());
        }
        Ok(AppealRestorationReceipt {
            case_id: case.id.clone(),
            subject: case.subject,
            finding_tick: case.filings[acquitted].tick,
            profile_version: self.profile.version,
        })
    }
    /// Who is on the case now.
    pub fn investigator_of(&self, id: &str) -> Option<&Investigation> {
        self.investigations
            .get(id)?
            .last()
            .filter(|row| row.ended.is_none())
    }
    /// The case `person` is at work on at `now`: from the tick their work is
    /// done they are free, the case brought or not.
    pub fn case_of(&self, person: PersonId, now: Tick) -> Option<&str> {
        self.investigations.iter().find_map(|(id, rows)| {
            rows.last()
                .is_some_and(|row| row.person == person && row.ended.is_none() && now < row.until)
                .then_some(id.as_str())
        })
    }
    /// Put somebody on a case under investigation, in place of whoever was.
    /// World decides who can do it; see `World::assign_investigator`.
    pub(crate) fn put_on(&mut self, id: &str, row: Investigation) -> Result<(), String> {
        let tick = row.taken;
        self.history.push(format!(
            "investigator_assigned:{id}:{}:{}:{}",
            row.person.0,
            tick.get(),
            row.until.get()
        ));
        self.take_off(id, tick);
        self.investigations
            .entry(id.to_owned())
            .or_default()
            .push(row);
        self.validate_investigations()
    }
    fn take_off(&mut self, id: &str, tick: Tick) {
        if let Some(row) = self
            .investigations
            .get_mut(id)
            .and_then(|rows| rows.last_mut())
            .filter(|row| row.ended.is_none())
        {
            row.ended = Some(tick);
        }
    }
    fn validate_investigations(&self) -> Result<(), String> {
        // By person, when they were at work: never on two cases at once.
        let mut work = BTreeMap::<PersonId, Vec<(Tick, Tick)>>::new();
        for (id, rows) in &self.investigations {
            let case = self
                .cases
                .get(id)
                .ok_or("investigation of a missing case")?;
            let open = case.stage == CaseStage::Investigating;
            for (index, row) in rows.iter().enumerate() {
                let last = index + 1 == rows.len();
                if row.person == case.subject
                    || row.taken < case.opened
                    || row.until <= row.taken
                    || row.ended.is_some_and(|ended| ended < row.taken)
                    || row.ended.is_none() != (last && open)
                    || (index > 0 && rows[index - 1].ended > Some(row.taken))
                {
                    return Err("invalid investigation".into());
                }
                let off = row.ended.map_or(row.until, |ended| ended.min(row.until));
                work.entry(row.person).or_default().push((row.taken, off));
            }
            if rows.is_empty() {
                return Err("invalid investigation".into());
            }
        }
        for spans in work.values_mut() {
            spans.sort();
            if spans.windows(2).any(|pair| pair[0].1 > pair[1].0) {
                return Err("somebody investigates two cases at once".into());
            }
        }
        Ok(())
    }
    pub fn process_queue(
        &mut self,
        actor: OrganizationId,
        tick: Tick,
    ) -> Result<Vec<String>, String> {
        let capacity = self.profile.investigation_capacity as usize;
        let available = capacity.saturating_sub(self.processing.len());
        if available == 0 {
            return Ok(vec![]);
        }
        let candidates: Vec<String> = self
            .queue
            .iter()
            .filter(|id| !self.processing.contains(id))
            .take(available)
            .cloned()
            .collect();
        for id in &candidates {
            let case = self.cases.get(id).ok_or("queue references missing case")?;
            if tick < case.opened || tick < case.stage_since {
                return Err("investigation reservation predates case time".into());
            }
            self.authorize(actor, Competency::Investigate, &case.jurisdiction)?;
        }
        let mut next = self.clone();
        for id in &candidates {
            next.processing.push(id.clone());
            next.history
                .push(format!("investigation_started:{id}:{}", tick.get()));
        }
        next.processing.sort();
        next.validate()?;
        *self = next;
        Ok(candidates)
    }
    pub fn add_evidence(&mut self, id: &str, e: Evidence) -> Result<(), String> {
        let c = self.cases.get_mut(id).ok_or("unknown case")?;
        if matches!(
            c.stage,
            CaseStage::Finalized
                | CaseStage::Archived
                | CaseStage::InsufficientEvidence
                | CaseStage::Accused
                | CaseStage::Lapsed
        ) {
            return Err("evidence intake closed".into());
        }
        if e.id.is_empty()
            || e.origin.is_empty()
            || e.reliability > 100
            || e.tick < c.opened
            || c.evidence.iter().any(|x| x.id == e.id)
        {
            return Err("invalid evidence".into());
        }
        c.evidence.push(e);
        c.evidence.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(())
    }
    pub fn transition(
        &mut self,
        id: &str,
        to: CaseStage,
        actor: OrganizationId,
        t: Tick,
    ) -> Result<(), String> {
        let c = self.cases.get(id).ok_or("unknown case")?;
        if t < c.stage_since || c.filings.last().is_some_and(|f| t < f.tick) {
            return Err("non-monotonic case tick".into());
        }
        if c.deadline.is_some_and(|deadline| t > deadline)
            && !matches!(to, CaseStage::Archived | CaseStage::Lapsed)
        {
            return Err("case deadline elapsed; only archival is allowed".into());
        }
        if to == CaseStage::Investigating
            && c.stage == CaseStage::Reported
            && !self.processing.contains(&id.to_owned())
            && self.processing.len() >= self.profile.investigation_capacity as usize
        {
            return Err("investigation processing capacity exhausted".into());
        }
        let competency = match (to, c.stage) {
            (CaseStage::Reported, CaseStage::Observed) => Competency::Investigate,
            (CaseStage::Investigating, CaseStage::Reported) => Competency::Investigate,
            (
                CaseStage::InsufficientEvidence | CaseStage::Archived,
                CaseStage::Investigating | CaseStage::Reported,
            ) => Competency::Investigate,
            (CaseStage::Accused, CaseStage::Investigating) => Competency::Prosecute,
            (CaseStage::Hearing, CaseStage::Accused) => Competency::Judge,
            (CaseStage::Hearing, CaseStage::Appeal) => Competency::Judge,
            (CaseStage::Appeal, CaseStage::Convicted | CaseStage::Acquitted) => Competency::Appeal,
            (
                CaseStage::Finalized,
                CaseStage::Convicted
                | CaseStage::Acquitted
                | CaseStage::Archived
                | CaseStage::InsufficientEvidence,
            ) => Competency::Judge,
            // Only a case nobody has decided lapses; a verdict is finalized.
            (
                CaseStage::Lapsed,
                CaseStage::Observed
                | CaseStage::Reported
                | CaseStage::Investigating
                | CaseStage::Accused
                | CaseStage::Hearing,
            ) if c.outcome.is_none() && !c.appeal_pending => Competency::Judge,
            _ => return Err("illegal lifecycle transition".into()),
        };
        self.authorize(actor, competency, &c.jurisdiction)?;
        if to == CaseStage::Accused && self.investigator_of(id).is_some_and(|row| t < row.until) {
            return Err("the investigation is not done".into());
        }
        if to == CaseStage::Accused
            && self.qualifying_evidence_at(id, t) < self.profile.minimum_evidence
        {
            return Err("insufficient admissible evidence".into());
        }
        if to == CaseStage::Finalized
            && c.outcome == Some(Finding::Guilty)
            && !self.burden_satisfied(id, t)
        {
            return Err("finalization burden not met".into());
        }
        if to == CaseStage::Hearing
            && c.stage == CaseStage::Appeal
            && t.get().saturating_sub(c.stage_since.get()) < self.profile.appeal_duration
        {
            return Err("appeal period has not elapsed".into());
        }
        let c = self.cases.get_mut(id).unwrap();
        if to == CaseStage::Investigating && !self.processing.contains(&id.to_owned()) {
            self.processing.push(id.to_owned());
            self.processing.sort();
        }
        if to == CaseStage::Appeal {
            c.appeal_pending = true;
        }
        c.stage = to;
        c.stage_since = t;
        c.filings.push(Filing {
            stage: to,
            authority: actor,
            tick: t,
            note: format!("transition:{to:?}"),
        });
        if matches!(
            to,
            CaseStage::Finalized
                | CaseStage::Archived
                | CaseStage::InsufficientEvidence
                | CaseStage::Accused
                | CaseStage::Lapsed
        ) {
            self.queue.retain(|x| x != id)
        }
        if matches!(
            to,
            CaseStage::Accused
                | CaseStage::InsufficientEvidence
                | CaseStage::Archived
                | CaseStage::Lapsed
        ) {
            self.processing.retain(|x| x != id);
            self.take_off(id, t);
        }
        let cost = match to {
            CaseStage::Investigating => Some(self.profile.investigation_cost),
            CaseStage::Hearing => Some(self.profile.hearing_cost),
            CaseStage::Appeal => Some(self.profile.appeal_cost),
            _ => None,
        };
        if let Some(cost) = cost.filter(|c| c.amount != Quantity::ZERO) {
            self.effects.push(JusticeEffect::CaseCostIntent {
                case_id: id.to_owned(),
                authority: actor,
                stage: to,
                resource: cost.resource,
                amount: cost.amount,
            });
        }
        if to == CaseStage::Lapsed {
            let subject = self.cases[id].subject;
            self.effects.push(JusticeEffect::CaseLapsed {
                case_id: id.to_owned(),
                subject,
                tick: t,
            });
        }
        self.history.push(format!("{id}:{to:?}:{}", t.get()));
        Ok(())
    }
    fn qualifying_evidence_at(&self, id: &str, now: Tick) -> u32 {
        self.cases
            .get(id)
            .map(|c| {
                c.evidence
                    .iter()
                    .filter(|e| {
                        e.allegation == c.allegation
                            && e.polarity == EvidencePolarity::Inculpatory
                            && e.accessible
                            && e.admissible
                            && e.reliability >= self.profile.minimum_reliability
                            && e.tick <= now
                            && now.get().saturating_sub(e.tick.get())
                                <= self.profile.maximum_evidence_age
                    })
                    .count() as u32
            })
            .unwrap_or(0)
    }
    pub fn record_finding(
        &mut self,
        id: &str,
        actor: OrganizationId,
        f: Finding,
        t: Tick,
    ) -> Result<(), String> {
        let c = self.cases.get(id).ok_or("unknown case")?;
        if c.stage != CaseStage::Hearing {
            return Err("case not at hearing".into());
        }
        self.authorize(actor, Competency::Judge, &c.jurisdiction)?;
        if t < c.stage_since
            || t.get().saturating_sub(c.stage_since.get()) < self.profile.hearing_duration
        {
            return Err("hearing duration has not elapsed".into());
        }
        if f == Finding::Guilty && !self.burden_satisfied(id, t) {
            return Err("profile burden not met".into());
        }
        let c = self.cases.get_mut(id).unwrap();
        c.stage = match f {
            Finding::Guilty => CaseStage::Convicted,
            Finding::Innocent => CaseStage::Acquitted,
        };
        c.stage_since = t;
        c.outcome = Some(f);
        c.filings.push(Filing {
            stage: c.stage,
            authority: actor,
            tick: t,
            note: "finding".into(),
        });
        c.appeal_pending = false;
        self.effects.push(JusticeEffect::LegalFinding {
            case_id: id.to_owned(),
            subject: c.subject,
            finding: f,
            tick: t,
            profile_version: self.profile.version,
        });
        self.history.push(format!("finding:{id}:{f:?}"));
        Ok(())
    }
    fn burden_satisfied(&self, id: &str, now: Tick) -> bool {
        let Some(case) = self.cases.get(id) else {
            return false;
        };
        let qualifying: Vec<_> = case
            .evidence
            .iter()
            .filter(|e| {
                e.allegation == case.allegation
                    && e.polarity != EvidencePolarity::Neutral
                    && e.accessible
                    && e.admissible
                    && e.tick <= now
                    && now.get().saturating_sub(e.tick.get()) <= self.profile.maximum_evidence_age
                    && e.reliability >= self.profile.minimum_reliability
            })
            .collect();
        let inculpatory: Vec<_> = qualifying
            .iter()
            .filter(|e| e.polarity == EvidencePolarity::Inculpatory)
            .collect();
        if inculpatory.len() < self.profile.minimum_evidence as usize {
            return false;
        }
        let guilt: u64 = inculpatory.iter().map(|e| u64::from(e.reliability)).sum();
        let defense: u64 = qualifying
            .iter()
            .filter(|e| e.polarity == EvidencePolarity::Exculpatory)
            .map(|e| u64::from(e.reliability))
            .sum();
        let average_guilt = guilt / inculpatory.len() as u64;
        match self.profile.decision {
            DecisionPolicy::HumanFindingRequired => true,
            DecisionPolicy::Preponderance => average_guilt >= 51 && guilt > defense,
            DecisionPolicy::ClearAndConvincing => {
                average_guilt >= 75
                    && u128::from(guilt) * 4 >= (u128::from(guilt) + u128::from(defense)) * 3
            }
        }
    }
    pub fn issue_order(
        &mut self,
        actor: OrganizationId,
        target: PersonId,
        action: OrderAction,
        jurisdiction: &str,
        t: Tick,
        expiry: Option<Tick>,
    ) -> Result<LegalOrder, String> {
        self.authorize(actor, Competency::IssueOrder, jurisdiction)?;
        if action == OrderAction::VirtualRestriction && !self.profile.virtual_restrictions_allowed {
            return Err("virtual restrictions disabled by legal profile".into());
        }
        if let Some(end) = expiry
            && end < t
        {
            return Err("expiry precedes issuance".into());
        }
        let next = self.next_order.checked_add(1).ok_or("order id overflow")?;
        let o = LegalOrder {
            id: self.next_order,
            issuer: actor,
            target,
            action,
            jurisdiction: jurisdiction.into(),
            issued: t,
            expiry,
            executed: false,
            executed_at: None,
            executor: None,
            virtual_only: action == OrderAction::VirtualRestriction,
            against: None,
        };
        self.orders.push(o.clone());
        self.next_order = next;
        self.history.push(format!("order_issued:{}", o.id));
        Ok(o)
    }
    /// Issue a seizure or dissolution order against `organization`, served
    /// on `target`.
    #[allow(clippy::too_many_arguments)]
    pub fn issue_order_against(
        &mut self,
        actor: OrganizationId,
        organization: OrganizationId,
        target: PersonId,
        action: OrderAction,
        jurisdiction: &str,
        t: Tick,
        expiry: Option<Tick>,
    ) -> Result<LegalOrder, String> {
        if !matches!(action, OrderAction::Seizure | OrderAction::Dissolution) {
            return Err("this order cannot name an organization".into());
        }
        let issued = self.issue_order(actor, target, action, jurisdiction, t, expiry)?;
        let order = self
            .orders
            .iter_mut()
            .find(|order| order.id == issued.id)
            .ok_or("issued order missing")?;
        order.against = Some(organization);
        Ok(order.clone())
    }
    pub fn confirm_execution(
        &mut self,
        o: &LegalOrder,
        executor: OrganizationId,
        c: ExecutionConfirmation,
        tick: Tick,
        capability: Option<&CapabilityConfirmation>,
    ) -> Result<JusticeEffect, String> {
        if c != ExecutionConfirmation::Confirmed {
            return Err("execution not confirmed".into());
        }
        let current = self
            .orders
            .iter()
            .find(|x| x.id == o.id)
            .ok_or("unknown order")?;
        if current != o {
            return Err("receipt does not match canonical order".into());
        }
        if tick < current.issued || current.expiry.is_some_and(|expiry| tick > expiry) {
            return Err("order not currently executable".into());
        }
        self.authorize(executor, Competency::ExecuteOrder, &current.jurisdiction)?;
        if current.executed {
            return Err("already executed".into());
        }
        let effect = match current.action {
            OrderAction::Custody
            | OrderAction::Seizure
            | OrderAction::Protection
            | OrderAction::Death
            | OrderAction::Exile
            | OrderAction::Servitude
            | OrderAction::Dissolution => {
                let cap = capability.ok_or("physical custody capability confirmation required")?;
                if cap.order_id != o.id
                    || cap.target != o.target
                    || cap.action != current.action
                    || cap.observed_at > tick
                    || tick.get().saturating_sub(cap.observed_at.get())
                        > self.profile.maximum_capability_age
                {
                    return Err("physical custody capability unavailable or mismatched".into());
                }
                if current.action == OrderAction::Custody {
                    JusticeEffect::PhysicalCustodyIntent {
                        order_id: o.id,
                        subject: o.target,
                        proof_id: cap.proof_id.clone(),
                    }
                } else {
                    JusticeEffect::OtherOrderExecuted {
                        order_id: o.id,
                        subject: o.target,
                        action: current.action,
                        proof_id: cap.proof_id.clone(),
                    }
                }
            }
            OrderAction::VirtualRestriction => {
                if !current.virtual_only || !self.profile.virtual_restrictions_allowed {
                    return Err("virtual restriction not authorized".into());
                }
                JusticeEffect::VirtualRestriction {
                    order_id: o.id,
                    subject: o.target,
                    expiry: o.expiry,
                }
            }
        };
        let current = self
            .orders
            .iter_mut()
            .find(|x| x.id == o.id)
            .expect("canonical order checked");
        current.executed = true;
        current.executed_at = Some(tick);
        current.executor = Some(executor);
        self.effects.push(effect.clone());
        self.history.push(format!("order_executed:{}", o.id));
        Ok(effect)
    }
    pub fn set_reputation(&mut self, p: PersonId, value: i32) -> Result<(), String> {
        if !(-100..=100).contains(&value) {
            return Err("reputation out of bounds".into());
        }
        self.reputation.insert(p, value);
        Ok(())
    }
    pub fn open_conflict(&mut self, request: OpenConflictRequest) -> Result<(), String> {
        let OpenConflictRequest {
            id,
            first,
            second,
            kind,
            jurisdiction,
            actor,
            tick,
        } = request;
        if id.is_empty()
            || first == second
            || jurisdiction.is_empty()
            || self.conflicts.contains_key(&id)
            || (actor != first && actor != second)
        {
            return Err("invalid conflict identity/parties".into());
        }
        self.authorize(actor, Competency::ResolveConflict, &jurisdiction)?;
        self.conflicts.insert(
            id.clone(),
            StrategicConflict {
                id: id.clone(),
                first,
                second,
                kind,
                jurisdiction,
                opened: tick,
                resolved_at: None,
                outcome: None,
                history: vec![format!("opened:{}", tick.get())],
            },
        );
        self.history.push(format!("conflict_opened:{id}"));
        Ok(())
    }
    pub fn resolve_conflict(
        &mut self,
        id: &str,
        actor: OrganizationId,
        first_power: u64,
        second_power: u64,
        tick: Tick,
    ) -> Result<ConflictResolution, String> {
        let c = self.conflicts.get(id).ok_or("unknown conflict")?;
        if c.resolved_at.is_some() || tick < c.opened || (actor != c.first && actor != c.second) {
            return Err("conflict not resolvable".into());
        }
        self.authorize(actor, Competency::ResolveConflict, &c.jurisdiction)?;
        let outcome = match first_power.cmp(&second_power) {
            std::cmp::Ordering::Greater => ConflictOutcome::FirstPrevails,
            std::cmp::Ordering::Less => ConflictOutcome::SecondPrevails,
            std::cmp::Ordering::Equal => ConflictOutcome::Stalemate,
        };
        let scaled = |power: u64| -> Result<Quantity, String> {
            let raw = i128::from(self.profile.conflict_cost_per_power.scaled())
                .checked_mul(i128::from(power))
                .ok_or("conflict cost overflow")?;
            Quantity::from_scaled(i64::try_from(raw / 1_000).map_err(|_| "conflict cost overflow")?)
                .ok_or_else(|| "conflict cost overflow".into())
        };
        let cost = StrategicCost {
            first: scaled(first_power)?,
            second: scaled(second_power)?,
        };
        let capability_required = c.kind == ConflictType::Armed;
        let c = self.conflicts.get_mut(id).expect("conflict validated");
        c.outcome = Some(outcome);
        c.resolved_at = Some(tick);
        c.history
            .push(format!("resolved:{}:{outcome:?}", tick.get()));
        self.history
            .push(format!("conflict_resolved:{id}:{outcome:?}"));
        Ok(ConflictResolution {
            outcome,
            cost,
            capability_required,
        })
    }
}
