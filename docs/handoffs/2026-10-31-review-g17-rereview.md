# WORKER REPORT — G17 re-review after finding fixes

Worktree: `/home/ai-debian/orca/workspaces/fde/g17-rereview`
HEAD reviewed: `8ba303a` (fix commit `9eb45d6`, merged as `f611dc8`; archived report `8ba303a`)
Scope: read-only for the codebase. The only file added to the worktree is this untracked
`WORKER_REPORT.md`; `git status --short` otherwise shows nothing. Throwaway probes live in
`/tmp/opencode/g17rr/probe` (path dependency, own `src/main.rs`, no repo edit).

VERDICT: FINDINGS

The fix commit closes F-02, F-03, F-04, F-05, F-06, F-07, F-08, F-10 and the PT-01/PT-10/PT-12
evidence items, and every named test asserts the invariant the review demanded. It does **not**
close F-01: the re-observation direction is fixed, but the converse order — a post-effect
authoritative stock observation accepted *before* the confirmation is journaled — still adds the
confirmed delta a second time (`total()` = 14 000 where the authoritative stock is 12 000), and that
order is reachable both through the public split API (`plan_and_request` → `dispatch` →
`accept_environment` → `confirm`) and through crash recovery (`from_json` observes the environment
before `resume` confirms). Four further ingress-validation gaps exist on the new surface
(one Medium: a forged persisted native credit inflates the total; three Low).

## 1. Per-finding closure

Legend: **CLOSED** = the original probe now behaves as the review demanded *and* the new test
asserts the strong invariant; **NOT CLOSED** = the probe still reproduces a defect in a reachable
order.

