//! Versioned adapter protocol v1: identities bound to a save and epoch, capability
//! declarations, effect intents, plans, receipts, verification and explicit outcomes.
//!
//! This module is transport-neutral and synchronous. It never performs I/O, reads
//! wall time, or talks to a game API: callers supply ticks, quantities and payloads.
use crate::{Capability, SaveIdentity};
use fde_types::{OrganizationId, Quantity, ResourceId, Tick};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Schema version of every struct in this module.
pub const ADAPTER_PROTOCOL_SCHEMA_VERSION: u16 = 1;
/// Adapter API version a v1 host understands.
pub const ADAPTER_API_VERSION: u16 = 1;
/// Wire protocol version a v1 host understands.
pub const ADAPTER_PROTOCOL_VERSION: u16 = 1;
/// Largest absolute scaled amount one effect part may request. Chosen so checked
/// accumulation of several parts cannot overflow `i64`.
pub const MAX_EFFECT_AMOUNT_SCALED: i64 = 1 << 62;

/// Save identity plus content epoch an adapter's capabilities are bound to.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdapterSaveBindingV1 {
    pub save_id: String,
    pub epoch: String,
}

impl AdapterSaveBindingV1 {
    pub fn from_save(save: &SaveIdentity) -> Self {
        Self {
            save_id: save.save_id.clone(),
            epoch: save.epoch.clone(),
        }
    }

    pub fn matches(&self, save: &SaveIdentity) -> bool {
        self.save_id == save.save_id && self.epoch == save.epoch
    }

    pub fn validate(&self) -> Result<(), AdapterFaultV1> {
        if self.save_id.trim().is_empty() {
            return Err(AdapterFaultV1::EmptyField("save_id"));
        }
        if self.epoch.trim().is_empty() {
            return Err(AdapterFaultV1::EmptyField("epoch"));
        }
        Ok(())
    }
}

/// Adapter identity as published during the handshake.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdapterIdentityV1 {
    pub schema_version: u16,
    pub adapter_id: String,
    pub api_version: u16,
    pub protocol_version: u16,
    pub content_version: u64,
    pub save: AdapterSaveBindingV1,
}

impl AdapterIdentityV1 {
    pub fn validate(&self) -> Result<(), AdapterFaultV1> {
        if self.schema_version != ADAPTER_PROTOCOL_SCHEMA_VERSION {
            return Err(AdapterFaultV1::UnsupportedSchema(self.schema_version));
        }
        if self.api_version != ADAPTER_API_VERSION {
            return Err(AdapterFaultV1::UnsupportedApiVersion(self.api_version));
        }
        if self.protocol_version != ADAPTER_PROTOCOL_VERSION {
            return Err(AdapterFaultV1::UnsupportedProtocolVersion(
                self.protocol_version,
            ));
        }
        if self.adapter_id.trim().is_empty() {
            return Err(AdapterFaultV1::EmptyField("adapter_id"));
        }
        self.save.validate()
    }

    pub fn save_binding(&self) -> &AdapterSaveBindingV1 {
        &self.save
    }
}

/// Negotiated capabilities, bound to one identity and therefore one save/epoch.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CapabilityDeclarationV1 {
    pub schema_version: u16,
    pub identity: AdapterIdentityV1,
    pub declared_at: Tick,
    pub capabilities: BTreeMap<String, Capability>,
}

impl CapabilityDeclarationV1 {
    pub fn validate(&self) -> Result<(), AdapterFaultV1> {
        if self.schema_version != ADAPTER_PROTOCOL_SCHEMA_VERSION {
            return Err(AdapterFaultV1::UnsupportedSchema(self.schema_version));
        }
        self.identity.validate()?;
        if self.capabilities.keys().any(|key| key.trim().is_empty()) {
            return Err(AdapterFaultV1::EmptyField("capability"));
        }
        Ok(())
    }

    pub fn capability(&self, effect: &str) -> Option<&Capability> {
        self.capabilities.get(effect)
    }
}

/// Distinguishes a native mutation from an FDE-only virtual consequence.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectScopeV1 {
    Native,
    Virtual,
}

/// One named, independently applicable part of an effect.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EffectPartV1 {
    pub part_id: String,
    pub unit: String,
    /// Signed scaled delta; positive adds, negative removes.
    pub amount: i64,
}

