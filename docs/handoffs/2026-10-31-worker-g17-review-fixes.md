# WORKER REPORT — G17 review fixes (F-01..F-10)

Worktree: `/home/ai-debian/orca/workspaces/fde/g17-review-fixes`
Base commit: `1bf8f5a`
Scope: exactly the findings F-01..F-10 in
`docs/handoffs/2026-10-31-review-g17-acceptance.md`, plus the PT evidence
corrections those findings require.
Nothing outside `crates/fde-host/**`, `crates/fde-environment/**`,
`crates/fde-core/tests/pt_01_core_only_portability.rs` and this untracked report
was edited. `lab/` was read only. The workspace-wide suite was not run.

## 1. Per-finding result

| Finding | Status | Change | Test |
|---|---|---|---|
| F-01 (High) double count after re-observation | Fixed | `NativeCreditV1 { delta, confirmed_at }`; `observe` retires a credit when a `Known` observation has `provenance.observed_at >= confirmed_at`; `total`/`confirmed_delta` read the credit delta | `adapter_journal::confirmed_native_delta_is_absorbed_by_a_fresh_authoritative_observation` |
| F-02 (Medium) non-contiguous journal ingress | Fixed | Ingress now requires the sequence count to fill exactly `1..next_sequence`; `{1,3}` is refused | `adapter_journal::journal_ingress_rejects_a_sequence_gap` |
| F-03 (Medium) forged persisted verification | Fixed | `from_json` re-derives `baseline + receipt delta == verification counters` with the runtime divergence semantics, checks effect id/idempotency key/counter coverage, and validates the optional receipts on `Deferred`/`Rejected` | `adapter_journal::journal_ingress_rederives_persisted_verification_and_receipts` |
| F-04 (Medium) multi-adapter resume aborts | Fixed | Journal schema 2 records `adapter_id`; `resume` filters to its adapter (foreign work is skipped and reported); new `resume_all(&mut [&mut dyn AdapterEndpointV1])` routes each pending effect to its owner | `adapter_journal::multi_adapter_resume_recovers_each_effect_through_its_own_adapter` |
| F-05 (Low-Medium) availability gate has no production caller | Fixed by wiring | Pipeline stores host-published `Availability<Quantity>` per requirement key; `requirement_gate` maps it through `availability_gate`, so `Unsupported → Reject` and `TemporarilyUnavailable → Defer` are reachable from `submit_effect` | `adapter_protocol::pt_04_partial_environment_states_are_gated_distinctly` |
| F-06 (Low) dead `native_authoritative` field | Fixed by removal | Field, empty-name validation, fake-adapter setter and test helper removed; guard test pins the v1 wire shape | `protocol::capability_declaration_carries_no_unused_native_authority_field` |
| F-07 (Low) missing baseline treated as zero | Fixed | Host verifier returns `PipelineError::Invalid("baseline is missing a planned part")` (journal ingress uses the same rule) | `adapter_journal::missing_baseline_part_is_invalid_not_a_known_zero` |
| F-08 (Low) credit committed before journal | Fixed | Credit is computed on a clone first, `record_confirmed` is the commit point, and the credit is assigned only after it succeeds | `adapter_journal::rejected_confirmation_never_leaves_an_unjournaled_native_credit` |
| F-09 PT-01 / PT-10 / PT-12 | Partially fixed as instructed | PT-01: new genuine core-only test; PT-10: unresolved gap recorded below (no fabrication); PT-12: deterministic bounded in-memory validation log with typed codes, asserted in PT-12 | `pt_01_core_only_portability::laboratory_domain_succession_and_needs_need_no_environment_or_renderer`; `adapter_protocol::pt_12_unknown_protocol_versions_are_validated_errors_not_panics`; `validation_log::tests::records_are_ordered_typed_and_bounded` |
| F-10 (Low) under-asserting adversarial tests | Fixed | Precedence test now flips `source_priority` so the winning source actually changes; duplicate case is a real duplicate (`fx-2.sequence = 1`) | `adapter_protocol::host_precedence_and_tie_breaks_are_reused_for_canonical_inputs`; `adapter_journal::journal_ingress_rejects_forgery_duplicates_and_foreign_saves` |

