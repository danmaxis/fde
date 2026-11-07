# WORKER REPORT — G17 adapter contracts, effect journal, executable fake adapter

Worktree: `/home/ai-debian/orca/workspaces/fde/g17-adapter-journal`
Branch: `Danilo/g17-adapter-journal` (not pushed)
Scope: `crates/fde-host/**`, `crates/fde-environment/**`, `crates/fde-environment-api/**`
(API crate intentionally unchanged — see “Reuse instead of duplication”).
No core, runtime, types, docs, lab, CLI, server or profiler files were touched.
Simul-tick (§4) was not started.

## 1. What was delivered

| Area | Location |
|---|---|
| Versioned adapter protocol (identity, save/epoch binding, capabilities, intents, plans, receipts, verification, explicit outcomes, faults, requirement gates, deterministic digest) | `crates/fde-host/src/adapter/protocol.rs` |
| Save/epoch-bound capability registry with version/epoch/redeclaration rejection and validated ingress | `crates/fde-host/src/adapter/registry.rs` |
| Versioned effect journal (intent→applied→confirmed/divergent, retry, rejection, baseline, export/reload validation) | `crates/fde-host/src/adapter/journal.rs` |
| Host pipeline: observation → reused resolver/precedence → canonical inputs → effect gate → plan → apply → host verification → journal | `crates/fde-host/src/adapter/pipeline.rs` |
| Host native authority (native vs synthetic stock, confirmed-delta idempotence, distinct availability states) | `crates/fde-host/src/adapter/authority.rs` |
| Executable deterministic fake adapter (scripted observations in guest-source order, counters, idempotent apply, receipts, verification, injected faults) | `crates/fde-environment/src/fake_adapter.rs` |
| Protocol/adversarial tests | `crates/fde-host/tests/adapter_protocol.rs`, `crates/fde-host/tests/adapter_journal.rs`, `crates/fde-host/tests/support/mod.rs` |
| End-to-end fake-adapter tests | `crates/fde-environment/tests/fake_adapter.rs` |
| Wiring | `crates/fde-host/src/lib.rs`, `crates/fde-environment/src/lib.rs`, both crate `Cargo.toml`s, `Cargo.lock` (2 generated lines) |

### Reuse instead of duplication

- Observation ordering, precedence, tie-breaking, authoritative death, duplicate
  message IDs and atomic batch rejection are **reused** from `fde_host::ObservationResolver`
  and `WorldPolicy`; the pipeline adds no second resolver.
- Availability/staleness normalization and snapshot validation are **reused** from
  `fde_environment_api::{EnvironmentSnapshot, Availability, validated_at, preflight}`.
- Protected-character and manual-balance decisions are **reused** from
  `fde_host::EffectPolicy::gate` (the world-policy protected set is unioned into it).
- `fde-environment-api` gained no new public API, so its v1 types and all 7 existing
  tests are untouched (additive-only trivially satisfied).

## 2. API inventory (new public surface)

`fde_host::adapter`

- `protocol`: `ADAPTER_PROTOCOL_SCHEMA_VERSION`, `ADAPTER_API_VERSION`,
  `ADAPTER_PROTOCOL_VERSION`, `MAX_EFFECT_AMOUNT_SCALED`,
  `AdapterSaveBindingV1`, `AdapterIdentityV1`, `CapabilityDeclarationV1`,
  `EffectScopeV1`, `EffectPartV1`, `EffectCauseV1`, `RequirementRefV1`,
  `NativeStockRefV1`, `EffectIntentV1` (+ `payload_digest`), `EffectPlanV1` (+ `new`/`digest`/`validate`),
  `PartReceiptV1`, `EffectReceiptV1` (+ `validate`/`outcome`), `UnappliedPartV1`,
  `EffectOutcomeV1` (Applied/Rejected/Deferred/Partial), `VerifiedCounterV1`,
  `EffectVerificationV1`, `AdapterFaultV1`, `RequirementGateV1`, `availability_gate`,
  `canonical_digest`, trait `AdapterEndpointV1` (`identity`, `capabilities`, `observe`,
  `plan`, `apply`, `verify`).
- `registry`: `AdapterRegistryV1`, `AdapterRegistrationV1`, `RegistrationError`
  (SaveMismatch, EpochMismatch, FutureDeclaration, UnknownAdapter,
  ConflictingRedeclaration, Protocol, UnsupportedSchema, Invalid).
