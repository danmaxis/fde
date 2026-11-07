//! The external-observation pipeline:
//! observation -> host resolution/precedence -> canonical input -> effect request
//! -> adapter plan/application -> host verification -> journaled confirmation.
//!
//! Resolution, precedence, tie-breaking and canonical-input validation are reused
//! from [`crate::ObservationResolver`] and `fde-environment-api`; this module only
//! sequences them and records the auditable outcome.
use super::authority::{
    NativeAuthorityError, NativeAuthorityV1, NativeSourceStateV1, NativeSourceV1,
};
use super::journal::{DivergenceV1, EffectJournalV1, JournalError, JournalStateV1};
use super::protocol::{
    AdapterEndpointV1, AdapterFaultV1, EffectIntentV1, EffectOutcomeV1, EffectReceiptV1,
    EffectScopeV1, EffectVerificationV1, PartReceiptV1, RequirementGateV1, availability_gate,
};
use super::registry::{AdapterRegistryV1, RegistrationError};
use super::validation_log::{ValidationErrorCodeV1, ValidationLogV1};
use crate::{
    EffectDisposition, EffectPolicy, EffectRequest, Observation, ObservationKey,
    ObservationResolver, ResolveError, ResolvedObservation, SaveIdentity, WorldPolicy,
};
use fde_environment_api::{Availability, EnvironmentSnapshot};
use fde_types::{Quantity, Tick};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Schema 3: journal entries also record the authoritative pre-effect quantity,
/// so confirmation can prove whether the game's state already includes an
/// applied delta. Schema 1 pipelines are refused with a typed
/// `UnsupportedSchema(1)` by probing the version before the typed body.
pub const ADAPTER_PIPELINE_SCHEMA_VERSION: u16 = 3;

/// Validated host policy bundle. Invariants are never configurable at runtime;
/// an invalid bundle is refused when the pipeline is created or restored.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PipelinePolicyV1 {
    pub schema_version: u16,
    pub world: WorldPolicy,
    pub effects: EffectPolicy,
    /// Ticks to wait before retrying a deferred effect.
    pub defer_retry_ticks: u32,
}

impl PipelinePolicyV1 {
    pub fn reference() -> Self {
        Self {
            schema_version: ADAPTER_PIPELINE_SCHEMA_VERSION,
            world: WorldPolicy {
                source_priority: BTreeMap::from([("game".into(), 0), ("adapter".into(), 1)]),
                ..WorldPolicy::default()
            },
            effects: EffectPolicy {
                manual_balance_enabled: true,
                ..EffectPolicy::default()
            },
            defer_retry_ticks: 2,
        }
    }

    pub fn validate(&self) -> Result<(), PipelineError> {
        if self.schema_version != ADAPTER_PIPELINE_SCHEMA_VERSION {
            return Err(PipelineError::UnsupportedSchema(self.schema_version));
        }
        if self.defer_retry_ticks == 0 {
            return Err(PipelineError::InvalidPolicy(
                "defer_retry_ticks must be positive".into(),
            ));
        }
        Ok(())
    }

