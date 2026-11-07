# WORKER REPORT — G17 review fixes, round 3 (F-1, F-2, F-3, F-4, N-08)

Worktree: `/home/ai-debian/orca/workspaces/fde/g17-review-fixes-3`
Branch: `Danilo/g17-review-fixes-3` (base `203dc2c`, the commit that archived
`docs/handoffs/2026-10-31-review-g17-rereview-2.md`)
Scope: exactly the re-review's §2/§4 findings — F-1 (P2e/P2i/P2h), F-2 (P10),
F-3 (PD2), F-4 (PG1/PG2), N-08 (P2f). Files: `crates/fde-host/**` only, plus this
untracked report. No push, no docs edit.

Test-first: every behaviour fix below has a test that failed before the change and
passes after it. RED output is quoted verbatim from the run at base HEAD; GREEN
output is the final focused run.

## 1. Per-finding result

| Finding | Change | Evidence | Status |
|---|---|---|---|
| **F-1a** stale baseline | `NativeAuthorityV1::baseline_quantity` returns `Known` **and** `Stale.last`; the pipeline captures the baseline with it, so an expired observation reconciles exactly like a fresh one. Confirmation uses the same accessor for the held side, and a stale source is now creditable (its last quantity is what `observe` reports) so a confirmation during an expiry gap cannot stall. | `an_expired_observation_is_a_usable_native_baseline` (was `Some(14000)`, now `Some(12000)`, `confirmed` empty); `confirming_while_the_source_is_stale_keeps_the_credit_until_a_report_absorbs_it` (was `Err(Authority(StaleSource))`, now confirmed → total `None` → 12 000 on the fresh report → credit retired) | **fixed** |
| **F-1b** absent baseline | `native_authority_baseline` is fallible; a native intent whose stock has no quantity (`Absent`/`Unknown`/`Unsupported`/`TemporarilyUnavailable`) is refused at `plan_and_request`, `submit_effect` **and** `dispatch_effect` with `PipelineError::Authority(NativeAuthorityError::NativeBaselineUnknown)` **before** any journal write or application. Confirm no longer credits without a baseline (`(None, _) => false`). | `a_native_effect_without_an_authoritative_baseline_is_refused_before_application` (was `Ok(())` + applied, now typed refusal, journal empty, 0 apply calls); `a_native_effect_on_an_unobservable_source_is_refused_instead_of_stalling` (was 1 apply call + journal `Applied`, now typed refusal, journal empty); `pt_05_...` extended with the unobserved and expired orders | **fixed** |
| **F-2** journal-consistent forged credit | `validate_native_credits` now also requires a journaled baseline and re-derives the absorption rule: refuses a credit whose `baseline + delta` equals the persisted held quantity (`Known` or `Stale.last`), because confirmation would have absorbed that delta. | `pipeline_ingress_rejects_a_journal_consistent_credit_for_an_absorbed_delta` (was reload accepted, `total = 14000`; now `Err(NativeCreditMismatch { effect_id: "fx-native" })`) | **fixed** |
| **F-3** public `AdapterPipelineV1::credit_confirmed_effect` | **Removed**. Nothing in the workspace consumed it (grep: only its own definition and the `NativeAuthorityV1` method it forwarded to); keeping it would preserve pre-fix "credit unconditionally" semantics as host-facing dead surface. The internal `NativeAuthorityV1::credit_confirmed_effect` remains, reached only through `confirm_effect`'s reconciliation. | `cargo test`/`clippy` prove no consumer; PD2 is unreachable because the method no longer exists | **fixed (removal)** |
| **F-4** unchecked `confirmed_delta()` and unbounded credit sum | `confirmed_delta` now returns `Option<i64>` via `checked_add` (`None` on overflow, like `total()`); `NativeAuthorityV1::validate` bounds the per-source cumulative credit sum with `checked_add`, so ingress refuses an impossible sum with `Authority(Overflow)` instead of reloading a value that panics/wraps on read. | `confirmed_delta_reports_an_overflow_instead_of_wrapping` (RED: `attempt to add with overflow` panic in `.sum()`; GREEN: `None`, `total() == None`, `validate() == Err(Overflow)`); `pipeline_ingress_bounds_the_cumulative_native_credit_sum` (was reload accepted; now typed refusal) | **fixed** |
| **N-08** deferral baseline trade-off | Documented in the authority module contract (`crates/fde-host/src/adapter/authority.rs`), on `native_authority_baseline`, and on `EffectJournalV1::record_attempt`. A characterization test pins the behaviour: a failed attempt that did not mutate locks the baseline, a retry can absorb a delta the game never received, and the next authoritative report heals the total. | `a_failed_attempt_keeps_its_baseline_and_the_next_report_self_heals` (12 000 vs authentic 14 000, then 14 000 after the next report) | **documented + characterized** |

