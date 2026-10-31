# WORKER REPORT — G17 independent acceptance review

Worktree: `/home/ai-debian/orca/workspaces/fde/g17-closure-review`
Base commit: `7e87928` (contains the reviewed implementation `adb6121`, merged in `fbb245b`)
Reviewer scope: read-only for the codebase. The only file added to the worktree is this untracked
`WORKER_REPORT.md`; `git status --short` otherwise shows nothing. Throwaway probes live in
`/tmp/opencode/g17probe` (path dependency, own `src/main.rs`, no repo edit).

VERDICT: FINDINGS

The G17 slice is real work: the protocol, registry, journal, host pipeline, native authority and
executable fake adapter exist, are exercised end to end, and the crash-safety ordering is sound
for a single adapter. The verdict is FINDINGS, not PASS, because two claims the plan and the worker
report make are **false as implemented and not covered by any test** — a confirmed native delta is
added a second time once the game re-reports the stock (F-01), and the journal ingress accepts a
non-contiguous sequence (F-02) — plus a persisted confirmation whose host-computed verification is
never re-derived on load (F-03) and a multi-adapter recovery path that aborts the whole resume (F-04).

## 1. Numbered findings

Severity: **High** = a §3-C invariant fails; **Medium** = a claim in the plan/report is not true, or a
recovery/audit path is broken; **Low** = contract hygiene, dead surface, weak evidence.

### F-01 (High) — Native production is counted twice once the game re-reports the stock

`NativeAuthorityV1::observe` (`crates/fde-host/src/adapter/authority.rs:66-93`) replaces
`NativeSourceV1::state` with the latest observation but **keeps `confirmed`**, and
`total` (`authority.rs:103-113`) returns `observed_quantity + sum(confirmed)`. A confirmed native
effect is therefore counted once by the game's own refreshed snapshot and once again by the
FDE-side credit that the snapshot already includes. Nothing ties a credit to the
`Provenance::observed_at` that would prove it is not yet reflected.

Probe (probe crate, `/tmp/opencode/g17probe`):

```
P2 after confirmed +2000 effect: total = Some(Quantity(12000)) (expected 12000)
P2 after fresh authoritative observation of 12000: total = Some(Quantity(14000)) (expected 12000)
P2 confirmed_delta = 2000 companion synthetic = None
```

This is exactly the class of error PT-05 exists to prevent (“se o jogo fornece uma produção de 10,
FDE não adiciona outros 10 pela mesma fonte”). `pt_05_native_production_is_never_counted_twice`
covers only the *forward* direction (FDE production refused for a `Known` source) and redelivery of
the same intent; it never re-observes after confirmation, so the defect is invisible to the suite.
Scope note: `total()` has no consumer inside this slice, but `sources()` (state **and** `confirmed`)
is exported verbatim into `CanonicalInputsV1::native_sources`, so any host that derives a stock
figure from canonical inputs inherits the same ambiguity; the defect is in the authority contract,
not only in one accessor.
`credit_fde_production` refusing `Known` does not help: the leak is inside `total()`/`sources()`.
Fix direction: retire a confirmed delta when a `Known` observation with
`provenance.observed_at >= confirming_tick` arrives (credit entries need their confirmation tick),
or refuse to add credits older than the observation. Test-first: re-observe 12 000 after the
confirmed +2 000 and assert `total() == 12 000`.

### F-02 (Medium) — Journal ingress accepts non-contiguous sequences

`EffectJournalV1::from_json` (`journal.rs:604-619`) rejects `sequence == 0`,
`sequence >= next_sequence` and duplicate sequences, then only checks
`next_sequence == highest + 1`. A gap below the highest sequence is never rejected.

Probe:

```
P1 journal with sequences {1,3} next_sequence=4 -> Ok(2)
```

The worker report's adversarial table claims “non-contiguous sequence … refused”, and the test it
names (`journal_ingress_rejects_forgery_duplicates_and_foreign_saves`,
`crates/fde-host/tests/adapter_journal.rs:405-410`) actually sets `sequence = 0`, which trips the
*range* check, not a duplicate/gap check. Recovery order is journal-sequence order
(`EffectJournalV1::pending`), so a silently accepted gap weakens audit and replay determinism.
Fix direction: require `sequences == 1..=highest` (or renumber from a stored sequence-less entry) and
add the missing test.

### F-03 (Medium) — A forged persisted verification reloads as a valid confirmation

