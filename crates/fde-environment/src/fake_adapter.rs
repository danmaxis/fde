//! Deterministic, scriptable in-memory game adapter.
//!
//! It exercises the whole G17 pipeline without wall time, a filesystem, an async
//! runtime or a game API: tests script observations (optionally from several guest
//! sources), seed native counters, drive effect requests through the host and read
//! back receipts/verification. Applying the same `effect_id` twice is idempotent.
use fde_host::adapter::protocol::{
    ADAPTER_API_VERSION, ADAPTER_PROTOCOL_SCHEMA_VERSION, ADAPTER_PROTOCOL_VERSION,
    AdapterEndpointV1, AdapterFaultV1, AdapterIdentityV1, AdapterSaveBindingV1,
    CapabilityDeclarationV1, EffectIntentV1, EffectPlanV1, EffectReceiptV1, EffectScopeV1,
    EffectVerificationV1, PartReceiptV1, VerifiedCounterV1,
};
use fde_host::{Capability, Observation, ObservationKind, SaveIdentity};
use fde_types::Tick;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

struct ObservationScriptV1<'a> {
    source: &'a str,
    subject: &'a str,
    property: &'a str,
    value: serde_json::Value,
    kind: ObservationKind,
    tick: Tick,
    expires_at: Option<Tick>,
}

/// Default effect names the fake adapter understands.
pub const DEFAULT_SUPPORTED_EFFECT: &str = "adjust_patrol_budget";
pub const DEFAULT_PRODUCTION_EFFECT: &str = "produce_native_stock";
pub const DEFAULT_UNSUPPORTED_EFFECT: &str = "create_native_faction";

#[derive(Clone, Debug)]
pub struct FakeAdapterV1 {
    identity: AdapterIdentityV1,
    declaration: CapabilityDeclarationV1,
    tick: Tick,
    native_version: String,
    counters: BTreeMap<String, i64>,
    receipts: BTreeMap<String, EffectReceiptV1>,
    applications: BTreeMap<String, u32>,
    apply_calls: u32,
    next_receipt_sequence: u64,
    faults: VecDeque<AdapterFaultV1>,
    verify_override: Option<BTreeMap<String, i64>>,
    observations: Vec<Observation>,
    next_sequence: BTreeMap<String, u64>,
}

impl FakeAdapterV1 {
    pub fn new(adapter_id: impl Into<String>, save: SaveIdentity, tick: Tick) -> Self {
        let identity = AdapterIdentityV1 {
            schema_version: ADAPTER_PROTOCOL_SCHEMA_VERSION,
            adapter_id: adapter_id.into(),
            api_version: ADAPTER_API_VERSION,
            protocol_version: ADAPTER_PROTOCOL_VERSION,
            content_version: 1,
            save: AdapterSaveBindingV1::from_save(&save),
        };
        let mut capabilities = BTreeMap::new();
        capabilities.insert(DEFAULT_SUPPORTED_EFFECT.into(), Capability::Supported);
        capabilities.insert(DEFAULT_PRODUCTION_EFFECT.into(), Capability::Supported);
        capabilities.insert(DEFAULT_UNSUPPORTED_EFFECT.into(), Capability::Unsupported);
        capabilities.insert(
            "observe_death".into(),
            Capability::Limited {
                reason: "death is reported by the game only while the cell is loaded".into(),
            },
        );
        let declaration = CapabilityDeclarationV1 {
            schema_version: ADAPTER_PROTOCOL_SCHEMA_VERSION,
            identity: identity.clone(),
            declared_at: tick,
            capabilities,
            native_authoritative: BTreeSet::new(),
        };
        Self {
            identity,
            declaration,
            tick,
            native_version: "snapshot-1".into(),
            counters: BTreeMap::new(),
            receipts: BTreeMap::new(),
            applications: BTreeMap::new(),
            apply_calls: 0,
            next_receipt_sequence: 1,
            faults: VecDeque::new(),
            verify_override: None,
            observations: Vec::new(),
            next_sequence: BTreeMap::new(),
        }
    }

    pub fn declaration(&self) -> CapabilityDeclarationV1 {
        self.declaration.clone()
    }

    pub fn tick(&self) -> Tick {
        self.tick
    }

    pub fn advance_to(&mut self, tick: Tick) {
        self.tick = tick;
    }