## 2. RED → GREEN

### RED (base `203dc2c`, before any source change)

`cargo test -j 1 -p fde-host --test adapter_journal` → `FAILED. 23 passed; 7 failed`:

```
---- a_native_effect_without_an_authoritative_baseline_is_refused_before_application ----
an absent native baseline is a typed refusal, got Ok(())

---- a_native_effect_on_an_unobservable_source_is_refused_instead_of_stalling ----
assertion `left == right` failed
  left: 1
 right: 0                      # one application already happened

---- an_expired_observation_is_a_usable_native_baseline ----
assertion `left == right` failed: the authoritative 12 000 already includes the confirmed +2 000
  left: Some(Quantity(14000))
 right: Some(Quantity(12000))

---- confirming_while_the_source_is_stale_keeps_the_credit_until_a_report_absorbs_it ----
called `Result::unwrap()` on an `Err` value: Authority(StaleSource)

---- pt_05_native_production_is_never_counted_twice ----
assertion `left == right` failed
  left: 1
 right: 0                      # the unobserved order applied once

---- pipeline_ingress_rejects_a_journal_consistent_credit_for_an_absorbed_delta ----
baseline 10 000 + delta 2 000 equals the persisted 12 000, a pair the runtime would have absorbed

---- pipeline_ingress_bounds_the_cumulative_native_credit_sum ----
two maximum-size credits on one source cannot be summed and must not reload
```

`cargo test -j 1 -p fde-host --lib confirmed_delta` → `FAILED. 0 passed; 1 failed`:

```
thread '...confirmed_delta_never_panics_on_an_overflowing_credit_sum' panicked at
library/core/src/iter/traits/accum.rs:206:1: attempt to add with overflow
```

This is the re-review's PG2 panic, reproduced in a debug build at HEAD. The RED
test caught the unwind (`catch_unwind`) and then failed its own assertion; after the
fix the same test asserts the checked result directly
(`confirmed_delta == None`, `validate() == Err(Overflow)`).

### GREEN (final)

```
$ cargo test -j 1 -p fde-environment-api -p fde-environment -p fde-host
  fde_environment unit            0 passed, 0 failed
  tests/fake_adapter.rs           5 passed, 0 failed
  tests/laboratory.rs             5 passed, 0 failed
  tests/semantic_graph.rs        12 passed, 0 failed
  fde_environment_api unit        7 passed, 0 failed
  fde_host unit                  22 passed, 0 failed   (21 before, +1)
  tests/adapter_journal.rs       31 passed, 0 failed   (24 before, +7)
  tests/adapter_protocol.rs      17 passed, 0 failed
  tests/ingress.rs                2 passed, 0 failed
  tests/naming.rs                13 passed, 0 failed
  doc-tests (three crates)        0 passed, 0 failed
  TOTAL: 114 passed, 0 failed
```

Every previously fixed test is still green (24 adapter-journal tests, 21 host unit
tests, environment tests unchanged). New tests are counted above: +7 adapter-journal,
+1 authority unit.

```
$ cargo clippy -j 1 -p fde-host -p fde-environment -p fde-environment-api --all-targets -- -D warnings
CLIPPY_EXIT=0
$ cargo fmt --all -- --check
FMT_EXIT=0
```

## 3. Design decisions

1. **`Stale { last }` is a full participant, not a fallback.** `observe` already
   treats `Stale.last` as the quantity the source reports; `baseline_quantity`
   (renamed from `known_quantity`) applies the same rule to the baseline, to the
   confirm-time "held" side, and to ingress re-derivation. `total()` deliberately
   stays `Known`-only: a stale source has no current total, and `None` is not zero.
   A credit confirmed while stale is stored and retired by the same consistency
   rule when the next `Known` report includes it. `NativeAuthorityError::StaleSource`
   became unreachable and was removed.
