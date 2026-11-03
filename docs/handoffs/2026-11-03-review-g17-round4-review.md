VERDICT: PASS

# WORKER REPORT — G17 round-4 review (post-round 4 re-review)

Worktree: `/home/ai-debian/orca/workspaces/fde/g17-round4-review`
HEAD reviewed: `1707429` (merge commit `44d1052` / fix commit `d1d0fa5`).
Scope: read-only adversarial review; no tracked file was modified, no commit was made.

Independent probe crate: `/tmp/opencode/g17r4` (path dependencies on `fde-host`, `fde-types`,
`fde-environment-api`, `fde-environment`). Probes: `src/main.rs` (historical §2, round-4 N-*,
and adversarial attack suite), `src/bin/pd2.rs` (public method check).

---

## 1. Executive Summary

Round 4 (`d1d0fa5`, merged `44d1052`) definitively closes findings **F-1R (High)**,
**F-2R (Low)**, **F-3R (Low)**, **N-1 (Note)**, and **N-2 (Note)**:

1. **F-1R (Double counting via stale baseline / unretired credits):**
   - Confirmation while the held state is `Stale` now stores no credit at all
     (`can_credit_now` is checked before confirmation; `credit_confirmed_effect` refuses
     stale sources).
   - Credit retirement is extended with a one-directional freshness check: a fresh `Known`
     report observed strictly after a credit's `confirmed_at` (`observed_at > confirmed_at`)
     retires that credit.
   - Together, these prevent both stale-growth double counting (17 000 authentic vs previous
     19 000) and fault-deferral no-sync double counting (14 000 authentic vs previous 16 000).
2. **F-2R (Ingress reload denial of runtime stale state):**
   - `NativeAuthorityV1::observe` now clears credits for a `Stale { last }` report when
     `last == held + credits`, mirroring the `Known` equality rule. Ingress validation
     no longer encounters an unabsorbed credit that matches persisted state. Exported
     runtime stale documents reload cleanly (`Ok`).
3. **F-3R (Gate precedence before baseline refusal):**
   - `submit_effect` and `plan_and_request` evaluate `gate_effect` *before* the baseline check.
     Unsupported capabilities record `Rejected` with `journal_len == 1`. Unknown requirements
     record `Deferred` with `journal_len == 1`. Infallible `recorded_native_baseline` records
     available held state without aborting. A deferred native intent with no initial baseline
     recovers and confirms once the source becomes observable.
4. **N-1 (N-08 Characterization):**
   - Both N-08 branches are pinned by tests: reported-growth (absorption) and no-sync
     (freshness retirement). Rustdocs explicitly distinguish absorption from retirement.
5. **N-2 (Protocol validation for native stock):**
   - `EffectIntentV1::validate` returns `AdapterFaultV1::NativeStockRequired` when
     `native: true` has `native_stock: None`.

Adversarial testing against the retirement rules (same-tick observations, multi-credit sources,
interleaved adapters, crash recovery, stale-then-known reports, forged observation timestamps,
and journal terminality) revealed no reachable over-count or non-self-healing under-count.

---

## 2. Per-Probe Table (Re-derived at HEAD `1707429`)

Native stock 10 000, native effect +2 000 unless stated; `total` is `authority().total(1, 7)`.