/// Why the host asked for the effect. Kept so a reduction always shows its cause.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EffectCauseV1 {
    pub source_id: String,
    pub observed_at: Tick,
    pub reason: String,
    pub quantity: Option<Quantity>,
}

/// Canonical observation a decision depended on, referenced by subject/property.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RequirementRefV1 {
    pub subject: String,
    pub property: String,
}

/// Native stock a confirmed effect mutates, expressed in FDE stock identity.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NativeStockRefV1 {
    pub organization: OrganizationId,
    pub resource: ResourceId,
}

/// A request for consequences, never an optimistic mutation.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EffectIntentV1 {
    pub schema_version: u16,
    pub effect_id: String,
    pub idempotency_key: String,
    pub effect: String,
    pub target: String,
    pub native: bool,
    pub requires_manual_balance: bool,
    pub expected_native_version: String,
    pub cause: Option<EffectCauseV1>,
    pub requirement: Option<RequirementRefV1>,
    pub native_stock: Option<NativeStockRefV1>,
    pub parts: BTreeMap<String, EffectPartV1>,
}

impl EffectIntentV1 {
    pub fn validate(&self) -> Result<(), AdapterFaultV1> {
        if self.schema_version != ADAPTER_PROTOCOL_SCHEMA_VERSION {
            return Err(AdapterFaultV1::UnsupportedSchema(self.schema_version));
        }
        for (name, value) in [
            ("effect_id", &self.effect_id),
            ("idempotency_key", &self.idempotency_key),
            ("effect", &self.effect),
            ("target", &self.target),
            ("expected_native_version", &self.expected_native_version),
        ] {
            if value.trim().is_empty() {
                return Err(AdapterFaultV1::EmptyField(name));
            }
        }
        if self.parts.is_empty() {
            return Err(AdapterFaultV1::Invalid("effect has no parts".into()));
        }
        for (key, part) in &self.parts {
            if key != &part.part_id {
                return Err(AdapterFaultV1::Invalid(format!(
                    "part key {key} does not match part id {}",
                    part.part_id
                )));
            }
            if part.part_id.trim().is_empty() || part.unit.trim().is_empty() {
                return Err(AdapterFaultV1::EmptyField("part"));
            }
            if part.amount.unsigned_abs() > MAX_EFFECT_AMOUNT_SCALED.unsigned_abs() {
                return Err(AdapterFaultV1::AmountOutOfRange(part.part_id.clone()));
            }
        }
        if let Some(requirement) = &self.requirement
            && (requirement.subject.trim().is_empty() || requirement.property.trim().is_empty())
        {
            return Err(AdapterFaultV1::EmptyField("requirement"));
        }
        if let Some(cause) = &self.cause
            && (cause.source_id.trim().is_empty() || cause.reason.trim().is_empty())
        {
            return Err(AdapterFaultV1::EmptyField("cause"));
        }
        // N-2: a native mutation is only meaningful against a named native stock.
        // Without one the host has nothing to record as a pre-effect baseline and
        // nothing to credit, so such an intent could be applied and silently never
        // accounted for. Refuse it at the protocol level instead of relying on the
        // pipeline to notice.
        if self.native && self.native_stock.is_none() {
            return Err(AdapterFaultV1::NativeStockRequired);
        }
        Ok(())
    }

    /// Digest of the effect semantics only: explanations and requirement
    /// references may be enriched without creating a conflicting duplicate.
    pub fn payload_digest(&self) -> String {
        let mut fields: Vec<String> = vec![
            self.effect.clone(),
            self.target.clone(),
            self.native.to_string(),
            self.requires_manual_balance.to_string(),
            self.expected_native_version.clone(),
            match &self.native_stock {
                Some(stock) => format!("{}:{}", stock.organization.0, stock.resource.0),
                None => "-".into(),
            },
        ];
        for part in self.parts.values() {
            fields.push(format!("{}:{}:{}", part.part_id, part.unit, part.amount));
        }
        let borrowed: Vec<&str> = fields.iter().map(String::as_str).collect();
        canonical_digest(&borrowed)
    }
}

/// A validated plan produced by the adapter before application.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EffectPlanV1 {
    pub schema_version: u16,
    pub effect_id: String,
    pub idempotency_key: String,
    pub adapter_id: String,
    pub scope: EffectScopeV1,
    pub expected_native_version: String,
    pub parts: BTreeMap<String, EffectPartV1>,
    pub plan_digest: String,
}

