//! Versioned, deterministic effect journal.
//!
//! Ordering of writes is what makes recovery safe:
//! 1. `Requested` is persisted before the adapter is allowed to mutate anything.
//! 2. `Applied` is persisted as soon as a receipt exists.
//! 3. `Confirmed` (or `Divergent`) is persisted after independent verification.
//!
//! A crash after step 1 but before step 2 re-dispatches the same stable
//! `effect_id`; the adapter contract makes that idempotent. A crash after step 2
//! never re-dispatches: it only re-verifies.
use super::protocol::{
    ADAPTER_PROTOCOL_SCHEMA_VERSION, AdapterFaultV1, EffectIntentV1, EffectOutcomeV1, EffectPlanV1,
    EffectReceiptV1, EffectVerificationV1, PartReceiptV1,
};
use crate::SaveIdentity;
use fde_types::Tick;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Schema 3 records the authoritative pre-effect quantity per entry so a
/// confirmation can prove whether the game's stock already contains the applied
/// delta. Schema 2 added the owning `adapter_id`; schema 1 had neither. Older and
/// future schemas are refused with a typed `UnsupportedSchema`: the journal
/// format is not frozen and an entry without an owner cannot be routed safely.
pub const EFFECT_JOURNAL_SCHEMA_VERSION: u16 = 3;

/// Version-first probe: reads only the schema version before the typed body, so a
/// genuine older document is refused as unsupported rather than malformed.
#[derive(Deserialize)]
struct SchemaVersionProbeV1 {
    schema_version: u16,
}

/// A host-computed mismatch between expected and observed native state.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DivergenceV1 {
    pub expected: i64,
    pub observed: i64,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum JournalStateV1 {
    Requested {
        planned_at: Tick,
        /// `None` until the host has an adapter plan; pre-dispatch outcomes carry
        /// no plan at all.
        plan_digest: Option<String>,
    },
    Applied {
        plan_digest: String,
        receipt: Box<EffectReceiptV1>,
        applied_at: Tick,
    },
    Confirmed {
        receipt: Box<EffectReceiptV1>,
        verification: Box<EffectVerificationV1>,
        outcome: Box<EffectOutcomeV1>,
        confirmed_at: Tick,
    },
    Divergent {
        receipt: Box<EffectReceiptV1>,
        verification: Box<EffectVerificationV1>,
        divergent: BTreeMap<String, DivergenceV1>,
        verified_at: Tick,
    },
    Rejected {
        reason: String,
        receipt: Option<Box<EffectReceiptV1>>,
        at: Tick,
    },
    Deferred {
        reason: String,
        plan_digest: Option<String>,
        receipt: Option<Box<EffectReceiptV1>>,
        retry_at: Tick,
    },
}