## 2. RED → GREEN evidence

All RED runs were made with the failing test already in place, before the
corresponding fix (except F-06/F-10 noted below).

### F-01 — RED

```
thread 'confirmed_native_delta_is_absorbed_by_a_fresh_authoritative_observation'
panicked at crates/fde-host/tests/adapter_journal.rs:606:5:
assertion `left == right` failed: a fresh authoritative observation absorbs the
confirmed delta instead of adding to it
  left: Some(Quantity(14000))
 right: Some(Quantity(12000))
test result: FAILED. 0 passed; 1 failed
```

GREEN: `test confirmed_native_delta_is_absorbed_by_a_fresh_authoritative_observation ... ok`.

### F-02 — RED

```
thread 'journal_ingress_rejects_a_sequence_gap' panicked at ...:
a journal with sequences {1,3} must be refused, not silently accepted
test result: FAILED. 0 passed; 1 failed
```

GREEN: `test journal_ingress_rejects_a_sequence_gap ... ok`.

### F-03 — RED

```
thread 'journal_ingress_rederives_persisted_verification_and_receipts'
panicked at ...:
a persisted confirmation whose counters do not re-derive from the baseline is refused
test result: FAILED. 0 passed; 1 failed
```

GREEN: `test journal_ingress_rederives_persisted_verification_and_receipts ... ok`
(also covers a forged `idempotency_key` on a deferred receipt).

### F-04 — RED

With the per-adapter filter temporarily disabled (same code shape as the
reviewed implementation):

```
thread 'multi_adapter_resume_recovers_each_effect_through_its_own_adapter'
panicked at ...: a foreign pending effect must not abort this adapter's resume:
PlanDivergence { effect_id: "fx-workshop" }
test result: FAILED. 0 passed; 1 failed
```

GREEN: `test multi_adapter_resume_recovers_each_effect_through_its_own_adapter ... ok`
(lab-only resume leaves workshop pending; `resume_all` then recovers it).

### F-05 — RED

With the new requirement-availability lookup temporarily disabled:

```
thread 'pt_04_partial_environment_states_are_gated_distinctly' panicked at ...:
an unsupported requirement rejects through submit_effect
test result: FAILED. 0 passed; 1 failed
```

GREEN: `test pt_04_partial_environment_states_are_gated_distinctly ... ok`
(Unsupported → Rejected, TemporarilyUnavailable/Unknown/Stale → Deferred,
Known zero → Confirmed; only the known-zero case reaches the adapter).

### F-06 — contract removal

The field was dead: `grep -rn native_authoritative crates --include=*.rs`
returned only its declaration, its emptiness check and two setters, with no
consumer. There is no runtime behaviour to fail first; the guard test now pins
the serialized declaration and would fail if the field returned. Before the
change it was present in the wire JSON, after the change it is absent.

### F-07 — RED

```
thread 'missing_baseline_part_is_invalid_not_a_known_zero' panicked at ...:
assertion `left == right` failed: a missing baseline counter is unknown, never a known zero
  left: Ok(Divergent { divergent: {"patrol_slots": DivergenceV1 { expected: -3, observed: 7 }} })
 right: Err(Invalid("baseline is missing a planned part"))
test result: FAILED. 0 passed; 1 failed
```

GREEN: `test missing_baseline_part_is_invalid_not_a_known_zero ... ok`.

### F-08 — RED

```
thread 'rejected_confirmation_never_leaves_an_unjournaled_native_credit'
panicked at ...:
assertion `left == right` failed: a rejected confirmation must not leave an unjournaled credit
  left: 2000
 right: 0
test result: FAILED. 0 passed; 1 failed
```

