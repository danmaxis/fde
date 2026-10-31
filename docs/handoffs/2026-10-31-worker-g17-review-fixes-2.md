# WORKER REPORT — G17 review fixes, round 2 (F-01 converse + N-01..N-05)

Branch: `Danilo/g17-review-fixes-2` (commit `6cefef7`, not pushed).
Base: `a44d986` (archived re-review `docs/handoffs/2026-10-31-review-g17-rereview.md`).
Assigned scope only: `crates/fde-host/**`, `crates/fde-environment-api/**`
(`crates/fde-environment/**` needed no production change). This report is untracked.

VERDICT: all assigned findings fixed; required suites green.

## 1. Per-finding closure

| Finding | Status | How | Test evidence |
|---|---|---|---|
| **F-01** (High) converse order / tick proxy | **Fixed** | Absorption is decided by quantity consistency only. `JournalEntryV1.native_authority_baseline` records the authoritative pre-effect quantity at request and refreshes it at the **first** dispatch attempt. At confirm: `held == baseline + delta` → absorbed (no credit), `held == baseline` → credit as before, anything else → no credit (existing divergence semantics untouched). At observe: credits are retired only when the fresh `Known` quantity equals the authority's reported total (held quantity + outstanding credits). `confirmed_at` is kept as audit metadata and for N-01, never for absorption. | `adapter_journal::post_effect_observation_before_confirmation_is_absorbed_not_double_counted` (P2b), `reaccepting_the_pre_effect_snapshot_does_not_retire_a_verified_credit` (P2c), `crash_recovery_absorbs_a_post_effect_observation_before_resume_confirms` (P2d), `a_deferred_native_effect_records_its_baseline_at_the_first_application`; round-1 `confirmed_native_delta_is_absorbed_by_a_fresh_authoritative_observation`, `pt_05_native_production_is_never_counted_twice` stay green. |
| **N-01** (Medium) forged persisted credit | **Fixed** | `AdapterPipelineV1::restore` calls `validate_native_credits` **before** `authority.observe` (observing could retire a forged credit). Every `NativeSourceV1.confirmed` entry must match a `Confirmed` journal entry with the same effect id, same intent `native_stock`, same summed `applied_parts` delta, the journal's `confirmed_at` (also `<= restored tick`). Violation → typed `PipelineError::NativeCreditMismatch { effect_id }`. | `adapter_journal::pipeline_ingress_rejects_a_native_credit_without_a_matching_confirmation` (P10: missing entry, wrong delta, future tick). |
| **N-02** (Low-Med) availability unvalidated | **Fixed** | New `Availability::validated_at(now)` is the single provenance/expiry rule; `EnvironmentSnapshot::validated_at` now delegates to it. `set_requirement_availability` and pipeline restore both run it (valid provenance, `expires_at >= observed_at`, no future observation relative to the current/restored tick) and refuse with `PipelineError::Environment`. `Availability` now has `#[serde(deny_unknown_fields)]`. | `adapter_protocol::requirement_availability_is_validated_when_set_and_at_restore` (P7: future set, invalid provenance, over-confidence, restore future, unknown persisted field). |
| **N-03** (Low) version-first parsing | **Fixed** | Both `EffectJournalV1::from_json` and `AdapterPipelineV1::restore` probe `schema_version` with a small `SchemaVersionProbeV1` before parsing the typed body. Genuine v1 fixtures (entries without `adapter_id`) now yield `UnsupportedSchema(1)`. | `adapter_journal::journal_ingress_rejects_forgery_duplicates_and_foreign_saves` (real v1 journal), `adapter_protocol::pt_09_foreign_save_inputs_fail_without_mutating_state` (real v1 pipeline + v1 journal). |
| **N-04** (Low) receipt/verification schema | **Fixed** | `validate_receipt_against_intent` rejects `receipt.schema_version != ADAPTER_PROTOCOL_SCHEMA_VERSION`; the `Confirmed` arm also runs `verification.validate(receipt)` (checks the verification schema, plan digest, receipt sequence and counter coverage). | `adapter_journal::journal_ingress_checks_receipt_and_verification_schema_versions` (P9). |
| **N-05** (Low) validation-log coverage | **Fixed** | `ValidationErrorCodeV1` gains `InvalidObservation`, `InvalidEnvironment`, `InvalidAvailability`, `InvalidJournalEntry`, `InvalidPersistedState`. Live `accept_observations`, `accept_environment`, `advance_to` and `set_requirement_availability` record typed rejections on the pipeline log. New `AdapterPipelineV1::from_json_with_log` returns the log for a **rejected** restore (journal errors keep `InvalidJournalEntry`, everything else `InvalidPersistedState`); `from_json` delegates and discards it, documented. Log stays bounded (32), ordered, monotonic, typed, deterministic, no env/wall time. | `adapter_protocol::validation_log_records_ingress_and_restore_rejections`. |

