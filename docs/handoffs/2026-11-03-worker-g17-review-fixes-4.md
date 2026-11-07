# WORKER REPORT — G17 review fixes, round 4

Worktree: `/home/ai-debian/orca/workspaces/fde/g17-review-fixes-4`
Branch: `Danilo/g17-review-fixes-4`, forked from `4e7b4a4` (round-4 dispatch).
Fix commit: `d1d0fa5` — `fix(host): retire stale-native credits and gate before the
baseline refusal`. Nothing was pushed.

Scope: exactly F-1R, F-2R, F-3R, N-1 and N-2 of
`docs/handoffs/2026-10-31-review-g17-final-verdict.md`. Test-first throughout: every
finding has a test that was observed failing on the pre-fix tree before the
production change.

Independent probe crate (outside the repo, no test-suite code imported):
`/tmp/opencode/g17rf-probe` (path deps on `fde-host`, `fde-types`,
`fde-environment-api`). Full capture: `/tmp/opencode/g17rf-probe-output.txt`.
RED capture: `/tmp/opencode/red-adapter-journal.txt`,
`/tmp/opencode/red-protocol-n2.txt`. GREEN capture:
`/tmp/opencode/green-suite.txt`.

## 1. Per-finding table

| Finding | Sev | Status | Mechanism | RED → GREEN test |
|---|---|---|---|---|
| **F-1R.1** no credit while stale | High | **Fixed** | `NativeAuthorityV1::credit_confirmed_effect` refuses a `Stale` source (`NativeSourceAuthority`). `confirm_effect` asks `can_credit_now` before crediting, so the effect is confirmed and journaled but no credit is stored. | `n_expiry_growth_…` (RED `confirm_delta Some(2000)`, GREEN `Some(0)`); `n_stale_growth_…`; `confirming_while_the_source_is_stale_stores_no_credit` |
| **F-1R.2** fresh post-confirmation report retires | High | **Fixed** | `observe` retains a credit only while `credit.confirmed_at >= observed_at`; the observed tick comes from `provenance`, never `expires_at`. Equality rule kept and now also applied to `Stale`. | `n_known_growth_…` (RED `19000`, GREEN `17000`), `n_fault_growth_…` (RED `16000`, GREEN `14000`) |
| **F-1R.2** rustdoc says ticks are not evidence | High | **Rewritten** | `observe`, `NativeCreditV1`, the module header, `native_authority_baseline` and `record_attempt` describe retirement and the one-directional use of `confirmed_at`. | doc-only |
| **F-1R.3** ingress refuses a retired credit | High | **Fixed, no schema bump** | `validate_native_credits` also refuses a credit when the persisted `Known` report's `provenance.observed_at > confirmed_at`. Every field was already persisted, so the pipeline and authority schemas stay at 3. | `n_ingress_refuses_a_credit_a_later_known_report_would_have_retired` |
| **F-2R** stale equality retires at runtime | Low | **Fixed** | `observe` clears the credits on `Stale { last }` when `last == held + credits`, with the same equality rule as `Known`. Ingress refusal kept for every remaining case. | `n_ingress_a_runtime_stale_state_with_an_absorbed_credit_reloads` (RED `delta Some(2000)`, GREEN `Some(0)` + `reload Ok`) |
| **F-3R** gate before the baseline refusal | Low | **Fixed** | `submit_effect` and `plan_and_request` call `gate_effect` first; `Reject`/`Defer` are journaled with the infallible `recorded_native_baseline`; `NativeBaselineUnknown` is raised only after `Allow`. | `n_gate_precedes_the_baseline_refusal_for_an_unsupported_capability` (RED `Err(Authority(NativeBaselineUnknown))`, GREEN `Rejected("capability is unsupported")` + `journal_len == 1`); `…for_a_requirement_deferral` |
| **N-1** N-08 characterization | note | **Fixed** | Both N-08 orders pinned: reported-growth (`a_failed_attempt_keeps_its_baseline_and_the_next_report_self_heals`, unchanged behaviour) and no-sync (`n_fault_growth_…`, previously 16 000, now 14 000). Rustdoc scopes "self-heals" to the reported-growth order and explains retirement for the other. | see both tests |
| **N-2** native intent needs a native stock | note | **Fixed** | `EffectIntentV1::validate` returns the new typed `AdapterFaultV1::NativeStockRequired` for `native: true` with `native_stock: None`. | `adapter::protocol::tests::n_2_a_native_intent_requires_a_native_stock` |