    pub fn set_native_version(&mut self, version: impl Into<String>) {
        self.native_version = version.into();
    }

    pub fn declare_capability(&mut self, effect: &str, capability: Capability) {
        self.declaration
            .capabilities
            .insert(effect.into(), capability);
    }

    pub fn mark_native_authoritative(&mut self, effect: &str) {
        self.declaration.native_authoritative.insert(effect.into());
    }

    pub fn seed_counter(&mut self, key: &str, scaled: i64) {
        self.counters.insert(key.into(), scaled);
    }

    pub fn counter(&self, key: &str) -> i64 {
        self.counters.get(key).copied().unwrap_or(0)
    }

    pub fn apply_calls(&self) -> u32 {
        self.apply_calls
    }

    pub fn applications(&self, effect_id: &str) -> u32 {
        self.applications.get(effect_id).copied().unwrap_or(0)
    }

    pub fn fail_next_apply(&mut self, fault: AdapterFaultV1) {
        self.faults.push_back(fault);
    }

    /// Reports native state the host did not expect, so verification must diverge.
    pub fn override_next_verification(&mut self, counters: BTreeMap<String, i64>) {
        self.verify_override = Some(counters);
    }

    /// Scripts an integer state observation. `source` is the guest source name and
    /// therefore participates in deterministic ordering and precedence.
    pub fn script_state(
        &mut self,
        source: &str,
        subject: &str,
        property: &str,
        value: i64,
        tick: Tick,
        expires_at: Option<Tick>,
    ) {
        self.push_observation(ObservationScriptV1 {
            source,
            subject,
            property,
            value: serde_json::Value::from(value),
            kind: ObservationKind::State,
            tick,
            expires_at,
        });
    }

    pub fn script_json_state(
        &mut self,
        source: &str,
        subject: &str,
        property: &str,
        value: serde_json::Value,
        tick: Tick,
        expires_at: Option<Tick>,
    ) {
        self.push_observation(ObservationScriptV1 {
            source,
            subject,
            property,
            value,
            kind: ObservationKind::State,
            tick,
            expires_at,
        });
    }

    pub fn script_death(&mut self, source: &str, subject: &str, tick: Tick) {
        self.push_observation(ObservationScriptV1 {
            source,
            subject,
            property: "alive",
            value: serde_json::Value::Bool(false),
            kind: ObservationKind::Death,
            tick,
            expires_at: None,
        });
    }

    fn push_observation(&mut self, script: ObservationScriptV1<'_>) {
        let source = script.source;
        let sequence = self.next_sequence.entry(source.into()).or_insert(0);
        *sequence += 1;
        self.observations.push(Observation {
            schema_version: 1,
            message_id: format!("{}:{}:{}", self.identity.adapter_id, source, *sequence),
            source: source.into(),
            source_sequence: *sequence,
            save: SaveIdentity {
                save_id: self.identity.save.save_id.clone(),
                epoch: self.identity.save.epoch.clone(),
            },
            tick: script.tick.get(),
            subject: script.subject.into(),
            property: script.property.into(),
            kind: script.kind,
            value: script.value,
            provenance: format!("adapter:{}:{source}", self.identity.adapter_id),
            expires_at_tick: script.expires_at.map(Tick::get),
        });
    }

    /// Returns scripted observations in stable guest-source order (source, then
    /// per-source sequence), independent of the order tests scripted them.
    pub fn drain_observations(&mut self) -> Vec<Observation> {
        let mut drained = std::mem::take(&mut self.observations);
        drained.sort_by(|left, right| {
            (&left.source, left.source_sequence).cmp(&(&right.source, right.source_sequence))
        });
        drained
    }

    pub fn pending_observations(&self) -> usize {
        self.observations.len()
    }
}

impl AdapterEndpointV1 for FakeAdapterV1 {
    fn identity(&self) -> &AdapterIdentityV1 {
        &self.identity
    }

    fn capabilities(&self) -> &CapabilityDeclarationV1 {
        &self.declaration
    }

    fn observe(&self, keys: &[String]) -> Result<BTreeMap<String, i64>, AdapterFaultV1> {
        Ok(keys
            .iter()
            .map(|key| (key.clone(), self.counter(key)))
            .collect())
    }