GREEN: `test rejected_confirmation_never_leaves_an_unjournaled_native_credit ... ok`.

### F-09 — new evidence tests

PT-01 is new coverage rather than a behaviour fix; the test passes on the
unchanged core (`1 passed`). PT-12's log is new surface: before it existed the
test could not compile; after it the three rejected declarations produce three
ordered typed records.

### F-10 — evidence strengthening

The strengthened precedence test changes `source_priority` from
`{game:0, mod:1}` to `{game:1, mod:0}` and asserts the winner changes from
`game/10` to `mod/1`. The old test only reversed ingestion order and would pass
even if precedence were ignored. The duplicate case is now two entries sharing
sequence `1`, not `sequence = 0`.

## 3. Verification commands and real output

```
$ cargo test -j 1 -p fde-environment-api -p fde-environment -p fde-host
     Running unittests src/lib.rs (fde_environment)          0 passed
     Running tests/fake_adapter.rs                           5 passed
     Running tests/laboratory.rs                             5 passed
     Running tests/semantic_graph.rs                        12 passed
     Running unittests src/lib.rs (fde_environment_api)      7 passed
     Running unittests src/lib.rs (fde_host)                21 passed
     Running tests/adapter_journal.rs                       18 passed
     Running tests/adapter_protocol.rs                      15 passed
     Running tests/ingress.rs                                2 passed
     Running tests/naming.rs                                13 passed
     Doc-tests (three crates)                                0 passed
  TOTAL: 98 passed, 0 failed
```

```
$ cargo test -j 1 -p fde-core --test pt_01_core_only_portability
running 1 test
test laboratory_domain_succession_and_needs_need_no_environment_or_renderer ... ok
test result: ok. 1 passed; 0 failed
```

```
$ cargo clippy -j 1 -p fde-host -p fde-environment -p fde-environment-api -p fde-core \
    --all-targets -- -D warnings
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.14s
EXIT=0
```

```
$ cargo fmt --all -- --check
FMT_OK (EXIT=0)
```

## 4. Design decisions

### F-04 journal schema (chosen: explicit version 2, old shape rejected)

`EFFECT_JOURNAL_SCHEMA_VERSION` is now `2`. `JournalEntryV1` gained a required
`adapter_id`, validated non-empty at request time and at ingress. A schema-1
journal is refused with the typed `JournalError::UnsupportedSchema(1)`; a
future schema is refused the same way. This was chosen over an optional field
because an entry without an owner cannot be routed safely and a silent default
would recreate the bug. `ADAPTER_PIPELINE_SCHEMA_VERSION` is bumped to `2` for
the same reason: the whole-pipeline wire embeds the journal, the authority
credit shape and the requirement-availability map. An old pipeline is refused
with `PipelineError::UnsupportedSchema(1)` (asserted in PT-09). The formats are
not frozen.

### F-05 production gate wiring (chosen: host-published availability map)

A flat `last_known` observation cannot express `Unsupported` or
`TemporarilyUnavailable`. The pipeline now stores
`BTreeMap<ObservationKey, Availability<Quantity>>`, populated by
`set_requirement_availability(subject, property, availability)`, and
`requirement_gate` calls the existing `availability_gate` over
`availability.at(tick)`. The fallback to `last_known` remains for hosts that
only publish observations. A `Known` value is still required to be
nonnegative. The five states stay distinct; no state collapses to zero.

### F-01 credit lifetime

A credit is `(delta, confirmed_at)`. `observe` retires credits only on a
`Known` observation with `provenance.observed_at >= confirmed_at`, which is the
only evidence that the game's own snapshot already contains the delta. Older
observations keep the credit, so out-of-order snapshots cannot erase legitimate
FDE-side production.

### F-03 / F-07 one divergence rule

The journal ingress and the runtime verifier use the same derivation
(`baseline + receipt delta == observed counter`, missing baseline part is an
error). The journal helper has its own copy because `fde-host`'s journal module
must not depend on the pipeline module; the semantics and error wording are the
same.