impl EffectPlanV1 {
    pub fn new(intent: &EffectIntentV1, adapter_id: &str, scope: EffectScopeV1) -> Self {
        let mut plan = Self {
            schema_version: ADAPTER_PROTOCOL_SCHEMA_VERSION,
            effect_id: intent.effect_id.clone(),
            idempotency_key: intent.idempotency_key.clone(),
            adapter_id: adapter_id.into(),
            scope,
            expected_native_version: intent.expected_native_version.clone(),
            parts: intent.parts.clone(),
            plan_digest: String::new(),
        };
        plan.plan_digest = plan.digest();
        plan
    }

    pub fn digest(&self) -> String {
        let mut fields: Vec<String> = vec![
            self.effect_id.clone(),
            self.idempotency_key.clone(),
            self.adapter_id.clone(),
            format!("{:?}", self.scope),
            self.expected_native_version.clone(),
        ];
        for part in self.parts.values() {
            fields.push(format!("{}:{}:{}", part.part_id, part.unit, part.amount));
        }
        let borrowed: Vec<&str> = fields.iter().map(String::as_str).collect();
        canonical_digest(&borrowed)
    }

    pub fn validate(&self) -> Result<(), AdapterFaultV1> {
        if self.schema_version != ADAPTER_PROTOCOL_SCHEMA_VERSION {
            return Err(AdapterFaultV1::UnsupportedSchema(self.schema_version));
        }
        if self.plan_digest != self.digest() {
            return Err(AdapterFaultV1::DigestMismatch(self.effect_id.clone()));
        }
        Ok(())
    }
}

/// Per-part result reported by the adapter immediately after application.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PartReceiptV1 {
    Applied { amount: i64 },
    Rejected { reason: String },
    Deferred { reason: String },
}

/// Adapter receipt. Explicitly *not* a confirmed effect: verification follows.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EffectReceiptV1 {
    pub schema_version: u16,
    pub effect_id: String,
    pub idempotency_key: String,
    pub adapter_id: String,
    pub plan_digest: String,
    pub receipt_sequence: u64,
    pub recorded_at: Tick,
    pub parts: BTreeMap<String, PartReceiptV1>,
}