| Probe | Real output at HEAD (`1707429`) | Expected | Status |
|---|---|---|---|
| **P2** post-confirm re-observation | `confirmed total_after_credit=Some(12000) total_after_reobserve=Some(12000) confirmed_delta=Some(0)` | 12 000 | **PASS** |
| **P2b** post-effect observation before confirm | `confirmed total=Some(12000) confirmed_delta=Some(0)` | 12 000 | **PASS** |
| **P2c** pre-effect snapshot re-accepted | `total=Some(12000) confirmed_delta=Some(2000)` | 12 000, credit kept | **PASS** |
| **P2d** crash recovery | `resume_confirmations=1 total=Some(12000) confirmed_delta=Some(0)` | 12 000 | **PASS** |
| **P2e** no baseline (plan + dispatch) | `plan_and_request=Authority(NativeBaselineUnknown) dispatch_after=Journal(UnknownEffect("fx")) apply_calls=0 journal_len=0` | typed refusal before application | **PASS** |
| **P2e** no baseline (`submit_effect`) | `submit_effect=Authority(NativeBaselineUnknown) apply_calls=0 journal_len=0` | typed refusal | **PASS** |
| **P2e** refusal released when observable | after observing 9 000: `submit_effect=Ok total=Some(11000) apply_calls=1` | accepted, 9 000 + 2 000 | **PASS** |
| **P2h** never observed | `plan_and_request=Authority(NativeBaselineUnknown) journal=0 apply_calls=0` | typed refusal, no `Applied` limbo | **PASS** |
| **P2i** stale baseline | `state=Stale { last: Quantity(10000) } confirm=confirmed total=Some(12000) confirmed_delta=Some(0)` | 12 000 | **PASS** |
| **P2f** fault deferral spanning reported obs | `first=deferred apply_calls=2 resumed_confirmations=1 total=Some(12000) delta=Some(0); after 14000 total=Some(14000)` | 14 000 | **PASS (N-08)** |
| **P2g** gate deferral | `first=deferred resumed_confirmations=1 total=Some(14000) delta=Some(2000)` | 14 000 | **PASS** |
| **PD1** redelivery after absorption | `submit=confirmed confirm=confirmed submit2=confirmed total=Some(12000) delta=Some(0) apply_calls=1` | no re-credit/re-apply | **PASS** |
| **PD2** public `credit_confirmed_effect` | compile of `/tmp/opencode/g17r4/src/bin/pd2.rs`: `error[E0599]: no method named credit_confirmed_effect found for struct AdapterPipelineV1` | method gone from pipeline | **PASS** |
| **PE1** double confirmation | `first=confirmed second=confirmed total=Some(12000) delta=Some(2000)` | idempotent | **PASS** |
| **PE2** confirmation after divergence | `first=divergent second=divergent total=Some(10000) delta=Some(0)` | no credit | **PASS** |
| **PG1/PG2** two max credits on one source | `refused at ingress: "Authority(Overflow)"` | typed refusal, no panic | **PASS** |
| **PG1** one max credit | `total=Some(4611686018427397904) confirmed_delta=Some(4611686018427387904)` | accepted, checked | **PASS** |
| **P10a** forged credit, no journal entry | `reload="NativeCreditMismatch { effect_id: \"forged-effect\" }"` | refused | **PASS** |
| **P10b** forged credit delta | `reload="NativeCreditMismatch { effect_id: \"fx-native\" }"` | refused | **PASS** |
| **P10c** credit confirmed in future | `reload="NativeCreditMismatch { effect_id: \"fx-native\" }"` | refused | **PASS** |
| **P10d** journal-consistent absorbed credit (Known) | `reload="NativeCreditMismatch { effect_id: \"fx-native\" }"` | refused | **PASS** |
| **P10d'** same, `Stale { last: 12000 }` held | `reload="NativeCreditMismatch { effect_id: \"fx-native\" }"` | refused | **PASS** |
| **P10e** credit whose journal entry has no baseline | `reload="NativeCreditMismatch { effect_id: \"fx-native\" }"` | refused | **PASS** |
| **P6** genuine schema-1 journal | `Err(UnsupportedSchema(1))` | `UnsupportedSchema(1)` | **PASS** |
| **P6b** genuine schema-1 pipeline (v1 journal body) | `Err(UnsupportedSchema(1))` | `UnsupportedSchema(1)` | **PASS** |
| **P6c/P6e** schema 2 / embedded v1 journal | `Err(UnsupportedSchema(2))` / `Err(Journal(UnsupportedSchema(1)))` | typed skew | **PASS** |
| **P7** future / over-confidence requirement | `Environment(FutureObservation)` / `Environment(ConfidenceOutOfRange)` | refused | **PASS** |
| **P7** same through `validated_at` / `accept_environment` | `Err(ConfidenceOutOfRange)` / `Err(Environment(ConfidenceOutOfRange))` | refused consistently | **PASS** |
| **P7** forged future availability at restore | `Err(Environment(FutureObservation))` | refused | **PASS** |
| **P7** persisted availability with unknown field | `Err(Invalid("invalid type: map, expected unit ..."))` | refused | **PASS** |
| **P9** receipt / verification schema 99 | `Err(Invalid("unknown field ..."))` | refused | **PASS** |

### Section 3 N-* Probes Re-derived at HEAD