## 2. F-01 reconciliation design (and why ticks are excluded)

### Why ticks cannot decide absorption

The round-1 rule retired a credit when a `Known` observation had
`provenance.observed_at >= confirmed_at`. The re-review proved this unsound in
both directions:

- **P2b/P2d (converse order):** an authoritative post-effect observation accepted
  *before* the confirmation is never compared against the credit (the credit does
  not exist yet), so the delta is added on top: `12 000 → 14 000`.
- **P2c:** re-accepting the *pre-effect* snapshot at the confirmation tick
  satisfies `>=`, retiring a credit the game never included: `12 000 → 10 000`.

A tick records when the host learned a value, not whether the value contains a
delta. Two snapshots can share a tick with opposite contents, and two different
ticks can carry the same content. The only decidable evidence is the number.

### Confirm-time rule

At request time the pipeline records the authoritative quantity the host holds for
`intent.native_stock` in `JournalEntryV1.native_authority_baseline`; the first
dispatch attempt refreshes it (a deferral may span authoritative observations, and
the first attempt is the true last pre-effect moment). At confirmation, with
`delta = sum(outcome.applied_parts())`:

| held authoritative `Known` quantity | decision |
|---|---|
| `baseline + delta` | **absorb** — the game's own state already includes the effect; add no credit |
| `baseline` | **credit** — not reflected yet; a later absorbing observation retires it |
| anything else | no credit (existing divergence semantics; no new divergence rule) |
| baseline recorded, held not `Known` | no credit (cannot prove either way) |
| no baseline recorded at all | credit as before (no pre-effect evidence to contradict it) |

The credit is still computed on a clone, the journal write remains the commit
point, and the clone is assigned only afterwards (round-1 F-08 ordering preserved).

### Observe-time rule

For a fresh `Known` value `V`, the authority's report before the observation is
`T = held quantity + Σ outstanding credits` (using `Stale { last }` as the held
quantity across an expiry gap). If `V == T`, the game's snapshot already contains
every credited delta, so all credits are retired; `total` is unchanged by that
retirement (`V`). If `V != T`, the credits stay. This is the same consistency test
in the opposite order; no tick comparison remains in `authority.rs`.

`confirmed_at` is retained: it is the journaled confirmation tick, cross-checked
against the `Confirmed` entry and the restored tick at pipeline ingress (N-01).

### Wire schemas

`EFFECT_JOURNAL_SCHEMA_VERSION` and `ADAPTER_PIPELINE_SCHEMA_VERSION` are bumped
to `3` for the new `native_authority_baseline` field. The formats are not frozen;
version-first parsing means an older document is refused with
`UnsupportedSchema(<n>)` instead of a serde missing-field error.

## 3. RED → GREEN evidence

RED run at `a44d986` + the new tests (before any fix):

```
$ cargo test -j 1 -p fde-host --test adapter_journal
---- post_effect_observation_before_confirmation_is_absorbed_not_double_counted
  left: Some(Quantity(14000))  right: Some(Quantity(12000))
---- reaccepting_the_pre_effect_snapshot_does_not_retire_a_verified_credit
  left: Some(Quantity(10000))  right: Some(Quantity(12000))
---- crash_recovery_absorbs_a_post_effect_observation_before_resume_confirms
  left: Some(Quantity(14000))  right: Some(Quantity(12000))
---- pipeline_ingress_rejects_a_native_credit_without_a_matching_confirmation
  panicked: a persisted native credit with no matching journal confirmation is refused
---- journal_ingress_checks_receipt_and_verification_schema_versions
  panicked: an unknown persisted receipt schema is refused
---- journal_ingress_rejects_forgery_duplicates_and_foreign_saves
  left: Err(Invalid("missing field `adapter_id` at line 1 column 948"))
  right: Err(UnsupportedSchema(1))
test result: FAILED. 17 passed; 6 failed

$ cargo test -j 1 -p fde-host --test adapter_protocol
---- requirement_availability_is_validated_when_set_and_at_restore
  left: Ok(())  right: Err(Environment(FutureObservation))
---- validation_log_records_ingress_and_restore_rejections
  assertion failed: pipeline.set_requirement_availability(... invalid provenance ...).is_err()
---- pt_09_foreign_save_inputs_fail_without_mutating_state
  left: Err(Invalid("missing field `adapter_id` at line 1 column 1019"))
  right: Err(UnsupportedSchema(1))
test result: FAILED. 14 passed; 3 failed
```