- `journal`: `EFFECT_JOURNAL_SCHEMA_VERSION`, `EffectJournalV1`, `JournalEntryV1`,
  `JournalStateV1` (Requested/Applied/Confirmed/Divergent/Rejected/Deferred),
  `DivergenceV1`, `JournalError`, `RequestDisposition`.
  Methods: `request`, `set_baseline`, `record_planned`, `record_attempt`,
  `record_applied`, `record_confirmed`, `record_divergent`, `record_rejected`,
  `record_deferred`, `retry`, `pending`, `result`, `entries`, `to_json`/`from_json`.
- `pipeline`: `ADAPTER_PIPELINE_SCHEMA_VERSION`, `AdapterPipelineV1`,
  `PipelinePolicyV1`, `CanonicalInputsV1`, `EffectGateV1`, `EffectResolutionV1`,
  `ResumeReportV1`, `PipelineError`.
  Methods: `new`, `advance_to`, `register_adapter`, `accept_observations`,
  `accept_environment`, `canonical_inputs(_json)`, `gate_effect`,
  `submit_effect`, `plan_and_request`, `dispatch`, `confirm`, `resume`,
  `credit_fde_production`, `credit_confirmed_effect`, `journal`, `registry`,
  `registry_json`, `authority`, `to_json`/`from_json`.
- `authority`: `NativeAuthorityV1`, `NativeSourceV1`, `NativeSourceStateV1`
  (Absent/Known/Stale/Unknown/Unsupported/TemporarilyUnavailable),
  `NativeAuthorityError`.

`fde_environment::fake_adapter`

- `FakeAdapterV1` (+ `DEFAULT_SUPPORTED_EFFECT`, `DEFAULT_PRODUCTION_EFFECT`,
  `DEFAULT_UNSUPPORTED_EFFECT`) implementing `AdapterEndpointV1`:
  `new`, `declaration`, `tick`, `advance_to`, `set_native_version`,
  `declare_capability`, `mark_native_authoritative`, `seed_counter`, `counter`,
  `apply_calls`, `applications`, `fail_next_apply`, `override_next_verification`,
  `script_state`, `script_json_state`, `script_death`, `drain_observations`,
  `pending_observations`.

## 3. PT-01 … PT-12 table

| PT | Test (exact name) | Invariant asserted |
|---|---|---|
| PT-01 | `adapter_protocol::pt_01_pipeline_requires_no_environment_provider_and_mints_nothing` | Pipeline + canonical inputs exist with zero observations; preflight reports `Disabled`; an unregistered adapter cannot plan/apply; no journal entry, no stock/fact minted. |
| PT-02 | `fake_adapter::pt_02_synthetic_laboratory_environment_is_optional_and_byte_deterministic` | `LabWorld` snapshot feeds canonical inputs (12 locations); observations from three guest-source entries arrive as `game:1, game:2, mod:1`; outcome confirmed; canonical JSON, journal JSON, observation order and resolutions are byte-identical across runs, including a run that performs extra inspection reads. |
| PT-03 | `fake_adapter::pt_03_semantic_graph_pipeline_needs_no_tiles_and_no_stock_authority` | Two abstract locations and one 2 km route from a manifest, no tiles/cells; `travel_costs` known, `stock_observations` absent; a Limited-capability effect applies and is journaled. |
| PT-04 | `adapter_protocol::pt_04_partial_environment_states_are_gated_distinctly` | Known zero → `Proceed(0)`; Stale/Unknown/TemporarilyUnavailable → `Defer`; Unsupported → `Reject`; canonical snapshot preserves all five states separately, and an expired known becomes `Stale{last}`, never 0/Unknown. |
| PT-05 | `adapter_journal::pt_05_native_production_is_never_counted_twice` | Native `Known(10 000)` stock is authoritative: FDE production is refused; a confirmed native effect credits +2 000 exactly once across redelivery (total 12 000); credit attempts on native stock still fail. |
| PT-06 | `adapter_journal::pt_06_duplicate_death_observations_and_effects_are_idempotent` | The same death message twice yields one canonical fact; the same effect intent twice yields one journal entry, one adapter application and one counter increment. |
| PT-07 | `adapter_journal::pt_07_effect_cause_and_requirement_survive_the_journal` | Cause (source, observed tick, reason, quantity) and requirement reference survive journal export/reload; baseline pre-state is recorded for verification. |
| PT-08 | `adapter_protocol::pt_08_unsupported_capability_rejects_without_applying` | `Unsupported` capability rejects with an explicit state `rejected`, **zero** `apply` calls, and unchanged canonical inputs. |
| PT-09 | `adapter_protocol::pt_09_foreign_save_inputs_fail_without_mutating_state` | Foreign-save declaration → `SaveMismatch`; foreign-save observation → `ResolveError::WrongSave`; canonical inputs, registry and journal unchanged; a whole pipeline snapshot restored under another save/epoch fails and the untampered one restores. |
| PT-10 | `adapter_protocol::pt_10_read_only_inspection_is_inert` | Repeated canonical-input reads are byte-identical, do not touch the journal, and perform no adapter calls. |
| PT-11 | `adapter_protocol::pt_11_domain_specific_resources_are_not_implicitly_converted` | A synthetic-river effect and a workshop-rating effect stay in separate adapters/counters; unsupported cross-resource use is rejected; unreported native sources stay `Absent`, not zero. |
| PT-12 | `adapter_protocol::pt_12_unknown_protocol_versions_are_validated_errors_not_panics` | Schema 7 / API 9 / protocol 2 produce typed `Unsupported*` errors at validation and registration; journal/registry state is unchanged (no panic, no mutation). |