`validate_state` for `Confirmed` (`journal.rs:688-718`) checks the receipt's plan digest, the
receipt sequence, the outcome identity and the timestamps, but **never re-derives the host-computed
expectation** `baseline + receipt delta == verification.counters`. It also does not compare
`verification.effect_id` / `receipt.effect_id` / `receipt.idempotency_key` with the intent, and does
not check that `verification.counters.keys()` equals the planned parts. `Deferred`/`Rejected`
receipts are not validated at all.

Probe (forged counter 999 where the host computed 10 − 3 = 7):

```
P3 confirmation counters before: {"patrol_slots":{"observed_scaled":7}}
P3 forged verification (observed 999 vs baseline 10 + delta -3 = 7) reloaded OK: true
```

The runtime path is correct (`pipeline.rs:902-928` computes the expectation from the recorded
baseline), so this is an ingress/integrity gap rather than a live miscalculation: a tampered or
foreign journal can be loaded with a `Confirmed` state that the host's own verifier would have
recorded as `Divergent`. Fix direction: re-run the same `divergence()` logic inside `from_json`
(and validate/clear the optional receipts on `Deferred`/`Rejected`).

### F-04 (Medium) — `resume` is journal-wide but takes one adapter; a foreign pending effect aborts all recovery

Journal entries record no owning adapter and `AdapterPipelineV1::resume` (`pipeline.rs:577-610`)
drives **every** pending entry through the single adapter passed in. Re-planning another adapter's
effect produces a different plan digest and `PipelineError::PlanDivergence`, which returns early and
leaves the remaining pending effects untouched.

Probe (two adapters registered, one pending effect each, `resume(&mut lab)`):

```
P5 resume(&mut lab) over both pending entries -> Err(PlanDivergence { effect_id: "fx-w" })
P5 lab counter 10 workshop counter 10
```

So with two adapters on one save (§3-C “capacidades e identidades por save/época”; PT-11 already
registers two), an interrupted effect of one adapter blocks recovery of the other. No double
mutation occurs, but §3-C “recuperação de interrupção entre aplicação e confirmação” is only proven
for the single-adapter case. Fix direction: record `adapter_id` on the journal entry (schema 2 or an
optional field with validation) and let `resume` filter by adapter, or take a set of endpoints.

### F-05 (Low-Medium) — The distinct-availability “gate” has no production caller

`availability_gate` (`protocol.rs:617-637`) is the only place mapping `Unsupported → Reject` and
`TemporarilyUnavailable → Defer` for a requirement, and nothing outside tests calls it (grep:
only `protocol.rs` unit tests and `adapter_protocol.rs:69-92`). The production requirement gate
(`pipeline.rs:378-414`) reads `last_known` observations, which can only express
*absent → Defer* and *expired → Defer*; `Unsupported` and `TemporarilyUnavailable` are
unrepresentable there. Consequently PT-04's “Unsupported → Reject” is asserted only against
unreachable code, and an effect whose environment requirement is `Unsupported` is not gated on the
production path at all. Distinctness is genuine in `EnvironmentSnapshot`, `NativeAuthorityV1` and
`canonical_inputs`; it is not genuine in the effect gate.

### F-06 (Low) — `CapabilityDeclarationV1::native_authoritative` is a dead contract field

Declared, serialized, validated for emptiness (`protocol.rs:97,109-115`) and settable on the fake
adapter (`fake_adapter.rs:115-117`), but never read by the registry gate, the pipeline or the
authority (grep over `crates/` finds no consumer). Native authority is realized only through
`EnvironmentSnapshot::stock_observations`. Either wire it into the gate (a native-authoritative
effect name should behave per the host policy) or drop it from v1 before freeze.

### F-07 (Low) — Verification treats a missing baseline counter as a known zero

`pipeline.rs:910` uses `entry.baseline.get(part).copied().unwrap_or(0)` inside the host verifier.
`prepare_effect` always records a full baseline, so today this only fires with a misbehaving
adapter — and then it produces a spurious divergence rather than a false confirmation — but the one
place that should never collapse “unknown” into 0 is exactly here. It should be an
`PipelineError::Invalid` (“baseline is missing a planned part”).

### F-08 (Low) — Native credit is committed before the confirmation is journaled

In `confirm_effect` (`pipeline.rs:856-869`) `authority.credit_confirmed_effect` runs on a clone and
is assigned to `self.authority` **before** `record_confirmed`. `record_confirmed` can still reject
on the timestamp ordering (`verification.observed_at > tick`), leaving the native delta credited
while the journal state stays `Applied`. It is not reachable with the fake adapter (receipt and
verification share its tick, and `record_applied` already forces `receipt.recorded_at <= tick`), and
it cannot double-count (the credit is keyed by `effect_id` and idempotent), but the ordering should
be journal-first-then-credit, or credit inside the same infallible step.