RED for the first-attempt baseline refinement (temporarily disabling the refresh):

```
---- a_deferred_native_effect_records_its_baseline_at_the_first_application
  left: Some(Quantity(12000))  right: Some(Quantity(14000))
test result: FAILED. 0 passed; 1 failed
```

GREEN after the fixes (same tests, plus the whole assigned suite):

```
$ cargo test -j 1 -p fde-environment-api -p fde-environment -p fde-host
     Running tests/fake_adapter.rs                             5 passed, 0 failed
     Running tests/laboratory.rs                               5 passed, 0 failed
     Running tests/semantic_graph.rs                          12 passed, 0 failed
     Running unittests src/lib.rs (fde_environment_api)        7 passed, 0 failed
     Running unittests src/lib.rs (fde_host)                  21 passed, 0 failed
     Running tests/adapter_journal.rs                         24 passed, 0 failed
     Running tests/adapter_protocol.rs                        17 passed, 0 failed
     Running tests/ingress.rs                                  2 passed, 0 failed
     Running tests/naming.rs                                  13 passed, 0 failed
     Doc-tests (three crates)                                  0 passed, 0 failed
  TOTAL: 106 passed, 0 failed (was 98; +8 new tests)
  EXIT=0
```

```
$ cargo clippy -j 1 -p fde-host -p fde-environment -p fde-environment-api \
    --all-targets -- -D warnings
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.39s
    CLIPPY_EXIT=0

$ cargo fmt --all -- --check
    FMT_EXIT=0
```

No workspace-wide suite was run. No PT-01/PT-10 claim is made here; PT-10 remains
the separately recorded UI evidence gap.

## 4. Files changed

- `crates/fde-host/src/adapter/authority.rs` — consistency-based observation reconciliation; `known_quantity`; credit docs.
- `crates/fde-host/src/adapter/journal.rs` — schema 3, `native_authority_baseline`, first-attempt refresh, version-first ingress, receipt/verification schema checks.
- `crates/fde-host/src/adapter/pipeline.rs` — confirm-time reconciliation, native-credit ingress cross-check, availability validation at set/restore, version-first restore, validation-log wiring, `from_json_with_log`, typed `NativeCreditMismatch`.
- `crates/fde-host/src/adapter/validation_log.rs` — new typed codes.
- `crates/fde-environment-api/src/lib.rs` — `Availability::validated_at` (shared by snapshot normalization), `deny_unknown_fields` on `Availability`.
- `crates/fde-host/tests/adapter_journal.rs` — P2b/P2c/P2d, P10, P9, deferred-baseline tests; genuine v1 journal fixture.
- `crates/fde-host/tests/adapter_protocol.rs` — P7, N-05 log test, genuine v1 pipeline fixture.

## 5. Known gaps / decisions for the coordinator

1. **No in-place migration.** A schema-2 journal/pipeline from the round-1 commit is
   refused with `UnsupportedSchema(2)`. Pre-freeze this is the explicit-version
   choice (the alternative was a `serde(default)` that silently treats a missing
   baseline as unknown); no data is corrupted, but an upgrade drops pending state.
2. **Baseline absent at confirmation.** If the stock was not `Known` when the effect
   was requested and never became known before the first attempt, no baseline is
   recorded and a credit is added as before: the host has no pre-effect evidence to
   prove the game already includes the delta.
3. **Known → Unknown gap.** `Stale { last }` keeps the last quantity, so the
   consistency rule still works across expiry. `Unknown`/`Unsupported`/
   `TemporarilyUnavailable` carry no quantity: outstanding credits are retained, so
   a later `Known` report can over-report rather than lose production. `total()` is
   `None` during the gap, so no inflated number is exposed while it lasts.
4. **Multi-part native effects.** The reconciled delta is the sum of all applied
   parts against the single `intent.native_stock`; the contract has no per-part
   stock mapping. Unchanged from round 1.
5. **Availability stricter globally.** `deny_unknown_fields` on `Availability`
   also tightens `EnvironmentSnapshot` deserialization (intended by N-02, but it is
   a behavioural change for any host that persisted extra fields).
6. **Restore log access.** Only `from_json_with_log` exposes the log of a rejected
   restore; `from_json` keeps its old signature and discards it (documented on the
   accessor). A live pipeline records all later ingress rejections on itself.
7. `crates/fde-host/tests/support/mod.rs` still duplicates `FakeAdapterV1`
   (pre-existing structural note, not in this task's scope).

Agent completion is not coordinator acceptance.
