//! Deterministic individual state, needs, perception, and costed action intents.
//!
//! Resource payment is deliberately outside this module. A World/orchestrator must
//! atomically settle every `CostedIntent.costs` entry with the economy, then pass a
//! matching `PaymentProof` to `apply_effect`; doing both in one world transaction is
//! the integration hook that prevents unpaid relief. This module never mints stock.
use std::collections::{BTreeMap, BTreeSet};

use fde_types::{LocationId, OrganizationId, PersonId, Quantity, ResourceId, Tick};
use serde::{Deserialize, Deserializer, Serialize, de::Error as _};

pub const NEED_MAX: u16 = 100;
pub const MAX_ACTION_ID: u64 = u64::MAX;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Need {
    Satiety,
    Energy,
    Safety,
    Sociability,
    Comfort,
    Wellbeing,
}
impl Need {
    pub const ALL: [Self; 6] = [
        Self::Satiety,
        Self::Energy,
        Self::Safety,
        Self::Sociability,
        Self::Comfort,
        Self::Wellbeing,
    ];
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(try_from = "u16", into = "u16")]
pub struct NeedValue(u16);
impl TryFrom<u16> for NeedValue {
    type Error = &'static str;
    fn try_from(value: u16) -> Result<Self, Self::Error> {
        (value <= NEED_MAX)
            .then_some(Self(value))
            .ok_or("need value exceeds 100")
    }
}
impl From<NeedValue> for u16 {
    fn from(value: NeedValue) -> Self {
        value.0
    }
}
impl NeedValue {
    pub const FULL: Self = Self(100);
    pub const fn get(self) -> u16 {
        self.0
    }
    pub fn new(value: u16) -> Result<Self, PeopleError> {
        (value <= NEED_MAX)
            .then_some(Self(value))
            .ok_or(PeopleError::InvalidNeed)
    }
    fn adjust(self, delta: i32) -> Self {
        Self((i32::from(self.0) + delta).clamp(0, 100) as u16)
    }
}
impl Default for NeedValue {
    fn default() -> Self {
        Self::FULL
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NeedMapping {
    NativeObserved,
    #[default]
    Synthetic,
    Aggregate,
    Unsupported,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Health {
    #[default]
    Healthy,
    Injured(u16),
    Critical(u16),
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LifeState {
    #[default]
    Alive,
    Dead {
        at: Tick,
    },
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LegalStatus {
    #[default]
    Free,
    Detained {
        since: Tick,
    },
    Convicted {
        at: Tick,
    },
    Acquitted {
        at: Tick,
    },
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Relations {
    pub membership: Option<OrganizationId>,
    pub employment: Option<OrganizationId>,
    pub residence: Option<LocationId>,
    pub protection: Option<OrganizationId>,
    pub supplied_by: Vec<OrganizationId>,
    /// What this person makes of other people, where it is anything.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub regard: BTreeMap<PersonId, Regard>,
    /// Organizations they belong to besides the main one, past ones kept.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub affiliations: Vec<Affiliation>,
    /// What they feel for the main organization, 0 to 100; full unless
    /// something moved it.
    #[serde(default = "full_loyalty", skip_serializing_if = "is_full_loyalty")]
    pub loyalty: u8,
    /// How loyal to the main organization each observer takes them to be,
    /// where that is not the ordinary full.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub seen: BTreeMap<PersonId, u8>,
}

pub const FULL_LOYALTY: u8 = 100;
fn full_loyalty() -> u8 {
    FULL_LOYALTY
}
fn is_full_loyalty(value: &u8) -> bool {
    *value == FULL_LOYALTY
}

impl Default for Relations {
    fn default() -> Self {
        Self {
            membership: None,
            employment: None,
            residence: None,
            protection: None,
            supplied_by: Vec::new(),
            regard: BTreeMap::new(),
            affiliations: Vec::new(),
            loyalty: FULL_LOYALTY,
            seen: BTreeMap::new(),
        }
    }
}

/// A membership besides the main one. Open, or secret and known only to
/// the people named. Ended, it stays on record.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Affiliation {
    pub organization: OrganizationId,
    pub since: Tick,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<Tick>,
    #[serde(default)]
    pub secret: bool,
    /// What they feel for it, 0 to 100.
    pub loyalty: u8,
    /// Who found the secret out, and when.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub known_to: BTreeMap<PersonId, Tick>,
}

/// What one person makes of another, each from 0 to 100.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Regard {
    #[serde(default)]
    pub trust: i16,
    #[serde(default)]
    pub hostility: i16,
}
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct ReferenceSummary {
    pub organizations: BTreeSet<OrganizationId>,
    pub locations: BTreeSet<LocationId>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct Traits {
    pub risk_aversion: i16,
    pub altruism: i16,
    pub discipline: i16,
    pub opportunism: i16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct NeedRelief {
    pub satiety: i16,
    pub energy: i16,
    pub safety: i16,
    pub sociability: i16,
    pub comfort: i16,
    pub wellbeing: i16,
}
impl NeedRelief {
    pub const ZERO: Self = Self {
        satiety: 0,
        energy: 0,
        safety: 0,
        sociability: 0,
        comfort: 0,
        wellbeing: 0,
    };
    pub const fn one(need: Need, value: i16) -> Self {
        match need {
            Need::Satiety => Self {
                satiety: value,
                ..Self::ZERO
            },
            Need::Energy => Self {
                energy: value,
                ..Self::ZERO
            },
            Need::Safety => Self {
                safety: value,
                ..Self::ZERO
            },
            Need::Sociability => Self {
                sociability: value,
                ..Self::ZERO
            },
            Need::Comfort => Self {
                comfort: value,
                ..Self::ZERO
            },
            Need::Wellbeing => Self {
                wellbeing: value,
                ..Self::ZERO
            },
        }
    }
    fn get(self, n: Need) -> i16 {
        match n {
            Need::Satiety => self.satiety,
            Need::Energy => self.energy,
            Need::Safety => self.safety,
            Need::Sociability => self.sociability,
            Need::Comfort => self.comfort,
            Need::Wellbeing => self.wellbeing,
        }
    }
    /// The relief this template grants to one need.
    pub fn amount(self, need: Need) -> i16 {
        self.get(need)
    }
    fn valid(self) -> bool {
        Need::ALL
            .into_iter()
            .all(|n| (-100..=100).contains(&self.get(n)))
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct NeedConfig {
    pub version: u32,
    pub base_decay: BTreeMap<Need, u16>,
    pub activity_decay: BTreeMap<ActivityKind, BTreeMap<Need, u16>>,
}
impl Default for NeedConfig {
    fn default() -> Self {
        let mut base_decay = BTreeMap::new();
        for n in Need::ALL {
            base_decay.insert(n, 1);
        }
        Self {
            version: 1,
            base_decay,
            activity_decay: BTreeMap::new(),
        }
    }
}
impl NeedConfig {
    pub fn validate(&self) -> Result<(), PeopleError> {
        if self.version != 1
            || self.base_decay.values().any(|v| *v > 100)
            || self.base_decay.len() != 6
            || self
                .activity_decay
                .values()
                .any(|m| m.values().any(|v| *v > 100))
        {
            return Err(PeopleError::InvalidConfig);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivityKind {
    Idle,
    Working,
    Sleeping,
    Traveling,
    Socializing,
    Sheltered,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Activity {
    pub kind: ActionKind,
    pub physical: bool,
    pub started: Tick,
    pub remaining: u32,
    pub reservation: Option<ReservationRef>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ActivityProgress {
    Idle,
    Ongoing {
        remaining: u32,
    },
    Completed {
        kind: ActionKind,
        reservation: Option<ReservationRef>,
    },
}
impl Activity {
    pub fn physical(
        kind: ActionKind,
        duration: u32,
        started: Tick,
        reservation: Option<ReservationRef>,
    ) -> Self {
        Self {
            kind,
            physical: true,
            started,
            remaining: duration,
            reservation,
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivityInterruptionReason {
    Custody,
    ServiceUnavailable,
    ResourceLost(ResourceId),
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivityEventKind {
    Started,
    Progressed,
    Interrupted(ActivityInterruptionReason),
    Resumed,
    Completed,
    Cancelled,
    TerminalDeath,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ActivityEvent {
    pub tick: Tick,
    pub action: ActionKind,
    pub remaining: u32,
    pub kind: ActivityEventKind,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SuspendedActivity {
    pub activity: Activity,
    pub interrupted_at: Tick,
    pub reason: ActivityInterruptionReason,
    pub renewed_reservation: Option<ReservationRef>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub struct ReservationRef {
    pub owner: OrganizationId,
    pub resource: ResourceId,
    pub token: u64,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Commitment {
    pub id: u64,
    pub value: i16,
    pub active: bool,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ScheduleWindow {
    pub start_tick: u64,
    pub end_tick: u64,
    pub priority: i16,
    pub preferred: ActionKind,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ReputationRecord {
    pub score: i16,
    pub source: PersonId,
    pub confidence: u8,
    pub cause: ReputationCause,
    pub tick: Tick,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReputationCause {
    Allegation,
    Evidence,
    Conviction,
    Acquittal,
    Desmoralization,
    Support,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ReputationChange {
    pub audience: OrganizationId,
    pub delta: i16,
    pub cause: ReputationCause,
    pub source: PersonId,
    pub confidence: u8,
    pub tick: Tick,
}
impl ReputationChange {
    pub fn new(
        audience: OrganizationId,
        delta: i16,
        cause: ReputationCause,
        source: PersonId,
        confidence: u8,
        tick: Tick,
    ) -> Self {
        Self {
            audience,
            delta,
            cause,
            source,
            confidence,
            tick,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ReputationEvent {
    pub audience: OrganizationId,
    pub before: i16,
    pub after: i16,
    pub source: PersonId,
    pub confidence: u8,
    pub cause: ReputationCause,
    pub tick: Tick,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SocialStanding {
    pub trust: i16,
    pub fear: i16,
    pub source: PersonId,
    pub confidence: u8,
    pub cause: ReputationCause,
    pub tick: Tick,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SocialChange {
    pub audience: OrganizationId,
    pub trust_delta: i16,
    pub fear_delta: i16,
    pub source: PersonId,
    pub confidence: u8,
    pub cause: ReputationCause,
    pub tick: Tick,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StatusEvent {
    pub at: Tick,
    pub status: LegalStatus,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum FactValue {
    Risk(u16),
    Price(i64),
    JobAvailable(bool),
    SupplierReputation(i16),
    Availability(bool),
    Text(String),
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct WorldFact {
    pub subject: String,
    pub value: FactValue,
    pub observed_at: Tick,
    pub expires_at: Option<Tick>,
    pub scope: BeliefScope,
}
impl WorldFact {
    pub fn new(
        subject: impl Into<String>,
        value: FactValue,
        observed_at: Tick,
        expires_at: Option<Tick>,
    ) -> Result<Self, PeopleError> {
        let x = Self {
            subject: subject.into(),
            value,
            observed_at,
            expires_at,
            scope: BeliefScope::Global,
        };
        x.validate()?;
        Ok(x)
    }
    fn validate(&self) -> Result<(), PeopleError> {
        if self.subject.is_empty() || self.expires_at.is_some_and(|e| e < self.observed_at) {
            Err(PeopleError::InvalidBelief)
        } else {
            Ok(())
        }
    }
}
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind", content = "location")]
pub enum BeliefScope {
    Global,
    Local(LocationId),
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Belief {
    pub subject: String,
    pub value: FactValue,
    pub source: Option<PersonId>,
    pub reliability: u8,
    pub observed_at: Tick,
    pub expires_at: Option<Tick>,
    pub scope: BeliefScope,
}
impl Belief {
    pub fn new(
        subject: impl Into<String>,
        value: FactValue,
        source: Option<PersonId>,
        reliability: u8,
        observed_at: Tick,
        expires_at: Option<Tick>,
        scope: BeliefScope,
    ) -> Result<Self, PeopleError> {
        let b = Self {
            subject: subject.into(),
            value,
            source,
            reliability,
            observed_at,
            expires_at,
            scope,
        };
        b.validate()?;
        Ok(b)
    }
    fn validate(&self) -> Result<(), PeopleError> {
        if self.subject.is_empty()
            || self.reliability > 100
            || matches!(self.value, FactValue::Risk(value) if value > 100)
            || matches!(self.value, FactValue::Price(value) if value < 0)
            || matches!(self.value, FactValue::SupplierReputation(value) if !(-100..=100).contains(&value))
            || self.expires_at.is_some_and(|e| e < self.observed_at)
        {
            Err(PeopleError::InvalidBelief)
        } else {
            Ok(())
        }
    }
    fn live(&self, now: Tick) -> bool {
        self.observed_at <= now && self.expires_at.is_none_or(|e| now <= e)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionKind {
    Eat,
    PurchaseFood,
    Work,
    Rest,
    SeekSafety,
    Socialize,
    ShareInformation,
    Comfort,
    Wellbeing,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionCapability {
    Route,
    Employer,
    Supplier,
    Shelter,
    SocialContact,
    HealthService,
    FoodSource,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ActionTemplate {
    pub action_id: u64,
    pub kind: ActionKind,
    pub relief: NeedRelief,
    pub costs: Vec<ActionCost>,
    pub payouts: Vec<PaymentFlow>,
    pub duration: u32,
    pub economic_value: i32,
    pub affinity: i32,
    pub perceived_risk: u16,
    pub principle_penalty: u16,
    pub requires_freedom: bool,
    pub required_capabilities: Vec<ActionCapability>,
    pub required_skill: Option<(String, u16)>,
    pub belief_subject: Option<String>,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ActionTemplateConfig {
    pub version: u32,
    pub templates: Vec<ActionTemplate>,
}
impl ActionTemplateConfig {
    pub fn validate(&self) -> Result<(), PeopleError> {
        if self.version != 1 {
            return Err(PeopleError::InvalidConfig);
        }
        let mut ids = std::collections::BTreeSet::new();
        for t in &self.templates {
            if !ids.insert(t.action_id)
                || t.duration == 0
                || !t.relief.valid()
                || t.perceived_risk > 100
                || t.principle_penalty > 100
                || !action_relief_allowed(t.kind, t.relief)
                || !action_settlement_valid(t.kind, &t.costs, &t.payouts)
                || t.required_skill
                    .as_ref()
                    .is_some_and(|(skill, _)| skill.trim().is_empty())
                || t.required_capabilities
                    .iter()
                    .collect::<std::collections::BTreeSet<_>>()
                    .len()
                    != t.required_capabilities.len()
            {
                return Err(PeopleError::InvalidConfig);
            }
        }
        Ok(())
    }
}
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct DecisionContext {
    /// How many ticks past due and grace the actor's latest debt is.
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub debt_late_ticks: u64,
    pub available_by_resource: BTreeMap<ResourceId, Quantity>,
    pub payout_available: BTreeMap<OrganizationId, BTreeMap<ResourceId, Quantity>>,
    pub capabilities: Vec<ActionCapability>,
    pub skills: BTreeMap<String, u16>,
    pub location: Option<LocationId>,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CandidateGeneration {
    pub candidates: Vec<ActionCandidate>,
    pub rejected: Vec<RejectedCandidate>,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ActionCost {
    pub resource: ResourceId,
    pub amount: Quantity,
}
/// A reward transfer request (for example wages) that the World must settle before commit.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct PaymentFlow {
    pub payer: OrganizationId,
    pub resource: ResourceId,
    pub amount: Quantity,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CostedIntent {
    pub intent_id: IntentId,
    pub action_id: u64,
    pub actor: PersonId,
    pub kind: ActionKind,
    pub costs: Vec<ActionCost>,
    pub payouts: Vec<PaymentFlow>,
    pub relief: NeedRelief,
    pub duration: u32,
    pub requires_freedom: bool,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub struct IntentId {
    pub actor: PersonId,
    pub tick: Tick,
    pub action_id: u64,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum PaymentProof {
    Paid {
        intent_id: IntentId,
        transaction_id: u64,
        costs: Vec<ActionCost>,
        payouts: Vec<PaymentFlow>,
    },
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ActionCandidate {
    pub action_id: u64,
    pub kind: ActionKind,
    pub relief: NeedRelief,
    pub costs: Vec<ActionCost>,
    pub payouts: Vec<PaymentFlow>,
    /// Immutable feasibility snapshot keyed by resource, never a cross-resource total.
    pub available: BTreeMap<ResourceId, Quantity>,
    pub payout_available: BTreeMap<OrganizationId, BTreeMap<ResourceId, Quantity>>,
    /// How many ticks past due and grace the actor's latest debt is.
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub debt_late_ticks: u64,
    pub economic_value: i32,
    pub commitment: i32,
    pub affinity: i32,
    pub perceived_risk: u16,
    pub principle_penalty: u16,
    pub duration: u32,
    pub requires_freedom: bool,
    pub belief_subject: Option<String>,
    pub schedule_priority: i16,
}
impl ActionCandidate {
    /// Whether what the candidate was told is available covers its costs,
    /// summed by resource, and its payouts, summed by payer and resource.
    /// No score enters.
    pub fn within_budget(&self) -> bool {
        self.costs_by_resource()
            .is_some_and(|costs| self.budget_covers(&costs))
    }

    /// The costs summed by resource; `None` where a sum overflows.
    fn costs_by_resource(&self) -> Option<BTreeMap<ResourceId, i64>> {
        let mut cost_by_resource = BTreeMap::<ResourceId, i64>::new();
        for item in &self.costs {
            let old = cost_by_resource.get(&item.resource).copied().unwrap_or(0);
            cost_by_resource.insert(item.resource, old.checked_add(item.amount.scaled())?);
        }
        Some(cost_by_resource)
    }

    fn budget_covers(&self, cost_by_resource: &BTreeMap<ResourceId, i64>) -> bool {
        cost_by_resource.iter().all(|(resource, cost)| {
            self.available
                .get(resource)
                .is_some_and(|amount| amount.scaled() >= *cost)
        }) && payouts_feasible(&self.payouts, &self.payout_available)
    }

    pub fn new(action_id: u64, kind: ActionKind) -> Self {
        Self {
            action_id,
            kind,
            relief: NeedRelief::ZERO,
            costs: Vec::new(),
            payouts: Vec::new(),
            available: BTreeMap::new(),
            payout_available: BTreeMap::new(),
            debt_late_ticks: 0,
            economic_value: 0,
            commitment: 0,
            affinity: 0,
            perceived_risk: 0,
            principle_penalty: 0,
            duration: 1,
            requires_freedom: true,
            belief_subject: None,
            schedule_priority: 0,
        }
    }
    pub fn with_relief(mut self, relief: NeedRelief) -> Self {
        self.relief = relief;
        self
    }
    pub fn with_cost(mut self, cost: Quantity) -> Self {
        self.costs = vec![ActionCost {
            resource: ResourceId(0),
            amount: cost,
        }];
        self
    }
    pub fn with_budget(mut self, resource: ResourceId, budget: Quantity) -> Self {
        self.available.insert(resource, budget);
        self
    }
    pub fn with_payout(mut self, payout: PaymentFlow) -> Self {
        self.payouts.push(payout);
        self
    }
    pub fn with_payout_budget(
        mut self,
        payer: OrganizationId,
        resource: ResourceId,
        amount: Quantity,
    ) -> Self {
        self.payout_available
            .entry(payer)
            .or_default()
            .insert(resource, amount);
        self
    }
}
fn is_zero_u64(value: &u64) -> bool {
    *value == 0
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct DecisionInput {
    pub tick: Tick,
    pub candidates: Vec<ActionCandidate>,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct DecisionWeights {
    pub need: i32,
    pub economic: i32,
    pub commitment: i32,
    pub affinity: i32,
    pub cost: i32,
    pub risk: i32,
    pub principles: i32,
    /// Converts each resource's fixed-point amount into comparable utility units.
    pub resource_cost: BTreeMap<ResourceId, i32>,
    /// How an actor's own holding of one resource eases earning and
    /// spending. Omitted while undeclared.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wealth: Option<WealthRule>,
    /// How a debt past due presses on earning and spending. Omitted while
    /// undeclared.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub debt: Option<DebtRule>,
}

/// While the actor has a debt past due, the pull of paid work rises by up to
/// `earning_boost_percent` and the weight of optional spending (comfort,
/// wellbeing, socializing) by up to `spending_penalty_percent`, linearly in
/// how late the debt is, reaching the full effect at `full_after_ticks`.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DebtRule {
    pub full_after_ticks: u64,
    pub earning_boost_percent: u16,
    pub spending_penalty_percent: u16,
}

impl DebtRule {
    fn is_valid(&self) -> bool {
        self.full_after_ticks > 0
            && self.earning_boost_percent <= 1_000
            && self.spending_penalty_percent <= 1_000
    }

    /// `amount` raised by `percent` in proportion to the delay. Exact
    /// integer arithmetic, rounded toward zero.
    fn pressed(&self, amount: i64, late: u64, percent: u16) -> Option<i64> {
        let full = i128::from(self.full_after_ticks);
        let late = i128::from(late).min(full);
        let whole = full.checked_mul(100)?;
        let raised = whole.checked_add(late.checked_mul(i128::from(percent))?)?;
        i64::try_from(i128::from(amount).checked_mul(raised)? / whole).ok()
    }
}

/// As the actor's known holding of `resource` rises from nothing to
/// `comfortable`, the pull of being paid in it falls by up to
/// `earning_relief_percent` and the weight of paying in it falls by up to
/// `cost_relief_percent`, linearly. An unknown holding changes nothing.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WealthRule {
    pub resource: ResourceId,
    pub comfortable: Quantity,
    pub earning_relief_percent: u8,
    pub cost_relief_percent: u8,
}

impl WealthRule {
    fn is_valid(&self) -> bool {
        self.comfortable > Quantity::ZERO
            && self.earning_relief_percent <= 100
            && self.cost_relief_percent <= 100
    }

    /// `amount` eased by `relief_percent` in proportion to how full the
    /// holding is. Exact integer arithmetic, rounded toward zero.
    fn eased(&self, amount: i64, held: Quantity, relief_percent: u8) -> Option<i64> {
        let comfortable = i128::from(self.comfortable.scaled());
        let held = i128::from(held.scaled()).clamp(0, comfortable);
        let whole = comfortable.checked_mul(100)?;
        let kept = whole.checked_sub(held.checked_mul(i128::from(relief_percent))?)?;
        i64::try_from(i128::from(amount).checked_mul(kept)? / whole).ok()
    }
}
impl Default for DecisionWeights {
    fn default() -> Self {
        Self {
            need: 10,
            economic: 1,
            commitment: 1,
            affinity: 1,
            cost: 1,
            risk: 1,
            principles: 1,
            resource_cost: BTreeMap::new(),
            wealth: None,
            debt: None,
        }
    }
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct DecisionConfig {
    pub version: u32,
    pub weights: DecisionWeights,
}
impl Default for DecisionConfig {
    fn default() -> Self {
        Self {
            version: 1,
            weights: DecisionWeights::default(),
        }
    }
}
impl DecisionConfig {
    pub fn validate(&self) -> Result<(), PeopleError> {
        let w = &self.weights;
        if self.version != 1
            || [
                w.need,
                w.economic,
                w.commitment,
                w.affinity,
                w.cost,
                w.risk,
                w.principles,
            ]
            .into_iter()
            .any(|x| x.unsigned_abs() > 10_000)
            || w.resource_cost.values().any(|v| !(0..=10_000).contains(v))
            || w.wealth.is_some_and(|rule| !rule.is_valid())
            || w.debt.is_some_and(|rule| !rule.is_valid())
        {
            Err(PeopleError::InvalidConfig)
        } else {
            Ok(())
        }
    }
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CandidateScore {
    pub action_id: u64,
    pub score: i64,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct RejectedCandidate {
    pub action_id: u64,
    pub reason: RejectionReason,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RejectionReason {
    OverBudget,
    InvalidCandidate,
    Custody,
    MissingCapability,
    MissingSkill,
    UnknownBelief,
    ExpiredBelief,
    KnownUnavailable,
    NeedExternallyManaged,
    Injured,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Decision {
    pub selected: Option<CostedIntent>,
    pub scores: Vec<CandidateScore>,
    pub rejected: Vec<RejectedCandidate>,
    pub weights: DecisionWeights,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Individual {
    pub id: PersonId,
    pub name: String,
    pub traits: Traits,
    pub health: Health,
    pub life: LifeState,
    pub legal_status: LegalStatus,
    pub needs: BTreeMap<Need, NeedValue>,
    pub mappings: BTreeMap<Need, NeedMapping>,
    pub relations: Relations,
    pub beliefs: BTreeMap<String, Belief>,
    pub reputation_by_audience: BTreeMap<OrganizationId, ReputationRecord>,
    pub social_by_audience: BTreeMap<OrganizationId, SocialStanding>,
    pub activity: Option<Activity>,
    pub suspended_activity: Option<SuspendedActivity>,
    pub activity_history: Vec<ActivityEvent>,
    pub commitments: Vec<Commitment>,
    pub schedule: Vec<ScheduleWindow>,
    pub history: Vec<StatusEvent>,
    pub reputation_history: Vec<ReputationEvent>,
    pub committed_intents: Vec<CommittedIntent>,
    pub native_need_observed_at: BTreeMap<Need, Tick>,
    pub aggregate_need_observed_at: BTreeMap<Need, Tick>,
    pub desertion_history: Vec<Tick>,
    pub last_need_update: Option<Tick>,
    pub last_event_tick: Option<Tick>,
    /// The tick an injury heals at. While set, the person does no work.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub injured_until: Option<Tick>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub struct CommittedIntent {
    pub id: IntentId,
    pub transaction_id: u64,
}
#[derive(Deserialize)]
struct IndividualWire {
    id: PersonId,
    name: String,
    traits: Traits,
    health: Health,
    life: LifeState,
    legal_status: LegalStatus,
    needs: BTreeMap<Need, NeedValue>,
    mappings: BTreeMap<Need, NeedMapping>,
    relations: Relations,
    beliefs: BTreeMap<String, Belief>,
    reputation_by_audience: BTreeMap<OrganizationId, ReputationRecord>,
    social_by_audience: BTreeMap<OrganizationId, SocialStanding>,
    activity: Option<Activity>,
    suspended_activity: Option<SuspendedActivity>,
    activity_history: Vec<ActivityEvent>,
    commitments: Vec<Commitment>,
    schedule: Vec<ScheduleWindow>,
    history: Vec<StatusEvent>,
    reputation_history: Vec<ReputationEvent>,
    committed_intents: Vec<CommittedIntent>,
    native_need_observed_at: BTreeMap<Need, Tick>,
    aggregate_need_observed_at: BTreeMap<Need, Tick>,
    desertion_history: Vec<Tick>,
    last_need_update: Option<Tick>,
    last_event_tick: Option<Tick>,
    #[serde(default)]
    injured_until: Option<Tick>,
}
impl<'de> Deserialize<'de> for Individual {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let w = IndividualWire::deserialize(deserializer)?;
        let value = Self {
            id: w.id,
            name: w.name,
            traits: w.traits,
            health: w.health,
            life: w.life,
            legal_status: w.legal_status,
            needs: w.needs,
            mappings: w.mappings,
            relations: w.relations,
            beliefs: w.beliefs,
            reputation_by_audience: w.reputation_by_audience,
            social_by_audience: w.social_by_audience,
            activity: w.activity,
            suspended_activity: w.suspended_activity,
            activity_history: w.activity_history,
            commitments: w.commitments,
            schedule: w.schedule,
            history: w.history,
            reputation_history: w.reputation_history,
            committed_intents: w.committed_intents,
            native_need_observed_at: w.native_need_observed_at,
            aggregate_need_observed_at: w.aggregate_need_observed_at,
            desertion_history: w.desertion_history,
            last_need_update: w.last_need_update,
            last_event_tick: w.last_event_tick,
            injured_until: w.injured_until,
        };
        value
            .validate()
            .map_err(|error| D::Error::custom(format!("invalid individual: {error:?}")))?;
        Ok(value)
    }
}
impl Individual {
    pub fn new(id: PersonId, name: impl Into<String>) -> Self {
        let mut needs = BTreeMap::new();
        let mut mappings = BTreeMap::new();
        for n in Need::ALL {
            needs.insert(n, NeedValue::FULL);
            mappings.insert(n, NeedMapping::Synthetic);
        }
        Self {
            id,
            name: name.into(),
            traits: Traits::default(),
            health: Health::default(),
            life: LifeState::Alive,
            legal_status: LegalStatus::Free,
            needs,
            mappings,
            relations: Relations::default(),
            beliefs: BTreeMap::new(),
            reputation_by_audience: BTreeMap::new(),
            social_by_audience: BTreeMap::new(),
            activity: None,
            suspended_activity: None,
            activity_history: Vec::new(),
            commitments: Vec::new(),
            schedule: Vec::new(),
            history: Vec::new(),
            reputation_history: Vec::new(),
            committed_intents: Vec::new(),
            native_need_observed_at: BTreeMap::new(),
            aggregate_need_observed_at: BTreeMap::new(),
            desertion_history: Vec::new(),
            last_need_update: None,
            last_event_tick: None,
            injured_until: None,
        }
    }
    pub fn validate(&self) -> Result<(), PeopleError> {
        if self.name.trim().is_empty()
            || self.needs.len() != 6
            || Need::ALL
                .into_iter()
                .any(|n| !self.needs.contains_key(&n) || !self.mappings.contains_key(&n))
            || self
                .beliefs
                .iter()
                .any(|(k, b)| k != &b.subject || b.validate().is_err())
            || self
                .schedule
                .iter()
                .any(|w| w.end_tick < w.start_tick || w.end_tick >= 24)
            || self.activity.as_ref().is_some_and(|a| a.remaining == 0)
            || self
                .schedule
                .iter()
                .any(|w| !(-100..=100).contains(&w.priority))
            || self.commitments.windows(2).any(|w| w[0].id >= w[1].id)
            || self
                .commitments
                .iter()
                .any(|c| !(-100..=100).contains(&c.value))
            || {
                self.committed_intents
                    .windows(2)
                    .any(|w| w[0].id >= w[1].id)
                    || self.committed_intents.iter().any(|x| x.transaction_id == 0)
                    || self.committed_intents.iter().any(|x| x.id.actor != self.id)
            }
            || self.relations.supplied_by.windows(2).any(|w| w[0] >= w[1])
            || self
                .native_need_observed_at
                .keys()
                .any(|n| self.mappings.get(n) != Some(&NeedMapping::NativeObserved))
            || self
                .aggregate_need_observed_at
                .keys()
                .any(|n| self.mappings.get(n) != Some(&NeedMapping::Aggregate))
            || self.reputation_history.iter().any(|r| {
                !(-100..=100).contains(&r.before)
                    || !(-100..=100).contains(&r.after)
                    || r.confidence > 100
            })
            || self.history.windows(2).any(|w| w[0].at > w[1].at)
            || self
                .reputation_history
                .windows(2)
                .any(|w| w[0].tick > w[1].tick)
            || (matches!(self.legal_status, LegalStatus::Detained { .. })
                && self.activity.as_ref().is_some_and(|a| a.physical))
            || self
                .reputation_by_audience
                .values()
                .any(|r| !(-100..=100).contains(&r.score) || r.confidence > 100)
            || self.social_by_audience.values().any(|r| {
                !(-100..=100).contains(&r.trust)
                    || !(-100..=100).contains(&r.fear)
                    || r.confidence > 100
            })
            || self.desertion_history.windows(2).any(|w| w[0] > w[1])
            || self
                .suspended_activity
                .as_ref()
                .is_some_and(|s| s.activity.remaining == 0 || s.activity.reservation.is_some())
            || self
                .activity_history
                .windows(2)
                .any(|w| w[0].tick > w[1].tick)
            || (matches!(self.life, LifeState::Dead { .. }) && self.suspended_activity.is_some())
        {
            return Err(PeopleError::InvalidState);
        }
        if [
            self.traits.risk_aversion,
            self.traits.altruism,
            self.traits.discipline,
            self.traits.opportunism,
        ]
        .into_iter()
        .any(|v| !(-100..=100).contains(&v))
        {
            return Err(PeopleError::InvalidState);
        }
        if matches!(self.life, LifeState::Dead { .. }) && self.activity.is_some() {
            return Err(PeopleError::InvalidState);
        }
        if matches!(
            self.health,
            Health::Injured(0)
                | Health::Injured(101..=u16::MAX)
                | Health::Critical(0)
                | Health::Critical(101..=u16::MAX)
        ) {
            return Err(PeopleError::InvalidState);
        }
        if self.injured_until.is_some() && self.health == Health::Healthy {
            return Err(PeopleError::InvalidState);
        }
        if let Some(latest) = self.latest_recorded_tick()
            && self.last_event_tick.is_none_or(|last| last < latest)
        {
            return Err(PeopleError::InvalidState);
        }
        Ok(())
    }
    fn latest_recorded_tick(&self) -> Option<Tick> {
        self.history
            .iter()
            .map(|e| e.at)
            .chain(self.reputation_history.iter().map(|e| e.tick))
            .chain(self.reputation_by_audience.values().map(|e| e.tick))
            .chain(self.social_by_audience.values().map(|e| e.tick))
            .chain(self.activity_history.iter().map(|e| e.tick))
            .chain(self.activity.iter().map(|e| e.started))
            .chain(self.suspended_activity.iter().map(|e| e.interrupted_at))
            .chain(self.desertion_history.iter().copied())
            .chain(self.last_need_update)
            .chain(self.native_need_observed_at.values().copied())
            .chain(self.aggregate_need_observed_at.values().copied())
            .chain(self.committed_intents.iter().map(|i| i.id.tick))
            .chain(status_tick(self.legal_status))
            .chain(match self.life {
                LifeState::Dead { at } => Some(at),
                LifeState::Alive => None,
            })
            .max()
    }
    fn check_event_tick(&self, tick: Tick) -> Result<(), PeopleError> {
        if self.last_event_tick.is_some_and(|last| tick < last) {
            Err(PeopleError::RetrogradeEvent)
        } else {
            Ok(())
        }
    }
    fn note_event_tick(&mut self, tick: Tick) {
        self.last_event_tick = Some(self.last_event_tick.map_or(tick, |last| last.max(tick)));
    }
    pub fn set_relations(
        &mut self,
        relations: Relations,
        references: &ReferenceSummary,
    ) -> Result<(), PeopleError> {
        self.validate()?;
        let orgs = [
            relations.membership,
            relations.employment,
            relations.protection,
        ]
        .into_iter()
        .flatten()
        .chain(relations.supplied_by.iter().copied());
        if orgs
            .into_iter()
            .any(|id| !references.organizations.contains(&id))
            || relations
                .residence
                .is_some_and(|id| !references.locations.contains(&id))
            || relations.supplied_by.windows(2).any(|w| w[0] >= w[1])
        {
            return Err(PeopleError::InvalidReference);
        }
        self.relations = relations;
        Ok(())
    }
    pub fn add_commitment(&mut self, commitment: Commitment) -> Result<(), PeopleError> {
        self.validate()?;
        if !(-100..=100).contains(&commitment.value)
            || self.commitments.iter().any(|c| c.id == commitment.id)
        {
            return Err(PeopleError::InvalidInput);
        }
        self.commitments.push(commitment);
        self.commitments.sort_by_key(|c| c.id);
        Ok(())
    }
    pub fn complete_commitment(&mut self, id: u64) -> Result<bool, PeopleError> {
        self.validate()?;
        let Some(commitment) = self.commitments.iter_mut().find(|c| c.id == id) else {
            return Ok(false);
        };
        commitment.active = false;
        Ok(true)
    }
    pub fn add_schedule_window(&mut self, window: ScheduleWindow) -> Result<(), PeopleError> {
        self.validate()?;
        if window.start_tick > window.end_tick
            || window.end_tick >= 24
            || !(-100..=100).contains(&window.priority)
        {
            return Err(PeopleError::InvalidInput);
        }
        self.schedule.push(window);
        self.schedule
            .sort_by_key(|w| (w.start_tick, w.end_tick, w.priority, w.preferred));
        Ok(())
    }
    pub fn advance_needs(
        &mut self,
        activity: ActivityKind,
        tick: Tick,
        config: &NeedConfig,
    ) -> Result<(), PeopleError> {
        self.validate()?;
        config.validate()?;
        if !matches!(self.life, LifeState::Alive) {
            return Err(PeopleError::Dead);
        }
        self.check_event_tick(tick)?;
        if self.last_need_update.is_some_and(|last| tick <= last) {
            return Err(PeopleError::StaleObservation);
        }
        for n in Need::ALL {
            if matches!(
                self.mappings[&n],
                NeedMapping::NativeObserved | NeedMapping::Aggregate | NeedMapping::Unsupported
            ) {
                continue;
            }
            let base = i32::from(
                *config
                    .base_decay
                    .get(&n)
                    .ok_or(PeopleError::InvalidConfig)?,
            );
            let extra = i32::from(
                config
                    .activity_decay
                    .get(&activity)
                    .and_then(|m| m.get(&n))
                    .copied()
                    .unwrap_or(0),
            );
            let trait_effect = if n == Need::Safety {
                i32::from(self.traits.risk_aversion) / 20
            } else {
                0
            };
            let next = self.needs[&n].adjust(-(base + extra + trait_effect));
            self.needs.insert(n, next);
        }
        self.last_need_update = Some(tick);
        self.note_event_tick(tick);
        Ok(())
    }
    pub fn prepare_effect(
        &self,
        kind: ActionKind,
        relief: NeedRelief,
        intent_id: Option<u64>,
        costs: Vec<ActionCost>,
        payouts: Vec<PaymentFlow>,
        requires_freedom: bool,
    ) -> Result<CostedIntent, PeopleError> {
        if !matches!(self.life, LifeState::Alive) {
            return Err(PeopleError::Dead);
        }
        if !relief.valid() || !action_relief_allowed(kind, relief) {
            return Err(PeopleError::InvalidNeed);
        }
        if !action_settlement_valid(kind, &costs, &payouts) {
            return Err(PeopleError::MissingSettlement);
        }
        Ok(CostedIntent {
            intent_id: IntentId {
                actor: self.id,
                tick: Tick::ZERO,
                action_id: intent_id.unwrap_or_else(|| self.id.0.saturating_add(1)),
            },
            action_id: intent_id.unwrap_or_else(|| self.id.0.saturating_add(1)),
            actor: self.id,
            kind,
            costs,
            payouts,
            relief,
            duration: 1,
            requires_freedom,
        })
    }
    pub fn apply_effect(
        &mut self,
        intent: &CostedIntent,
        proof: PaymentProof,
    ) -> Result<(), PeopleError> {
        self.apply_effect_at(intent, proof, intent.intent_id.tick)
    }
    /// Commit a settled intent at its actual completion/settlement tick.
    /// Multi-tick intents require a matching activity completion; the intent id
    /// and payment receipt continue to identify the original decision.
    pub fn apply_effect_at(
        &mut self,
        intent: &CostedIntent,
        proof: PaymentProof,
        completed_at: Tick,
    ) -> Result<(), PeopleError> {
        self.validate()?;
        let PaymentProof::Paid {
            intent_id,
            transaction_id,
            costs,
            payouts,
        } = proof;
        if intent.actor != self.id
            || intent.intent_id.actor != self.id
            || intent.intent_id.action_id != intent.action_id
            || intent_id != intent.intent_id
            || transaction_id == 0
            || costs != intent.costs
            || payouts != intent.payouts
            || !intent.relief.valid()
        {
            return Err(PeopleError::InvalidProof);
        }
        if intent.duration == 0 {
            return Err(PeopleError::InvalidCandidate);
        }
        let earliest_completion = intent
            .intent_id
            .tick
            .checked_add(u64::from(intent.duration - 1))
            .ok_or(PeopleError::TickOverflow)?;
        if completed_at < intent.intent_id.tick {
            return Err(PeopleError::FutureEvent);
        }
        self.check_event_tick(completed_at)?;
        if completed_at < earliest_completion {
            return Err(PeopleError::ActivityDurationNotElapsed);
        }
        if intent.duration > 1 {
            let (started, completed) = self.completed_activity(intent)?;
            if !started {
                return Err(PeopleError::ActivityIncomplete);
            }
            let Some(activity_completed_at) = completed else {
                return Err(PeopleError::ActivityIncomplete);
            };
            if activity_completed_at < earliest_completion {
                return Err(PeopleError::ActivityDurationNotElapsed);
            }
            if completed_at < activity_completed_at {
                return Err(PeopleError::ActivityIncomplete);
            }
        }
        if self
            .committed_intents
            .iter()
            .any(|x| x.id == intent.intent_id)
            || self
                .committed_intents
                .iter()
                .any(|x| x.transaction_id == transaction_id)
        {
            return Err(PeopleError::DuplicateIntent);
        }
        if !matches!(self.life, LifeState::Alive) {
            return Err(PeopleError::Dead);
        }
        if self.activity.is_some() {
            return Err(PeopleError::InvalidTransition);
        }
        if matches!(self.legal_status, LegalStatus::Detained { .. }) && intent.requires_freedom {
            return Err(PeopleError::Detained);
        }
        if !action_relief_allowed(intent.kind, intent.relief) {
            return Err(PeopleError::InvalidCandidate);
        }
        if !action_settlement_valid(intent.kind, &intent.costs, &intent.payouts) {
            return Err(PeopleError::MissingSettlement);
        }
        if Need::ALL.into_iter().any(|n| {
            matches!(
                self.mappings[&n],
                NeedMapping::NativeObserved | NeedMapping::Aggregate | NeedMapping::Unsupported
            ) && intent.relief.get(n) != 0
        }) {
            return Err(PeopleError::NativeAuthoritative);
        }
        let mut staged = self.clone();
        for n in Need::ALL {
            let v = staged.needs[&n].adjust(i32::from(intent.relief.get(n)));
            staged.needs.insert(n, v);
        }
        staged.committed_intents.push(CommittedIntent {
            id: intent.intent_id,
            transaction_id,
        });
        staged.committed_intents.sort_by_key(|x| x.id);
        staged.note_event_tick(completed_at);
        staged.validate()?;
        *self = staged;
        Ok(())
    }
    fn completed_activity(
        &self,
        intent: &CostedIntent,
    ) -> Result<(bool, Option<Tick>), PeopleError> {
        let start = self.activity_history.iter().rposition(|event| {
            event.tick == intent.intent_id.tick
                && event.action == intent.kind
                && event.remaining == intent.duration
                && event.kind == ActivityEventKind::Started
        });
        let Some(start) = start else {
            return Ok((false, None));
        };
        let events = &self.activity_history[start + 1..];
        for event in events {
            if matches!(event.kind, ActivityEventKind::Started) {
                break;
            }
            if event.action == intent.kind && event.kind == ActivityEventKind::Completed {
                return Ok((true, Some(event.tick)));
            }
        }
        Ok((true, None))
    }
    pub fn update_native_need(
        &mut self,
        need: Need,
        value: NeedValue,
        observed_at: Tick,
    ) -> Result<(), PeopleError> {
        self.validate()?;
        if self.mappings.get(&need) != Some(&NeedMapping::NativeObserved) {
            return Err(PeopleError::InvalidMapping);
        }
        if !matches!(self.life, LifeState::Alive) {
            return Err(PeopleError::Dead);
        }
        if self
            .native_need_observed_at
            .get(&need)
            .is_some_and(|t| *t >= observed_at)
        {
            return Err(PeopleError::StaleObservation);
        }
        self.check_event_tick(observed_at)?;
        self.needs.insert(need, value);
        self.native_need_observed_at.insert(need, observed_at);
        self.note_event_tick(observed_at);
        Ok(())
    }
    pub fn update_aggregate_need(
        &mut self,
        need: Need,
        value: NeedValue,
        observed_at: Tick,
    ) -> Result<(), PeopleError> {
        self.validate()?;
        if self.mappings.get(&need) != Some(&NeedMapping::Aggregate) {
            return Err(PeopleError::InvalidMapping);
        }
        if !matches!(self.life, LifeState::Alive) {
            return Err(PeopleError::Dead);
        }
        if self
            .aggregate_need_observed_at
            .get(&need)
            .is_some_and(|tick| *tick >= observed_at)
        {
            return Err(PeopleError::StaleObservation);
        }
        self.check_event_tick(observed_at)?;
        self.needs.insert(need, value);
        self.aggregate_need_observed_at.insert(need, observed_at);
        self.note_event_tick(observed_at);
        Ok(())
    }
    pub fn observe(&mut self, fact: &WorldFact, now: Tick) -> Result<(), PeopleError> {
        self.validate()?;
        self.check_event_tick(now)?;
        fact.validate()?;
        if fact.expires_at.is_some_and(|e| now > e) {
            return Err(PeopleError::Expired);
        }
        if fact.observed_at > now {
            return Err(PeopleError::FutureObservation);
        }
        self.beliefs.insert(
            fact.subject.clone(),
            Belief::new(
                fact.subject.clone(),
                fact.value.clone(),
                None,
                100,
                now,
                fact.expires_at,
                fact.scope.clone(),
            )?,
        );
        self.note_event_tick(now);
        Ok(())
    }
    pub fn transfer_belief(
        &self,
        other: &mut Individual,
        subject: &str,
        now: Tick,
    ) -> Result<(), PeopleError> {
        self.validate()?;
        other.validate()?;
        other.check_event_tick(now)?;
        let mut b = self
            .beliefs
            .get(subject)
            .filter(|b| b.live(now))
            .ok_or(PeopleError::UnknownBelief)?
            .clone();
        b.source = Some(self.id);
        other.beliefs.insert(subject.to_owned(), b);
        other.note_event_tick(now);
        Ok(())
    }
    pub fn perceived_risk(&self, subject: &str, now: Tick) -> Option<u16> {
        match &self.beliefs.get(subject).filter(|b| b.live(now))?.value {
            FactValue::Risk(v) => Some(*v),
            _ => None,
        }
    }
    pub fn adjust_reputation(&mut self, c: ReputationChange) -> Result<(), PeopleError> {
        self.validate()?;
        self.check_event_tick(c.tick)?;
        if c.confidence > 100 {
            return Err(PeopleError::InvalidInput);
        }
        let before = self.reputation(c.audience);
        let after = (i32::from(before) + i32::from(c.delta)).clamp(-100, 100) as i16;
        let r = ReputationRecord {
            score: after,
            source: c.source,
            confidence: c.confidence,
            cause: c.cause,
            tick: c.tick,
        };
        self.reputation_by_audience.insert(c.audience, r);
        self.reputation_history.push(ReputationEvent {
            audience: c.audience,
            before,
            after,
            source: c.source,
            confidence: c.confidence,
            cause: c.cause,
            tick: c.tick,
        });
        self.note_event_tick(c.tick);
        Ok(())
    }
    pub fn reputation(&self, audience: OrganizationId) -> i16 {
        self.reputation_by_audience
            .get(&audience)
            .map_or(0, |r| r.score)
    }
    pub fn adjust_social_standing(&mut self, change: SocialChange) -> Result<(), PeopleError> {
        self.validate()?;
        self.check_event_tick(change.tick)?;
        if change.confidence > 100 {
            return Err(PeopleError::InvalidInput);
        }
        let previous = self.social_by_audience.get(&change.audience);
        let trust = (i32::from(previous.map_or(0, |x| x.trust)) + i32::from(change.trust_delta))
            .clamp(-100, 100) as i16;
        let fear = (i32::from(previous.map_or(0, |x| x.fear)) + i32::from(change.fear_delta))
            .clamp(-100, 100) as i16;
        self.social_by_audience.insert(
            change.audience,
            SocialStanding {
                trust,
                fear,
                source: change.source,
                confidence: change.confidence,
                cause: change.cause,
                tick: change.tick,
            },
        );
        self.note_event_tick(change.tick);
        Ok(())
    }
    pub fn trust(&self, audience: OrganizationId) -> i16 {
        self.social_by_audience
            .get(&audience)
            .map_or(0, |x| x.trust)
    }
    pub fn fear(&self, audience: OrganizationId) -> i16 {
        self.social_by_audience.get(&audience).map_or(0, |x| x.fear)
    }
    pub fn set_legal_status(
        &mut self,
        status: LegalStatus,
        at: Tick,
    ) -> Result<Vec<ReservationRef>, PeopleError> {
        self.validate()?;
        if matches!(self.life, LifeState::Dead { .. }) {
            return Err(PeopleError::Dead);
        }
        self.check_event_tick(at)?;
        if status_tick(status).is_some_and(|status_at| status_at > at) {
            return Err(PeopleError::FutureEvent);
        }
        if matches!(self.legal_status, LegalStatus::Detained { .. })
            && matches!(status, LegalStatus::Detained { .. })
        {
            return Err(PeopleError::InvalidTransition);
        }
        self.legal_status = status;
        self.history.push(StatusEvent { at, status });
        self.note_event_tick(at);
        if matches!(status, LegalStatus::Detained { .. })
            && self.activity.as_ref().is_some_and(|a| a.physical)
        {
            Ok(self.interrupt(at, ActivityInterruptionReason::Custody, true))
        } else {
            Ok(Vec::new())
        }
    }
    /// An injury of `severity` that heals at `until`. A lighter or shorter
    /// one never softens what is already there.
    pub fn injure(&mut self, severity: u16, until: Tick) -> Result<(), PeopleError> {
        if !matches!(self.life, LifeState::Alive) {
            return Err(PeopleError::Dead);
        }
        if !(1..=100).contains(&severity) {
            return Err(PeopleError::InvalidState);
        }
        self.health = match self.health {
            Health::Healthy => Health::Injured(severity),
            Health::Injured(now) => Health::Injured(now.max(severity)),
            critical @ Health::Critical(_) => critical,
        };
        self.injured_until = Some(self.injured_until.map_or(until, |now| now.max(until)));
        Ok(())
    }

    /// Heal an injury whose time has come.
    pub fn recover(&mut self, tick: Tick) {
        if self.injured_until.is_some_and(|until| until <= tick) {
            self.injured_until = None;
            self.health = Health::Healthy;
        }
    }

    pub fn start_activity(&mut self, activity: Activity) -> Result<(), PeopleError> {
        self.validate()?;
        self.check_event_tick(activity.started)?;
        if !matches!(self.life, LifeState::Alive)
            || (matches!(self.legal_status, LegalStatus::Detained { .. }) && activity.physical)
        {
            return Err(PeopleError::Ineligible);
        }
        if activity.remaining == 0 {
            return Err(PeopleError::InvalidInput);
        }
        if self.activity.is_some() || self.suspended_activity.is_some() {
            return Err(PeopleError::InvalidTransition);
        }
        self.activity_history.push(ActivityEvent {
            tick: activity.started,
            action: activity.kind,
            remaining: activity.remaining,
            kind: ActivityEventKind::Started,
        });
        self.note_event_tick(activity.started);
        self.activity = Some(activity);
        Ok(())
    }
    /// Suspend a physical activity because its facility service lost eligible
    /// staff. This keeps the original activity identity and records the cause
    /// without changing the person's custody or life status.
    pub fn suspend_activity_for_service(&mut self, at: Tick) -> Result<(), PeopleError> {
        self.validate()?;
        self.check_event_tick(at)?;
        let activity = self
            .activity
            .as_ref()
            .ok_or(PeopleError::InvalidTransition)?;
        if !activity.physical || activity.reservation.is_some() {
            return Err(PeopleError::InvalidTransition);
        }
        let mut staged = self.clone();
        staged.interrupt(at, ActivityInterruptionReason::ServiceUnavailable, true);
        staged.note_event_tick(at);
        staged.validate()?;
        *self = staged;
        Ok(())
    }
    fn interrupt(
        &mut self,
        at: Tick,
        reason: ActivityInterruptionReason,
        suspend: bool,
    ) -> Vec<ReservationRef> {
        let Some(mut activity) = self.activity.take() else {
            return Vec::new();
        };
        let reservation = activity.reservation.take();
        self.activity_history.push(ActivityEvent {
            tick: at,
            action: activity.kind,
            remaining: activity.remaining,
            kind: if suspend {
                ActivityEventKind::Interrupted(reason)
            } else {
                ActivityEventKind::TerminalDeath
            },
        });
        if suspend {
            self.suspended_activity = Some(SuspendedActivity {
                activity,
                interrupted_at: at,
                reason,
                renewed_reservation: reservation,
            });
        }
        reservation.into_iter().collect()
    }
    pub fn resume_activity(
        &mut self,
        at: Tick,
        reservation: Option<ReservationRef>,
    ) -> Result<(), PeopleError> {
        self.validate()?;
        if !matches!(self.life, LifeState::Alive) {
            return Err(PeopleError::Dead);
        }
        self.check_event_tick(at)?;
        if matches!(self.legal_status, LegalStatus::Detained { .. }) {
            return Err(PeopleError::Detained);
        }
        if self.activity.is_some() {
            return Err(PeopleError::InvalidTransition);
        }
        let suspended = self
            .suspended_activity
            .as_ref()
            .ok_or(PeopleError::InvalidTransition)?;
        match (suspended.renewed_reservation, reservation) {
            (Some(old), Some(new))
                if old.owner == new.owner
                    && old.resource == new.resource
                    && old.token != new.token => {}
            (Some(_), _) => return Err(PeopleError::RenewedReservationRequired),
            (None, None) => {}
            (None, Some(_)) => return Err(PeopleError::InvalidInput),
        }
        let mut staged = self.clone();
        let mut suspended = staged
            .suspended_activity
            .take()
            .ok_or(PeopleError::InvalidTransition)?;
        suspended.activity.reservation = reservation;
        let activity = suspended.activity;
        staged.activity_history.push(ActivityEvent {
            tick: at,
            action: activity.kind,
            remaining: activity.remaining,
            kind: ActivityEventKind::Resumed,
        });
        staged.activity = Some(activity);
        staged.note_event_tick(at);
        staged.validate()?;
        *self = staged;
        Ok(())
    }
    pub fn cancel_suspended_activity(&mut self, at: Tick) -> Result<bool, PeopleError> {
        self.validate()?;
        self.check_event_tick(at)?;
        let Some(suspended) = self.suspended_activity.take() else {
            return Ok(false);
        };
        self.activity_history.push(ActivityEvent {
            tick: at,
            action: suspended.activity.kind,
            remaining: suspended.activity.remaining,
            kind: ActivityEventKind::Cancelled,
        });
        self.note_event_tick(at);
        Ok(true)
    }
    /// Interrupt an activity only when it is physical and references the lost resource.
    /// The returned reservation reference is released by the World/economy transaction.
    pub fn resource_lost(
        &mut self,
        resource: ResourceId,
        at: Tick,
    ) -> Result<Vec<ReservationRef>, PeopleError> {
        self.validate()?;
        self.check_event_tick(at)?;
        let matches = self.activity.as_ref().is_some_and(|activity| {
            activity.physical
                && activity
                    .reservation
                    .is_some_and(|reservation| reservation.resource == resource)
        });
        if matches {
            let refs = self.interrupt(at, ActivityInterruptionReason::ResourceLost(resource), true);
            self.note_event_tick(at);
            Ok(refs)
        } else {
            self.note_event_tick(at);
            Ok(Vec::new())
        }
    }
    pub fn progress_activity(
        &mut self,
        at: Tick,
        ticks: u32,
    ) -> Result<ActivityProgress, PeopleError> {
        self.validate()?;
        self.check_event_tick(at)?;
        if ticks == 0 {
            return Err(PeopleError::InvalidInput);
        }
        if !matches!(self.life, LifeState::Alive) {
            return Err(PeopleError::Dead);
        }
        let Some(current) = self.activity.as_ref() else {
            return Ok(ActivityProgress::Idle);
        };
        if matches!(self.legal_status, LegalStatus::Detained { .. }) && current.physical {
            return Err(PeopleError::Detained);
        }
        if ticks >= current.remaining {
            let activity = self.activity.take().expect("activity observed above");
            self.activity_history.push(ActivityEvent {
                tick: at,
                action: activity.kind,
                remaining: 0,
                kind: ActivityEventKind::Completed,
            });
            self.note_event_tick(at);
            Ok(ActivityProgress::Completed {
                kind: activity.kind,
                reservation: activity.reservation,
            })
        } else {
            let activity = self.activity.as_mut().expect("activity observed above");
            activity.remaining -= ticks;
            let remaining = activity.remaining;
            self.activity_history.push(ActivityEvent {
                tick: at,
                action: activity.kind,
                remaining,
                kind: ActivityEventKind::Progressed,
            });
            self.note_event_tick(at);
            Ok(ActivityProgress::Ongoing { remaining })
        }
    }
    pub fn detain(&mut self, at: Tick) -> Result<Vec<ReservationRef>, PeopleError> {
        self.set_legal_status(LegalStatus::Detained { since: at }, at)
    }
    pub fn release(&mut self, at: Tick) -> Result<Vec<ReservationRef>, PeopleError> {
        if !matches!(self.legal_status, LegalStatus::Detained { .. }) {
            return Err(PeopleError::InvalidTransition);
        }
        self.set_legal_status(LegalStatus::Free, at)
    }
    pub fn die(&mut self, at: Tick) -> Result<Vec<ReservationRef>, PeopleError> {
        self.validate()?;
        if matches!(self.life, LifeState::Dead { .. }) {
            return Err(PeopleError::Dead);
        }
        self.check_event_tick(at)?;
        let reservations = self.interrupt(at, ActivityInterruptionReason::Custody, false);
        if let Some(suspended) = self.suspended_activity.take() {
            self.activity_history.push(ActivityEvent {
                tick: at,
                action: suspended.activity.kind,
                remaining: suspended.activity.remaining,
                kind: ActivityEventKind::TerminalDeath,
            });
        }
        self.life = LifeState::Dead { at };
        self.history.push(StatusEvent {
            at,
            status: self.legal_status,
        });
        self.note_event_tick(at);
        Ok(reservations)
    }
    pub fn desert(&mut self, at: Tick) -> Result<(), PeopleError> {
        self.validate()?;
        if !matches!(self.life, LifeState::Alive) || self.relations.membership.is_none() {
            return Err(PeopleError::InvalidTransition);
        }
        self.check_event_tick(at)?;
        self.relations.membership = None;
        self.desertion_history.push(at);
        self.history.push(StatusEvent {
            at,
            status: self.legal_status,
        });
        self.note_event_tick(at);
        Ok(())
    }
    pub fn generate_candidates(
        &self,
        tick: Tick,
        templates: &[ActionTemplate],
        context: &DecisionContext,
    ) -> Result<CandidateGeneration, PeopleError> {
        self.validate()?;
        if !matches!(self.life, LifeState::Alive) {
            return Err(PeopleError::Dead);
        }
        let mut seen = std::collections::BTreeSet::new();
        let mut candidates = Vec::new();
        let mut rejected = Vec::new();
        for template in templates {
            if !seen.insert(template.action_id) {
                return Err(PeopleError::DuplicateActionId);
            }
            if template.duration == 0
                || !template.relief.valid()
                || template.perceived_risk > 100
                || template.principle_penalty > 100
                || !action_relief_allowed(template.kind, template.relief)
                || !action_settlement_valid(template.kind, &template.costs, &template.payouts)
            {
                rejected.push(RejectedCandidate {
                    action_id: template.action_id,
                    reason: RejectionReason::InvalidCandidate,
                });
                continue;
            }
            if relief_conflicts_with_mapping(&self.mappings, template.relief) {
                rejected.push(RejectedCandidate {
                    action_id: template.action_id,
                    reason: RejectionReason::NeedExternallyManaged,
                });
                continue;
            }
            if self.injured_until.is_some() && template.kind == ActionKind::Work {
                rejected.push(RejectedCandidate {
                    action_id: template.action_id,
                    reason: RejectionReason::Injured,
                });
                continue;
            }
            if matches!(self.legal_status, LegalStatus::Detained { .. })
                && template.requires_freedom
            {
                rejected.push(RejectedCandidate {
                    action_id: template.action_id,
                    reason: RejectionReason::Custody,
                });
                continue;
            }
            if template
                .required_capabilities
                .iter()
                .any(|cap| !context.capabilities.contains(cap))
            {
                rejected.push(RejectedCandidate {
                    action_id: template.action_id,
                    reason: RejectionReason::MissingCapability,
                });
                continue;
            }
            if template
                .required_skill
                .as_ref()
                .is_some_and(|(skill, level)| {
                    context
                        .skills
                        .get(skill)
                        .is_none_or(|actual| actual < level)
                })
            {
                rejected.push(RejectedCandidate {
                    action_id: template.action_id,
                    reason: RejectionReason::MissingSkill,
                });
                continue;
            }
            let belief = if let Some(subject) = &template.belief_subject {
                match self.beliefs.get(subject) {
                    Some(b)
                        if b.live(tick)
                            && match &b.scope {
                                BeliefScope::Global => true,
                                BeliefScope::Local(loc) => context.location == Some(*loc),
                            } =>
                    {
                        Some(b)
                    }
                    Some(b) if !b.live(tick) => {
                        rejected.push(RejectedCandidate {
                            action_id: template.action_id,
                            reason: RejectionReason::ExpiredBelief,
                        });
                        continue;
                    }
                    Some(_) => {
                        rejected.push(RejectedCandidate {
                            action_id: template.action_id,
                            reason: RejectionReason::UnknownBelief,
                        });
                        continue;
                    }
                    None => {
                        rejected.push(RejectedCandidate {
                            action_id: template.action_id,
                            reason: RejectionReason::UnknownBelief,
                        });
                        continue;
                    }
                }
            } else {
                None
            };
            if belief.is_some_and(|b| {
                b.reliability >= 50
                    && matches!(
                        &b.value,
                        FactValue::JobAvailable(false) | FactValue::Availability(false)
                    )
            }) {
                rejected.push(RejectedCandidate {
                    action_id: template.action_id,
                    reason: RejectionReason::KnownUnavailable,
                });
                continue;
            }
            let mut candidate = ActionCandidate::new(template.action_id, template.kind)
                .with_relief(template.relief);
            candidate.costs = template.costs.clone();
            candidate.payouts = template.payouts.clone();
            candidate.available = context.available_by_resource.clone();
            candidate.payout_available = context.payout_available.clone();
            candidate.duration = template.duration;
            candidate.economic_value = template.economic_value;
            candidate.affinity = template.affinity;
            candidate.perceived_risk = template.perceived_risk;
            candidate.principle_penalty = template.principle_penalty;
            candidate.requires_freedom = template.requires_freedom;
            candidate.debt_late_ticks = context.debt_late_ticks;
            candidate.belief_subject = template.belief_subject.clone();
            if let Some(b) = belief {
                let confidence = i64::from(b.reliability);
                match &b.value {
                    FactValue::Risk(r) => {
                        candidate.perceived_risk = ((i64::from(candidate.perceived_risk)
                            * (100 - confidence)
                            + i64::from(*r) * confidence)
                            / 100) as u16
                    }
                    FactValue::Price(p) => {
                        let weighted = p.saturating_mul(confidence) / 100;
                        candidate.economic_value = candidate.economic_value.saturating_sub(
                            (weighted / 1000).clamp(i64::from(i32::MIN), i64::from(i32::MAX))
                                as i32,
                        )
                    }
                    FactValue::SupplierReputation(r) => {
                        candidate.affinity = candidate
                            .affinity
                            .saturating_add(i32::from(*r) * i32::from(b.reliability) / 100)
                    }
                    FactValue::JobAvailable(false) | FactValue::Availability(false) => {
                        candidate.economic_value = candidate
                            .economic_value
                            .saturating_sub(i32::from(50 - b.reliability))
                    }
                    _ => {}
                }
            }
            if let Some(window) = self
                .schedule
                .iter()
                .filter(|w| {
                    w.start_tick <= tick.get() % 24
                        && tick.get() % 24 <= w.end_tick
                        && w.preferred == candidate.kind
                })
                .max_by_key(|w| (w.priority, std::cmp::Reverse(w.start_tick)))
            {
                candidate.schedule_priority = window.priority;
            }
            if let Some(commitment) = self
                .commitments
                .iter()
                .find(|c| c.active && c.id == candidate.action_id)
            {
                candidate.commitment = i32::from(commitment.value);
            }
            candidates.push(candidate);
        }
        Ok(CandidateGeneration {
            candidates,
            rejected,
        })
    }
    pub fn generate_configured_candidates(
        &self,
        tick: Tick,
        config: &ActionTemplateConfig,
        context: &DecisionContext,
    ) -> Result<CandidateGeneration, PeopleError> {
        config.validate()?;
        self.generate_candidates(tick, &config.templates, context)
    }
    pub fn decide_from_templates(
        &self,
        tick: Tick,
        templates: &[ActionTemplate],
        context: &DecisionContext,
        config: &DecisionConfig,
    ) -> Result<Decision, PeopleError> {
        let generation = self.generate_candidates(tick, templates, context)?;
        let mut result = self.decide(
            &DecisionInput {
                tick,
                candidates: generation.candidates,
            },
            config,
        )?;
        result.rejected.extend(generation.rejected);
        result.rejected.sort_by_key(|r| r.action_id);
        Ok(result)
    }
    pub fn decide_configured(
        &self,
        tick: Tick,
        templates: &ActionTemplateConfig,
        context: &DecisionContext,
        config: &DecisionConfig,
    ) -> Result<Decision, PeopleError> {
        templates.validate()?;
        self.decide_from_templates(tick, &templates.templates, context, config)
    }
    pub fn decide(
        &self,
        input: &DecisionInput,
        config: &DecisionConfig,
    ) -> Result<Decision, PeopleError> {
        self.validate()?;
        config.validate()?;
        if !matches!(self.life, LifeState::Alive) {
            return Err(PeopleError::Dead);
        }
        let w = &config.weights;
        let mut scores = Vec::new();
        let mut rejected = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        for c in &input.candidates {
            if !seen.insert(c.action_id) {
                return Err(PeopleError::DuplicateActionId);
            }
            if c.duration == 0 {
                return Err(PeopleError::InvalidCandidate);
            }
            if self.injured_until.is_some() && c.kind == ActionKind::Work {
                rejected.push(RejectedCandidate {
                    action_id: c.action_id,
                    reason: RejectionReason::Injured,
                });
                continue;
            }
            if matches!(self.legal_status, LegalStatus::Detained { .. }) && c.requires_freedom {
                rejected.push(RejectedCandidate {
                    action_id: c.action_id,
                    reason: RejectionReason::Custody,
                });
                continue;
            }
            if !c.relief.valid()
                || !action_relief_allowed(c.kind, c.relief)
                || !action_settlement_valid(c.kind, &c.costs, &c.payouts)
                || c.perceived_risk > 100
                || c.principle_penalty > 100
            {
                rejected.push(RejectedCandidate {
                    action_id: c.action_id,
                    reason: RejectionReason::InvalidCandidate,
                });
                continue;
            }
            if relief_conflicts_with_mapping(&self.mappings, c.relief) {
                rejected.push(RejectedCandidate {
                    action_id: c.action_id,
                    reason: RejectionReason::NeedExternallyManaged,
                });
                continue;
            }
            let Some(cost_by_resource) =
                c.costs_by_resource().filter(|costs| c.budget_covers(costs))
            else {
                rejected.push(RejectedCandidate {
                    action_id: c.action_id,
                    reason: RejectionReason::OverBudget,
                });
                continue;
            };
            // The actor's known holding of the wealth rule's resource.
            let wealth = w
                .wealth
                .and_then(|rule| Some((rule, *c.available.get(&rule.resource)?)));
            let cost_score = cost_by_resource
                .iter()
                .try_fold(0i64, |sum, (resource, amount)| {
                    let weighed = amount.checked_mul(i64::from(
                        w.resource_cost.get(resource).copied().unwrap_or(1),
                    ))?;
                    sum.checked_add(match wealth {
                        Some((rule, held)) if rule.resource == *resource => {
                            rule.eased(weighed, held, rule.cost_relief_percent)?
                        }
                        _ => weighed,
                    })
                })
                .ok_or(PeopleError::ArithmeticOverflow)?;
            // A debt past due presses on optional spending and on paid work.
            let pressure = w.debt.filter(|_| c.debt_late_ticks > 0);
            let cost_score = match pressure {
                Some(rule)
                    if matches!(
                        c.kind,
                        ActionKind::Comfort | ActionKind::Wellbeing | ActionKind::Socialize
                    ) =>
                {
                    rule.pressed(cost_score, c.debt_late_ticks, rule.spending_penalty_percent)
                        .ok_or(PeopleError::ArithmeticOverflow)?
                }
                _ => cost_score,
            };
            let economic = i64::from(c.economic_value)
                * i64::from(w.economic)
                * i64::from(100 + self.traits.opportunism)
                / 100;
            // Only a good prospect paid in that resource is eased.
            let economic = match wealth {
                Some((rule, held))
                    if economic > 0 && c.payouts.iter().any(|p| p.resource == rule.resource) =>
                {
                    rule.eased(economic, held, rule.earning_relief_percent)
                        .ok_or(PeopleError::ArithmeticOverflow)?
                }
                _ => economic,
            };
            let economic = match pressure {
                Some(rule) if economic > 0 && !c.payouts.is_empty() => rule
                    .pressed(economic, c.debt_late_ticks, rule.earning_boost_percent)
                    .ok_or(PeopleError::ArithmeticOverflow)?,
                _ => economic,
            };
            let need_gain = Need::ALL
                .into_iter()
                .map(|n| i64::from(c.relief.get(n)) * i64::from(100 - self.needs[&n].get()))
                .sum::<i64>();
            let score = need_gain
                .checked_mul(i64::from(w.need))
                .and_then(|x| x.checked_add(economic))
                .and_then(|x| {
                    x.checked_add(
                        i64::from(c.commitment)
                            * i64::from(w.commitment)
                            * i64::from(100 + self.traits.discipline)
                            / 100,
                    )
                })
                .and_then(|x| {
                    x.checked_add(
                        i64::from(c.affinity)
                            * i64::from(w.affinity)
                            * i64::from(100 + self.traits.altruism)
                            / 100,
                    )
                })
                .and_then(|x| {
                    x.checked_add(
                        i64::from(c.schedule_priority)
                            * i64::from(self.traits.discipline)
                            * i64::from(w.commitment)
                            / 100,
                    )
                })
                .and_then(|x| x.checked_sub(cost_score.checked_mul(i64::from(w.cost))?))
                .and_then(|x| {
                    x.checked_sub(
                        i64::from(c.perceived_risk)
                            * i64::from(w.risk)
                            * i64::from(100 + self.traits.risk_aversion)
                            / 100,
                    )
                })
                .and_then(|x| {
                    x.checked_sub(i64::from(c.principle_penalty) * i64::from(w.principles))
                })
                .ok_or(PeopleError::ArithmeticOverflow)?;
            scores.push(CandidateScore {
                action_id: c.action_id,
                score,
            });
        }
        scores.sort_by_key(|s| s.action_id);
        let winner = scores
            .iter()
            .max_by(|a, b| {
                a.score
                    .cmp(&b.score)
                    .then_with(|| b.action_id.cmp(&a.action_id))
            })
            .and_then(|s| input.candidates.iter().find(|c| c.action_id == s.action_id));
        let selected = winner.map(|c| CostedIntent {
            intent_id: IntentId {
                actor: self.id,
                tick: input.tick,
                action_id: c.action_id,
            },
            action_id: c.action_id,
            actor: self.id,
            kind: c.kind,
            costs: c.costs.clone(),
            payouts: c.payouts.clone(),
            relief: c.relief,
            duration: c.duration,
            requires_freedom: c.requires_freedom,
        });
        Ok(Decision {
            selected,
            scores,
            rejected,
            weights: config.weights.clone(),
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PeopleError {
    InvalidNeed,
    InvalidConfig,
    InvalidBelief,
    InvalidState,
    InvalidInput,
    InvalidProof,
    InvalidTransition,
    Expired,
    UnknownBelief,
    Dead,
    Detained,
    Ineligible,
    ArithmeticOverflow,
    DuplicateActionId,
    InvalidCandidate,
    NativeAuthoritative,
    InvalidMapping,
    StaleObservation,
    DuplicateIntent,
    FutureObservation,
    MissingSettlement,
    InvalidReference,
    RetrogradeEvent,
    FutureEvent,
    RenewedReservationRequired,
    ActivityIncomplete,
    ActivityDurationNotElapsed,
    TickOverflow,
}

fn status_tick(status: LegalStatus) -> Option<Tick> {
    match status {
        LegalStatus::Detained { since } => Some(since),
        LegalStatus::Convicted { at } | LegalStatus::Acquitted { at } => Some(at),
        LegalStatus::Free => None,
    }
}

fn action_settlement_valid(
    kind: ActionKind,
    costs: &[ActionCost],
    payouts: &[PaymentFlow],
) -> bool {
    if costs.iter().any(|c| c.amount == Quantity::ZERO)
        || payouts.iter().any(|p| p.amount == Quantity::ZERO)
    {
        return false;
    }
    match kind {
        ActionKind::Eat | ActionKind::PurchaseFood => !costs.is_empty(),
        ActionKind::Work => !payouts.is_empty(),
        _ => true,
    }
}

fn action_relief_allowed(kind: ActionKind, relief: NeedRelief) -> bool {
    Need::ALL.into_iter().all(|need| {
        let amount = relief.get(need);
        if amount < 0 {
            return false;
        }
        if amount == 0 {
            return true;
        }
        match kind {
            ActionKind::Eat | ActionKind::PurchaseFood => need == Need::Satiety,
            ActionKind::Work => matches!(need, Need::Satiety | Need::Energy | Need::Wellbeing),
            ActionKind::Rest => matches!(need, Need::Energy | Need::Wellbeing),
            ActionKind::SeekSafety => matches!(need, Need::Safety | Need::Wellbeing),
            ActionKind::Socialize | ActionKind::ShareInformation => {
                matches!(need, Need::Sociability | Need::Wellbeing)
            }
            ActionKind::Comfort => matches!(need, Need::Comfort | Need::Wellbeing),
            ActionKind::Wellbeing => matches!(need, Need::Wellbeing | Need::Safety),
        }
    })
}

fn payouts_feasible(
    payouts: &[PaymentFlow],
    available: &BTreeMap<OrganizationId, BTreeMap<ResourceId, Quantity>>,
) -> bool {
    let mut sums = BTreeMap::<(OrganizationId, ResourceId), i64>::new();
    for payout in payouts {
        let key = (payout.payer, payout.resource);
        let old = sums.get(&key).copied().unwrap_or(0);
        let Some(next) = old.checked_add(payout.amount.scaled()) else {
            return false;
        };
        sums.insert(key, next);
    }
    sums.into_iter().all(|((payer, resource), amount)| {
        available
            .get(&payer)
            .and_then(|m| m.get(&resource))
            .is_some_and(|balance| balance.scaled() >= amount)
    })
}
fn relief_conflicts_with_mapping(
    mappings: &BTreeMap<Need, NeedMapping>,
    relief: NeedRelief,
) -> bool {
    Need::ALL.into_iter().any(|need| {
        relief.get(need) != 0
            && matches!(
                mappings.get(&need),
                Some(
                    NeedMapping::NativeObserved | NeedMapping::Aggregate | NeedMapping::Unsupported
                )
            )
    })
}
