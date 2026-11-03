//! Shared, deterministic test doubles for the adapter protocol tests.
//! No wall time, no filesystem, no game API: every value is explicit.
#![allow(dead_code)]

use fde_host::adapter::protocol::{
    ADAPTER_API_VERSION, ADAPTER_PROTOCOL_SCHEMA_VERSION, ADAPTER_PROTOCOL_VERSION,
    AdapterEndpointV1, AdapterFaultV1, AdapterIdentityV1, AdapterSaveBindingV1,
    CapabilityDeclarationV1, EffectIntentV1, EffectPartV1, EffectPlanV1, EffectReceiptV1,
    EffectVerificationV1, PartReceiptV1, VerifiedCounterV1,
};
use fde_host::{Capability, Observation, ObservationKind, SaveIdentity};
use fde_types::Tick;
use std::collections::VecDeque;
use std::collections::{BTreeMap, BTreeSet};

pub fn save() -> SaveIdentity {
    SaveIdentity {
        save_id: "save-03".into(),
        epoch: "epoch-01".into(),
    }
}

pub fn previous_epoch() -> SaveIdentity {
    SaveIdentity {
        save_id: "save-03".into(),
        epoch: "epoch-00".into(),
    }
}

pub fn other_save() -> SaveIdentity {
    SaveIdentity {
        save_id: "save-99".into(),
        epoch: "epoch-01".into(),
    }
}

pub fn identity(adapter_id: &str, save: &SaveIdentity) -> AdapterIdentityV1 {
    AdapterIdentityV1 {
        schema_version: ADAPTER_PROTOCOL_SCHEMA_VERSION,
        adapter_id: adapter_id.into(),
        api_version: ADAPTER_API_VERSION,
        protocol_version: ADAPTER_PROTOCOL_VERSION,
        content_version: 1,
        save: AdapterSaveBindingV1::from_save(save),
    }
}

pub fn declaration(
    identity: AdapterIdentityV1,
    capabilities: &[(&str, Capability)],
) -> CapabilityDeclarationV1 {
    CapabilityDeclarationV1 {
        schema_version: ADAPTER_PROTOCOL_SCHEMA_VERSION,
        identity,
        declared_at: Tick::new(0),
        capabilities: capabilities
            .iter()
            .map(|(name, capability)| ((*name).into(), capability.clone()))
            .collect(),
    }
}

/// A neutral effect intent. It is **virtual** by default: N-2 makes `native: true`
/// without a `native_stock` a protocol error, and most protocol tests exercise
/// journal mechanics rather than native-stock authority. Native tests opt in with
/// `native_request` or by setting `native`/`native_stock` explicitly.
pub fn intent(
    effect_id: &str,
    effect: &str,
    target: &str,
    parts: &[(&str, &str, i64)],
) -> EffectIntentV1 {
    EffectIntentV1 {
        schema_version: ADAPTER_PROTOCOL_SCHEMA_VERSION,
        effect_id: effect_id.into(),
        idempotency_key: format!("{effect_id}:key"),
        effect: effect.into(),
        target: target.into(),
        native: false,
        requires_manual_balance: false,
        expected_native_version: "snapshot-1".into(),
        cause: None,
        requirement: None,
        native_stock: None,
        parts: parts
            .iter()
            .map(|(part_id, unit, amount)| {
                (
                    (*part_id).into(),
                    EffectPartV1 {
                        part_id: (*part_id).into(),
                        unit: (*unit).into(),
                        amount: *amount,
                    },
                )
            })
            .collect(),
    }
}

/// A native intent against the conventionally observed test stock.
pub fn native_action(
    effect_id: &str,
    effect: &str,
    target: &str,
    parts: &[(&str, &str, i64)],
) -> EffectIntentV1 {
    let mut request = intent(effect_id, effect, target, parts);
    request.native = true;
    request.native_stock = Some(fde_host::adapter::protocol::NativeStockRefV1 {
        organization: fde_types::OrganizationId(1),
        resource: fde_types::ResourceId(7),
    });
    request
}

/// Minimal in-memory adapter used to exercise the host protocol without the
/// richer fake adapter shipped in `fde-environment`.
#[derive(Clone, Debug)]
pub struct TestAdapter {
    identity: AdapterIdentityV1,
    declaration: CapabilityDeclarationV1,
    tick: Tick,
    counters: BTreeMap<String, i64>,
    receipts: BTreeMap<String, EffectReceiptV1>,
    applications: BTreeMap<String, u32>,
    apply_calls: u32,
    next_receipt_sequence: u64,
    fault: VecDeque<AdapterFaultV1>,
    verify_override: Option<BTreeMap<String, i64>>,
    omitted_observations: BTreeSet<String>,
    verify_tick: Option<Tick>,
    observations: VecDeque<Observation>,
    next_sequence: BTreeMap<String, u64>,
}

impl TestAdapter {
    pub fn new(identity: AdapterIdentityV1, capabilities: &[(&str, Capability)]) -> Self {
        let declaration = declaration(identity.clone(), capabilities);
        Self {
            identity,
            declaration,
            tick: Tick::ZERO,
            counters: BTreeMap::new(),
            receipts: BTreeMap::new(),
            applications: BTreeMap::new(),
            apply_calls: 0,
            next_receipt_sequence: 1,
            fault: VecDeque::new(),
            verify_override: None,
            omitted_observations: BTreeSet::new(),
            verify_tick: None,
            observations: VecDeque::new(),
            next_sequence: BTreeMap::new(),
        }
    }