| Finding | Status | Evidence at HEAD |
|---|---|---|
| **F-01** (High) native delta double-counted after re-observation | **NOT CLOSED** | The named probe is fixed (`P2`: after confirmed +2000, re-observing 12000 gives `total = 12000`, `confirmed_delta = 0`; test `adapter_journal::confirmed_native_delta_is_absorbed_by_a_fresh_authoritative_observation` passes). The converse order still double counts: `P2b` (split API) and `P2d` (crash recovery) both return `Some(Quantity(14000))` against an authoritative 12000. See §2. |
| **F-02** (Medium) journal accepts a sequence gap | **CLOSED** | `P1`: sequences `{1,3}`, `next_sequence=4` → `Err(Invalid("journal sequence is not contiguous"))`. `journal.rs:590-638` proves distinct sequences below `next_sequence` can only fill `1..=highest`; `journal_ingress_rejects_a_sequence_gap` asserts the message. The F-10 duplicate case is now a real duplicate (`fx-2.sequence = 1`). |
| **F-03** (Medium) forged persisted verification reloads | **CLOSED** | `P3`: forged counter 999 vs baseline 10 + (-3) = 7 → `Err(Invalid("persisted confirmation diverges from the recorded baseline"))`. `journal.rs:707-747` re-derives with the runtime rule and checks plan digest, receipt sequence, effect id, counter coverage, outcome parts; `validate_receipt_against_intent` (`journal.rs:829-866`) covers `Deferred`/`Rejected` receipts; `journal_ingress_rederives_persisted_verification_and_receipts` asserts both. Residual ingress gap: persisted protocol schema versions are unchecked (N-04). |
| **F-04** (Medium) foreign pending effect aborts resume | **CLOSED** | `P5`: `resume(&mut lab)` → `Ok((1 resolution, 1 confirmation))`, lab 90 / workshop 100, workshop entry still `Requested`; `resume_all` then confirms workshop → 80. `journal.rs:91-92` requires `adapter_id`; `pipeline.rs:663-718` filters by owner and routes `resume_all` per entry. `multi_adapter_resume_recovers_each_effect_through_its_own_adapter` asserts the same. Residual: the claimed *typed* schema-1 refusal is not what a genuine v1 payload gets (N-03). |
| **F-05** (Low-Med) availability gate had no production caller | **CLOSED** | `pipeline.rs:337-356,443-498` store host-published `Availability<Quantity>` per requirement key and route it through `availability_gate`. `pt_04_partial_environment_states_are_gated_distinctly` drives `submit_effect`: `Unsupported → Rejected`, `TemporarilyUnavailable/Unknown/Stale → Deferred`, `Known zero → Confirmed`, `apply_calls == 1`. Five states stay distinct. Residual: the new map is not validated at set/restore (N-02). |
| **F-06** (Low) dead `native_authoritative` field | **CLOSED** | `grep -rn native_authoritative crates/` returns only the guard assertion at `protocol.rs:818`. Field, validation, fake-adapter setter and test helper removed; the serialized declaration is pinned. |
| **F-07** (Low) missing baseline treated as zero | **CLOSED** | `pipeline.rs:1073-1076` returns `PipelineError::Invalid("baseline is missing a planned part")`; `journal.rs:871-899` applies the same rule at ingress. `missing_baseline_part_is_invalid_not_a_known_zero` asserts the exact error and that the entry stays `applied`. |
| **F-08** (Low) credit committed before the journal | **CLOSED** | `pipeline.rs:1003-1033`: credit is computed on a clone, `record_confirmed` is the commit point, assignment follows. `rejected_confirmation_never_leaves_an_unjournaled_native_credit` asserts `confirmed_delta == 0`, `total == 10000`, journal still `applied`. |
| **F-09** (Low) PT substitutions | **CLOSED** (PT-01, PT-10, PT-12) | PT-01: `crates/fde-core/tests/pt_01_core_only_portability.rs` runs succession (tenure history preserved, successor installed, `validate()`) and needs (one decay step, backdated tick refused) with no environment/region/renderer/host import. PT-10: the adapter test is renamed `read_only_pipeline_inspection_is_inert` with an explicit "This is NOT PT-10" comment; no test claims PT-10, and the gap is recorded in the fix report §5/§7 (see §5). PT-12: three ordered typed records (`UnsupportedProtocolVersion`, `UnsupportedApiVersion`, `UnsupportedSchema`) asserted, state unchanged. |
| **F-10** (Low) under-asserting adversarial tests | **CLOSED** | `host_precedence_and_tie_breaks_are_reused_for_canonical_inputs` now flips `source_priority` to `{game:1, mod:0}`, asserts the winner changes to `mod/1`, and keeps the ingestion-order determinism check. The duplicate-sequence case is a real duplicate. |

## 2. F-01 is not closed — the converse order still counts twice

The fix retires a credit only when a `Known` observation is *absorbed after* the credit exists
(`authority.rs:106-111`). It never refuses to add a credit that an already-absorbed observation at
or after the confirmation tick already covers — the second half of the review's own fix direction
("or refuse to add credits older than the observation"). `NativeSourceV1` keeps no
`observed_at`, so the authority cannot make that decision at credit time.

Probe (`/tmp/opencode/g17rr/probe`), pipeline tick 10, native stock 10 000, native effect +2 000:

```
P2  total after credit = Some(Quantity(12000)); after re-observation of 12000 = Some(Quantity(12000)) (expect 12000)
P2  confirmed_delta after re-observation = 0 (expect 0)                                   <- the named test's case
P2b confirm resolution = "confirmed"
P2b total after observation(12000) then confirmation(+2000) = Some(Quantity(14000)) (expected 12000)
P2b confirmed_delta = 2000 (the observation at observed_at 10 >= confirmed_at 10 already included it)
P2d crash-recovery: resume confirmations=1 total=Some(Quantity(14000)) (expected 12000)
```