PT-01/PT-10 are mapped to the adapter layer because these crates contain no renderer or
core runner; the invariant tested is the one that matters here (no required provider and
no state change from inspection).

## 4. Adversarial coverage

| Scenario | Test | Assertion |
|---|---|---|
| Version skew adapter ↔ host | `pt_12_*`, `adapter_object_identity_must_match_its_registration`, `capabilities_are_bound_to_save_and_epoch_and_redeclaration_is_explicit` | Protocol 2 / API 9 / schema 7 refused; adapter object whose identity differs from its registration is refused before any journal write; capability re-declaration at the same epoch is refused; a previous epoch is refused. |
| Retries / redeliveries | `transient_fault_defers_then_resumes_once_without_double_application`, `pt_06_*`, `redelivered_effect_with_a_different_payload_conflicts_atomically` | Transient adapter fault → `Deferred` (attempts=1), not retried before `retry_at`, then a single application (attempts=2, counter moved once). Duplicate intents dedupe; same id with a different payload is an atomic `EffectIdConflict`. |
| Integer overflow | `integer_overflow_attempts_are_rejected_without_mutation` | `i64::MAX`/`i64::MIN` amounts are refused before a journal entry; a counter at `i64::MAX-5` plus 10 is rejected with unchanged native counter. All sums use checked arithmetic. |
| Expired / stale data | `pt_04_*`, `explainable_effect_keeps_its_cause_and_requirement_source`, `authority_states_are_distinct_and_unobservable_production_is_refused` | Expired environment values → `Stale`; stale requirement → `Deferred`; expired native stock → `Stale`, `total()` returns `None`, never 0; Unknown/Unsupported/TemporarilyUnavailable each have distinct handling and errors. |
| Divergent / forged confirmation | `divergent_or_forged_confirmation_is_recorded_without_reapplying` | Adapter claims success but the fresh observation differs → journal `Divergent{expected, observed}`, exactly one native application, no re-apply on resume. Verification is host-computed from the recorded baseline + receipt. |
| Crash between application and confirmation | `crash_between_application_and_confirmation_does_not_apply_twice` | Crash after receipt persisted: resume performs 0 dispatches, 1 confirmation, native counter moved once. |
| Crash between application and receipt persistence | `crash_before_the_applied_record_is_absorbed_by_adapter_idempotency` | Journal still `Requested` but native state already changed: resume re-dispatches the stable id, the adapter returns its stored receipt without a second native application (`applications == 1`), same `receipt_sequence`. |
| Journal export/reload replay | `journal_export_reload_is_byte_identical_and_replay_is_a_no_op`, `journal_ingress_rejects_forgery_duplicates_and_foreign_saves` | Re-export is byte-identical; reloaded outcomes match; a settled journal has no pending work; forged intent digest, forged outcome, non-contiguous sequence, schema 2 and foreign save are all refused. |
| Forged canonical state | `from_json` (used in the crash tests + PT-09) | Canonical facts must replay through `ObservationResolver` under the policy, and must belong to the snapshot's save; otherwise restore fails. |
| Partial outcomes | `partial_application_enumerates_exactly_which_parts_applied`, `protocol::partial_outcomes_enumerate_applied_and_unapplied_parts` | Partial result enumerates applied map and per-part unapplied reason; invariant `applied` non-empty and `not_applied` non-empty is validated. |