| Probe | Order / Scenario | Real output at HEAD | Status |
|---|---|---|---|
| **N-expiry** | Gate deferral spanning expiry, synced before resume | `resumed_confirmations=1 total=Some(14000) delta=Some(2000) journal_baseline=Some(12000)` | **PASS** |
| **N-expiry-growth** | Gate deferral spanning expiry, growth NOT synced before resume | `deferred=true journal_baseline=Some(10000) resumed_confirmations=1 pre_report_total=None confirm_delta=Some(0) after_17k_report=Some(17000) after_3_more_reports=Some(17000) authentic=Some(17000)` | **PASS (F-1R Closed)** |
| **N-stale-growth** | Direct confirm while stale, then fresh 17 000 report | `confirm_delta=Some(0) after_17k_report=Some(17000) delta_after=Some(0) authentic=Some(17000)` | **PASS (F-1R Closed)** |
| **N-known-growth** | Fresh Known baseline, unsynced growth to 15k, +2k fx, 17k report | `confirm_delta=Some(2000) after_17k_report=Some(17000) delta_after=Some(0) authentic=Some(17000)` | **PASS (F-1R Closed)** |
| **N-report-before-confirm** | Control: report 17k arrives before confirm | `total=Some(17000) delta=Some(0)` | **PASS** |
| **N-fault-growth** | N-08 fault deferral, unsynced game growth to 12k, +2k retry, 14k report | `resumed_confirmations=1 after_resume=Some(12000) resume_delta=Some(2000) after_14k_report=Some(14000) authentic=Some(14000)` | **PASS (F-1R Closed)** |
| **N-stale-credit** | Confirm while stale (stores no credit), then 12k report | `confirm_delta=Some(0) after_12k_report=Some(12000) final_delta=Some(0)` | **PASS** |
| **N-two-adapters(a)** | A confirms + 12k report retires A, B dispatch refreshes base to 12k, B confirms | `A_credit_then_report_retires=Ok B_confirm=true total=Some(14000) delta=Some(2000) authentic=Some(14000)` | **PASS** |
| **N-two-adapters(b)** | Both confirm before any report | `total=Some(14000) delta=Some(4000) authentic=Some(14000)` | **PASS** |
| **N-two-adapters(c)** | Both apply, 14k report, then both confirm | `total=Some(14000) delta=Some(0) authentic=Some(14000)` | **PASS** |
| **N-refusal** | Unknown / Unsupported / TemporarilyUnavailable source | `state=unknown submit=Authority(NativeBaselineUnknown) apply_calls=0 journal_len=0` (same for unsupported, temporarily_unavailable) | **PASS** |
| **N-resume** | Resume while source temporarily unavailable | `first=Authority(NativeBaselineUnknown) journal_state=requested attempts=0 apply_calls=0; recovered_confirmations=1 total=Some(11000)` | **PASS** |
| **N-ingress (runtime stale)** | Reload runtime stale state where held quantity equals baseline + delta | `before_stale state=Known { quantity: Quantity(10000) } total=Some(12000) delta=Some(2000) \| after_stale_report state=Stale { last: Quantity(12000) } total=None delta=Some(0) \| reload=Ok` | **PASS (F-2R Closed)** |
| **N-ingress (divergent stale)** | Reload divergent stale state | `divergent_stale state=Stale { last: Quantity(11500) } delta=Some(2000) reload=Ok` | **PASS** |
| **N-ingress (forged retirement)** | Ingress refuses credit that later Known report would have retired | `reload="NativeCreditMismatch { effect_id: \"fx-native\" }"` | **PASS** |
| **N-precedence (unsupported)** | Unsupported capability without baseline | `Ok("Rejected(\"capability is unsupported\")") journal_len=1 apply_calls=0` | **PASS (F-3R Closed)** |
| **N-precedence (gated req)** | Requirement-gated intent without baseline | `Ok("Deferred(\"requirement observation is unknown\")") journal_len=1 apply_calls=0` | **PASS (F-3R Closed)** |
| **N-2** | Native intent without `native_stock` vs virtual intent | `native_no_stock=Err(NativeStockRequired) virtual_no_stock=Ok(())` | **PASS (N-2 Closed)** |

---

## 3. Adversarial Attacks on the New Retirement Rule

We attempted to induce permanent over-counting or non-self-healing under-counting across all boundary conditions:

| Attack Scenario | Execution & Probe Mechanism | Real Output | Verdict |
|---|---|---|---|
| **A1. Same-tick observation (`observed_at == confirmed_at`)** | (a) Pre-effect snapshot (10 000) re-accepted at tick 10.<br>(b) Exact equality report (12 000) at tick 10.<br>(c) Divergent report (13 000) at tick 10, then tick 11 fresh report. | (a) `total=Some(12000) delta=Some(2000)` (P2c credit kept).<br>(b) `total=Some(12000) delta=Some(0)` (equality retirement fires).<br>(c) `total=Some(13000) delta=Some(0)` (equality/freshness clears; at tick 11 `observed_at > confirmed_at` retires credit). | **SOUND** — No over-count. Pre-effect re-acceptance keeps credit; post-effect report clears it. |
| **A2. Two credits with different `confirmed_at` on one source** | Fx1 confirmed at 10 (+2 000), Fx2 confirmed at 12 (+1 000).<br>Report at 11 (between credits) observed at 11 (12 500).<br>Report at 13 (after both credits) observed at 13 (13 500). | After Fx1+Fx2: `total=Some(13000) delta=Some(3000)`.<br>After report at 11: `total=Some(13500) delta=Some(1000)` (Fx1 retired, Fx2 kept).<br>After report at 13: `total=Some(13500) delta=Some(0)` (Fx2 retired). | **SOUND** — Per-credit retirement correctly decouples older absorbed deltas from pending newer deltas. |
| **A3. Interleaved adapters with different confirmation ticks** | Adapter 1 confirms at 10 (+2 000), Adapter 2 confirms at 11 (+3 000).<br>Report at 11 (12 000).<br>Report at 12 (15 000). | At 11 before report: `total=Some(15000) delta=Some(5000)`.<br>After report at 11: `total=Some(15000) delta=Some(3000)` (A1 retired).<br>After report at 12: `total=Some(15000) delta=Some(0)` (A2 retired). | **SOUND** — Interleaved adapter credits retire independently without cross-adapter interference. |
| **A4. Crash and reload between confirmation and next report** | Pipeline confirmed effect at 10 (+2 000 credit), serialized to JSON, restored at 10, then received fresh report at 12. | Reloaded at 10: `total=Some(12000) delta=Some(2000)`.<br>After report at 12: `total=Some(12000) delta=Some(0)`. | **SOUND** — `confirmed_at` survives serialization; fresh report after reload retires credit properly. |
| **A5. Stale report followed by Known report** | Fx confirmed at 10 (+2 000 credit).<br>At tick 12, stale report arrives (`last: 10 500, observed_at: 0`).<br>At tick 14, fresh Known report arrives (`value: 12 500, observed_at: 13`). | After stale report at 12: `total=None delta=Some(2000) state=Stale`.<br>After fresh Known at 14: `total=Some(12500) delta=Some(0) state=Known`. | **SOUND** — Stale report does not prematurely retire credit; later fresh Known report retires credit cleanly. |
| **A6. Forged `observed_at` in persisted environment** | (a) Persisted environment has `observed_at == 15 > tick 10`.<br>(b) Persisted environment has `observed_at == 11 > confirmed_at 10` at tick 11 with credit still present. | (a) `reload=Environment(FutureObservation)`.<br>(b) `reload=NativeCreditMismatch { effect_id: "fx" }`. | **SOUND** — Ingress rejects future observations and refuses unretired credits that post-date the observation tick. |
| **A7. Ingress round-trip of runtime-produced states** | Round-trip tests for 5 legitimate runtime states:<br>1. Known with standing credit.<br>2. Stale confirmed (no credit).<br>3. Known with credit aged into Stale.<br>4. Stale report equal to held + credits.<br>5. Deferred native entry with null baseline. | 1. `reload=Ok`<br>2. `reload=Ok`<br>3. `reload=Ok`<br>4. `reload=Ok`<br>5. `reload=Ok` | **SOUND** — No false-positive ingress refusals for any runtime-produced state. |
| **A8. Stale no-credit path journal terminality** | Confirming native intent while source is `Stale` stores no credit. Check whether journal entry reaches terminal `Confirmed`, whether receipts exist, and whether redelivery or resume causes duplicate application. | Entry state: `state=confirmed, is_terminal=true`.<br>`apply_calls=1`.<br>`resume`: `confirmations=0, apply_calls=1`.<br>Redelivery: `res=confirmed, apply_calls=1`. | **SOUND** — Effect is fully confirmed in journal, idempotent, and cannot stall in non-terminal state. |

---

## 4. Evaluation of N-2 and Test Integrity

### 4.1 N-2 Scope Adjustment Evaluation
`EffectIntentV1::validate` now returns `AdapterFaultV1::NativeStockRequired` when `native == true` and `native_stock.is_none()`.