`P2b` uses only public API: `plan_and_request` → `dispatch` (the documented "hosts that batch
application across a tick boundary" path) → `accept_environment` with the game's post-effect stock
`observed_at 10` → `confirm`. `P2d` is the crash-recovery path: export while `Applied`, persist a
post-effect environment, `from_json` (which calls `authority.observe` at `pipeline.rs:1218`) then
`resume`, which confirms and credits. Both violate §3-C "recuperação de interrupção entre aplicação
e confirmação, **sem duplicação**" and the native-authority bullet ("o jogo fornece a produção, FDE
não adiciona a mesma fonte de novo").

The equal-tick rule is also unsound in the other direction: re-accepting the *pre-effect* snapshot
(`observed_at` equal to the confirmation tick) after confirmation retires a credit the game's stock
never included:

```
P2c total after re-accepting the pre-effect snapshot observed at the confirmation tick = Some(Quantity(10000)) (the effect really happened: 12000)
```

Root cause is the same: `>= confirming_tick` is used as a proxy for "the snapshot includes the
delta", but the tick alone cannot decide it in either order. A sound fix needs the authority to
record the `observed_at` of the state it holds and to reconcile at credit time (skip/absorb when the
held observation already covers the delta), or a confirmation/observation sequencing rule enforced
by the pipeline. Test-first: re-run `P2b` and `P2d` as tests and assert `total() == 12 000`.

## 3. New-surface findings

### N-01 (Medium) — A forged persisted native credit reloads as valid and inflates the total

`NativeAuthorityV1` is persisted inside the pipeline, and `validate()` (`authority.rs:239-259`) only
checks key syntax, non-empty credit ids and a non-negative `Known` quantity. It does not check that a
credit corresponds to a `Confirmed` journal entry with the same delta, nor bound `confirmed_at` by
the restored tick, nor re-derive anything. The journal sits in the same wire document, so a
cross-check is feasible. This is the same defect class F-03 closed for verifications.

```
P10 forged native credit in a persisted pipeline -> Ok("Ok"); total=Some(Quantity(112000)) (the journal has no such effect)
```

(`authority.sources["1:7"].confirmed["forged-effect"] = {delta: 100000, confirmed_at: 999}` was added
to a pipeline whose real total is 12 000. The forged credit also survives every later observation
because `confirmed_at 999 > observed_at`.)

### N-02 (Low-Medium) — Requirement availability is accepted unvalidated at set time and at restore

`set_requirement_availability` (`pipeline.rs:337-356`) stores any `Availability<Quantity>` after
checking only that the key is non-empty, and `PipelineWireV1.requirement_availability` (`pipeline.rs:188-189,1251`)
is plain serde with no `validated_at` pass. `EnvironmentSnapshot` by contrast rejects invalid
provenance and future observations. A future `Known` observation therefore gates as `Proceed`:

```
P7 future requirement observation accepted by set_requirement_availability: true; gate=Ok("Confirmed { scope: Native, outcome: Applied { ... } }")
P7 invalid provenance accepted by EnvironmentSnapshot::validated_at: false
P7 invalid provenance accepted by set_requirement_availability: true; gate=Ok("Deferred { reason: \"requirement observation is stale\", retry_at: Tick(12) }")
P7 forged future requirement availability restored: Ok("Ok")
P7 restored gate = Ok("Confirmed { scope: Native, outcome: Applied { ... } }")
```

(The second case only deferred because `expires_at` was already in the past, so `at()` downgraded it;
`confidence = 5000` and `expires_at < observed_at` were otherwise accepted. `Availability` also has
no `deny_unknown_fields`, so a persisted state with extra fields is accepted.)

### N-03 (Low) — A genuine schema-1 journal/pipeline is refused as *malformed*, not as unsupported

The fix report and commit message claim "A schema-1 journal is refused with the typed
`JournalError::UnsupportedSchema(1)`" and "An old pipeline is refused with
`PipelineError::UnsupportedSchema(1)`". Serde runs before the version check and `adapter_id` is now
required, so a real v1 payload fails deserialization first:

```
P6  genuine schema-1 journal -> Some(Invalid("missing field `adapter_id` at line 1 column 955")) (report claims UnsupportedSchema(1))
P6b genuine schema-1 pipeline (schema_version 1, v1 journal shape) -> Some(Invalid("missing field `adapter_id` at line 1 column 1163"))
```

Both `journal_ingress_rejects_forgery_duplicates_and_foreign_saves` and PT-09 build the "schema 1"
case by mutating only `schema_version` on a v2-shaped document, so they prove the check exists but
not the claim about real v1 data. Refusal still happens (no corruption), so this is a typed-error /
evidence-accuracy defect, not a data-loss one. Either parse the version first (probe the
`schema_version` field before the typed body) or correct the claim and the test names.

### N-04 (Low) — Persisted receipt/verification protocol schema versions are unchecked

`validate_receipt_against_intent` never inspects `receipt.schema_version`, and the `Confirmed` arm
does not call `verification.validate(receipt)`, so `verification.schema_version` is unchecked too:

```
P9 confirmed state with receipt/verification schema_version=99 -> Ok(1) (Ok means unchecked)
```

The counters are still re-derived, so this does not create a false credit by itself, but a
future-format receipt/verification is accepted as a v1 confirmation. `EffectIntentV1::validate`
already checks its own schema; the persisted receipt and verification should do the same at ingress.

### N-05 (Low, note) — The validation log records registration failures only

`ValidationLogV1` is deterministic, bounded (32), monotonic and typed, and PT-12 asserts it. But
`pipeline.rs` records only in `register_adapter` (`pipeline.rs:269-284`); journal ingress rejections
(`EffectJournalV1::from_json`), pipeline restore rejections and observation-ingress rejections leave
no record, while the accessor is documented as the "record of host validation failures". PT-12's
named case (unknown protocol versions) is covered; the doc/coverage mismatch is the only issue.

### Non-findings checked and cleared

- **Checked arithmetic**: credit accumulation uses `checked_add` in `total`, `credit_confirmed_effect`
  and `confirm_effect`; the `confirmed_delta` `.sum()` cannot overflow because `total = quantity + sum`
  is checked and `quantity >= 0`.
- **Idempotence**: re-observation replaces state; credit is keyed by effect id; redelivery is journal
  deduped; `resume` never re-dispatches an `Applied` entry.
- **Ordering**: journal write order unchanged and sound; F-08 ordering is now journal-first.
- **Distinct availability states**: all five survive `observe`, `canonical_inputs` and the effect gate;
  a known zero is never collapsed into absence.
- **Version skew**: unknown *future* schemas are refused with typed errors; protocol/API/version
  skew on declarations is typed and logged. The old-schema case is N-03.
- **`CanonicalInputsV1.schema_version`** shares `ADAPTER_PIPELINE_SCHEMA_VERSION` (`pipeline.rs:371`),
  so two wire formats cannot be versioned independently. The canonical input shape *did* change
  (`native_sources.confirmed` values are now `NativeCreditV1` objects), so the bump is correct today;
  it is a contract-hygiene note, not a defect.
- **F-06 protocol version**: `ADAPTER_PROTOCOL_SCHEMA_VERSION` stayed 1 while the declaration wire
  shape lost a field. Pre-freeze this is the sanctioned "drop it from v1" option, but an old
  declaration now fails as malformed rather than as an unsupported version — same note as N-03.

## 4. Real command evidence

Run in the re-review worktree, `-j 1`, no other concurrent cargo job. Full logs in
`/tmp/opencode/g17rr/`.

```
$ cargo test -j 1 -p fde-environment-api -p fde-environment -p fde-host
EXIT=0
     Running unittests src/lib.rs (fde_environment)            0 passed, 0 failed
     Running tests/fake_adapter.rs                             5 passed, 0 failed
     Running tests/laboratory.rs                               5 passed, 0 failed
     Running tests/semantic_graph.rs                          12 passed, 0 failed
     Running unittests src/lib.rs (fde_environment_api)        7 passed, 0 failed
     Running unittests src/lib.rs (fde_host)                  21 passed, 0 failed
     Running tests/adapter_journal.rs                         18 passed, 0 failed
     Running tests/adapter_protocol.rs                        15 passed, 0 failed
     Running tests/ingress.rs                                  2 passed, 0 failed
     Running tests/naming.rs                                  13 passed, 0 failed
   Doc-tests (three crates)                                    0 passed, 0 failed
  TOTAL: 98 passed, 0 failed        (adapter tests: 5 + 18 + 15 = 38; host lib 21)
```

```
$ cargo test -j 1 -p fde-core --test pt_01_core_only_portability
running 1 test
test laboratory_domain_succession_and_needs_need_no_environment_or_renderer ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
EXIT=0
```

```
$ cargo clippy -j 1 -p fde-host -p fde-environment -p fde-environment-api -p fde-core \
    --all-targets -- -D warnings
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 39.20s
EXIT=0

$ cargo fmt --all -- --check
FMT_EXIT=0
```

The counts match the fix report exactly (98 total, 1 PT-01). The workspace-wide suite was **not**
run, per the brief. Probes: `cargo run` in `/tmp/opencode/g17rr/probe` (path dependencies, no repo
edit).

## 5. PT-10 status

- **Recorded as unresolved**: yes — `docs/handoffs/2026-10-31-worker-g17-review-fixes.md` §5 ("PT-10 —
  explicitly unresolved") and §7 ("PT-10 remains unresolved for the reason above"), with the reason:
  PT-10 asks for UI inertness (open maps, zoom, filters produce no institutional command), that
  surface is outside this gate's crate set, and `lab/replay/src/components/LabTileMap.vue` has no
  test file. I verified the component exists and that `find lab -name '*.spec.*'` returns nothing.
- **No test claims PT-10**: yes — the former `pt_10_read_only_inspection_is_inert` is now
  `read_only_pipeline_inspection_is_inert` (`adapter_protocol.rs:378-396`) with an explicit
  "This is NOT PT-10" comment; `grep -rn "PT-10"` finds no test claim at HEAD.
- **Do I accept the reason?** Yes for the *evidence* disposition: fabricating a PT-10 test in the
  adapter layer would be worse, and PT-10's authoritative definition
  (`FDE_Documentacao_v0.2/docs/17_...md:74`) is a UI behaviour. It remains a real acceptance gap for
  G17 as a whole and must stay open in the ledger until a UI test exists. Note the gate ledger
  (`docs/progress/g17-ledger.md`) still stops at "Review fixes dispatched" and does not yet record
  the merge, the re-review or the PT-10 gap — that ledger update is still owed by the coordinator.

## 6. Remaining gaps / notes for the coordinator

1. **F-01 residual is the blocker**: re-observation is fixed, the converse order and the crash-recovery
   order are not. §3-C is not satisfied until `total()` is 12 000 in `P2b`/`P2d`.
2. N-01 (forged credit) is the strongest new-surface item: the same "persisted state must be
   re-derived" rule F-03 established was not applied to the authority block, which now carries a
   `confirmed_at` field.
3. N-03/N-04 are version-skew accuracy/coverage gaps; they do not corrupt data.
4. PT-01 is genuine but imports `fde_types` alongside `fde_core` (the crate does not re-export it);
   the report is transparent about this. It satisfies the intent ("no environment, region,
   renderer"), not the literal "importar apenas `fde-core`".
5. The structural caveat from the first review stands: `crates/fde-host/tests/support/mod.rs` still
   duplicates `FakeAdapterV1`; not one of F-01..F-10.
6. The validation log is in-memory only and reset by `from_json` (documented); it is not canonical
   state, which is correct.

Agent completion is not coordinator acceptance.