## 5. RED → GREEN evidence

Tests were written before the implementation. The first `cargo check -p fde-host --all-targets`
produced the expected compile-level RED for the new contract/test surface
(`E0432: unresolved import fde_host::adapter::pipeline::RequirementGateV1`,
`E0599: no method ... identity_mut/plan/apply` in the new tests, trait signature
mismatch), i.e. the tests could not pass without the new modules.

Behavioral REDs observed after implementation:

1. `journal_ingress_rejects_forgery_duplicates_and_foreign_saves` failed: expected
   `JournalError::Invalid` but a forged `intent_digest` correctly produced
   `JournalError::DigestMismatch`. Test tightened to the precise typed error (the
   production behavior was already the stronger one). → GREEN.
2. `transient_fault_defers_then_resumes_once_without_double_application` failed
   (`attempts` left 0 vs expected 1): a failed dispatch was invisible. Added
   `EffectJournalV1::record_attempt` persisted **before** `adapter.apply`; `record_applied`
   no longer increments; resume counts attempts from the journal. → GREEN, and the
   crash-before-receipt path now records that a dispatch was attempted.
3. `journal_ingress...` forged-outcome case initially did not fail because the test
   injected a non-existent JSON path (`state.Confirmed.…`). Fixed the path to the real
   internally-tagged shape; the reload validator then compared outcome parts with the
   receipt and rejected it. → GREEN.
4. `virtual_effects_never_claim_a_native_mutation` and
   `protected_native_targets_are_rejected_while_authoritative_death_survives` failed
   because the test doubles had a zero counter (a −1 part legitimately defers) and one
   test forgot to register the adapter. Test defects, fixed with real seeded state and
   registration. → GREEN.
5. PT-02 first failed with `Resolve(Invalid("future observation…"))` because the
   pipeline tick had not advanced before ingestion; PT-03 assumed the semantic snapshot
   publishes `locations`, but the documented contract publishes routes only
   (`travel_costs`) while locations stay on the graph. Assertions were corrected to the
   real contract (not weakened: route cost, two locations and absence of stocks are
   asserted). → GREEN.
6. Clippy `-D warnings` REDs: `too_many_arguments` (fake adapter), three
   `field_reassign_with_default`, `cloned_ref_to_slice_refs`, `bool_assert_comparison`.
   Fixed structurally (script struct, snapshot literals, `slice::from_ref`, `assert!`).

## 6. Commands and real results

```
cargo fmt --all -- --check
  PASS (no diff)

cargo clippy -j 1 -p fde-host -p fde-environment -p fde-environment-api \
    --all-targets -- -D warnings
  Finished dev profile — PASS (no warnings)

cargo test -j 1 -p fde-environment-api -p fde-environment -p fde-host
  fde-environment-api lib         :  7 passed, 0 failed
  fde-environment fake_adapter    :  5 passed, 0 failed   (new)
  fde-environment laboratory      :  5 passed, 0 failed
  fde-environment semantic_graph  : 12 passed, 0 failed
  fde-host lib                    : 19 passed, 0 failed   (5 protocol + 2 registry + 2 authority + 10 existing)
  fde-host adapter_journal        : 12 passed, 0 failed   (new)
  fde-host adapter_protocol       : 15 passed, 0 failed   (new)
  fde-host ingress                :  2 passed, 0 failed
  fde-host naming                 : 13 passed, 0 failed
  TOTAL: 90 passed, 0 failed (41 new adapter/protocol tests)
```

Evidence log: `/tmp/opencode/g17-final-crate-tests.log`.
The workspace-wide suite was **not** run (coordinator owns it). One earlier attempt was
OOM-killed (`SIGKILL`) because another worktree was compiling `fde-core` in release on
the same 8 GB host with a full swap; the successful runs above used `-j 1`.

## 7. Design decisions

- **Where the contract lives.** The adapter wire contract lives in `fde-host::adapter`
  because it encodes host authority, versions, ordering and reconciliation; the host is
  the single validator of already-ordered canonical inputs (ADR-0001). `fde-environment`
  implements the executable fake adapter against that trait. In a real deployment the
  adapter is a separate process speaking the same serialized protocol (FDE-14 §2); the
  Rust trait is the in-process harness for the fake adapter.