    /// Protected characters from the world policy always gate native effects,
    /// even if the effect policy was authored separately.
    fn effective_effect_policy(&self) -> EffectPolicy {
        let mut policy = self.effects.clone();
        policy
            .protected_subjects
            .extend(self.world.protected_subjects.iter().cloned());
        policy
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PipelineError {
    UnsupportedSchema(u16),
    InvalidPolicy(String),
    Invalid(String),
    Registration(RegistrationError),
    Resolve(ResolveError),
    Environment(fde_environment_api::ValidationError),
    Protocol(AdapterFaultV1),
    Journal(JournalError),
    Authority(NativeAuthorityError),
    /// A persisted native credit that the journal cannot back.
    NativeCreditMismatch {
        effect_id: String,
    },
    IdentityMismatch,
    TickRegression,
    PlanDivergence {
        effect_id: String,
    },
    Overflow,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EffectGateV1 {
    Allow {
        scope: EffectScopeV1,
        reason: String,
    },
    Defer {
        reason: String,
        retry_at: Tick,
    },
    Reject {
        reason: String,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EffectResolutionV1 {
    Confirmed {
        scope: EffectScopeV1,
        outcome: EffectOutcomeV1,
    },
    Rejected {
        reason: String,
    },
    Deferred {
        reason: String,
        retry_at: Tick,
    },
    Divergent {
        divergent: BTreeMap<String, DivergenceV1>,
    },
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ResumeReportV1 {
    pub resolutions: Vec<(String, EffectResolutionV1)>,
    /// Dispatch attempts performed by this resume pass.
    pub applied_effects: u32,
    /// Effects confirmed by this resume pass.
    pub confirmations: u32,
    /// Pending effects whose owning adapter was not part of this pass.
    pub skipped_effects: Vec<String>,
}

/// Canonical input set recorded before core execution. Already ordered and
/// validated; no provider is required for it to exist.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CanonicalInputsV1 {
    pub schema_version: u16,
    pub save: SaveIdentity,
    pub tick: Tick,
    pub facts: Vec<ResolvedObservation>,
    pub environment: EnvironmentSnapshot,
    pub native_sources: BTreeMap<String, NativeSourceV1>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AdapterPipelineV1 {
    schema_version: u16,
    save: SaveIdentity,
    tick: Tick,
    policy: PipelinePolicyV1,
    registry: AdapterRegistryV1,
    resolver: ObservationResolver,
    facts: Vec<ResolvedObservation>,
    last_known: BTreeMap<ObservationKey, Observation>,
    /// Explicit host-published availability for requirement keys. Unlike a flat
    /// last-known value it can express all five states, so `Unsupported` and
    /// `TemporarilyUnavailable` reach the production effect gate unchanged.
    requirement_availability: BTreeMap<ObservationKey, Availability<Quantity>>,
    environment: EnvironmentSnapshot,
    authority: NativeAuthorityV1,
    journal: EffectJournalV1,
    /// In-memory diagnostic log; it is not canonical state and is not persisted.
    validation_log: ValidationLogV1,
}

/// Version-first probe: reads only the schema version before the typed body.
#[derive(Deserialize)]
struct SchemaVersionProbeV1 {
    schema_version: u16,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PipelineWireV1 {
    schema_version: u16,
    save: SaveIdentity,
    tick: Tick,
    policy: PipelinePolicyV1,
    registry: AdapterRegistryV1,
    resolver: serde_json::Value,
    facts: Vec<ResolvedObservation>,
    last_known: BTreeMap<ObservationKey, Observation>,
    #[serde(default)]
    requirement_availability: BTreeMap<ObservationKey, Availability<Quantity>>,
    environment: EnvironmentSnapshot,
    authority: NativeAuthorityV1,
    journal: EffectJournalV1,
}

impl AdapterPipelineV1 {
    pub fn new(
        save: SaveIdentity,
        policy: PipelinePolicyV1,
        now: Tick,
    ) -> Result<Self, PipelineError> {
        policy.validate()?;
        Ok(Self {
            schema_version: ADAPTER_PIPELINE_SCHEMA_VERSION,
            registry: AdapterRegistryV1::new(save.clone()),
            journal: EffectJournalV1::new(save.clone()),
            resolver: ObservationResolver::for_save(save.clone()),
            save,
            tick: now,
            policy,
            facts: Vec::new(),
            last_known: BTreeMap::new(),
            requirement_availability: BTreeMap::new(),
            environment: EnvironmentSnapshot::default(),
            authority: NativeAuthorityV1::new(),
            validation_log: ValidationLogV1::default(),
        })
    }

    pub fn save(&self) -> &SaveIdentity {
        &self.save
    }

    pub fn tick(&self) -> Tick {
        self.tick
    }

    pub fn registry(&self) -> &AdapterRegistryV1 {
        &self.registry
    }

    pub fn registry_json(&self) -> Result<String, PipelineError> {
        self.registry.to_json().map_err(PipelineError::Registration)
    }

    pub fn journal(&self) -> &EffectJournalV1 {
        &self.journal
    }

    pub fn authority(&self) -> &NativeAuthorityV1 {
        &self.authority
    }

    /// Deterministic in-memory record of host validation failures: adapter
    /// registration, observation/environment ingress, requirement availability,
    /// journal ingress and pipeline restore. It is not canonical state and is not
    /// persisted; a rejected restore surfaces it through
    /// [`Self::from_json_with_log`].
    pub fn validation_log(&self) -> &ValidationLogV1 {
        &self.validation_log
    }

    /// Advances the integer tick. Never reads wall time. Expired canonical facts
    /// are dropped; expired environment values become `Stale`, not `Unknown`.
    pub fn advance_to(&mut self, tick: Tick) -> Result<(), PipelineError> {
        if tick < self.tick {
            return Err(PipelineError::TickRegression);
        }
        let environment = match std::mem::take(&mut self.environment).validated_at(tick) {
            Ok(environment) => environment,
            Err(error) => {
                self.validation_log.record(
                    ValidationErrorCodeV1::InvalidEnvironment,
                    None,
                    format!("{error:?}"),
                );
                return Err(PipelineError::Environment(error));
            }
        };
        self.authority.observe(&environment);
        self.environment = environment;
        self.tick = tick;
        let now = self.tick;
        self.facts.retain(|fact| {
            fact.observation
                .expires_at_tick
                .is_none_or(|expiry| now.get() <= expiry)
        });
        Ok(())
    }

    pub fn register_adapter(
        &mut self,
        declaration: super::protocol::CapabilityDeclarationV1,
    ) -> Result<(), PipelineError> {
        let adapter_id = declaration.identity.adapter_id.clone();
        self.registry
            .register(declaration, self.tick)
            .map_err(|error| {
                self.validation_log.record(
                    registration_code(&error),
                    Some(adapter_id),
                    format!("{error:?}"),
                );
                PipelineError::Registration(error)
            })
    }

    /// Batch observation ingress: atomic, ordered and delegated to the existing
    /// resolver so precedence/tie-breaking is not reimplemented here.
    pub fn accept_observations(
        &mut self,
        batch: &[Observation],
    ) -> Result<Vec<ResolvedObservation>, PipelineError> {
        let winners = match self
            .resolver
            .resolve(batch, self.tick.get(), &self.policy.world)
        {
            Ok(winners) => winners,
            Err(error) => {
                self.validation_log.record(
                    ValidationErrorCodeV1::InvalidObservation,
                    None,
                    format!("{error:?}"),
                );
                return Err(PipelineError::Resolve(error));
            }
        };
        if winners.is_empty() {
            let now = self.tick.get();
            self.facts.retain(|fact| {
                fact.observation
                    .expires_at_tick
                    .is_none_or(|expiry| now <= expiry)
            });
            return Ok(winners);
        }
        for winner in &winners {
            self.last_known.insert(
                ObservationKey {
                    subject: winner.observation.subject.clone(),
                    property: winner.observation.property.clone(),
                },
                winner.observation.clone(),
            );
        }
        self.facts = winners.clone();
        Ok(winners)
    }

    /// Validates and normalizes an imported environment snapshot using the v1
    /// availability contract, then absorbs native stock authority atomically.
    pub fn accept_environment(
        &mut self,
        snapshot: EnvironmentSnapshot,
    ) -> Result<(), PipelineError> {
        let validated = match snapshot.validated_at(self.tick) {
            Ok(validated) => validated,
            Err(error) => {
                self.validation_log.record(
                    ValidationErrorCodeV1::InvalidEnvironment,
                    None,
                    format!("{error:?}"),
                );
                return Err(PipelineError::Environment(error));
            }
        };
        let mut authority = self.authority.clone();
        authority.observe(&validated);
        self.authority = authority;
        self.environment = validated;
        Ok(())
    }

    /// Publishes the host-validated availability of a requirement key. This is
    /// the production input that lets `submit_effect` distinguish supported,
    /// stale, unknown, unsupported and temporarily unavailable requirements.
    ///
    /// The same provenance contract `EnvironmentSnapshot` enforces applies here:
    /// invalid provenance, a future observation and `expires_at < observed_at`
    /// are refused instead of being stored.
    pub fn set_requirement_availability(
        &mut self,
        subject: &str,
        property: &str,
        availability: Availability<Quantity>,
    ) -> Result<(), PipelineError> {
        if subject.trim().is_empty() || property.trim().is_empty() {
            self.validation_log.record(
                ValidationErrorCodeV1::InvalidAvailability,
                Some(subject.into()),
                "requirement key cannot be empty",
            );
            return Err(PipelineError::Invalid(
                "requirement key cannot be empty".into(),
            ));
        }
        let availability = match availability.validated_at(self.tick) {
            Ok(availability) => availability,
            Err(error) => {
                self.validation_log.record(
                    ValidationErrorCodeV1::InvalidAvailability,
                    Some(subject.into()),
                    format!("{error:?}"),
                );
                return Err(PipelineError::Environment(error));
            }
        };
        self.requirement_availability.insert(
            ObservationKey {
                subject: subject.into(),
                property: property.into(),
            },
            availability,
        );
        Ok(())
    }

    pub fn requirement_availability(
        &self,
        subject: &str,
        property: &str,
    ) -> Option<&Availability<Quantity>> {
        self.requirement_availability.get(&ObservationKey {
            subject: subject.into(),
            property: property.into(),
        })
    }

    pub fn canonical_inputs(&self) -> CanonicalInputsV1 {
        CanonicalInputsV1 {
            schema_version: ADAPTER_PIPELINE_SCHEMA_VERSION,
            save: self.save.clone(),
            tick: self.tick,
            facts: self.facts.clone(),
            environment: self.environment.clone(),
            native_sources: self.authority.sources().clone(),
        }
    }

    pub fn canonical_inputs_json(&self) -> Result<String, PipelineError> {
        serde_json::to_string(&self.canonical_inputs())
            .map_err(|error| PipelineError::Invalid(error.to_string()))
    }

    /// Host gate: negotiated capability and world-specific authority first, then
    /// the canonical requirement a decision depends on.
    pub fn gate_effect(
        &self,
        adapter_id: &str,
        intent: &EffectIntentV1,
    ) -> Result<EffectGateV1, PipelineError> {
        intent.validate().map_err(PipelineError::Protocol)?;
        let registration = self
            .registry
            .require(adapter_id, &self.save)
            .map_err(PipelineError::Registration)?;
        let capability_gate = match registration.declaration.capability(&intent.effect) {
            Some(crate::Capability::Supported) => None,
            Some(crate::Capability::Limited { .. }) => None,
            Some(crate::Capability::ReadOnly) => Some(EffectGateV1::Reject {
                reason: "capability is read-only".into(),
            }),
            Some(crate::Capability::Unknown) => Some(EffectGateV1::Defer {
                reason: "capability is unknown; refresh required".into(),
                retry_at: self.retry_tick()?,
            }),
            Some(crate::Capability::Unsupported) => Some(EffectGateV1::Reject {
                reason: "capability is unsupported".into(),
            }),
            None => Some(EffectGateV1::Reject {
                reason: format!("capability {} was not declared", intent.effect),
            }),
        };
        let policy = self.policy.effective_effect_policy();
        let decision = policy.gate(&EffectRequest {
            id: intent.effect_id.clone(),
            target: intent.target.clone(),
            effect: intent.effect.clone(),
            native: intent.native,
            requires_manual_balance: intent.requires_manual_balance,
        });
        let policy_gate = match decision.disposition {
            EffectDisposition::Reject => Some(EffectGateV1::Reject {
                reason: decision.reason,
            }),
            EffectDisposition::Virtual => Some(EffectGateV1::Allow {
                scope: EffectScopeV1::Virtual,
                reason: decision.reason,
            }),
            EffectDisposition::Allow => Some(EffectGateV1::Allow {
                scope: if intent.native {
                    EffectScopeV1::Native
                } else {
                    EffectScopeV1::Virtual
                },
                reason: decision.reason,
            }),
        };
        let requirement_gate = self.requirement_gate(intent)?;
        combine_gates(capability_gate, policy_gate, requirement_gate)
    }

    fn requirement_gate(
        &self,
        intent: &EffectIntentV1,
    ) -> Result<Option<EffectGateV1>, PipelineError> {
        let Some(requirement) = &intent.requirement else {
            return Ok(None);
        };
        let key = ObservationKey {
            subject: requirement.subject.clone(),
            property: requirement.property.clone(),
        };
        // Prefer the explicit host-published availability when present: it is the
        // only input that can express `Unsupported` and `TemporarilyUnavailable`.
        if let Some(availability) = self.requirement_availability.get(&key) {
            return match availability_gate(&availability.clone().at(self.tick)) {
                RequirementGateV1::Proceed { value } => {
                    if value.scaled() < 0 {
                        return Err(PipelineError::Invalid(
                            "requirement value is not a nonnegative integer".into(),
                        ));
                    }
                    Ok(None)
                }
                RequirementGateV1::Defer { reason } => Ok(Some(EffectGateV1::Defer {
                    reason,
                    retry_at: self.retry_tick()?,
                })),
                RequirementGateV1::Reject { reason } => Ok(Some(EffectGateV1::Reject { reason })),
            };
        }
        let Some(observation) = self.last_known.get(&key) else {
            return Ok(Some(EffectGateV1::Defer {
                reason: "requirement observation is unknown".into(),
                retry_at: self.retry_tick()?,
            }));
        };
        if observation
            .expires_at_tick
            .is_some_and(|expiry| self.tick.get() > expiry)
        {
            return Ok(Some(EffectGateV1::Defer {
                reason: "requirement observation is stale".into(),
                retry_at: self.retry_tick()?,
            }));
        }
        let scaled = observation
            .value
            .as_i64()
            .filter(|scaled| *scaled >= 0)
            .ok_or_else(|| {
                PipelineError::Invalid("requirement value is not a nonnegative integer".into())
            })?;
        Quantity::from_scaled(scaled)
            .ok_or_else(|| PipelineError::Invalid("requirement value is out of range".into()))?;
        Ok(None)
    }

    fn retry_tick(&self) -> Result<Tick, PipelineError> {
        self.tick
            .checked_add(u64::from(self.policy.defer_retry_ticks))
            .ok_or(PipelineError::Overflow)
    }

    /// Authoritative quantity the host holds for the intent's native stock before
    /// any dispatch. It is journaled with the request so confirmation can decide
    /// whether the game's later snapshot already includes the applied delta.
    ///
    /// A fresh `Known` report and an expired `Stale { last }` report both qualify:
    /// `Stale.last` is the quantity `observe` reports, so the baseline half and the
    /// confirmation half of the reconciliation use the same rule. Being usable as a
    /// baseline is not the same as being creditable: a `Stale` baseline records
    /// where the effect started, while confirmation refuses to credit against a
    /// stale held quantity (see [`super::authority::NativeAuthorityV1::credit_confirmed_effect`]).
    ///
    /// A native intent whose stock has never been observed (or was observed in a
    /// state that carries no quantity) has no baseline to reconcile against. It is
    /// refused here, before any application, because applying first and failing to
    /// credit afterwards either double counts permanently or leaves an applied
    /// effect that can never be confirmed. This refusal runs only where the gate
    /// allowed the effect (F-3R): a `Reject`/`Defer` verdict is journaled first.
    ///
    /// # Deferral baseline trade-off (N-08)
    ///
    /// The baseline is refreshed only while the journal entry has `attempts == 0`
    /// ([`super::journal::EffectJournalV1::record_attempt`]). A failed attempt that
    /// did not mutate the game still locks the baseline to that attempt: if the game
    /// reports an unrelated change before the retry applies, the retry can absorb a
    /// delta the game never received, so the confirmed total under-counts the game
    /// until the next authoritative report. That report is observed after the
    /// confirmation, so it retires the credit and the total becomes authentic
    /// again — a brief under-count, never a permanent over-count. Refreshing on
    /// every attempt would be worse: when the failed attempt *did* mutate the game,
    /// the refreshed baseline already contains the delta and crediting it again
    /// would double count permanently.
    fn native_authority_baseline(
        &self,
        intent: &EffectIntentV1,
    ) -> Result<Option<i64>, PipelineError> {
        let Some(stock) = intent.native_stock else {
            return Ok(None);
        };
        if !intent.native {
            return Ok(None);
        }
        self.authority
            .baseline_quantity(stock.organization, stock.resource)
            .map(Some)
            .ok_or(PipelineError::Authority(
                NativeAuthorityError::NativeBaselineUnknown,
            ))
    }

    /// The best baseline value to persist for a request that will not be applied:
    /// the held quantity when there is one, `None` otherwise. It never fails, so a
    /// gate verdict is always journaled even when the stock has no baseline yet; the
    /// first real dispatch attempt refreshes the value anyway.
    fn recorded_native_baseline(&self, intent: &EffectIntentV1) -> Option<i64> {
        let stock = intent.native_stock?;
        if !intent.native {
            return None;
        }
        self.authority
            .baseline_quantity(stock.organization, stock.resource)
    }

    fn require_adapter<A: AdapterEndpointV1 + ?Sized>(
        &self,
        adapter: &A,
    ) -> Result<(), PipelineError> {
        let registration = self
            .registry
            .require(&adapter.identity().adapter_id, &self.save)
            .map_err(PipelineError::Registration)?;
        if &registration.declaration != adapter.capabilities()
            || &registration.declaration.identity != adapter.identity()
        {
            return Err(PipelineError::IdentityMismatch);
        }
        Ok(())
    }

    /// Submits an effect and drives it as far as possible. Re-submitting the same
    /// effect id with the same payload is idempotent through the journal.
    pub fn submit_effect<A: AdapterEndpointV1 + ?Sized>(
        &mut self,
        adapter: &mut A,
        intent: EffectIntentV1,
    ) -> Result<EffectResolutionV1, PipelineError> {
        self.require_adapter(adapter)?;
        intent.validate().map_err(PipelineError::Protocol)?;
        let digest = intent.payload_digest();
        if let Some(entry) = self.journal.entry(&intent.effect_id).cloned() {
            if entry.intent_digest != digest {
                return Err(PipelineError::Journal(JournalError::EffectIdConflict {
                    effect_id: intent.effect_id,
                }));
            }
            return self.drive_effect(adapter, &intent.effect_id);
        }
        let adapter_id = adapter.identity().adapter_id.clone();
        // The gate decides first: a `Reject` or `Defer` is a journaled verdict, and
        // a missing native baseline must not mask it (F-3R). The request still
        // records the baseline value available now — infallibly, because it has no
        // effect on a rejected/deferred outcome and the first dispatch attempt
        // refreshes it anyway.
        match self.gate_effect(&adapter_id, &intent)? {
            EffectGateV1::Reject { reason } => {
                self.journal
                    .request(
                        &adapter_id,
                        intent.clone(),
                        BTreeMap::new(),
                        self.recorded_native_baseline(&intent),
                        self.tick,
                    )
                    .map_err(PipelineError::Journal)?;
                self.journal
                    .record_rejected(&intent.effect_id, reason.clone(), None, self.tick)
                    .map_err(PipelineError::Journal)?;
                return Ok(EffectResolutionV1::Rejected { reason });
            }
            EffectGateV1::Defer { reason, retry_at } => {
                self.journal
                    .request(
                        &adapter_id,
                        intent.clone(),
                        BTreeMap::new(),
                        self.recorded_native_baseline(&intent),
                        self.tick,
                    )
                    .map_err(PipelineError::Journal)?;
                self.journal
                    .record_deferred(&intent.effect_id, reason.clone(), None, None, retry_at)
                    .map_err(PipelineError::Journal)?;
                return Ok(EffectResolutionV1::Deferred { reason, retry_at });
            }
            EffectGateV1::Allow { .. } => {}
        }
        let native_authority_baseline = self.native_authority_baseline(&intent)?;
        let keys: Vec<String> = intent.parts.keys().cloned().collect();
        let baseline = match adapter.observe(&keys) {
            Ok(baseline) => baseline,
            Err(fault) => {
                self.journal
                    .request(
                        &adapter_id,
                        intent.clone(),
                        BTreeMap::new(),
                        native_authority_baseline,
                        self.tick,
                    )
                    .map_err(PipelineError::Journal)?;
                return self.record_fault(&intent.effect_id, None, fault);
            }
        };
        self.journal
            .request(
                &adapter_id,
                intent.clone(),
                baseline,
                native_authority_baseline,
                self.tick,
            )
            .map_err(PipelineError::Journal)?;
        match adapter.plan(&intent) {
            Ok(plan) => {
                self.journal
                    .record_planned(&intent.effect_id, plan.plan_digest.clone(), self.tick)
                    .map_err(PipelineError::Journal)?;
            }
            Err(fault) => return self.record_fault(&intent.effect_id, None, fault),
        }
        self.drive_effect(adapter, &intent.effect_id)
    }

    /// Plans and records the request without dispatching. Used by recovery tests
    /// and by hosts that batch application across a tick boundary.
    pub fn plan_and_request<A: AdapterEndpointV1 + ?Sized>(
        &mut self,
        adapter: &mut A,
        intent: EffectIntentV1,
    ) -> Result<(), PipelineError> {
        self.require_adapter(adapter)?;
        intent.validate().map_err(PipelineError::Protocol)?;
        let adapter_id = adapter.identity().adapter_id.clone();
        // Gate first, exactly as `submit_effect` does (F-3R): the gate verdict is
        // journaled in both entry points and must not be masked by a missing
        // baseline.
        match self.gate_effect(&adapter_id, &intent)? {
            EffectGateV1::Allow { .. } => {}
            EffectGateV1::Reject { reason } => {
                self.journal
                    .request(
                        &adapter_id,
                        intent.clone(),
                        BTreeMap::new(),
                        self.recorded_native_baseline(&intent),
                        self.tick,
                    )
                    .map_err(PipelineError::Journal)?;
                self.journal
                    .record_rejected(&intent.effect_id, reason.clone(), None, self.tick)
                    .map_err(PipelineError::Journal)?;
                return Err(PipelineError::Invalid(format!(
                    "effect was rejected: {reason}"
                )));
            }
            EffectGateV1::Defer { reason, retry_at } => {
                self.journal
                    .request(
                        &adapter_id,
                        intent.clone(),
                        BTreeMap::new(),
                        self.recorded_native_baseline(&intent),
                        self.tick,
                    )
                    .map_err(PipelineError::Journal)?;
                self.journal
                    .record_deferred(&intent.effect_id, reason.clone(), None, None, retry_at)
                    .map_err(PipelineError::Journal)?;
                return Err(PipelineError::Invalid(format!(
                    "effect was deferred: {reason}"
                )));
            }
        }
        let native_authority_baseline = self.native_authority_baseline(&intent)?;
        let keys: Vec<String> = intent.parts.keys().cloned().collect();
        let baseline = adapter.observe(&keys).map_err(PipelineError::Protocol)?;
        let plan = adapter.plan(&intent).map_err(PipelineError::Protocol)?;
        self.journal
            .request(
                &adapter_id,
                intent.clone(),
                baseline,
                native_authority_baseline,
                self.tick,
            )
            .map_err(PipelineError::Journal)?;
        self.journal
            .record_planned(&intent.effect_id, plan.plan_digest, self.tick)
            .map_err(PipelineError::Journal)?;
        Ok(())
    }

    /// Applies a requested effect. Persists the receipt before any confirmation.
    pub fn dispatch<A: AdapterEndpointV1 + ?Sized>(
        &mut self,
        adapter: &mut A,
        effect_id: &str,
    ) -> Result<(), PipelineError> {
        self.require_adapter(adapter)?;
        match self.dispatch_effect(adapter, effect_id)? {
            Some(resolution) => match resolution {
                EffectResolutionV1::Deferred { reason, .. } => Err(PipelineError::Invalid(
                    format!("dispatch deferred: {reason}"),
                )),
                EffectResolutionV1::Rejected { reason } => Err(PipelineError::Invalid(format!(
                    "dispatch rejected: {reason}"
                ))),
                _ => Ok(()),
            },
            None => Ok(()),
        }
    }

    /// Verifies an applied effect and records confirmation or divergence.
    pub fn confirm<A: AdapterEndpointV1 + ?Sized>(
        &mut self,
        adapter: &A,
        effect_id: &str,
    ) -> Result<EffectResolutionV1, PipelineError> {
        self.require_adapter(adapter)?;
        let applied = self
            .journal
            .entry(effect_id)
            .is_some_and(|entry| matches!(entry.state, JournalStateV1::Applied { .. }));
        if !applied {
            return self.journal_resolution(effect_id);
        }
        self.confirm_effect(adapter, effect_id)
    }

    /// Resumes the pending effects owned by `adapter`, in journal order. Pending
    /// effects of other adapters are skipped (and reported) instead of being
    /// planned through the wrong endpoint. Never re-applies an effect whose
    /// receipt is already persisted.
    pub fn resume<A: AdapterEndpointV1 + ?Sized>(
        &mut self,
        adapter: &mut A,
    ) -> Result<ResumeReportV1, PipelineError> {
        self.require_adapter(adapter)?;
        let adapter_id = adapter.identity().adapter_id.clone();
        let pending: Vec<String> = self
            .journal
            .pending(self.tick)
            .into_iter()
            .filter(|entry| entry.adapter_id == adapter_id)
            .map(|entry| entry.intent.effect_id.clone())
            .collect();
        let mut report = ResumeReportV1::default();
        for effect_id in pending {
            self.resume_effect(adapter, &effect_id, &mut report)?;
        }
        report.skipped_effects = self.pending_effect_ids(Some(&adapter_id));
        Ok(report)
    }

    /// Resumes every pending effect through the adapter that owns it. An effect
    /// whose owner is not supplied is skipped, never routed to a foreign adapter.
    pub fn resume_all(
        &mut self,
        adapters: &mut [&mut dyn AdapterEndpointV1],
    ) -> Result<ResumeReportV1, PipelineError> {
        for adapter in adapters.iter() {
            self.require_adapter(*adapter)?;
        }
        let pending: Vec<String> = self
            .journal
            .pending(self.tick)
            .into_iter()
            .map(|entry| entry.intent.effect_id.clone())
            .collect();
        let mut report = ResumeReportV1::default();
        for effect_id in pending {
            let Some(adapter_id) = self
                .journal
                .entry(&effect_id)
                .map(|entry| entry.adapter_id.clone())
            else {
                continue;
            };
            let Some(adapter) = adapters
                .iter_mut()
                .find(|adapter| adapter.identity().adapter_id == adapter_id)
            else {
                report.skipped_effects.push(effect_id);
                continue;
            };
            self.resume_effect(*adapter, &effect_id, &mut report)?;
        }
        Ok(report)
    }

    fn resume_effect<A: AdapterEndpointV1 + ?Sized>(
        &mut self,
        adapter: &mut A,
        effect_id: &str,
        report: &mut ResumeReportV1,
    ) -> Result<(), PipelineError> {
        let attempts_before = self
            .journal
            .entry(effect_id)
            .map(|entry| entry.attempts)
            .unwrap_or(0);
        let resolution = self.drive_effect(adapter, effect_id)?;
        let attempts_after = self
            .journal
            .entry(effect_id)
            .map(|entry| entry.attempts)
            .unwrap_or(0);
        if attempts_after > attempts_before {
            report.applied_effects += 1;
        }
        if matches!(resolution, EffectResolutionV1::Confirmed { .. }) {
            report.confirmations += 1;
        }
        report.resolutions.push((effect_id.into(), resolution));
        Ok(())
    }

    /// Pending effect ids, optionally excluding one adapter's own work.
    fn pending_effect_ids(&self, exclude_adapter: Option<&str>) -> Vec<String> {
        self.journal
            .pending(self.tick)
            .into_iter()
            .filter(|entry| exclude_adapter.is_none_or(|adapter_id| entry.adapter_id != adapter_id))
            .map(|entry| entry.intent.effect_id.clone())
            .collect()
    }

    /// Credits FDE-only production. Distinct native states produce distinct errors.
    pub fn credit_fde_production(
        &mut self,
        organization: fde_types::OrganizationId,
        resource: fde_types::ResourceId,
        quantity: Quantity,
    ) -> Result<Quantity, NativeAuthorityError> {
        self.authority
            .credit_fde_production(organization, resource, quantity)
    }

    fn drive_effect<A: AdapterEndpointV1 + ?Sized>(
        &mut self,
        adapter: &mut A,
        effect_id: &str,
    ) -> Result<EffectResolutionV1, PipelineError> {
        for _ in 0..4 {
            let entry = self
                .journal
                .entry(effect_id)
                .cloned()
                .ok_or_else(|| JournalError::UnknownEffect(effect_id.into()))
                .map_err(PipelineError::Journal)?;
            match entry.state {
                JournalStateV1::Requested {
                    plan_digest: None, ..
                } => {
                    if let Some(resolution) = self.prepare_effect(adapter, effect_id)? {
                        return Ok(resolution);
                    }
                }
                JournalStateV1::Requested {
                    plan_digest: Some(_),
                    ..
                } => {
                    if let Some(resolution) = self.dispatch_effect(adapter, effect_id)? {
                        return Ok(resolution);
                    }
                }
                JournalStateV1::Applied { .. } => {
                    return self.confirm_effect(adapter, effect_id);
                }
                JournalStateV1::Deferred { .. } => {
                    if !self
                        .journal
                        .retry(effect_id, self.tick)
                        .map_err(PipelineError::Journal)?
                    {
                        return self.journal_resolution(effect_id);
                    }
                }
                _ => return self.journal_resolution(effect_id),
            }
        }
        Err(PipelineError::Invalid(
            "effect did not settle within the bounded drive".into(),
        ))
    }

    fn prepare_effect<A: AdapterEndpointV1 + ?Sized>(
        &mut self,
        adapter: &mut A,
        effect_id: &str,
    ) -> Result<Option<EffectResolutionV1>, PipelineError> {
        let intent = self
            .journal
            .entry(effect_id)
            .map(|entry| entry.intent.clone())
            .ok_or_else(|| JournalError::UnknownEffect(effect_id.into()))
            .map_err(PipelineError::Journal)?;
        let adapter_id = adapter.identity().adapter_id.clone();
        match self.gate_effect(&adapter_id, &intent)? {
            EffectGateV1::Allow { .. } => {}
            EffectGateV1::Reject { reason } => {
                self.journal
                    .record_rejected(effect_id, reason.clone(), None, self.tick)
                    .map_err(PipelineError::Journal)?;
                return Ok(Some(EffectResolutionV1::Rejected { reason }));
            }
            EffectGateV1::Defer { reason, retry_at } => {
                self.journal
                    .record_deferred(effect_id, reason.clone(), None, None, retry_at)
                    .map_err(PipelineError::Journal)?;
                return Ok(Some(EffectResolutionV1::Deferred { reason, retry_at }));
            }
        }
        let keys: Vec<String> = intent.parts.keys().cloned().collect();
        let baseline = match adapter.observe(&keys) {
            Ok(baseline) => baseline,
            Err(fault) => return Ok(Some(self.record_fault(effect_id, None, fault)?)),
        };
        self.journal
            .set_baseline(effect_id, baseline)
            .map_err(PipelineError::Journal)?;
        match adapter.plan(&intent) {
            Ok(plan) => {
                self.journal
                    .record_planned(effect_id, plan.plan_digest, self.tick)
                    .map_err(PipelineError::Journal)?;
                Ok(None)
            }
            Err(fault) => Ok(Some(self.record_fault(effect_id, None, fault)?)),
        }
    }

    fn dispatch_effect<A: AdapterEndpointV1 + ?Sized>(
        &mut self,
        adapter: &mut A,
        effect_id: &str,
    ) -> Result<Option<EffectResolutionV1>, PipelineError> {
        let entry = self
            .journal
            .entry(effect_id)
            .cloned()
            .ok_or_else(|| JournalError::UnknownEffect(effect_id.into()))
            .map_err(PipelineError::Journal)?;
        let JournalStateV1::Requested {
            plan_digest: Some(recorded),
            ..
        } = &entry.state
        else {
            return Err(PipelineError::Invalid(
                "effect is not ready to dispatch".into(),
            ));
        };
        let intent = entry.intent.clone();
        let plan = match adapter.plan(&intent) {
            Ok(plan) => plan,
            Err(fault) => {
                return Ok(Some(self.record_fault(
                    effect_id,
                    Some(recorded.clone()),
                    fault,
                )?));
            }
        };
        if plan.plan_digest != *recorded {
            return Err(PipelineError::PlanDivergence {
                effect_id: effect_id.into(),
            });
        }
        let native_authority_baseline = self.native_authority_baseline(&intent)?;
        self.journal
            .record_attempt(effect_id, native_authority_baseline)
            .map_err(PipelineError::Journal)?;
        match adapter.apply(&plan) {
            Ok(receipt) => {
                self.journal
                    .record_applied(effect_id, &plan, receipt, self.tick)
                    .map_err(PipelineError::Journal)?;
                Ok(None)
            }
            Err(fault) => Ok(Some(self.record_fault(
                effect_id,
                Some(recorded.clone()),
                fault,
            )?)),
        }
    }

    fn confirm_effect<A: AdapterEndpointV1 + ?Sized>(
        &mut self,
        adapter: &A,
        effect_id: &str,
    ) -> Result<EffectResolutionV1, PipelineError> {
        let entry = self
            .journal
            .entry(effect_id)
            .cloned()
            .ok_or_else(|| JournalError::UnknownEffect(effect_id.into()))
            .map_err(PipelineError::Journal)?;
        let JournalStateV1::Applied {
            plan_digest,
            receipt,
            ..
        } = &entry.state
        else {
            return Err(PipelineError::Invalid(
                "effect has no persisted receipt to confirm".into(),
            ));
        };
        let verification = match adapter.verify(receipt) {
            Ok(verification) => verification,
            Err(fault) => {
                return self.record_fault(effect_id, Some(plan_digest.clone()), fault);
            }
        };
        verification
            .validate(receipt)
            .map_err(PipelineError::Protocol)?;
        let divergent = self.divergence(&entry, receipt, &verification)?;
        if !divergent.is_empty() {
            self.journal
                .record_divergent(effect_id, verification, divergent.clone(), self.tick)
                .map_err(PipelineError::Journal)?;
            return Ok(EffectResolutionV1::Divergent { divergent });
        }
        let retry_at = self.retry_tick()?;
        let outcome = receipt.outcome(retry_at);
        outcome.validate().map_err(PipelineError::Protocol)?;
        match &outcome {
            EffectOutcomeV1::Applied { .. } | EffectOutcomeV1::Partial { .. } => {
                let scope = if intent_is_native(&entry.intent) {
                    EffectScopeV1::Native
                } else {
                    EffectScopeV1::Virtual
                };
                // Compute the credit on a clone first so every authority error is
                // still a clean pre-journal failure. The journal write is the
                // commit point: the credit is only assigned afterwards, so a
                // rejected `record_confirmed` cannot leave an unjournaled credit.
                let mut credit = None;
                if scope == EffectScopeV1::Native
                    && let Some(stock) = entry.intent.native_stock
                {
                    let delta = outcome
                        .applied_parts()
                        .values()
                        .try_fold(0_i64, |total, part| total.checked_add(*part))
                        .ok_or(PipelineError::Overflow)?;
                    // Reconcile by consistency with the authoritative state, never
                    // by ticks: if the held quantity already equals baseline + delta
                    // the game has absorbed the effect and a credit would count it
                    // twice. If it still equals the baseline the effect is not
                    // reflected yet, so the credit stands in. Any other quantity is
                    // not evidence of either, so no credit is added. Only a fresh
                    // `Known` quantity may be credited: a `Stale` one is the host's
                    // admission that the pre-effect stock is unknown, so the next
                    // authoritative report decides (a brief under-count, never a
                    // permanent over-count). Without any authoritative quantity
                    // there is no evidence either way, so nothing is credited (a
                    // native request without a baseline never reaches application).
                    let held = self
                        .authority
                        .baseline_quantity(stock.organization, stock.resource);
                    let creditable = self
                        .authority
                        .can_credit_now(stock.organization, stock.resource);
                    let should_credit = match (entry.native_authority_baseline, held) {
                        (Some(baseline), Some(held)) if creditable => {
                            let absorbed =
                                baseline.checked_add(delta).ok_or(PipelineError::Overflow)?;
                            held != absorbed && held == baseline
                        }
                        _ => false,
                    };
                    if should_credit {
                        let mut authority = self.authority.clone();
                        authority
                            .credit_confirmed_effect(
                                &entry.intent.effect_id,
                                stock.organization,
                                stock.resource,
                                delta,
                                self.tick,
                            )
                            .map_err(PipelineError::Authority)?;
                        credit = Some(authority);
                    }
                }
                self.journal
                    .record_confirmed(effect_id, verification, outcome.clone(), self.tick)
                    .map_err(PipelineError::Journal)?;
                if let Some(authority) = credit {
                    self.authority = authority;
                }
                Ok(EffectResolutionV1::Confirmed { scope, outcome })
            }
            EffectOutcomeV1::Rejected { reasons, .. } => {
                let reason = join_reasons(reasons);
                self.journal
                    .record_rejected(
                        effect_id,
                        reason.clone(),
                        Some((**receipt).clone()),
                        self.tick,
                    )
                    .map_err(PipelineError::Journal)?;
                Ok(EffectResolutionV1::Rejected { reason })
            }
            EffectOutcomeV1::Deferred { reasons, .. } => {
                let reason = join_reasons(reasons);
                self.journal
                    .record_deferred(
                        effect_id,
                        reason.clone(),
                        Some(plan_digest.clone()),
                        Some((**receipt).clone()),
                        retry_at,
                    )
                    .map_err(PipelineError::Journal)?;
                Ok(EffectResolutionV1::Deferred { reason, retry_at })
            }
        }
    }

    /// Host-side verification: the expected post-state comes from the recorded
    /// baseline plus the receipt, never from an adapter-declared match flag.
    fn divergence(
        &self,
        entry: &super::journal::JournalEntryV1,
        receipt: &EffectReceiptV1,
        verification: &EffectVerificationV1,
    ) -> Result<BTreeMap<String, DivergenceV1>, PipelineError> {
        let mut divergent = BTreeMap::new();
        for (part, part_receipt) in &receipt.parts {
            let baseline = entry.baseline.get(part).copied().ok_or_else(|| {
                PipelineError::Invalid("baseline is missing a planned part".into())
            })?;
            let delta = match part_receipt {
                PartReceiptV1::Applied { amount } => *amount,
                _ => 0,
            };
            let expected = baseline.checked_add(delta).ok_or(PipelineError::Overflow)?;
            let observed = verification
                .counters
                .get(part)
                .map(|counter| counter.observed_scaled)
                .ok_or_else(|| {
                    PipelineError::Invalid("verification is missing a planned part".into())
                })?;
            if observed != expected {
                divergent.insert(part.clone(), DivergenceV1 { expected, observed });
            }
        }
        Ok(divergent)
    }

    fn record_fault(
        &mut self,
        effect_id: &str,
        plan_digest: Option<String>,
        fault: AdapterFaultV1,
    ) -> Result<EffectResolutionV1, PipelineError> {
        let retry_at = self.retry_tick()?;
        match fault {
            AdapterFaultV1::Stale | AdapterFaultV1::Unavailable(_) | AdapterFaultV1::Overflow => {
                let reason = fault.to_string();
                self.journal
                    .record_deferred(effect_id, reason.clone(), plan_digest, None, retry_at)
                    .map_err(PipelineError::Journal)?;
                Ok(EffectResolutionV1::Deferred { reason, retry_at })
            }
            other => {
                let reason = other.to_string();
                self.journal
                    .record_rejected(effect_id, reason.clone(), None, self.tick)
                    .map_err(PipelineError::Journal)?;
                Ok(EffectResolutionV1::Rejected { reason })
            }
        }
    }

    fn journal_resolution(&self, effect_id: &str) -> Result<EffectResolutionV1, PipelineError> {
        let entry = self
            .journal
            .entry(effect_id)
            .ok_or_else(|| JournalError::UnknownEffect(effect_id.into()))
            .map_err(PipelineError::Journal)?;
        let scope = if intent_is_native(&entry.intent) {
            EffectScopeV1::Native
        } else {
            EffectScopeV1::Virtual
        };
        match &entry.state {
            JournalStateV1::Confirmed { outcome, .. } => Ok(EffectResolutionV1::Confirmed {
                scope,
                outcome: *outcome.clone(),
            }),
            JournalStateV1::Rejected { reason, .. } => Ok(EffectResolutionV1::Rejected {
                reason: reason.clone(),
            }),
            JournalStateV1::Deferred {
                reason, retry_at, ..
            } => Ok(EffectResolutionV1::Deferred {
                reason: reason.clone(),
                retry_at: *retry_at,
            }),
            JournalStateV1::Divergent { divergent, .. } => Ok(EffectResolutionV1::Divergent {
                divergent: divergent.clone(),
            }),
            other => Err(PipelineError::Invalid(format!(
                "effect {} is not settled ({})",
                effect_id,
                other.label()
            ))),
        }
    }

    pub fn to_json(&self) -> Result<String, PipelineError> {
        let wire = PipelineWireV1 {
            schema_version: self.schema_version,
            save: self.save.clone(),
            tick: self.tick,
            policy: self.policy.clone(),
            registry: self.registry.clone(),
            resolver: serde_json::to_value(&self.resolver)
                .map_err(|error| PipelineError::Invalid(error.to_string()))?,
            facts: self.facts.clone(),
            last_known: self.last_known.clone(),
            requirement_availability: self.requirement_availability.clone(),
            environment: self.environment.clone(),
            authority: self.authority.clone(),
            journal: self.journal.clone(),
        };
        serde_json::to_string(&wire).map_err(|error| PipelineError::Invalid(error.to_string()))
    }

    /// Restores the whole host-side pipeline state, revalidating every contract
    /// (save binding, registry declarations, journal digests, canonical facts).
    pub fn from_json(json: &str, now: Tick) -> Result<Self, PipelineError> {
        Self::from_json_with_log(json, now).0
    }

    /// Same restore as [`Self::from_json`], also returning the validation log it
    /// produced so a rejected document still leaves an auditable record.
    pub fn from_json_with_log(
        json: &str,
        now: Tick,
    ) -> (Result<Self, PipelineError>, ValidationLogV1) {
        let result = Self::restore(json, now);
        let mut log = ValidationLogV1::default();
        if let Err(error) = &result {
            log.record(restore_code(error), None, format!("{error:?}"));
        }
        (result, log)
    }

    fn restore(json: &str, now: Tick) -> Result<Self, PipelineError> {
        // Probe the version before the typed body: a genuine older document must be
        // refused as unsupported, never as malformed.
        let probe: SchemaVersionProbeV1 = serde_json::from_str(json)
            .map_err(|error| PipelineError::Invalid(error.to_string()))?;
        if probe.schema_version != ADAPTER_PIPELINE_SCHEMA_VERSION {
            return Err(PipelineError::UnsupportedSchema(probe.schema_version));
        }
        let wire: PipelineWireV1 = serde_json::from_str(json)
            .map_err(|error| PipelineError::Invalid(error.to_string()))?;
        wire.policy.validate()?;
        if wire.tick != now {
            return Err(PipelineError::Invalid(
                "restored tick does not match the requested tick".into(),
            ));
        }
        let registry = AdapterRegistryV1::from_json(
            &serde_json::to_string(&wire.registry)
                .map_err(|error| PipelineError::Invalid(error.to_string()))?,
            wire.save.clone(),
            wire.tick,
        )
        .map_err(PipelineError::Registration)?;
        let resolver = ObservationResolver::from_json(
            &wire.resolver.to_string(),
            wire.save.clone(),
            wire.tick.get(),
            &wire.policy.world,
        )
        .map_err(|error| PipelineError::Invalid(format!("resolver snapshot: {error}")))?;
        let journal = EffectJournalV1::from_json(
            &serde_json::to_string(&wire.journal)
                .map_err(|error| PipelineError::Invalid(error.to_string()))?,
            wire.save.clone(),
            wire.tick,
        )
        .map_err(PipelineError::Journal)?;
        let environment = wire
            .environment
            .clone()
            .validated_at(wire.tick)
            .map_err(PipelineError::Environment)?;
        let mut requirement_availability = BTreeMap::new();
        for (key, availability) in wire.requirement_availability {
            let availability = availability
                .validated_at(wire.tick)
                .map_err(PipelineError::Environment)?;
            requirement_availability.insert(key, availability);
        }
        let mut authority = wire.authority;
        authority.validate().map_err(PipelineError::Authority)?;
        // Cross-check persisted credits against the journal and the retirement rules
        // *before* observing the environment: observing could retire a forged credit
        // and hide it.
        validate_native_credits(&authority, &journal, &environment, wire.tick)?;
        authority.observe(&environment);

        let batch: Vec<Observation> = wire
            .facts
            .iter()
            .map(|fact| fact.observation.clone())
            .collect();
        let mut replay = ObservationResolver::for_save(wire.save.clone());
        let winners = replay
            .resolve(&batch, wire.tick.get(), &wire.policy.world)
            .map_err(PipelineError::Resolve)?;
        if winners != wire.facts {
            return Err(PipelineError::Invalid(
                "canonical facts do not replay through the resolver".into(),
            ));
        }
        for fact in &wire.facts {
            if fact.observation.save != wire.save {
                return Err(PipelineError::Invalid(
                    "canonical fact belongs to another save".into(),
                ));
            }
        }

        Ok(Self {
            schema_version: wire.schema_version,
            save: wire.save,
            tick: wire.tick,
            policy: wire.policy,
            registry,
            resolver,
            facts: wire.facts,
            last_known: wire.last_known,
            requirement_availability,
            environment,
            authority,
            journal,
            validation_log: ValidationLogV1::default(),
        })
    }
}

/// Typed code for a rejected restore. Journal ingress keeps its own code so a
/// rejected journal is distinguishable from a rejected pipeline document.
fn restore_code(error: &PipelineError) -> ValidationErrorCodeV1 {
    match error {
        PipelineError::UnsupportedSchema(_) => ValidationErrorCodeV1::UnsupportedSchema,
        PipelineError::Journal(_) => ValidationErrorCodeV1::InvalidJournalEntry,
        _ => ValidationErrorCodeV1::InvalidPersistedState,
    }
}

/// Cross-checks every persisted native credit against the journal *and* against
/// the confirm-time and retirement rules. A credit is a host-side claim that a
/// specific confirmed effect added `delta` to a specific native stock; it must
/// reload only when the runtime could have produced it:
///
/// - the journal must carry the matching `Confirmed` entry (same effect id, same
///   summed delta, same stock, the journal's confirmation tick, not in the future);
/// - the entry must record a pre-effect baseline (a credit without one cannot be
///   produced after native requests began requiring a baseline);
/// - `baseline + delta` must not equal the persisted held quantity: that is the
///   absorption case, where confirmation would have skipped the credit and a later
///   observation would have retired it, so a journal match alone is not evidence;
/// - the held report must not already have retired the credit: a `Known` report
///   whose observation tick is strictly after `confirmed_at` retires it in
///   [`NativeAuthorityV1::observe`], so the pair cannot survive a runtime at all.
///
/// The equality rule covers a `Stale { last }` held quantity too, because the
/// runtime retires on a stale report equal to `held + credits` (F-2R). Every other
/// check reads only fields the runtime already persists, so ingress needs no extra
/// recorded tick and the pipeline/authority schemas do not change.
///
/// The cumulative credit sum per source is bounded by
/// [`NativeAuthorityV1::validate`], which runs before this check.
fn validate_native_credits(
    authority: &NativeAuthorityV1,
    journal: &EffectJournalV1,
    environment: &EnvironmentSnapshot,
    now: Tick,
) -> Result<(), PipelineError> {
    for (source_key, source) in authority.sources() {
        let (organization, resource) = source_key
            .split_once(':')
            .ok_or_else(|| PipelineError::Invalid("native source key is malformed".into()))?;
        let organization = organization
            .parse::<u64>()
            .map_err(|_| PipelineError::Invalid("native source key is malformed".into()))?;
        let resource = resource
            .parse::<u64>()
            .map_err(|_| PipelineError::Invalid("native source key is malformed".into()))?;
        // The quantity the runtime compares a baseline against: `Known` and an
        // expired `Stale.last` both count, exactly as in the confirm-time rule.
        let held = match source.state {
            NativeSourceStateV1::Known { quantity } => Some(quantity.scaled()),
            NativeSourceStateV1::Stale { last } => Some(last.scaled()),
            _ => None,
        };
        // The observation tick of the persisted report, when it is a fresh `Known`
        // one. A `Stale` report carries no fresh evidence, so it cannot retire.
        let held_observation_tick = environment
            .stock_observations
            .as_ref()
            .and_then(|stocks| stocks.get(&fde_types::OrganizationId(organization)))
            .and_then(|resources| resources.get(&fde_types::ResourceId(resource)))
            .and_then(|availability| match availability {
                Availability::Known { provenance, .. } => Some(provenance.observed_at),
                _ => None,
            });
        for (effect_id, credit) in &source.confirmed {
            let mismatch = || PipelineError::NativeCreditMismatch {
                effect_id: effect_id.clone(),
            };
            let entry = journal.entry(effect_id).ok_or_else(mismatch)?;
            let JournalStateV1::Confirmed {
                outcome,
                confirmed_at,
                ..
            } = &entry.state
            else {
                return Err(mismatch());
            };
            let stock = entry.intent.native_stock.ok_or_else(mismatch)?;
            if !entry.intent.native
                || stock.organization.0 != organization
                || stock.resource.0 != resource
            {
                return Err(mismatch());
            }
            let baseline = entry.native_authority_baseline.ok_or_else(mismatch)?;
            let delta = outcome
                .applied_parts()
                .values()
                .try_fold(0_i64, |total, part| total.checked_add(*part))
                .ok_or_else(mismatch)?;
            if delta != credit.delta
                || credit.confirmed_at != *confirmed_at
                || credit.confirmed_at > now
            {
                return Err(mismatch());
            }
            let absorbed = baseline.checked_add(credit.delta).ok_or_else(mismatch)?;
            if held == Some(absorbed) {
                return Err(mismatch());
            }
            // A `Known` report observed strictly after the confirmation is proof
            // that the game's snapshot postdates the effect, so `observe` retires the
            // credit. A document that still carries it could only come from a stale
            // write, never from the runtime.
            if held_observation_tick.is_some_and(|observed_at| observed_at > credit.confirmed_at) {
                return Err(mismatch());
            }
        }
    }
    Ok(())
}

fn registration_code(error: &RegistrationError) -> ValidationErrorCodeV1 {
    match error {
        RegistrationError::UnsupportedSchema(_) => ValidationErrorCodeV1::UnsupportedSchema,
        RegistrationError::Invalid(_) => ValidationErrorCodeV1::InvalidProtocolData,
        RegistrationError::Protocol(fault) => protocol_code(fault),
        RegistrationError::SaveMismatch => ValidationErrorCodeV1::SaveMismatch,
        RegistrationError::EpochMismatch => ValidationErrorCodeV1::EpochMismatch,
        RegistrationError::FutureDeclaration => ValidationErrorCodeV1::FutureDeclaration,
        RegistrationError::UnknownAdapter(_) => ValidationErrorCodeV1::UnknownAdapter,
        RegistrationError::ConflictingRedeclaration(_) => {
            ValidationErrorCodeV1::ConflictingRedeclaration
        }
    }
}

fn protocol_code(fault: &AdapterFaultV1) -> ValidationErrorCodeV1 {
    match fault {
        AdapterFaultV1::UnsupportedSchema(_) => ValidationErrorCodeV1::UnsupportedSchema,
        AdapterFaultV1::UnsupportedApiVersion(_) => ValidationErrorCodeV1::UnsupportedApiVersion,
        AdapterFaultV1::UnsupportedProtocolVersion(_) => {
            ValidationErrorCodeV1::UnsupportedProtocolVersion
        }
        _ => ValidationErrorCodeV1::InvalidProtocolData,
    }
}

fn intent_is_native(intent: &EffectIntentV1) -> bool {
    intent.native
}

fn join_reasons(reasons: &BTreeMap<String, String>) -> String {
    let parts: Vec<String> = reasons
        .iter()
        .map(|(part, reason)| format!("{part}: {reason}"))
        .collect();
    if parts.is_empty() {
        "adapter reported no reason".into()
    } else {
        parts.join("; ")
    }
}

fn combine_gates(
    capability: Option<EffectGateV1>,
    policy: Option<EffectGateV1>,
    requirement: Option<EffectGateV1>,
) -> Result<EffectGateV1, PipelineError> {
    let gates: Vec<EffectGateV1> = [capability, policy, requirement]
        .into_iter()
        .flatten()
        .collect();
    if let Some(EffectGateV1::Reject { reason }) = gates
        .iter()
        .find(|gate| matches!(gate, EffectGateV1::Reject { .. }))
    {
        return Ok(EffectGateV1::Reject {
            reason: reason.clone(),
        });
    }
    if let Some(EffectGateV1::Defer { reason, retry_at }) = gates
        .iter()
        .find(|gate| matches!(gate, EffectGateV1::Defer { .. }))
    {
        return Ok(EffectGateV1::Defer {
            reason: reason.clone(),
            retry_at: *retry_at,
        });
    }
    gates
        .into_iter()
        .find(|gate| matches!(gate, EffectGateV1::Allow { .. }))
        .ok_or_else(|| PipelineError::Invalid("effect gate produced no decision".into()))
}