impl EffectReceiptV1 {
    pub fn validate(
        &self,
        intent: &EffectIntentV1,
        plan: &EffectPlanV1,
    ) -> Result<(), AdapterFaultV1> {
        if self.schema_version != ADAPTER_PROTOCOL_SCHEMA_VERSION {
            return Err(AdapterFaultV1::UnsupportedSchema(self.schema_version));
        }
        if self.effect_id != intent.effect_id
            || self.idempotency_key != intent.idempotency_key
            || self.adapter_id != plan.adapter_id
        {
            return Err(AdapterFaultV1::Invalid(
                "receipt does not belong to this plan".into(),
            ));
        }
        if self.plan_digest != plan.plan_digest {
            return Err(AdapterFaultV1::DigestMismatch(self.effect_id.clone()));
        }
        if self.receipt_sequence == 0 {
            return Err(AdapterFaultV1::Invalid(
                "receipt sequence must be positive".into(),
            ));
        }
        if self.parts.keys().ne(plan.parts.keys()) {
            return Err(AdapterFaultV1::Invalid(
                "receipt must cover exactly the planned parts".into(),
            ));
        }
        for (part_id, part) in &self.parts {
            match part {
                PartReceiptV1::Applied { amount } if *amount != plan.parts[part_id].amount => {
                    return Err(AdapterFaultV1::Invalid(format!(
                        "applied amount for {part_id} differs from the plan"
                    )));
                }
                PartReceiptV1::Rejected { reason } | PartReceiptV1::Deferred { reason }
                    if reason.trim().is_empty() =>
                {
                    return Err(AdapterFaultV1::EmptyField("reason"));
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Collapses the per-part receipt into the explicit v1 outcome.
    pub fn outcome(&self, retry_at: Tick) -> EffectOutcomeV1 {
        let applied: BTreeMap<String, i64> = self
            .parts
            .iter()
            .filter_map(|(part, receipt)| match receipt {
                PartReceiptV1::Applied { amount } => Some((part.clone(), *amount)),
                _ => None,
            })
            .collect();
        let deferred: BTreeMap<String, String> = self
            .parts
            .iter()
            .filter_map(|(part, receipt)| match receipt {
                PartReceiptV1::Deferred { reason } => Some((part.clone(), reason.clone())),
                _ => None,
            })
            .collect();
        let rejected: BTreeMap<String, String> = self
            .parts
            .iter()
            .filter_map(|(part, receipt)| match receipt {
                PartReceiptV1::Rejected { reason } => Some((part.clone(), reason.clone())),
                _ => None,
            })
            .collect();
        if applied.is_empty() && !deferred.is_empty() {
            return EffectOutcomeV1::Deferred {
                effect_id: self.effect_id.clone(),
                retry_at,
                reasons: deferred,
            };
        }
        if applied.is_empty() {
            return EffectOutcomeV1::Rejected {
                effect_id: self.effect_id.clone(),
                reasons: rejected,
            };
        }
        if deferred.is_empty() && rejected.is_empty() {
            return EffectOutcomeV1::Applied {
                effect_id: self.effect_id.clone(),
                applied,
            };
        }
        let mut not_applied = BTreeMap::new();
        for (part, reason) in rejected {
            not_applied.insert(part, UnappliedPartV1::Rejected { reason });
        }
        for (part, reason) in deferred {
            not_applied.insert(part, UnappliedPartV1::Deferred { reason });
        }
        EffectOutcomeV1::Partial {
            effect_id: self.effect_id.clone(),
            applied,
            not_applied,
        }
    }
}

/// A part that did not apply, and why.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum UnappliedPartV1 {
    Rejected { reason: String },
    Deferred { reason: String },
}

/// Versioned result a host and an adapter can both reason about.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EffectOutcomeV1 {
    Applied {
        effect_id: String,
        applied: BTreeMap<String, i64>,
    },
    Rejected {
        effect_id: String,
        reasons: BTreeMap<String, String>,
    },
    Deferred {
        effect_id: String,
        retry_at: Tick,
        reasons: BTreeMap<String, String>,
    },
    /// A partial result enumerates exactly which parts applied and which did not.
    Partial {
        effect_id: String,
        applied: BTreeMap<String, i64>,
        not_applied: BTreeMap<String, UnappliedPartV1>,
    },
}

impl EffectOutcomeV1 {
    pub fn effect_id(&self) -> &str {
        match self {
            Self::Applied { effect_id, .. }
            | Self::Rejected { effect_id, .. }
            | Self::Deferred { effect_id, .. }
            | Self::Partial { effect_id, .. } => effect_id,
        }
    }

    pub fn applied_parts(&self) -> BTreeMap<String, i64> {
        match self {
            Self::Applied { applied, .. } | Self::Partial { applied, .. } => applied.clone(),
            Self::Rejected { .. } | Self::Deferred { .. } => BTreeMap::new(),
        }
    }

    pub fn is_applied(&self) -> bool {
        matches!(self, Self::Applied { .. } | Self::Partial { .. })
    }

    pub fn validate(&self) -> Result<(), AdapterFaultV1> {
        match self {
            Self::Applied { applied, .. } if applied.is_empty() => {
                Err(AdapterFaultV1::Invalid("applied outcome is empty".into()))
            }
            Self::Rejected { reasons, .. } if reasons.is_empty() => Err(AdapterFaultV1::Invalid(
                "rejected outcome has no reasons".into(),
            )),
            Self::Deferred { reasons, .. } if reasons.is_empty() => Err(AdapterFaultV1::Invalid(
                "deferred outcome has no reasons".into(),
            )),
            Self::Partial {
                applied,
                not_applied,
                ..
            } if applied.is_empty() || not_applied.is_empty() => Err(AdapterFaultV1::Invalid(
                "partial outcome must have both applied and unapplied parts".into(),
            )),
            _ => Ok(()),
        }
    }
}

/// Observation of native state after application, used by the host to confirm.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VerifiedCounterV1 {
    pub observed_scaled: i64,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EffectVerificationV1 {
    pub schema_version: u16,
    pub effect_id: String,
    pub plan_digest: String,
    pub receipt_sequence: u64,
    pub observed_at: Tick,
    pub counters: BTreeMap<String, VerifiedCounterV1>,
}

impl EffectVerificationV1 {
    pub fn validate(&self, receipt: &EffectReceiptV1) -> Result<(), AdapterFaultV1> {
        if self.schema_version != ADAPTER_PROTOCOL_SCHEMA_VERSION {
            return Err(AdapterFaultV1::UnsupportedSchema(self.schema_version));
        }
        if self.effect_id != receipt.effect_id || self.plan_digest != receipt.plan_digest {
            return Err(AdapterFaultV1::Invalid(
                "verification does not belong to this receipt".into(),
            ));
        }
        if self.receipt_sequence != receipt.receipt_sequence {
            return Err(AdapterFaultV1::Invalid(
                "verification cites a different receipt".into(),
            ));
        }
        if self.counters.keys().ne(receipt.parts.keys()) {
            return Err(AdapterFaultV1::Invalid(
                "verification must observe every planned part".into(),
            ));
        }
        Ok(())
    }
}

/// Explicit protocol failures. Never a panic; each carries the offending value.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AdapterFaultV1 {
    UnsupportedSchema(u16),
    UnsupportedApiVersion(u16),
    UnsupportedProtocolVersion(u16),
    EmptyField(&'static str),
    Invalid(String),
    AmountOutOfRange(String),
    /// A native intent did not name the native stock it mutates (N-2).
    NativeStockRequired,
    DigestMismatch(String),
    DuplicateConflict(String),
    UnknownEffect(String),
    UnsupportedCapability(String),
    ReadOnlyCapability(String),
    Stale,
    Unavailable(String),
    Overflow,
}

impl std::fmt::Display for AdapterFaultV1 {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnsupportedSchema(version) => write!(formatter, "unsupported schema {version}"),
            Self::UnsupportedApiVersion(version) => {
                write!(formatter, "unsupported api version {version}")
            }
            Self::UnsupportedProtocolVersion(version) => {
                write!(formatter, "unsupported protocol version {version}")
            }
            Self::EmptyField(field) => write!(formatter, "empty field {field}"),
            Self::Invalid(message) => write!(formatter, "invalid protocol data: {message}"),
            Self::AmountOutOfRange(part) => write!(formatter, "amount out of range for {part}"),
            Self::NativeStockRequired => {
                write!(
                    formatter,
                    "a native intent must name the native stock it mutates"
                )
            }
            Self::DigestMismatch(effect) => write!(formatter, "digest mismatch for {effect}"),
            Self::DuplicateConflict(effect) => write!(formatter, "conflicting duplicate {effect}"),
            Self::UnknownEffect(effect) => write!(formatter, "unknown effect {effect}"),
            Self::UnsupportedCapability(capability) => {
                write!(formatter, "unsupported capability {capability}")
            }
            Self::ReadOnlyCapability(capability) => {
                write!(formatter, "capability {capability} is read-only")
            }
            Self::Stale => write!(formatter, "observation is stale"),
            Self::Unavailable(reason) => write!(formatter, "adapter unavailable: {reason}"),
            Self::Overflow => write!(formatter, "checked quantity overflow"),
        }
    }
}