2. **Refusal points.** The typed refusal is raised where the intent enters the
   pipeline (`plan_and_request`, `submit_effect`) and again at `dispatch_effect`
   before `record_attempt`/`apply`, so a restored or redelivered entry cannot reach
   the game either. In `submit_effect` the refusal runs after the idempotency
   short-circuit (an already-journaled effect keeps its recorded baseline) and
   before the gate/journal write, so a refused intent leaves no entry and no
   `Applied`-without-confirm limbo. States with no quantity are all refused with
   the same error; `Absent` (never observed) is the primary case.
3. **F-3 removed, not routed.** The method had no consumer anywhere in the
   workspace and its whole purpose was the pre-reconciliation semantics; routing it
   through the confirm decision would have kept a second entry point into credit
   mutation for hosts that should call `submit_effect`/`confirm`. Removal is the
   smaller, auditable API. `NativeAuthorityV1::credit_confirmed_effect` stays as the
   internal primitive used by `confirm_effect`.
4. **F-4 classification.** The cumulative-sum bound lives in
   `NativeAuthorityV1::validate`, so ingress reports `Authority(Overflow)` (a
   structural impossibility) while the absorption re-derivation keeps
   `NativeCreditMismatch` (a journal/runtime mismatch). Both are typed refusals and
   neither can be read through the accessors: `total()` and `confirmed_delta()` are
   checked and return `None` for an unrepresentable sum.
5. **N-08 documented as a trade-off, not "fixed".** Refreshing the baseline on
   every attempt would double count when the failed attempt actually mutated the
   game; the one-shot baseline can under-report once and self-heals. The rustdoc
   states both directions and the characterization test pins the concrete value.

## 4. Known gaps / notes

1. **F-2 is a conservative reload check.** Credits survive a divergent intermediate
   observation by design (the observation rule only retires on exact equality with
   the reported total). A later report that happens to land exactly on
   `baseline + delta` therefore leaves a credit the runtime produced but ingress now
   refuses to reload. This is a reload denial (no wrong total is exposed), and the
   review direction authorised rejection; absorbing at restore would be the
   alternative if a future host needs looser ingress.
2. **Schema stays 3.** A pre-fix document with a native `Confirmed` credit whose
   entry has `native_authority_baseline: None` is now refused at ingress
   (`NativeCreditMismatch`) instead of reloading the double-counted total; a
   pre-fix `Applied` native entry without a baseline can no longer dispatch (typed
   refusal until the host observes the stock). No schema bump was requested; these
   are intentional rejections of states the new contract cannot reconcile.
3. **N-08 behaviour is unchanged** (per the finding): the baseline is still locked
   to the first attempt. Only the contract text and a characterization test were
   added.
4. **PT-10** (UI evidence) remains the separately recorded gap; out of scope here.
5. `crates/fde-host/tests/support/mod.rs` still duplicates `FakeAdapterV1`
   (structural note, unchanged).
6. `NativeAuthorityV1::known_quantity` was replaced by `baseline_quantity` and
   `NativeAuthorityError::StaleSource` was removed; both were internal to
   `crates/fde-host` (no consumer outside `adapter/`).

## 5. Files changed

- `crates/fde-host/src/adapter/authority.rs` — baseline semantics + N-08 contract
  docs, `baseline_quantity`, stale crediting, checked `confirmed_delta`, per-source
  credit-sum bound in `validate`, unit test for the overflow.
- `crates/fde-host/src/adapter/journal.rs` — baseline/trade-off rustdoc.
- `crates/fde-host/src/adapter/pipeline.rs` — fallible baseline capture and refusal
  points, stale-aware confirmation, F-2 ingress re-derivation, F-3 method removal,
  N-08 rustdoc.
- `crates/fde-host/tests/adapter_journal.rs` — 7 new/ extended tests (P2e, P2i, P2h,
  P10, PG1/PG2, P2f) and `pt_05` extension; `confirmed_delta` assertions moved to
  `Option`.
- `WORKER_REPORT.md` (this file, untracked).

Agent completion is not coordinator acceptance.