    fn plan(&self, intent: &EffectIntentV1) -> Result<EffectPlanV1, AdapterFaultV1> {
        intent.validate()?;
        match self.declaration.capability(&intent.effect) {
            Some(Capability::Supported) | Some(Capability::Limited { .. }) => {}
            Some(Capability::ReadOnly) => {
                return Err(AdapterFaultV1::ReadOnlyCapability(intent.effect.clone()));
            }
            Some(Capability::Unknown) => {
                return Err(AdapterFaultV1::Unavailable(
                    "capability state is unknown".into(),
                ));
            }
            Some(Capability::Unsupported) | None => {
                return Err(AdapterFaultV1::UnsupportedCapability(intent.effect.clone()));
            }
        }
        if intent.expected_native_version != self.native_version {
            return Err(AdapterFaultV1::Stale);
        }
        let scope = if intent.native {
            EffectScopeV1::Native
        } else {
            EffectScopeV1::Virtual
        };
        Ok(EffectPlanV1::new(intent, &self.identity.adapter_id, scope))
    }

    fn apply(&mut self, plan: &EffectPlanV1) -> Result<EffectReceiptV1, AdapterFaultV1> {
        self.apply_calls = self
            .apply_calls
            .checked_add(1)
            .ok_or(AdapterFaultV1::Overflow)?;
        if let Some(fault) = self.faults.pop_front() {
            return Err(fault);
        }
        plan.validate()?;
        if let Some(existing) = self.receipts.get(&plan.effect_id) {
            if existing.plan_digest != plan.plan_digest {
                return Err(AdapterFaultV1::DuplicateConflict(plan.effect_id.clone()));
            }
            return Ok(existing.clone());
        }
        let mut next = self.counters.clone();
        let mut parts = BTreeMap::new();
        for (part_id, part) in &plan.parts {
            let current = next.get(part_id).copied().unwrap_or(0);
            match current.checked_add(part.amount) {
                Some(value) if value >= 0 => {
                    next.insert(part_id.clone(), value);
                    parts.insert(
                        part_id.clone(),
                        PartReceiptV1::Applied {
                            amount: part.amount,
                        },
                    );
                }
                Some(_) => {
                    parts.insert(
                        part_id.clone(),
                        PartReceiptV1::Deferred {
                            reason: format!("{part_id} cannot go negative"),
                        },
                    );
                }
                None => {
                    parts.insert(
                        part_id.clone(),
                        PartReceiptV1::Rejected {
                            reason: format!("{part_id} would overflow the native counter"),
                        },
                    );
                }
            }
        }
        let receipt = EffectReceiptV1 {
            schema_version: ADAPTER_PROTOCOL_SCHEMA_VERSION,
            effect_id: plan.effect_id.clone(),
            idempotency_key: plan.idempotency_key.clone(),
            adapter_id: plan.adapter_id.clone(),
            plan_digest: plan.plan_digest.clone(),
            receipt_sequence: self.next_receipt_sequence,
            recorded_at: self.tick,
            parts,
        };
        self.next_receipt_sequence = self
            .next_receipt_sequence
            .checked_add(1)
            .ok_or(AdapterFaultV1::Overflow)?;
        self.counters = next;
        self.receipts
            .insert(plan.effect_id.clone(), receipt.clone());
        *self.applications.entry(plan.effect_id.clone()).or_insert(0) += 1;
        Ok(receipt)
    }

    fn verify(&self, receipt: &EffectReceiptV1) -> Result<EffectVerificationV1, AdapterFaultV1> {
        let counters = self.verify_override.clone().unwrap_or_else(|| {
            receipt
                .parts
                .keys()
                .map(|key| (key.clone(), self.counter(key)))
                .collect()
        });
        Ok(EffectVerificationV1 {
            schema_version: ADAPTER_PROTOCOL_SCHEMA_VERSION,
            effect_id: receipt.effect_id.clone(),
            plan_digest: receipt.plan_digest.clone(),
            receipt_sequence: receipt.receipt_sequence,
            observed_at: self.tick,
            counters: counters
                .into_iter()
                .map(|(key, scaled)| {
                    (
                        key,
                        VerifiedCounterV1 {
                            observed_scaled: scaled,
                        },
                    )
                })
                .collect(),
        })
    }
}