/// Gate outcome for an observed requirement: distinct for each availability state.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RequirementGateV1 {
    Proceed { value: Quantity },
    Defer { reason: String },
    Reject { reason: String },
}

/// Maps the v1 availability model onto protocol handling without collapsing states.
pub fn availability_gate(
    availability: &fde_environment_api::Availability<Quantity>,
) -> RequirementGateV1 {
    match availability {
        fde_environment_api::Availability::Known { value, .. } => {
            RequirementGateV1::Proceed { value: *value }
        }
        fde_environment_api::Availability::Stale { .. } => RequirementGateV1::Defer {
            reason: "requirement observation is stale".into(),
        },
        fde_environment_api::Availability::Unknown => RequirementGateV1::Defer {
            reason: "requirement observation is unknown".into(),
        },
        fde_environment_api::Availability::TemporarilyUnavailable => RequirementGateV1::Defer {
            reason: "requirement source is temporarily unavailable".into(),
        },
        fde_environment_api::Availability::Unsupported => RequirementGateV1::Reject {
            reason: "requirement is unsupported by this world".into(),
        },
    }
}

/// Length-prefixed FNV-1a digest. Deterministic and dependency-free; it is an
/// integrity/idempotency fingerprint, not an authentication mechanism.
pub fn canonical_digest(fields: &[&str]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for field in fields {
        for byte in (field.len() as u64)
            .to_le_bytes()
            .into_iter()
            .chain(field.as_bytes().iter().copied())
        {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x100_0000_01b3);
        }
    }
    format!("fnv1a64:{hash:016x}")
}