## 2. Design decisions

### 2.1 The retirement rule (F-1R.2)

Two independent rules, both in `NativeAuthorityV1::observe`:

1. **Equality (kept from round 3).** A `Known` report equal to `held + credits`
   retires every credit; a `Stale { last }` report whose `last` equals the same
   total now does too, whatever its tick.
2. **Freshness (new).** A `Known` report whose `provenance.observed_at` is
   **strictly** after a credit's `confirmed_at` retires that credit.

Why freshness is sound, and why it is one-directional. The game's own economy may
advance while the host is not looking — doc 14 §8 says a save can advance "ao
dormir ou viajar" — so a report *taken after the effect* necessarily includes
whatever the game produced, including the credited delta. A report observed *at or
before* `confirmed_at` proves nothing either way, so it must not retire. That
asymmetry is exactly what keeps P2c at 12 000: re-accepting the pre-effect snapshot
at `observed_at == confirmed_at` does not satisfy `observed_at > confirmed_at`.

Only `Known` retires on freshness. A `Stale` report may carry an old `observed_at`
(the value's provenance is preserved), and a stale value is precisely the statement
"this may be out of date", so it is not evidence about tick order — it only
participates in the equality rule.

The tick is always `provenance.observed_at`, never `expires_at`. `expires_at` only
says when the host stopped trusting the value.

Both rules are conservative in the coordinator's sense: a brief under-count that
the next authoritative report corrects is acceptable; a permanent over-count is not.
Retirement can only ever *remove* a provisional credit.

### 2.2 The stale no-credit rule (F-1R.1)

A `Stale { last }` quantity remains usable as a **baseline** — the effect really did
start from that quantity, and that is what `journal.native_authority_baseline`
records. It is **not** creditable: a stale held state is the host's admission that
the pre-effect stock is unknown, so a credit would be an unverifiable guess layered
on a game that may have moved. `confirm_effect` therefore journals the confirmation
and stores nothing. The next fresh `Known` report is authoritative in both
directions (12 000 when the effect is reflected, an under-count when it is not).

Implementation: `credit_confirmed_effect` returns `NativeSourceAuthority` for a stale
source; `confirm_effect` checks `can_credit_now` first so a stale confirmation is a
success with no credit rather than an error after the game was already mutated.

### 2.3 Schema: no bump (F-1R.3)

Deliberately not bumped; `ADAPTER_PIPELINE_SCHEMA_VERSION` and
`EFFECT_JOURNAL_SCHEMA_VERSION` remain **3**. The ingress retirement check needs the
held report's observation tick. That tick is already persisted: the environment
snapshot in the pipeline document carries each availability's full `provenance`,
including `observed_at`, and `restore` already parses it before validating credits.
`validate_native_credits` now receives that validated `environment` and reads the
tick from it. No new persisted field, so an older document is not refused and no
migration is needed. Had a new field been required, this would have been schema 4
with `UnsupportedSchema(3)` for the old shape; it was not, and inventing a bump
would have refused documents the runtime still produces.

Ingress keeps and extends the round-3 guarantees: journal match, non-null baseline,
`baseline + delta != held`, `confirmed_at <= now`, and now
`!(known_observed_at > confirmed_at)`.

### 2.4 Gate precedence (F-3R)

`gate_effect` runs first in both entry points. `submit_effect` journals `Reject` and
`Defer` exactly as for any other intent. `plan_and_request` now journals them too,
instead of only returning `PipelineError::Invalid` — that is required for the journal
record to be auditable and idempotent, and it is what makes a deferred native intent
survive to a later `resume`. `NativeBaselineUnknown` is raised only after an `Allow`.

The request needs a baseline value at journal time even for a gated effect, so
`recorded_native_baseline` supplies the held quantity when there is one and `None`
otherwise, infallibly. That is why a requirement-gated native intent with no baseline
is now journaled as `Deferred` instead of refused, and its `native_authority_baseline`
is `null` until the first real dispatch attempt refreshes it. `JournalEntryV1`'s
`native_authority_baseline` rustdoc was updated accordingly: `None` is no longer "not
a runtime state" for an unattempted entry.

A deferred native entry with no baseline is refused at `dispatch`/`resume`
(`NativeAuthorityError::NativeBaselineUnknown`), keeps `state == Requested` and
`attempts == 0`, and recovers once the stock becomes observable — the same shape as
the review's N-resume behaviour. Pinned in
`n_gate_precedes_the_baseline_refusal_for_a_requirement_deferral`.

### 2.5 N-2 typed error

`AdapterFaultV1::NativeStockRequired` (new variant, `Display`: "a native intent must
name the native stock it mutates"). A boolean `native: true` was the wrong shape of
contract: the host cannot record a baseline or a credit for an intent that names no
stock, so such an intent could be applied and silently never accounted for. Test-first.

### 2.6 Test-fixture consequence of N-2 (justified edits)

N-2 invalidates every pre-existing fixture that built `native: true` with
`native_stock: None`. No assertion was weakened; fixtures were made honest:

- `crates/fde-host/tests/support/mod.rs`: `intent()` is now **virtual** by default,
  with a new `native_action()` for tests that need a native stock. The old fixture
  already mislabelled virtual journal mechanics (fuel, patrol slots) as native.
- `crates/fde-host/src/adapter/protocol.rs` unit `intent()`: supplies a
  `NativeStockRefV1`, because its tests are about amounts/digests, not authority.
- `crates/fde-environment/tests/fake_adapter.rs`: fixture is virtual by default
  (laboratory and semantic-graph scenarios publish **no** stocks at all, so their
  effects are the institutional/virtual consequences of doc 14 §6); the
  native-credit test opts in with `native = true`.
- `adapter_journal.rs`: the five native sites now set `native = true` explicitly
  (one already did).

## 3. Verbatim RED → GREEN

### 3.1 RED (pre-fix tree, before any production change)

`cargo test -j 1 -p fde-host --test adapter_journal n_`:

```
test n_fault_growth_the_no_sync_retry_ends_at_the_authentic_total ... FAILED
test n_gate_precedes_the_baseline_refusal_for_an_unsupported_capability ... FAILED
test n_gate_precedes_the_baseline_refusal_for_a_requirement_deferral ... FAILED
test n_ingress_a_runtime_stale_state_with_an_absorbed_credit_reloads ... FAILED
test n_stale_growth_a_direct_confirm_while_stale_ends_at_the_authentic_total ... FAILED
test n_known_growth_a_fresh_report_retires_the_standing_credit ... FAILED
test n_expiry_growth_a_deferral_spanning_an_expiry_ends_at_the_authentic_total ... FAILED
test n_ingress_refuses_a_credit_a_later_known_report_would_have_retired ... FAILED

test result: FAILED. 17 passed; 8 failed; 0 ignored; 0 measured; 14 filtered out
```

```
---- n_expiry_growth_a_deferral_spanning_an_expiry_ends_at_the_authentic_total stdout ----
thread '…' panicked at crates/fde-host/tests/adapter_journal.rs:948:5:
assertion `left == right` failed: a confirmation while the held state is stale must not store a native credit
  left: Some(2000)
 right: Some(0)

---- n_stale_growth_a_direct_confirm_while_stale_ends_at_the_authentic_total stdout ----
thread '…' panicked at crates/fde-host/tests/adapter_journal.rs:994:5:
assertion `left == right` failed: no credit is stored while the held state is stale
  left: Some(2000)
 right: Some(0)

---- n_known_growth_a_fresh_report_retires_the_standing_credit stdout ----
thread '…' panicked at crates/fde-host/tests/adapter_journal.rs:1049:5:
assertion `left == right` failed: a fresh post-confirmation report retires the credit instead of adding to it
  left: Some(Quantity(19000))
 right: Some(Quantity(17000))

---- n_fault_growth_the_no_sync_retry_ends_at_the_authentic_total stdout ----
thread '…' panicked at crates/fde-host/tests/adapter_journal.rs:1108:5:
assertion `left == right` failed: the first report after the confirmation is authoritative
  left: Some(Quantity(16000))
 right: Some(Quantity(14000))

---- n_ingress_a_runtime_stale_state_with_an_absorbed_credit_reloads stdout ----
thread '…' panicked at crates/fde-host/tests/adapter_journal.rs:1165:5:
assertion `left == right` failed: a stale report equal to held + credits retires the credits
  left: Some(2000)
 right: Some(0)

---- n_ingress_refuses_a_credit_a_later_known_report_would_have_retired stdout ----
thread '…' panicked at crates/fde-host/tests/adapter_journal.rs:1214:5:
a credit confirmed before the held Known observation tick cannot reload

---- n_gate_precedes_the_baseline_refusal_for_an_unsupported_capability stdout ----
thread '…' panicked at crates/fde-host/tests/adapter_journal.rs:1249:55:
called `Result::unwrap()` on an `Err` value: Authority(NativeBaselineUnknown)

---- n_gate_precedes_the_baseline_refusal_for_a_requirement_deferral stdout ----
thread '…' panicked at crates/fde-host/tests/adapter_journal.rs:1290:59:
called `Result::unwrap()` on an `Err` value: Authority(NativeBaselineUnknown)
```

`cargo test -j 1 -p fde-host --lib n_2`:

```
test adapter::protocol::tests::n_2_a_native_intent_requires_a_native_stock ... FAILED

---- adapter::protocol::tests::n_2_a_native_intent_requires_a_native_stock stdout ----
thread '…' panicked at crates/fde-host/src/adapter/protocol.rs:729:9:
assertion `left == right` failed: native: true with native_stock: None is refused
  left: Ok(())
 right: Err(Invalid("a native intent must name the native stock it mutates"))

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 22 filtered out
```

The `pt_05` suite was green at that point, which is the review's point: the defect
was reachable only through orders no test pinned.

### 3.2 GREEN (at `d1d0fa5`)

`cargo test -j 1 -p fde-environment-api -p fde-environment -p fde-host` — `EXIT=0`,
**123 passed, 0 failed** (baseline was 114; +9 net = 8 new `#[test]` functions in
`adapter_journal.rs` — the stale-confirm test was renamed and rewritten, not added —
plus 1 new unit test in `fde-host`):

```
fde_environment unit            0 passed, 0 failed
tests/fake_adapter.rs           5 passed, 0 failed
tests/laboratory.rs             5 passed, 0 failed
tests/semantic_graph.rs        12 passed, 0 failed
fde_environment_api unit        7 passed, 0 failed
fde_host unit                  23 passed, 0 failed   (was 22)
tests/adapter_journal.rs       39 passed, 0 failed   (was 31)
tests/adapter_protocol.rs      17 passed, 0 failed
tests/ingress.rs                2 passed, 0 failed
tests/naming.rs                13 passed, 0 failed
doc-tests (three crates)        0 passed, 0 failed
TOTAL: 123 passed, 0 failed
```

The new tests specifically:

```
test n_expiry_growth_a_deferral_spanning_an_expiry_ends_at_the_authentic_total ... ok
test n_stale_growth_a_direct_confirm_while_stale_ends_at_the_authentic_total ... ok
test n_known_growth_a_fresh_report_retires_the_standing_credit ... ok
test n_fault_growth_the_no_sync_retry_ends_at_the_authentic_total ... ok
test n_ingress_a_runtime_stale_state_with_an_absorbed_credit_reloads ... ok
test n_ingress_refuses_a_credit_a_later_known_report_would_have_retired ... ok
test n_gate_precedes_the_baseline_refusal_for_an_unsupported_capability ... ok
test n_gate_precedes_the_baseline_refusal_for_a_requirement_deferral ... ok
test adapter::protocol::tests::n_2_a_native_intent_requires_a_native_stock ... ok
test confirming_while_the_source_is_stale_stores_no_credit ... ok
test result: ok. 25 passed; 0 failed
```

Clippy and fmt:

```
$ cargo clippy -j 1 -p fde-host -p fde-environment -p fde-environment-api \
    --all-targets -- -D warnings
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.76s   (CLIPPY_EXIT=0)

$ cargo fmt --all -- --check
FMT_EXIT=0
```

### 3.3 The values the brief requires to stay

Pinned in the suite and reproduced by the probe crate:

| Order | Value |
|---|---|
| P2 / P2b / P2d / P2i | 12 000 |
| **P2c** pre-effect snapshot re-accepted | **12 000, credit kept** (`delta Some(2000)`) |
| PE1 / PE2 | unchanged |
| PD1 | unchanged |
| all three two-adapter orders | 14 000 |
| N-report-before-confirm | 17 000 |
| N-expiry (synced before resume) | 14 000 |

## 4. Real probe outputs (every N-* order)

From `/tmp/opencode/g17rf-probe-output.txt` (independent crate, pre-fix tree for
contrast in §3.1):

```
pipeline/authority schema = 3 (unchanged; no persisted-shape change)
P2     confirmed=true total_after_credit=Some(12000) reobserve_total=Some(12000) delta=Some(0)
P2c    total=Some(12000) delta=Some(2000) state=Known{10000:}
N-expiry resumed_confirmations=1 total=Some(14000) delta=Some(2000) journal_baseline=Some(12000)
N-expiry-growth deferred=true journal_baseline=Some(10000) at12=Stale{last:10000:} resumed_confirmations=1 pre_report_total=None confirm_delta=Some(0) after_17k_report=Some(17000) after_3_more_reports=Some(17000) authentic=Some(17000)
N-stale-growth confirm_delta=Some(0) after_17k_report=Some(17000) authentic=Some(17000)
N-known-growth confirm_delta=Some(2000) after_17k_report=Some(17000) delta_after=Some(0) authentic=Some(17000)
N-report-before-confirm total=Some(17000) delta=Some(0)
N-fault-growth resumed_confirmations=1 after_resume=Some(12000) resume_delta=Some(2000) after_14k_report=Some(14000) authentic=Some(14000)
N-stale-credit confirm_delta=Some(0) after_12k_report=Some(12000) final_delta=Some(0)
N-two-adapters(a) A_credit_then_report_retires=Ok B_confirm=true total=Some(14000) delta=Some(2000) authentic=Some(14000)
N-two-adapters(b) total=Some(14000) delta=Some(4000) authentic=Some(14000)
N-two-adapters(c) total=Some(14000) delta=Some(0) authentic=Some(14000)
N-refusal 2->Err(Authority(NativeBaselineUnknown)) journal=0 apply_calls=0 | 3->Err(Authority(NativeBaselineUnknown)) journal=0 apply_calls=0 | 4->Err(Authority(NativeBaselineUnknown)) journal=0 apply_calls=0
N-resume first=Err(Authority(NativeBaselineUnknown)) journal_state=requested attempts=0 apply_calls=0 recovered_confirmations=1 total=Some(11000)
N-ingress before_stale state=Known{10000:} total=Some(12000) delta=Some(2000) | after_stale_report state=Stale{last:12000:} total=None delta=Some(0) | reload=Ok
N-ingress divergent_stale state=Stale{11500:} delta=Some(2000) reload=Ok
N-precedence unsupported_no_baseline: Ok("Rejected(\"capability is unsupported\")") journal_len=1 apply_calls=0
N-precedence requirement_gated_no_baseline: Ok("Deferred(\"requirement observation is unknown\")") journal_len=1 apply_calls=0
N-2 native_no_stock=Err(NativeStockRequired) virtual_no_stock=Ok(())
```

Every order that previously over-counted now ends at the authentic total:

| Order | Before (`434eb1c`) | Now |
|---|---|---|
| N-expiry-growth | 19 000 vs 17 000 (permanent) | **17 000** |
| N-stale-growth | 19 000 vs 17 000 (permanent) | **17 000** |
| N-known-growth | 19 000 vs 17 000 (permanent) | **17 000** |
| N-fault-growth | 16 000 vs 14 000 (permanent) | **14 000** |
| N-ingress (runtime stale) | `Err(NativeCreditMismatch)` | **`Ok`** |
| N-precedence (unsupported) | `Err(NativeBaselineUnknown)`, journal 0 | **`Rejected`, journal 1** |
| N-precedence (requirement) | `Err(NativeBaselineUnknown)`, journal 0 | **`Deferred`, journal 1** |

## 5. Changed files

| File | Change |
|---|---|
| `crates/fde-host/src/adapter/authority.rs` | Retirement rules (equality + freshness, `Known` and `Stale`), stale no-credit, `can_credit_now`, module/`observe`/`NativeCreditV1`/`credit_confirmed_effect` rustdocs. |
| `crates/fde-host/src/adapter/pipeline.rs` | `can_credit_now` in `confirm_effect`; gate-before-baseline in `submit_effect`/`plan_and_request`; `recorded_native_baseline`; `plan_and_request` journals `Reject`/`Defer`; ingress freshness refusal; `native_authority_baseline` rustdoc. |
| `crates/fde-host/src/adapter/journal.rs` | `record_attempt` and `native_authority_baseline` rustdocs (N-1/F-3R). |
| `crates/fde-host/src/adapter/protocol.rs` | `AdapterFaultV1::NativeStockRequired` + validation + `Display`; unit fixture and N-2 test. |
| `crates/fde-host/tests/adapter_journal.rs` | 7 new tests; the stale-confirm test rewritten to the decision; native sites opt in explicitly. |
| `crates/fde-host/tests/adapter_protocol.rs` | Protected-native test uses `native_action`. |
| `crates/fde-host/tests/support/mod.rs` | Virtual `intent()` + `native_action()`. |
| `crates/fde-environment/tests/fake_adapter.rs` | Fixture virtual by default; `pt_02` scope expectation documented; native-credit test opts in. |
| `WORKER_REPORT.md` | This file, untracked. |

No `Cargo.toml`/`Cargo.lock`, `AGENTS.md`, `IMPLEMENTATION.md` or `docs/` edit.

## 6. Conflict with an existing assertion (declared, not silent)

`confirming_while_the_source_is_stale_keeps_the_credit_until_a_report_absorbs_it`
asserted `!confirmed.is_empty()` — "the confirmed delta stands in while the game has
not re-reported". That assertion *encoded the defect F-1R is about*: if the game's
own economy moved during the expiry gap, that standing credit was never retired and
the total was permanently `+delta`. It is not compatible with the coordinator's
decision (no credit while stale), so per the brief I am declaring it rather than
changing it silently. The test was rewritten as
`confirming_while_the_source_is_stale_stores_no_credit`, which keeps every other
assertion (confirmed, journaled, `total() == None`, `Stale`, first fresh report
12 000) and asserts the new no-credit rule. The divergent orders it failed to cover
are now pinned by the four `n_*_growth` tests and the fault-growth test.

Its sibling `an_expired_observation_is_a_usable_native_baseline` (P2i) is untouched
and still passes: a stale quantity remains a usable *baseline*.

## 7. Process note (needed for auditability)

At 14:59 local, after the suite had been green, all four
`crates/fde-host/src/adapter/*.rs` files were reverted to their pre-fix bytes and my
source changes were found in `git stash stash@{0}` labelled `red-capture-g17r4`,
which I did not create. No process of mine runs `git stash`. I recovered them with
`git stash apply`, re-ran the suite, clippy and fmt (all green), committed as
`d1d0fa5`, then `git stash drop`. The coordinator should treat any later
`crates/fde-host/src/adapter/*.rs` content that lacks `can_credit_now`,
`NativeStockRequired` or the `retain(… confirmed_at >= observed_at)` line as a lost
working tree rather than a revert by this worker.

## 8. Known gaps

1. **`plan_and_request` now journals a `Reject`/`Defer` and still returns
   `PipelineError::Invalid`.** That keeps the old signature and the error text, but
   a caller can no longer tell a journaled verdict from a bare validation failure by
   the error type alone; the journal entry is the record. A richer
   `PipelineError::Gated { decision }` would be cleaner and is a separate contract
   change.
2. **A gated native request can carry `native_authority_baseline: null`** until its
   first dispatch attempt. Ingress accepts `null` for an unattempted entry (that is
   what F-3R requires) and refuses it for a `Confirmed` credit, so no credit can be
   forged through it. A reviewer may still want `null` legal only for
   `Requested`/`Deferred`/`Rejected` states to be enforced explicitly in
   `validate_state`; I did not tighten beyond the credit path to avoid refusing
   documents the fixed runtime legitimately writes.
3. **Freshness retirement is per credit, equality retirement is per source.** When a
   report arrives after one credit's `confirmed_at` but before another's, only the
   older one is retired; the survivor still participates in the total. That is
   intentional (each credit has its own evidence) but means `confirmed_delta` can
   be partially retired.
4. **`Stale` never retires on freshness.** A stale report preserves the value's
   original `observed_at`, so using it for tick order would compare an old
   observation against `confirmed_at` and could retire prematurely. Only equality
   applies. A reviewer re-deriving the rule should not expect stale ticks to matter.
5. **The probe crate's pre-fix contrast in §3/§4 comes from the RED captures and the
   review's own table**, not from a re-run of the probe against `434eb1c`; the probe
   was executed on the fixed tree. The RED numbers for 19 000/16 000 match both the
   review and my RED test failures.
6. **`crates/fde-host/tests/support/mod.rs` still duplicates `FakeAdapterV1`**
   (pre-existing structural note, unchanged).
7. **The gate ledger (`docs/progress/g17-ledger.md`) is not updated** — `docs/` is
   out of scope for this worker; that is the coordinator's.
8. **PT-10 remains the separately recorded UI-evidence gap**; not touched here.

Agent completion is not coordinator acceptance.