### F-08 ordering

The credit is computed on a clone (so authority errors still fail before any
journal write), then `record_confirmed` commits, then the clone is assigned.
This is journal-first-then-credit with no fallible step between commit and
assignment.

### F-09 PT-12 log

`validation_log::ValidationLogV1` is plain deterministic data: fixed capacity
32, monotonic record sequence, typed `ValidationErrorCodeV1`, no tracing, no
environment, no wall time, no filesystem. It lives on the pipeline in memory and
is deliberately not canonical state or persisted; `register_adapter` records
every rejected declaration. An evicted record leaves a gap in the sequence so a
reader can tell the log was truncated.

## 5. PT evidence status

- **PT-01 — now genuine.** `crates/fde-core/tests/pt_01_core_only_portability.rs`
  imports only `fde_core` behaviour types plus the shared `fde_types` IDs/tick
  that `fde-core` already depends on; it imports no environment, region,
  renderer, host or UI crate. It runs succession (departure ends the exact
  tenure, history preserved, successor installed, organization validates) and
  needs (one deterministic decay step per need, backdated ticks refused,
  individual validates).
- **PT-10 — explicitly unresolved.** `lab/replay` has UI tests for panels,
  institutions and host controls, but no test that opens the map and exercises
  zoom/filters and asserts that no institutional command is posted. The map
  component (`LabTileMap.vue`) has no test file at all. PT-10 asks for UI
  inertness, which is outside this gate's crate set, so it is recorded here as
  a gap rather than fabricated. The former
  `pt_10_read_only_inspection_is_inert` adapter test was renamed
  `read_only_pipeline_inspection_is_inert` so it no longer claims PT-10.
- **PT-12 — typed error + log.** PT-12 now asserts three ordered records with
  codes `UnsupportedProtocolVersion`, `UnsupportedApiVersion`,
  `UnsupportedSchema` while registry/journal state stays unchanged.

## 6. Files changed

Source:

- `crates/fde-host/src/adapter/authority.rs` (F-01)
- `crates/fde-host/src/adapter/journal.rs` (F-02, F-03, F-04)
- `crates/fde-host/src/adapter/pipeline.rs` (F-01, F-04, F-05, F-07, F-08, PT-12, schema 2)
- `crates/fde-host/src/adapter/protocol.rs` (F-06)
- `crates/fde-host/src/adapter/registry.rs` (F-06 test fixture)
- `crates/fde-host/src/adapter/mod.rs` (exports)
- `crates/fde-host/src/adapter/validation_log.rs` (new, PT-12)
- `crates/fde-environment/src/fake_adapter.rs` (F-06)

Tests:

- `crates/fde-host/tests/adapter_journal.rs` (F-01, F-02, F-03, F-04, F-07, F-08, F-10)
- `crates/fde-host/tests/adapter_protocol.rs` (F-05/PT-04, F-10, PT-12, schema-1 refusal, PT-01/PT-10 test renames)
- `crates/fde-host/tests/support/mod.rs` (F-06, F-07/F-08 test doubles)
- `crates/fde-core/tests/pt_01_core_only_portability.rs` (new, PT-01)

Untracked: `WORKER_REPORT.md` (this file).

## 7. Known gaps / notes for the coordinator

- PT-10 remains unresolved for the reason above; this is the
  coordinator-accepted outcome described in the task.
- The adapter test doubles in `crates/fde-host/tests/support/mod.rs` still
  duplicate `FakeAdapterV1`; the review called that out as a structural caveat,
  not one of F-01..F-10, so it was left untouched.
- Pipeline/journal schema 1 is refused rather than migrated. No persisted
  adapter fixture exists in-tree; the freeze tests cover core scenario bytes,
  not adapter snapshots.
- `cargo test` was run only for the three assigned packages plus the PT-01
  target, as instructed; the workspace-wide suite is the coordinator's.

Agent completion is not coordinator acceptance.