- **Save/epoch binding.** `CapabilityDeclarationV1` embeds a full
  `AdapterIdentityV1 { api_version, protocol_version, content_version, save{save_id, epoch} }`.
  Registration and every use (`require` at gate/submit/resume time) re-check the binding.
  Identical re-registration is idempotent; any change inside the same epoch is refused
  (`ConflictingRedeclaration`) so live adapters cannot silently widen/narrow.
- **Journal schema (schema 1).** `EffectJournalV1 { schema_version, save, next_sequence,
  entries: BTreeMap<effect_id, JournalEntryV1> }`; entry =
  `{ sequence, intent, intent_digest, baseline, attempts, state }`, state ∈
  Requested{planned_at, plan_digest?} / Applied{plan_digest, receipt, applied_at} /
  Confirmed{receipt, verification, outcome, confirmed_at} /
  Divergent{receipt, verification, divergent, verified_at} / Rejected{reason, receipt?, at} /
  Deferred{reason, plan_digest?, receipt?, retry_at}.
  Write ordering is the recovery contract: **intent (Requested) → attempt counter →
  adapter apply → receipt (Applied) → independent verify → Confirmed/Divergent**. A crash
  before `Applied` re-dispatches the stable `effect_id` and relies on the adapter’s
  documented idempotency; a crash after `Applied` only re-verifies and never re-applies.
  `resume` iterates `pending()` in journal sequence order.
- **Idempotence layers.** Duplicate *observations* are deduped by `message_id` in the
  reused resolver; duplicate *effect requests* by `effect_id` + payload digest (same →
  existing state, different → atomic conflict); duplicate *native application* by the
  adapter (stored receipt per effect id); duplicate *confirmation credits* by
  `effect_id` in `NativeAuthorityV1`.
- **Verification is host-computed.** The host records the pre-state (`baseline`) before
  planning and computes `expected = baseline + receipt delta`; the adapter only returns
  fresh counters. A "matches: true" flag is not part of the contract, so a forged
  confirmation cannot assert success.
- **Digests** are length-prefixed FNV-1a 64 (`fnv1a64:…`): deterministic, dependency-free,
  used for integrity/dedupe only, never as authentication.
- **Partial outcomes.** Parts are all-or-nothing; a receipt must cover exactly the
  planned parts, and `EffectOutcomeV1::Partial` lists the applied map and per-part
  `UnappliedPartV1::{Rejected,Deferred}` with reasons; `Partial` requires both sides
  non-empty.
- **Distinct absence states.** `Availability` is never flattened: Known(0) proceeds,
  Stale/Unknown/TemporarilyUnavailable defer (with distinct reasons), Unsupported
  rejects; native stock keeps `Stale{last}` after expiry and `total()` returns `None`.
- **No wall time / no I/O.** Ticks are integers supplied by the caller; journal,
  registry, pipeline state and canonical inputs serialize to strings for the host’s
  persistence layer. There is no filesystem, env-var, async or game API access.

## 8. Known gaps / open items

- **`Cargo.lock` changed mechanically (2 dependency lines).** Adding the intra-workspace
  edges `fde-host → fde-environment-api` and `fde-environment → fde-host` makes Cargo
  record them in the root lockfile. No external versions changed and the file was not
  hand-edited; it is committed so the tree is reproducible. Flagged because the brief
  reserved the root lockfile for the coordinator.
- Adapter identity/authenticity is self-declared (protocol provenance). Save/epoch
  mismatch, versions and digests are enforced, but there is no cryptographic adapter
  authentication in v1.
- PT-12 asks for a validated error *and a log*. These crates have no logging subsystem;
  the typed `AdapterFaultV1` is returned with the offending version (no panic). A host
  log sink can record it without changing the contract.
- Divergence is terminal for the effect until a reconciliation policy exists; there is
  no automatic native rollback and no automatic re-application after divergence.
- A verification failure (`AdapterFaultV1`) on an `Applied` entry defers and may cause a
  re-dispatch on retry. No double native mutation occurs because the adapter returns the
  stored receipt for the same `effect_id`, but the attempt count increases; a phase-aware
  "confirm-only retry" state is a possible refinement.
- Partial application within a single part (e.g. apply 6 of 10 units) is not modeled;
  parts are all-or-nothing, and `ProRata` belongs to simul-tick, which stays blocked.
- `EffectIntentV1::native_stock` credit sums applied parts as a single stock delta; unit
  conversion between adapter part units and FDE resources is scenario configuration and
  is not validated here.
- The fake adapter is in-memory and single-writer by construction; no transport adapter
  (HTTP/files/subprocess) is implemented (FDE-14 §11 spike remains future work).