- **Justification:** Previously, an intent could declare `native: true` without naming a `native_stock`. Such an intent was executed, but because `pipeline.native_authority_baseline` and `authority.credit_confirmed_effect` require `intent.native_stock`, it bypassed all baseline capturing, credit accounting, and authority reconciliation. It was applied as a native effect but treated as uncredited ghost production.
- **Fixture edits in `tests/support/mod.rs` and `fake_adapter.rs`:** In earlier tests, `intent()` defaulted to `native: true` with `native_stock: None`. This was inaccurate: the laboratory and semantic-graph scenarios publish no stock observations at all, and their resources (fuel, patrol slots) are virtual/institutional mechanics (doc 14 §6). Switching default fixtures to `native: false` with explicit opt-in (`native_action` / `request.native = true` + `native_stock = Some(...)`) makes the tests faithful to the protocol contract.
- **Lost coverage check:** Every native test path (stock credit accounting, idempotency, baseline locking, gate deferrals, divergence, and protected target handling) has explicit tests specifying `native_stock`:
  - `native_stock_credit_uses_the_confirmed_effect_once` in `fake_adapter.rs`
  - `protected_native_targets_are_rejected_while_authoritative_death_survives` in `adapter_protocol.rs`
  - Over 15 comprehensive tests in `adapter_journal.rs`.
  No native path lost test coverage.

### 4.2 Test Integrity Check
Comparison between `d1d0fa5^` and `d1d0fa5`:
- `confirming_while_the_source_is_stale_keeps_the_credit_until_a_report_absorbs_it` was renamed to `confirming_while_the_source_is_stale_stores_no_credit`. The assertion was changed from `!confirmed.is_empty()` to `confirmed.is_empty()`. This directly reflects the user-approved binding rule: *"Confirming while the held source is Stale stores no credit."*
- An additional assertion was added ensuring `pipeline.journal().entry("fx-native").unwrap().state.label() == "confirmed"`.
- All other tests were strictly preserved or strengthened with new test cases. No test assertion was weakened.

---

## 5. Regression Suite Outputs

All commands run cleanly against HEAD (`1707429`) with zero warnings and zero failures:

### 5.1 Cargo Test
```
$ CARGO_TARGET_DIR=/home/ai-debian/projects/fde/target CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_DEV_INCREMENTAL=false cargo test -j 1 -p fde-environment-api -p fde-environment -p fde-host
     Running unittests src/lib.rs (fde_environment): 0 passed, 0 failed
     Running tests/fake_adapter.rs: 5 passed, 0 failed
     Running tests/laboratory.rs: 5 passed, 0 failed
     Running tests/semantic_graph.rs: 12 passed, 0 failed
     Running unittests src/lib.rs (fde_environment_api): 7 passed, 0 failed
     Running unittests src/lib.rs (fde_host): 23 passed, 0 failed
     Running tests/adapter_journal.rs: 39 passed, 0 failed
     Running tests/adapter_protocol.rs: 17 passed, 0 failed
     Running tests/ingress.rs: 2 passed, 0 failed
     Running tests/naming.rs: 13 passed, 0 failed
     Doc-tests: 0 passed, 0 failed
TOTAL: 123 passed, 0 failed (EXIT 0)
```

### 5.2 Cargo Clippy
```
$ CARGO_TARGET_DIR=/home/ai-debian/projects/fde/target CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_DEV_INCREMENTAL=false cargo clippy -j 1 -p fde-host -p fde-environment -p fde-environment-api --all-targets -- -D warnings
Finished `dev` profile [unoptimized] target(s) in 12.83s (EXIT 0)
```

### 5.3 Cargo Fmt
```
$ cargo fmt --all -- --check
(No diff, EXIT 0)
```

---

## 6. Findings and Remaining Gaps

### Findings
**None.** All prior findings (F-1R, F-2R, F-3R, N-1, N-2) are fully resolved. Adversarial attacks produced no new defects, regressions, or bypasses.

### Remaining Notes for Coordinator
1. **PT-10 Gap:** PT-10 remains recorded in `docs/progress/g17-ledger.md` as an unresolved UI-evidence gap. We verified that no test in `crates/` incorrectly claims PT-10; `crates/fde-host/tests/adapter_protocol.rs:694` explicitly comments that read-only pipeline inspection is inert and is *not* PT-10.
2. **`support/mod.rs` duplication:** `crates/fde-host/tests/support/mod.rs` still contains an in-tree test adapter double alongside `fde-environment::tests::fake_adapter`. This remains a known structural note from earlier rounds.

Agent completion is not coordinator acceptance.