### F-09 (Low) — PT mapping substitutions the plan does not authorise

Authoritative PT definitions are in `FDE_Documentacao_v0.2/docs/17_decisoes_contratos_testes_de_portabilidade.md:56-70`.

- **PT-01** (“importar apenas `fde-core`, executar cenário sem região e renderizador e validar
  contratos/sucessão/necessidades”) is substituted by an adapter-pipeline test. Nothing in this
  slice imports only `fde-core`, and succession/needs are not exercised. The worker acknowledges the
  substitution; it still means PT-01 is **not** evidenced by this commit.
- **PT-10** (“abrir mapas, interagir com zoom e filtros não produz comando institucional”) is
  substituted by “repeated read-only reads are inert”. That is a useful invariant but not PT-10.
- **PT-12** requires “erro validado **e log**”. No logging exists (acknowledged in §8 of the worker
  report), so only the typed-error half is met.

### F-10 (Low) — Two adversarial tests assert less than their names claim

- `host_precedence_and_tie_breaks_are_reused_for_canonical_inputs`
  (`adapter_protocol.rs:447-464`): both policies are built with the identical
  `source_priority = {game: 0, mod: 1}`; only the *ingestion order* is reversed. No test shows that
  a different world precedence changes the winning source — the one thing the bullet asks for.
- `journal_ingress_rejects_forgery_duplicates_and_foreign_saves` (`adapter_journal.rs:405-410`):
  as noted in F-02, the “duplicate sequence” case is really the `sequence == 0` range check.

Neither test is hollow (both assert real state), but both need the stronger case to close their
claim.

## 2. §3-C requirement mapping

| §3-C bullet | Code | Tests | Verdict |
|---|---|---|---|
| Capacidades e identidades por save/época | `protocol.rs` `AdapterIdentityV1`/`AdapterSaveBindingV1`/`CapabilityDeclarationV1`; `registry.rs` `register`/`require` re-checking save **and** epoch at use time | `capabilities_are_bound_to_save_and_epoch_and_redeclaration_is_explicit`, `adapter_object_identity_must_match_its_registration`, `pt_09` | **Genuinely satisfied.** Identity/save/epoch/version skew and same-epoch redeclaration are enforced. `native_authoritative` is declared but unused (F-06). |
| Observação → resolução no host → entrada canônica → pedido de efeito → aplicação → verificação | `pipeline.rs` `accept_observations` (delegates to `ObservationResolver` + `WorldPolicy`), `canonical_inputs`, `submit_effect`, `dispatch`, `confirm`; `pipeline.rs:902-928` host-side divergence | `pt_02`, `pt_09`, `explainable_effect_keeps_its_cause_and_requirement_source`, `host_precedence…` (weak, F-10) | **Satisfied**, single adapter. Precedence is reused, not reimplemented; ordering/tie-break determinism is asserted byte-for-byte in PT-02. |
| Resultados aplicado, rejeitado, adiado e parcial | `protocol.rs` `EffectOutcomeV1::{Applied,Rejected,Deferred,Partial}` (+ `UnappliedPartV1`), journal states, `EffectResolutionV1` | `partial_application_enumerates_exactly_which_parts_applied`, `protocol::partial_outcomes_enumerate_applied_and_unapplied_parts`, `pt_08`, `effect_gate_separates_deferral_from_rejection`, `transient_fault…` | **Satisfied.** Note the pipeline exposes `Partial` only inside `Confirmed { outcome }`, not as its own resolution variant; the journaled outcome keeps all four. |
| Recuperação de interrupção entre aplicação e confirmação, sem duplicação | `journal.rs` write order (Requested → attempt → Applied → Confirmed/Divergent), `pipeline.rs` `resume`/`drive_effect` | `crash_between_application_and_confirmation_does_not_apply_twice`, `crash_before_the_applied_record_is_absorbed_by_adapter_idempotency`, `transient_fault_defers_then_resumes_once_without_double_application` | **Satisfied for one adapter; broken across adapters** (F-04). Both crash windows (before/after the receipt) are covered and the assertions are real (`applications`, `receipt_sequence`, counter values). |
| Autoridade nativa, precedência específica do mundo e proteção de personagens no host | `authority.rs`; `PipelinePolicyV1::effective_effect_policy` unions world `protected_subjects`; `registry.rs` binding; capability/policy/requirement gate in `pipeline.rs:322-376` | `pt_05`, `authority_states_are_distinct_and_unobservable_production_is_refused`, `protected_native_targets_are_rejected_while_authoritative_death_survives`, `pt_02` | **Partially satisfied.** Protected characters, death authority, precedence and the forward native-authority direction are real; the re-observation double count (F-01) breaks the same invariant from the other side. |
| PT-01…PT-12 + adversariais (versões, retries, overflow, dados expirados, confirmações divergentes) | see table below | see table below | **Partially satisfied.** Versions, retries, overflow, expiry and divergence are genuinely tested; sequence gaps are accepted (F-02), forged verification reloads (F-03), PT-01/PT-10 are substituted and PT-12 lacks the log (F-09). |