    pub fn with_counter(mut self, key: &str, scaled: i64) -> Self {
        self.counters.insert(key.into(), scaled);
        self
    }

    pub fn declaration(&self) -> CapabilityDeclarationV1 {
        self.declaration.clone()
    }

    pub fn identity_mut(&mut self) -> &mut AdapterIdentityV1 {
        &mut self.identity
    }

    pub fn counter(&self, key: &str) -> i64 {
        self.counters.get(key).copied().unwrap_or(0)
    }

    pub fn set_counter(&mut self, key: &str, scaled: i64) {
        self.counters.insert(key.into(), scaled);
    }

    pub fn applications(&self, effect_id: &str) -> u32 {
        self.applications.get(effect_id).copied().unwrap_or(0)
    }

    pub fn apply_calls(&self) -> u32 {
        self.apply_calls
    }

    pub fn fail_next_apply(&mut self, fault: AdapterFaultV1) {
        self.fault.push_back(fault);
    }

    /// Simulates a native state change the adapter did not report through the
    /// protocol, so the host-side verification must notice the divergence.
    pub fn override_next_verification(&mut self, counters: BTreeMap<String, i64>) {
        self.verify_override = Some(counters);
    }

    /// Simulates an adapter that omits a counter from its pre-state observation.
    pub fn omit_observation(&mut self, key: &str) {
        self.omitted_observations.insert(key.into());
    }

    /// Reports verification at a different tick than the application receipt.
    pub fn override_verification_tick(&mut self, tick: Tick) {
        self.verify_tick = Some(tick);
    }

    pub fn advance_to(&mut self, tick: Tick) {
        self.tick = tick;
    }

    pub fn script_state(
        &mut self,
        subject: &str,
        property: &str,
        value: serde_json::Value,
        tick: Tick,
        expires_at: Option<Tick>,
    ) {
        let source = self.identity.adapter_id.clone();
        let sequence = self.next_sequence.entry(source.clone()).or_insert(0);
        *sequence += 1;
        self.observations.push_back(Observation {
            schema_version: 1,
            message_id: format!("{source}:msg:{}", *sequence),
            source,
            source_sequence: *sequence,
            save: SaveIdentity {
                save_id: self.identity.save.save_id.clone(),
                epoch: self.identity.save.epoch.clone(),
            },
            tick: tick.get(),
            subject: subject.into(),
            property: property.into(),
            kind: ObservationKind::State,
            value,
            provenance: format!("adapter:{}", self.identity.adapter_id),
            expires_at_tick: expires_at.map(Tick::get),
        });
    }

    pub fn script_death(&mut self, subject: &str, tick: Tick) {
        let source = self.identity.adapter_id.clone();
        let sequence = self.next_sequence.entry(source.clone()).or_insert(0);
        *sequence += 1;
        self.observations.push_back(Observation {
            schema_version: 1,
            message_id: format!("{source}:death:{}", *sequence),
            source,
            source_sequence: *sequence,
            save: SaveIdentity {
                save_id: self.identity.save.save_id.clone(),
                epoch: self.identity.save.epoch.clone(),
            },
            tick: tick.get(),
            subject: subject.into(),
            property: "alive".into(),
            kind: ObservationKind::Death,
            value: serde_json::Value::Bool(false),
            provenance: format!("adapter:{}", self.identity.adapter_id),
            expires_at_tick: None,
        });
    }

    pub fn drain_observations(&mut self) -> Vec<Observation> {
        self.observations.drain(..).collect()
    }
}

impl AdapterEndpointV1 for TestAdapter {
    fn identity(&self) -> &AdapterIdentityV1 {
        &self.identity
    }

    fn capabilities(&self) -> &CapabilityDeclarationV1 {
        &self.declaration
    }

    fn observe(&self, keys: &[String]) -> Result<BTreeMap<String, i64>, AdapterFaultV1> {
        Ok(keys
            .iter()
            .filter(|key| !self.omitted_observations.contains(*key))
            .map(|key| (key.clone(), self.counter(key)))
            .collect())
    }

    fn plan(&self, intent: &EffectIntentV1) -> Result<EffectPlanV1, AdapterFaultV1> {
        intent.validate()?;
        if intent.expected_native_version != "snapshot-1" {
            return Err(AdapterFaultV1::Stale);
        }
        let scope = if intent.native {
            fde_host::adapter::protocol::EffectScopeV1::Native
        } else {
            fde_host::adapter::protocol::EffectScopeV1::Virtual
        };
        Ok(EffectPlanV1::new(intent, &self.identity.adapter_id, scope))
    }

    fn apply(&mut self, plan: &EffectPlanV1) -> Result<EffectReceiptV1, AdapterFaultV1> {
        self.apply_calls += 1;
        if let Some(fault) = self.fault.pop_front() {
            return Err(fault);
        }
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
                            reason: "insufficient native counter".into(),
                        },
                    );
                }
                None => {
                    parts.insert(
                        part_id.clone(),
                        PartReceiptV1::Rejected {
                            reason: "native counter overflow".into(),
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
        self.next_receipt_sequence += 1;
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
            observed_at: self.verify_tick.unwrap_or(self.tick),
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