/// Adapter endpoint the host drives. A real adapter implements the same
/// serialized protocol over its transport; the trait keeps the harness in-process.
pub trait AdapterEndpointV1 {
    fn identity(&self) -> &AdapterIdentityV1;
    fn capabilities(&self) -> &CapabilityDeclarationV1;
    /// Read the native counters a plan will touch, before any mutation.
    fn observe(&self, keys: &[String]) -> Result<BTreeMap<String, i64>, AdapterFaultV1>;
    fn plan(&self, intent: &EffectIntentV1) -> Result<EffectPlanV1, AdapterFaultV1>;
    /// Must be idempotent per `effect_id`: a redelivered plan returns the stored
    /// receipt without mutating native state again.
    fn apply(&mut self, plan: &EffectPlanV1) -> Result<EffectReceiptV1, AdapterFaultV1>;
    /// Fresh read of native state; never trusted as a self-declared "matches".
    fn verify(&self, receipt: &EffectReceiptV1) -> Result<EffectVerificationV1, AdapterFaultV1>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use fde_environment_api::provenance;

    fn intent(amount: i64) -> EffectIntentV1 {
        EffectIntentV1 {
            schema_version: ADAPTER_PROTOCOL_SCHEMA_VERSION,
            effect_id: "fx-1".into(),
            idempotency_key: "fx-1:key".into(),
            effect: "adjust_budget".into(),
            target: "store".into(),
            native: true,
            requires_manual_balance: false,
            expected_native_version: "snapshot-1".into(),
            cause: None,
            requirement: None,
            native_stock: Some(NativeStockRefV1 {
                organization: OrganizationId(1),
                resource: ResourceId(7),
            }),
            parts: BTreeMap::from([(
                "fuel".into(),
                EffectPartV1 {
                    part_id: "fuel".into(),
                    unit: "litres".into(),
                    amount,
                },
            )]),
        }
    }

    #[test]
    fn digests_are_stable_and_payload_scoped() {
        let first = intent(-10);
        let mut annotated = first.clone();
        annotated.cause = Some(EffectCauseV1 {
            source_id: "game".into(),
            observed_at: Tick::new(3),
            reason: "fuel shortage".into(),
            quantity: None,
        });
        assert_eq!(first.payload_digest(), annotated.payload_digest());
        let mut different_amount = first.clone();
        different_amount.parts.get_mut("fuel").unwrap().amount = -11;
        assert_ne!(first.payload_digest(), different_amount.payload_digest());
        assert!(first.payload_digest().starts_with("fnv1a64:"));
        let plan = EffectPlanV1::new(&first, "lab", EffectScopeV1::Native);
        plan.validate().unwrap();
        assert_eq!(plan.plan_digest, plan.digest());
    }

    #[test]
    fn amounts_are_checked_and_min_is_rejected() {
        assert!(intent(MAX_EFFECT_AMOUNT_SCALED).validate().is_ok());
        assert_eq!(
            intent(i64::MAX).validate(),
            Err(AdapterFaultV1::AmountOutOfRange("fuel".into()))
        );
        assert_eq!(
            intent(i64::MIN).validate(),
            Err(AdapterFaultV1::AmountOutOfRange("fuel".into()))
        );
    }

    #[test]
    fn n_2_a_native_intent_requires_a_native_stock() {
        // N-2: "every native intent needs a baseline" is a protocol invariant, not
        // only a pipeline convenience. A native intent with no stock can never be
        // credited, so it is malformed at the protocol level.
        let mut stockless = intent(-10);
        stockless.native_stock = None;
        assert_eq!(
            stockless.validate(),
            Err(AdapterFaultV1::NativeStockRequired),
            "native: true with native_stock: None is refused"
        );
        let mut virtual_only = stockless;
        virtual_only.native = false;
        virtual_only.validate().unwrap();
        let mut native_stocked = intent(-10);
        native_stocked.native_stock = Some(NativeStockRefV1 {
            organization: OrganizationId(1),
            resource: ResourceId(7),
        });
        native_stocked.validate().unwrap();
    }