impl JournalStateV1 {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Requested { .. } => "requested",
            Self::Applied { .. } => "applied",
            Self::Confirmed { .. } => "confirmed",
            Self::Divergent { .. } => "divergent",
            Self::Rejected { .. } => "rejected",
            Self::Deferred { .. } => "deferred",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JournalEntryV1 {
    /// Monotonic journal sequence, assigned once when the request is recorded.
    pub sequence: u64,
    /// Adapter that owns this effect. Recovery routes the entry back to it.
    pub adapter_id: String,
    pub intent: EffectIntentV1,
    pub intent_digest: String,
    /// Native pre-state observed by the host before planning; verification compares
    /// against this value, never against an adapter-declared "matches" flag.
    pub baseline: BTreeMap<String, i64>,
    /// Authoritative quantity the host held for `intent.native_stock` at the last
    /// pre-effect moment (the first dispatch attempt, or the request when it was
    /// never dispatched). Confirmation compares the currently held quantity against
    /// this baseline and the receipt delta: equal to `baseline + delta` means the
    /// game's own state already includes the effect. A fresh `Known` report and an
    /// expired `Stale.last` report both qualify. `None` means no authoritative
    /// quantity was available when the request was recorded. It is not a runtime
    /// outcome for an applied effect (the first dispatch attempt refreshes it and
    /// refuses when there is still no quantity), but it *is* an ordinary value for
    /// a native request that a gate rejected or deferred before any dispatch (F-3R).
    pub native_authority_baseline: Option<i64>,
    pub attempts: u32,
    pub state: JournalStateV1,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EffectJournalV1 {
    pub schema_version: u16,
    pub save: SaveIdentity,
    pub next_sequence: u64,
    entries: BTreeMap<String, JournalEntryV1>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RequestDisposition {
    New,
    Existing {
        state: JournalStateV1,
        attempts: u32,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum JournalError {
    UnsupportedSchema(u16),
    WrongSave,
    Invalid(String),
    EffectIdConflict {
        effect_id: String,
    },
    UnknownEffect(String),
    InvalidTransition {
        effect_id: String,
        state: &'static str,
        operation: &'static str,
    },
    DigestMismatch {
        effect_id: String,
    },
    Overflow,
}

impl EffectJournalV1 {
    pub fn new(save: SaveIdentity) -> Self {
        Self {
            schema_version: EFFECT_JOURNAL_SCHEMA_VERSION,
            save,
            next_sequence: 1,
            entries: BTreeMap::new(),
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn entry(&self, effect_id: &str) -> Option<&JournalEntryV1> {
        self.entries.get(effect_id)
    }

    pub fn entries(&self) -> Vec<&JournalEntryV1> {
        let mut entries: Vec<_> = self.entries.values().collect();
        entries.sort_by_key(|entry| entry.sequence);
        entries
    }

    /// Effects that still need host work at `now`, in journal order.
    pub fn pending(&self, now: Tick) -> Vec<&JournalEntryV1> {
        self.entries()
            .into_iter()
            .filter(|entry| match &entry.state {
                JournalStateV1::Requested { .. } | JournalStateV1::Applied { .. } => true,
                JournalStateV1::Deferred { retry_at, .. } => *retry_at <= now,
                _ => false,
            })
            .collect()
    }

    pub fn result(&self, effect_id: &str) -> Option<&EffectOutcomeV1> {
        match &self.entry(effect_id)?.state {
            JournalStateV1::Confirmed { outcome, .. } => Some(outcome),
            _ => None,
        }
    }

    /// Records the request before any native mutation. Re-requesting the same
    /// effect semantics returns the existing entry; a different payload under the
    /// same stable ID is a hard conflict and changes nothing.
    pub fn request(
        &mut self,
        adapter_id: &str,
        intent: EffectIntentV1,
        baseline: BTreeMap<String, i64>,
        native_authority_baseline: Option<i64>,
        tick: Tick,
    ) -> Result<RequestDisposition, JournalError> {
        intent
            .validate()
            .map_err(|error| JournalError::Invalid(error.to_string()))?;
        if adapter_id.trim().is_empty() {
            return Err(JournalError::Invalid("journal entry has no adapter".into()));
        }
        if !baseline.keys().all(|part| intent.parts.contains_key(part)) {
            return Err(JournalError::Invalid(
                "baseline names a part outside the intent".into(),
            ));
        }
        if let Some(baseline) = native_authority_baseline
            && (baseline < 0 || !intent.native || intent.native_stock.is_none())
        {
            return Err(JournalError::Invalid(
                "native authority baseline must be nonnegative and belong to a native stock intent"
                    .into(),
            ));
        }
        let digest = intent.payload_digest();
        if let Some(existing) = self.entries.get(&intent.effect_id) {
            if existing.intent_digest == digest && existing.baseline == baseline {
                return Ok(RequestDisposition::Existing {
                    state: existing.state.clone(),
                    attempts: existing.attempts,
                });
            }
            return Err(JournalError::EffectIdConflict {
                effect_id: intent.effect_id,
            });
        }
        let sequence = self.next_sequence;
        let next_sequence = sequence.checked_add(1).ok_or(JournalError::Overflow)?;
        let effect_id = intent.effect_id.clone();
        self.entries.insert(
            effect_id,
            JournalEntryV1 {
                sequence,
                adapter_id: adapter_id.into(),
                intent,
                intent_digest: digest,
                baseline,
                native_authority_baseline,
                attempts: 0,
                state: JournalStateV1::Requested {
                    planned_at: tick,
                    plan_digest: None,
                },
            },
        );
        self.next_sequence = next_sequence;
        Ok(RequestDisposition::New)
    }

    /// Records the adapter plan for an entry that was requested before planning
    /// (or re-planned for a retry).
    pub fn record_planned(
        &mut self,
        effect_id: &str,
        plan_digest: String,
        tick: Tick,
    ) -> Result<(), JournalError> {
        if plan_digest.trim().is_empty() {
            return Err(JournalError::Invalid("empty plan digest".into()));
        }
        let entry = self
            .entries
            .get_mut(effect_id)
            .ok_or_else(|| JournalError::UnknownEffect(effect_id.into()))?;
        match &entry.state {
            JournalStateV1::Requested { .. } | JournalStateV1::Deferred { .. } => {}
            other => {
                return Err(JournalError::InvalidTransition {
                    effect_id: effect_id.into(),
                    state: other.label(),
                    operation: "plan",
                });
            }
        }
        if tick < entry_base_tick(entry) {
            return Err(JournalError::Invalid(
                "a plan cannot predate its request".into(),
            ));
        }
        entry.state = JournalStateV1::Requested {
            planned_at: tick,
            plan_digest: Some(plan_digest),
        };
        Ok(())
    }

    /// Records the host-observed pre-state before a plan is dispatched.
    pub fn set_baseline(
        &mut self,
        effect_id: &str,
        baseline: BTreeMap<String, i64>,
    ) -> Result<(), JournalError> {
        let entry = self
            .entries
            .get_mut(effect_id)
            .ok_or_else(|| JournalError::UnknownEffect(effect_id.into()))?;
        if !baseline
            .keys()
            .all(|part| entry.intent.parts.contains_key(part))
        {
            return Err(JournalError::Invalid(
                "baseline names a part outside the intent".into(),
            ));
        }
        if !matches!(
            entry.state,
            JournalStateV1::Requested { .. } | JournalStateV1::Deferred { .. }
        ) {
            return Err(JournalError::InvalidTransition {
                effect_id: effect_id.into(),
                state: entry.state.label(),
                operation: "baseline",
            });
        }
        entry.baseline = baseline;
        Ok(())
    }

    /// Counts a dispatch attempt before native state may change. Persisted so a
    /// crash cannot hide that the adapter was already asked to apply the effect.
    ///
    /// The first attempt also records the authoritative pre-effect baseline: that is
    /// the last moment before the effect may mutate the game, so a deferral that
    /// spans authoritative observations cannot compare the confirmation against a
    /// stale pre-request quantity. A baseline that was already recorded when the
    /// request was journaled (a gate-rejected or gate-deferred native request) is
    /// replaced by the fresher one, because nothing has been applied yet.
    ///
    /// The baseline is deliberately *not* refreshed on later attempts. A failed
    /// attempt that did not mutate the game therefore keeps the failed attempt's
    /// baseline, so a retry that applies after an unrelated authoritative change
    /// can absorb a delta the game never received — the confirmed total then
    /// under-counts the game until the next authoritative report. That report is
    /// observed after the confirmation, so `NativeAuthorityV1::observe` retires the
    /// credit and the total becomes authentic: a brief under-count, never a
    /// permanent over-count. Refreshing on every attempt would instead double count
    /// when the failed attempt did mutate the game (the new baseline would already
    /// contain the delta). See the authority contract for the full trade-off.
    pub fn record_attempt(
        &mut self,
        effect_id: &str,
        native_authority_baseline: Option<i64>,
    ) -> Result<u32, JournalError> {
        let entry = self
            .entries
            .get_mut(effect_id)
            .ok_or_else(|| JournalError::UnknownEffect(effect_id.into()))?;
        if !matches!(entry.state, JournalStateV1::Requested { .. }) {
            return Err(JournalError::InvalidTransition {
                effect_id: effect_id.into(),
                state: entry.state.label(),
                operation: "attempt",
            });
        }
        if entry.attempts == 0
            && let Some(baseline) = native_authority_baseline
        {
            if baseline < 0 {
                return Err(JournalError::Invalid(
                    "native authority baseline must be nonnegative".into(),
                ));
            }
            entry.native_authority_baseline = Some(baseline);
        }
        entry.attempts = entry
            .attempts
            .checked_add(1)
            .ok_or(JournalError::Overflow)?;
        Ok(entry.attempts)
    }

    pub fn record_applied(
        &mut self,
        effect_id: &str,
        plan: &EffectPlanV1,
        receipt: EffectReceiptV1,
        tick: Tick,
    ) -> Result<(), JournalError> {
        let entry = self
            .entries
            .get_mut(effect_id)
            .ok_or_else(|| JournalError::UnknownEffect(effect_id.into()))?;
        let plan_digest = match &entry.state {
            JournalStateV1::Requested { plan_digest, .. } => plan_digest.clone(),
            other => {
                return Err(JournalError::InvalidTransition {
                    effect_id: effect_id.into(),
                    state: other.label(),
                    operation: "apply",
                });
            }
        };
        if plan_digest.as_deref() != Some(plan.plan_digest.as_str()) {
            return Err(JournalError::DigestMismatch {
                effect_id: effect_id.into(),
            });
        }
        receipt
            .validate(&entry.intent, plan)
            .map_err(|error| JournalError::Invalid(error.to_string()))?;
        if receipt.recorded_at > tick {
            return Err(JournalError::Invalid(
                "receipt recorded in the future".into(),
            ));
        }
        entry.state = JournalStateV1::Applied {
            plan_digest: plan.plan_digest.clone(),
            receipt: Box::new(receipt),
            applied_at: tick,
        };
        Ok(())
    }

    pub fn record_confirmed(
        &mut self,
        effect_id: &str,
        verification: EffectVerificationV1,
        outcome: EffectOutcomeV1,
        tick: Tick,
    ) -> Result<(), JournalError> {
        let entry = self
            .entries
            .get_mut(effect_id)
            .ok_or_else(|| JournalError::UnknownEffect(effect_id.into()))?;
        let receipt = match &entry.state {
            JournalStateV1::Applied { receipt, .. } => receipt.clone(),
            other => {
                return Err(JournalError::InvalidTransition {
                    effect_id: effect_id.into(),
                    state: other.label(),
                    operation: "confirm",
                });
            }
        };
        verification
            .validate(&receipt)
            .map_err(|error| JournalError::Invalid(error.to_string()))?;
        outcome
            .validate()
            .map_err(|error| JournalError::Invalid(error.to_string()))?;
        if outcome.effect_id() != effect_id || !outcome.is_applied() {
            return Err(JournalError::Invalid(
                "confirmed outcome must be applied or partial for this effect".into(),
            ));
        }
        if outcome.applied_parts() != receipt_applied(&receipt) {
            return Err(JournalError::Invalid(
                "outcome parts do not match the receipt".into(),
            ));
        }
        if verification.observed_at > tick || receipt.recorded_at > verification.observed_at {
            return Err(JournalError::Invalid(
                "confirmation timestamps are out of order".into(),
            ));
        }
        entry.state = JournalStateV1::Confirmed {
            receipt,
            verification: Box::new(verification),
            outcome: Box::new(outcome),
            confirmed_at: tick,
        };
        Ok(())
    }

    pub fn record_divergent(
        &mut self,
        effect_id: &str,
        verification: EffectVerificationV1,
        divergent: BTreeMap<String, DivergenceV1>,
        tick: Tick,
    ) -> Result<(), JournalError> {
        let entry = self
            .entries
            .get_mut(effect_id)
            .ok_or_else(|| JournalError::UnknownEffect(effect_id.into()))?;
        let receipt = match &entry.state {
            JournalStateV1::Applied { receipt, .. } => receipt.clone(),
            other => {
                return Err(JournalError::InvalidTransition {
                    effect_id: effect_id.into(),
                    state: other.label(),
                    operation: "diverge",
                });
            }
        };
        verification
            .validate(&receipt)
            .map_err(|error| JournalError::Invalid(error.to_string()))?;
        if divergent.is_empty() {
            return Err(JournalError::Invalid(
                "a divergence must name at least one part".into(),
            ));
        }
        if !divergent
            .keys()
            .all(|part| receipt.parts.contains_key(part))
        {
            return Err(JournalError::Invalid(
                "divergence names a part outside the receipt".into(),
            ));
        }
        if verification.observed_at > tick || receipt.recorded_at > verification.observed_at {
            return Err(JournalError::Invalid(
                "divergence timestamps are out of order".into(),
            ));
        }
        entry.state = JournalStateV1::Divergent {
            receipt,
            verification: Box::new(verification),
            divergent,
            verified_at: tick,
        };
        Ok(())
    }

    pub fn record_rejected(
        &mut self,
        effect_id: &str,
        reason: String,
        receipt: Option<EffectReceiptV1>,
        tick: Tick,
    ) -> Result<(), JournalError> {
        let entry = self
            .entries
            .get_mut(effect_id)
            .ok_or_else(|| JournalError::UnknownEffect(effect_id.into()))?;
        if !matches!(
            entry.state,
            JournalStateV1::Requested { .. } | JournalStateV1::Applied { .. }
        ) {
            return Err(JournalError::InvalidTransition {
                effect_id: effect_id.into(),
                state: entry.state.label(),
                operation: "reject",
            });
        }
        if reason.trim().is_empty() {
            return Err(JournalError::Invalid("rejection needs a reason".into()));
        }
        entry.state = JournalStateV1::Rejected {
            reason,
            receipt: receipt.map(Box::new),
            at: tick,
        };
        Ok(())
    }

    pub fn record_deferred(
        &mut self,
        effect_id: &str,
        reason: String,
        plan_digest: Option<String>,
        receipt: Option<EffectReceiptV1>,
        retry_at: Tick,
    ) -> Result<(), JournalError> {
        let entry = self
            .entries
            .get_mut(effect_id)
            .ok_or_else(|| JournalError::UnknownEffect(effect_id.into()))?;
        if !matches!(
            entry.state,
            JournalStateV1::Requested { .. } | JournalStateV1::Applied { .. }
        ) {
            return Err(JournalError::InvalidTransition {
                effect_id: effect_id.into(),
                state: entry.state.label(),
                operation: "defer",
            });
        }
        if reason.trim().is_empty() {
            return Err(JournalError::Invalid("deferral needs a reason".into()));
        }
        entry.state = JournalStateV1::Deferred {
            reason,
            plan_digest,
            receipt: receipt.map(Box::new),
            retry_at,
        };
        Ok(())
    }

    /// Re-opens a deferred effect for a new attempt at or after `retry_at`.
    pub fn retry(&mut self, effect_id: &str, tick: Tick) -> Result<bool, JournalError> {
        let entry = self
            .entries
            .get_mut(effect_id)
            .ok_or_else(|| JournalError::UnknownEffect(effect_id.into()))?;
        let (plan_digest, retry_at) = match &entry.state {
            JournalStateV1::Deferred {
                plan_digest,
                retry_at,
                ..
            } => (plan_digest.clone(), *retry_at),
            _ => return Ok(false),
        };
        if tick < retry_at {
            return Ok(false);
        }
        entry.state = JournalStateV1::Requested {
            planned_at: tick,
            plan_digest,
        };
        Ok(true)
    }

    pub fn to_json(&self) -> Result<String, JournalError> {
        serde_json::to_string(self).map_err(|error| JournalError::Invalid(error.to_string()))
    }

    /// Full ingress validation. Forged digests, duplicate sequences, foreign
    /// saves and inconsistent state transitions are refused without mutation.
    ///
    /// The schema version is probed before the typed body is parsed, so a genuine
    /// older document (whose body no longer matches this schema) is refused as
    /// `UnsupportedSchema`, never as malformed.
    pub fn from_json(
        json: &str,
        expected_save: SaveIdentity,
        now: Tick,
    ) -> Result<Self, JournalError> {
        let probe: SchemaVersionProbeV1 =
            serde_json::from_str(json).map_err(|error| JournalError::Invalid(error.to_string()))?;
        if probe.schema_version != EFFECT_JOURNAL_SCHEMA_VERSION {
            return Err(JournalError::UnsupportedSchema(probe.schema_version));
        }
        let journal: Self =
            serde_json::from_str(json).map_err(|error| JournalError::Invalid(error.to_string()))?;
        if journal.save != expected_save {
            return Err(JournalError::WrongSave);
        }
        if journal.next_sequence == 0 {
            return Err(JournalError::Invalid(
                "next_sequence must be positive".into(),
            ));
        }
        let mut sequences = BTreeMap::new();
        for (effect_id, entry) in &journal.entries {
            if effect_id != &entry.intent.effect_id {
                return Err(JournalError::Invalid(
                    "journal key does not match the effect id".into(),
                ));
            }
            if entry.adapter_id.trim().is_empty() {
                return Err(JournalError::Invalid("journal entry has no adapter".into()));
            }
            entry
                .intent
                .validate()
                .map_err(|error| JournalError::Invalid(error.to_string()))?;
            if entry.intent_digest != entry.intent.payload_digest() {
                return Err(JournalError::DigestMismatch {
                    effect_id: effect_id.clone(),
                });
            }
            if !entry
                .baseline
                .keys()
                .all(|part| entry.intent.parts.contains_key(part))
            {
                return Err(JournalError::Invalid(
                    "baseline names a part outside the intent".into(),
                ));
            }
            if let Some(baseline) = entry.native_authority_baseline
                && (baseline < 0 || !entry.intent.native || entry.intent.native_stock.is_none())
            {
                return Err(JournalError::Invalid(
                    "native authority baseline must be nonnegative and belong to a native stock intent"
                        .into(),
                ));
            }
            if entry.sequence == 0 || entry.sequence >= journal.next_sequence {
                return Err(JournalError::Invalid(
                    "journal sequence is out of range".into(),
                ));
            }
            if sequences.insert(entry.sequence, effect_id).is_some() {
                return Err(JournalError::Invalid("duplicate journal sequence".into()));
            }
            validate_state(effect_id, entry, now)?;
        }
        // Every sequence is distinct and below `next_sequence`. The only way the
        // count can fill `1..next_sequence` is for the sequences to form exactly
        // `1..=highest`; a gap such as {1,3} leaves a hole the count exposes.
        let expected_next = u64::try_from(sequences.len())
            .ok()
            .and_then(|count| count.checked_add(1));
        if expected_next != Some(journal.next_sequence) {
            return Err(JournalError::Invalid(
                "journal sequence is not contiguous".into(),
            ));
        }
        Ok(journal)
    }
}

fn validate_state(effect_id: &str, entry: &JournalEntryV1, now: Tick) -> Result<(), JournalError> {
    match &entry.state {
        JournalStateV1::Requested {
            planned_at,
            plan_digest,
        } => {
            if *planned_at > now {
                return Err(JournalError::Invalid(
                    "request planned in the future".into(),
                ));
            }
            if plan_digest
                .as_ref()
                .is_some_and(|digest| digest.trim().is_empty())
            {
                return Err(JournalError::Invalid("empty plan digest".into()));
            }
        }
        JournalStateV1::Applied {
            plan_digest,
            receipt,
            applied_at,
        } => {
            if entry.baseline.keys().ne(entry.intent.parts.keys()) {
                return Err(JournalError::Invalid(
                    "an applied effect needs a full baseline".into(),
                ));
            }
            if receipt.plan_digest != *plan_digest
                || receipt.effect_id != entry.intent.effect_id
                || receipt.idempotency_key != entry.intent.idempotency_key
            {
                return Err(JournalError::DigestMismatch {
                    effect_id: effect_id.into(),
                });
            }
            receipt
                .parts
                .keys()
                .eq(entry.intent.parts.keys())
                .then_some(())
                .ok_or_else(|| {
                    JournalError::Invalid("receipt does not cover the intent parts".into())
                })?;
            for (part, receipt) in &receipt.parts {
                if let PartReceiptV1::Applied { amount } = receipt
                    && *amount != entry.intent.parts[part].amount
                {
                    return Err(JournalError::Invalid(
                        "applied amount differs from the intent".into(),
                    ));
                }
            }
            if *applied_at > now || receipt.recorded_at > *applied_at {
                return Err(JournalError::Invalid(
                    "applied timestamps are out of order".into(),
                ));
            }
            if entry.attempts == 0 {
                return Err(JournalError::Invalid(
                    "an applied effect needs at least one attempt".into(),
                ));
            }
        }
        JournalStateV1::Confirmed {
            receipt,
            verification,
            outcome,
            confirmed_at,
        } => {
            if entry.baseline.keys().ne(entry.intent.parts.keys()) {
                return Err(JournalError::Invalid(
                    "a confirmed effect needs a full baseline".into(),
                ));
            }
            validate_receipt_against_intent(entry, receipt)?;
            verification
                .validate(receipt)
                .map_err(|error| JournalError::Invalid(error.to_string()))?;
            if receipt.plan_digest != verification.plan_digest
                || verification.receipt_sequence != receipt.receipt_sequence
                || verification.effect_id != entry.intent.effect_id
                || !verification.counters.keys().eq(entry.intent.parts.keys())
                || outcome.effect_id() != entry.intent.effect_id
                || !outcome.is_applied()
                || outcome.applied_parts() != receipt_applied(receipt)
            {
                return Err(JournalError::Invalid(
                    "confirmed state is internally inconsistent".into(),
                ));
            }
            if *confirmed_at > now
                || receipt.recorded_at > verification.observed_at
                || verification.observed_at > *confirmed_at
            {
                return Err(JournalError::Invalid(
                    "confirmed timestamps are out of order".into(),
                ));
            }
            // Same host-side derivation the runtime uses: the expected counter is
            // the recorded baseline plus the receipt delta. A forged persisted
            // confirmation must not reload as valid.
            if !verify_counters(entry, receipt, verification)?.is_empty() {
                return Err(JournalError::Invalid(
                    "persisted confirmation diverges from the recorded baseline".into(),
                ));
            }
        }
        JournalStateV1::Divergent {
            receipt,
            verification,
            divergent,
            verified_at,
        } => {
            if entry.baseline.keys().ne(entry.intent.parts.keys()) {
                return Err(JournalError::Invalid(
                    "a divergent effect needs a full baseline".into(),
                ));
            }
            if receipt.plan_digest != verification.plan_digest
                || verification.receipt_sequence != receipt.receipt_sequence
                || divergent.is_empty()
                || !divergent
                    .keys()
                    .all(|part| receipt.parts.contains_key(part))
            {
                return Err(JournalError::Invalid(
                    "divergent state is internally inconsistent".into(),
                ));
            }
            if *verified_at > now || verification.observed_at > *verified_at {
                return Err(JournalError::Invalid(
                    "divergent timestamps are out of order".into(),
                ));
            }
        }
        JournalStateV1::Rejected {
            reason,
            receipt,
            at,
        } => {
            if reason.trim().is_empty() || *at > now {
                return Err(JournalError::Invalid("rejected state is invalid".into()));
            }
            if let Some(receipt) = receipt {
                validate_receipt_against_intent(entry, receipt)?;
                if receipt.recorded_at > now {
                    return Err(JournalError::Invalid(
                        "rejected receipt is in the future".into(),
                    ));
                }
            }
        }
        JournalStateV1::Deferred {
            reason,
            plan_digest,
            receipt,
            ..
        } => {
            if reason.trim().is_empty()
                || plan_digest
                    .as_ref()
                    .is_some_and(|digest| digest.trim().is_empty())
            {
                return Err(JournalError::Invalid("deferred state is invalid".into()));
            }
            if let Some(receipt) = receipt {
                validate_receipt_against_intent(entry, receipt)?;
                if let Some(digest) = plan_digest
                    && receipt.plan_digest != *digest
                {
                    return Err(JournalError::DigestMismatch {
                        effect_id: effect_id.into(),
                    });
                }
                if receipt.recorded_at > now {
                    return Err(JournalError::Invalid(
                        "deferred receipt is in the future".into(),
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Identity, coverage and amount checks shared by every journal state that may
/// carry an adapter receipt. A receipt is never trusted just because it is
/// persisted; it must still belong to the recorded intent.
fn validate_receipt_against_intent(
    entry: &JournalEntryV1,
    receipt: &EffectReceiptV1,
) -> Result<(), JournalError> {
    if receipt.schema_version != ADAPTER_PROTOCOL_SCHEMA_VERSION {
        return Err(JournalError::Invalid(format!(
            "unsupported receipt schema version {}",
            receipt.schema_version
        )));
    }
    if receipt.effect_id != entry.intent.effect_id
        || receipt.idempotency_key != entry.intent.idempotency_key
    {
        return Err(JournalError::DigestMismatch {
            effect_id: entry.intent.effect_id.clone(),
        });
    }
    if receipt.receipt_sequence == 0 {
        return Err(JournalError::Invalid(
            "receipt sequence must be positive".into(),
        ));
    }
    if !receipt.parts.keys().eq(entry.intent.parts.keys()) {
        return Err(JournalError::Invalid(
            "receipt does not cover the intent parts".into(),
        ));
    }
    for (part, part_receipt) in &receipt.parts {
        match part_receipt {
            PartReceiptV1::Applied { amount } if *amount != entry.intent.parts[part].amount => {
                return Err(JournalError::Invalid(
                    "applied amount differs from the intent".into(),
                ));
            }
            PartReceiptV1::Rejected { reason } | PartReceiptV1::Deferred { reason }
                if reason.trim().is_empty() =>
            {
                return Err(JournalError::Invalid("receipt reason is empty".into()));
            }
            _ => {}
        }
    }
    Ok(())
}

/// Re-derives the expected counter for every planned part from the recorded
/// baseline plus the receipt, mirroring the runtime verifier. A missing planned
/// part is an error, never a known zero.
fn verify_counters(
    entry: &JournalEntryV1,
    receipt: &EffectReceiptV1,
    verification: &EffectVerificationV1,
) -> Result<BTreeMap<String, DivergenceV1>, JournalError> {
    let mut divergent = BTreeMap::new();
    for (part, part_receipt) in &receipt.parts {
        let baseline =
            entry.baseline.get(part).copied().ok_or_else(|| {
                JournalError::Invalid("baseline is missing a planned part".into())
            })?;
        let delta = match part_receipt {
            PartReceiptV1::Applied { amount } => *amount,
            _ => 0,
        };
        let expected = baseline.checked_add(delta).ok_or(JournalError::Overflow)?;
        let observed = verification
            .counters
            .get(part)
            .map(|counter| counter.observed_scaled)
            .ok_or_else(|| {
                JournalError::Invalid("verification is missing a planned part".into())
            })?;
        if observed != expected {
            divergent.insert(part.clone(), DivergenceV1 { expected, observed });
        }
    }
    Ok(divergent)
}

fn receipt_applied(receipt: &EffectReceiptV1) -> BTreeMap<String, i64> {
    receipt
        .parts
        .iter()
        .filter_map(|(part, receipt)| match receipt {
            PartReceiptV1::Applied { amount } => Some((part.clone(), *amount)),
            _ => None,
        })
        .collect()
}

impl From<AdapterFaultV1> for JournalError {
    fn from(fault: AdapterFaultV1) -> Self {
        JournalError::Invalid(fault.to_string())
    }
}

fn entry_base_tick(entry: &JournalEntryV1) -> Tick {
    match &entry.state {
        JournalStateV1::Requested { planned_at, .. } => *planned_at,
        _ => Tick::ZERO,
    }
}