### PT evidence, re-checked (not taken from the worker report)

| PT | Test | Real? |
|---|---|---|
| PT-01 | `adapter_protocol::pt_01_…` | **Substituted** (F-09). Asserts pipeline works with no environment and no adapter/stock minted — genuine for the adapter layer, not PT-01. |
| PT-02 | `fake_adapter::pt_02_…` | Genuine. Byte-identical canonical/journal JSON, exact `game:1, game:2, mod:1` ordering, exact `Confirmed` outcome, game wins over mod. |
| PT-03 | `fake_adapter::pt_03_…` | Genuine. 2 locations / 1 route (cost 2), `locations` absent, `stock_observations` absent, Limited capability applies. |
| PT-04 | `adapter_protocol::pt_04_…` | Genuine for state preservation; the “gate” half calls the unused helper (F-05). |
| PT-05 | `adapter_journal::pt_05_…` | Genuine for the forward direction only; **incomplete** (F-01). |
| PT-06 | `adapter_journal::pt_06_…` | Genuine. One fact, one journal entry, one adapter application, one counter increment. |
| PT-07 | `adapter_journal::pt_07_…` | Genuine. Cause/requirement/baseline survive an export+reload. |
| PT-08 | `adapter_protocol::pt_08_…` | Genuine. Explicit `rejected`, `apply_calls == 0`, canonical inputs unchanged. |
| PT-09 | `adapter_protocol::pt_09_…` | Genuine. Foreign save rejected at registration, at ingestion and at whole-pipeline restore; untampered restore succeeds. |
| PT-10 | `adapter_protocol::pt_10_…` | **Substituted** (F-09). Read-only pipeline reads are inert; no UI. |
| PT-11 | `adapter_protocol::pt_11_…` | Genuine for the cross-domain claim; the “Absent, not zero” assertion is only about an empty authority map. |
| PT-12 | `adapter_protocol::pt_12_…` | Typed errors, no panic, state unchanged — but no log (F-09). |

Adversarial set: version skew ✔, retries/redelivery ✔ (including conflicting payload → atomic
`EffectIdConflict`), overflow ✔ (host-side range check, adapter-side `checked_add`, `i64::MAX-5`),
expired data ✔ (environment → `Stale`, `total() == None`, requirement → `Defer`), divergent/forged
confirmation ✔ at runtime, crash windows ✔, export/reload ✔, **sequence gap ✘ (F-02)**, forged
persisted verification ✘ (F-03).

## 3. Real command evidence

Run in the review worktree, `-j 1`, no other concurrent cargo job.

```
$ cargo test -j 1 -p fde-environment-api -p fde-environment -p fde-host
EXIT=0
     Running unittests src/lib.rs (fde_environment)           0 passed
     Running tests/fake_adapter.rs                            5 passed, 0 failed
     Running tests/laboratory.rs                              5 passed, 0 failed
     Running tests/semantic_graph.rs                         12 passed, 0 failed
     Running unittests src/lib.rs (fde_environment_api)       7 passed, 0 failed
     Running unittests src/lib.rs (fde_host)                 19 passed, 0 failed
     Running tests/adapter_journal.rs                        12 passed, 0 failed
     Running tests/adapter_protocol.rs                       15 passed, 0 failed
     Running tests/ingress.rs                                 2 passed, 0 failed
     Running tests/naming.rs                                 13 passed, 0 failed
   Doc-tests (three crates)                                   0 passed
  TOTAL: 90 passed, 0 failed        (new adapter tests: 5 + 12 + 15 = 32)
```

The worker report's “41 new adapter/protocol tests” is reproducible: 32 integration tests
(5 fake-adapter + 12 journal + 15 protocol) plus 9 new unit tests inside the `fde_host` lib target
(`protocol.rs` 5, `registry.rs` 2, `authority.rs` 2 — `journal.rs` and `pipeline.rs` have none),
against a lib total of 19. The per-crate totals and the 90 total in the report are all accurate.
Full log: `/tmp/opencode/g17rev/test.log`.

```
$ cargo clippy -j 1 -p fde-host -p fde-environment -p fde-environment-api --all-targets -- -D warnings
EXIT=0
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 18.97s
```