    #[test]
    fn partial_outcomes_enumerate_applied_and_unapplied_parts() {
        let request = intent(-10);
        let plan = EffectPlanV1::new(&request, "lab", EffectScopeV1::Native);
        let receipt = EffectReceiptV1 {
            schema_version: ADAPTER_PROTOCOL_SCHEMA_VERSION,
            effect_id: plan.effect_id.clone(),
            idempotency_key: plan.idempotency_key.clone(),
            adapter_id: plan.adapter_id.clone(),
            plan_digest: plan.plan_digest.clone(),
            receipt_sequence: 1,
            recorded_at: Tick::new(4),
            parts: BTreeMap::from([
                ("fuel".into(), PartReceiptV1::Applied { amount: -10 }),
                (
                    "water".into(),
                    PartReceiptV1::Deferred {
                        reason: "insufficient".into(),
                    },
                ),
            ]),
        };
        let mut two_part = request.clone();
        two_part.parts.insert(
            "water".into(),
            EffectPartV1 {
                part_id: "water".into(),
                unit: "l".into(),
                amount: -1,
            },
        );
        let plan = EffectPlanV1::new(&two_part, "lab", EffectScopeV1::Native);
        let mut receipt = receipt;
        receipt.plan_digest = plan.plan_digest.clone();
        receipt.validate(&two_part, &plan).unwrap();
        let outcome = receipt.outcome(Tick::new(5));
        assert_eq!(
            outcome,
            EffectOutcomeV1::Partial {
                effect_id: "fx-1".into(),
                applied: BTreeMap::from([("fuel".into(), -10)]),
                not_applied: BTreeMap::from([(
                    "water".into(),
                    UnappliedPartV1::Deferred {
                        reason: "insufficient".into()
                    }
                )]),
            }
        );
        outcome.validate().unwrap();
    }

    #[test]
    fn availability_states_map_to_distinct_gates() {
        let known = fde_environment_api::Availability::Known {
            value: Quantity::ZERO,
            provenance: provenance(1, 2),
        };
        assert_eq!(
            availability_gate(&known.clone().at(Tick::new(2))),
            RequirementGateV1::Proceed {
                value: Quantity::ZERO
            }
        );
        assert!(matches!(
            availability_gate(&known.at(Tick::new(3))),
            RequirementGateV1::Defer { .. }
        ));
        assert!(matches!(
            availability_gate(&fde_environment_api::Availability::<Quantity>::Unsupported),
            RequirementGateV1::Reject { .. }
        ));
    }

    #[test]
    fn capability_declaration_carries_no_unused_native_authority_field() {
        let declaration = CapabilityDeclarationV1 {
            schema_version: ADAPTER_PROTOCOL_SCHEMA_VERSION,
            identity: AdapterIdentityV1 {
                schema_version: ADAPTER_PROTOCOL_SCHEMA_VERSION,
                adapter_id: "lab".into(),
                api_version: ADAPTER_API_VERSION,
                protocol_version: ADAPTER_PROTOCOL_VERSION,
                content_version: 1,
                save: AdapterSaveBindingV1 {
                    save_id: "s".into(),
                    epoch: "e".into(),
                },
            },
            declared_at: Tick::ZERO,
            capabilities: BTreeMap::from([("adjust_budget".into(), Capability::Supported)]),
        };
        let wire = serde_json::to_value(&declaration).unwrap();
        assert!(
            wire.get("native_authoritative").is_none(),
            "the v1 declaration must not carry an unread native-authority claim"
        );
    }

    #[test]
    fn capability_declaration_identity_versions_are_explicit() {
        let mut identity = AdapterIdentityV1 {
            schema_version: ADAPTER_PROTOCOL_SCHEMA_VERSION,
            adapter_id: "lab".into(),
            api_version: ADAPTER_API_VERSION,
            protocol_version: ADAPTER_PROTOCOL_VERSION,
            content_version: 1,
            save: AdapterSaveBindingV1 {
                save_id: "s".into(),
                epoch: "e".into(),
            },
        };
        identity.validate().unwrap();
        identity.protocol_version = 2;
        assert_eq!(
            identity.validate(),
            Err(AdapterFaultV1::UnsupportedProtocolVersion(2))
        );
    }
}
