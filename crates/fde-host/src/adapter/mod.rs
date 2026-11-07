//! G17 adapter and reconciliation contracts, outside the core.
//!
//! Layering: this crate owns host-side authority, precedence, protected-character
//! policy, reconciliation and the effect journal. `fde-environment-api` keeps the
//! observation/availability vocabulary it reuses, and `fde-environment` hosts the
//! executable fake adapter. Nothing here reaches into `fde-core`.
pub mod authority;
pub mod journal;
pub mod pipeline;
pub mod protocol;
pub mod registry;
pub mod validation_log;

pub use authority::{
    NativeAuthorityError, NativeAuthorityV1, NativeCreditV1, NativeSourceStateV1, NativeSourceV1,
};
pub use journal::{
    DivergenceV1, EFFECT_JOURNAL_SCHEMA_VERSION, EffectJournalV1, JournalEntryV1, JournalError,
    JournalStateV1, RequestDisposition,
};
pub use pipeline::{
    ADAPTER_PIPELINE_SCHEMA_VERSION, AdapterPipelineV1, CanonicalInputsV1, EffectGateV1,
    EffectResolutionV1, PipelineError, PipelinePolicyV1, ResumeReportV1,
};
pub use protocol::{
    ADAPTER_API_VERSION, ADAPTER_PROTOCOL_SCHEMA_VERSION, ADAPTER_PROTOCOL_VERSION,
    AdapterEndpointV1, AdapterFaultV1, AdapterIdentityV1, AdapterSaveBindingV1,
    CapabilityDeclarationV1, EffectCauseV1, EffectIntentV1, EffectOutcomeV1, EffectPartV1,
    EffectPlanV1, EffectReceiptV1, EffectScopeV1, EffectVerificationV1, NativeStockRefV1,
    PartReceiptV1, RequirementGateV1, RequirementRefV1, UnappliedPartV1, VerifiedCounterV1,
    availability_gate, canonical_digest,
};
pub use registry::{AdapterRegistrationV1, AdapterRegistryV1, RegistrationError};
pub use validation_log::{
    VALIDATION_LOG_CAPACITY, ValidationErrorCodeV1, ValidationLogV1, ValidationRecordV1,
};