Log: `/tmp/opencode/g17rev/clippy.log`. The workspace-wide suite was **not** run, per the brief.

### No core leakage (task item 5)

`grep -rn "fde_core|fde_runtime"` over `crates/fde-host/src/adapter/**`,
`crates/fde-environment/src/fake_adapter.rs` and the adapter tests returns **one** hit: the module
doc comment in `adapter/mod.rs:6` saying nothing reaches into `fde-core`. No import, no runtime
branch, no duplicate resolver: observation ordering/precedence/tie-breaking come from
`fde_host::ObservationResolver` + `WorldPolicy`, availability/staleness from
`fde_environment_api`, protected characters from `fde_host::EffectPolicy`. Dependency direction
`fde-environment → fde-host → fde-environment-api → fde-types` is acyclic; the two `Cargo.lock`
lines are mechanical, as declared.

## 4. Journal crash-safety, scenario by scenario

| Scenario | Covered? | Result |
|---|---|---|
| Crash after `record_attempt`, before `record_applied`, adapter **did** mutate | ✔ `crash_before_the_applied_record_is_absorbed_by_adapter_idempotency` | Resume re-dispatches the same stable id, adapter returns the stored receipt (`applications == 1`, same `receipt_sequence`). Sound. |
| Crash after `record_attempt`, before `record_applied`, adapter did **not** mutate | ~ `transient_fault_…` proves the attempt is persisted and the retry applies once | Sound by inspection; no test crashes at exactly that point. |
| Crash after `Applied`, before `Confirmed` | ✔ `crash_between_application_and_confirmation_does_not_apply_twice` | `applied_effects == 0`, `confirmations == 1`, one native mutation. Sound. |
| Redelivery, identical payload | ✔ PT-06, PT-05, PT-02 | Journal dedupe by `effect_id` + payload digest; one application. Sound. |
| Redelivery, different payload | ✔ `redelivered_effect_with_a_different_payload_conflicts_atomically` | Atomic `EffectIdConflict`, whole-pipeline JSON unchanged. Sound. |
| Resume from a journal exported mid-flight | ✔ `crash_*` tests export/restore the whole pipeline | Sound for one adapter (F-04 for several). |
| Sequence gaps | ✘ | **Accepted** (F-02). Duplicates are rejected; gaps are not. |
| Receipt whose verification would differ after reload | ✘ | **Accepted** (F-03). Runtime is correct; ingress does not re-derive. |
| Re-plan on resume after the native version changed | covered by `plan` returning `Stale` → `Deferred` | Sound, but a plan whose digest legitimately differs (F-04's case) is a hard `PlanDivergence`, not a deferral. |

## 5. Test-quality sample

Read in full: all of `adapter_journal.rs`, `adapter_protocol.rs`, `crates/fde-environment/tests/fake_adapter.rs`,
`crates/fde-host/tests/support/mod.rs`. No hollow tests (nothing asserts “did not panic” as its main
claim). Assertions are on real state: counters, `applications`, `receipt_sequence`, exact JSON
equality, exact outcome maps, typed errors. Weak spots are F-09/F-10 only.

One structural caveat: `crates/fde-host/tests/support/mod.rs` (358 lines) is a second in-memory
adapter that duplicates most of `fde_environment::fake_adapter::FakeAdapterV1` (374 lines). Two
implementation doubles means two places to keep honest; the fake-adapter crate already exists to be
the executable one.

## 6. Gaps I could not verify

- The workspace-wide suite, `fde-core`/`fde-runtime` untouched-ness by execution (only by diff:
  `adb6121` touches 16 files, none in `fde-core`, `fde-runtime`, `lab`, `scenarios`, `scripts`).
- Real transport behaviour (HTTP/files/subprocess): not implemented in this slice, by design.
- PT-01 as written (core-only headless run) and PT-10 as written (UI inertness): out of this
  crate set and not evidenced here.
- Cryptographic adapter authenticity: explicitly self-declared, no v1 mechanism (declared gap).
- `Capability::Limited` semantics beyond “treated as supported”: no plan text defines what Limited
  must additionally restrict, so I can only note that it is accepted unchanged.

## 7. What would flip this to PASS

1. F-01 fixed with a test that re-observes the post-effect stock and asserts no double count.
2. F-02 fixed (contiguous sequence or explicit renumbering) with a real gap/duplicate test.
3. F-03 fixed by re-deriving the verification at ingress (or dropping it from the persisted state).
4. F-04 fixed by recording the owning adapter on the entry and routing `resume` per adapter.
5. F-05 either wired into the effect gate or removed from v1; F-09/F-10 corrected in the evidence
   before G17 is declared accepted.

Agent completion is not coordinator acceptance.
