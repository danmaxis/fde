VERDICT: FINDINGS

# WORKER REPORT — G17 final re-review (round 2 fixes)

Worktree: `/home/ai-debian/orca/workspaces/fde/g17-rereview-2`
HEAD reviewed: `18bfe51` (fix commit `6cefef7`, merged `a60b3c9`; archived report `18bfe51`)
Scope: read-only. The only file added to the worktree is this untracked `WORKER_REPORT.md`;
`git status --short` is otherwise empty. Probes live outside the repo in
`/tmp/opencode/g17rr2/probe` (path dependencies on `fde-host`, `fde-types`,
`fde-environment-api`, own `src/main.rs`, no repo edit). Full capture:
`/tmp/opencode/g17rr2/probe-final.txt`; test log `/tmp/opencode/g17rr2/test.log`.

The round-2 fix is a real, well-targeted correction: F-01's *named* orders (P2/P2b/P2c/P2d) now
return 12 000, N-01's "credit with no matching journal entry" is refused, N-02..N-05 are closed,
and every new test asserts the strong value. It is **not** complete: the confirm-time rule still
credits when no `Known` pre-effect baseline was captured — which happens on the ordinary
"observation expired before the effect request" path — and that double count is permanent. A
journal-consistent forged credit and two smaller new-surface gaps also remain.

## 1. Re-review probes re-derived at HEAD

Probe crate run with `cargo run` (`/tmp/opencode/g17rr2/probe`), tick/stock/delta identical to
the archived re-review: native stock 10 000, native effect +2 000, pipeline tick 10.

| Probe | Real output at HEAD (`18bfe51`) | Expected | Status |
|---|---|---|---|
| **P2** post-confirm re-observation | `total_after_credit=Some(12000)`; `total_after_reobserve=Some(12000)`; `confirmed_delta=0` | 12 000 | **PASS** |
| **P2b** post-effect observation before confirmation (split API) | `confirm=confirmed total=Some(12000) confirmed_delta=0` | 12 000 | **PASS** |
| **P2c** pre-effect snapshot re-accepted at the confirmation tick | `total=Some(12000) confirmed_delta=2000` | 12 000, credit kept | **PASS** |
| **P2d** crash recovery with persisted post-effect environment | `resume_confirmations=1 total=Some(12000) confirmed_delta=0` | 12 000 | **PASS** |
| **P10a** forged credit, no journal entry | `Err(NativeCreditMismatch { effect_id: "forged-effect" })` | refused | **PASS** |
| **P10b** forged credit delta | `Err(NativeCreditMismatch { effect_id: "fx-native" })` | refused | **PASS** |
| **P10c** credit confirmed in the future | `Err(NativeCreditMismatch { effect_id: "fx-native" })` | refused | **PASS** |
| **P7** future requirement observation at `set_requirement_availability` | `Err(Environment(FutureObservation))` | refused | **PASS** |
| **P7** over-confidence (5000) | `Err(Environment(ConfidenceOutOfRange))` | refused | **PASS** |
| **P7** same availability through `EnvironmentSnapshot::validated_at` / `accept_environment` | `Err(ConfidenceOutOfRange)` / `Err(Environment(ConfidenceOutOfRange))` | refused, same rule | **PASS** |
| **P7** forged future requirement availability at restore | `Err(Environment(FutureObservation))` | refused | **PASS** |
| **P7** persisted availability with an unknown field | `Err(Invalid("invalid type: map, expected unit ..."))` | refused | **PASS** |
| **P6** genuine schema-1 journal (entries without `adapter_id`, `schema_version 1`) | `Err(UnsupportedSchema(1))` | `UnsupportedSchema(1)` | **PASS** |
| **P6b** genuine schema-1 pipeline (v1 journal body embedded) | `Err(UnsupportedSchema(1))` | `UnsupportedSchema(1)` | **PASS** |
| **P6c** schema 2 pipeline (round-1 fix) | `Err(UnsupportedSchema(2))` | typed skew | **PASS** |
| **P6e** v3 pipeline with an embedded schema-1 journal | `Err(Journal(UnsupportedSchema(1)))` | typed skew | **PASS** |
| **P9** persisted receipt `schema_version 99` | `Err(Invalid("unsupported receipt schema version 99"))` | refused | **PASS** |
| **P9** persisted verification `schema_version 99` | `Err(Invalid("unsupported schema 99"))` | refused | **PASS** |

Totals are 12 000 in P2, P2b, P2c and P2d, as the brief requires. The four probes the archived
re-review used to prove F-01 was open now behave correctly.

## 2. The next order permutation — F-01 is still not closed for a missing/expired baseline

Confirmation decides by `should_credit = match (entry.native_authority_baseline, held)` with the
important branch `(None, _) => true` (`pipeline.rs:1132-1139`). The baseline comes from
`NativeAuthorityV1::known_quantity`, which returns `None` for `Stale { last }`
(`authority.rs:140-149`). Two consequences, both reachable through the public API:

*(a) No baseline yet, but an authoritative post-effect observation before confirmation*

```
P2e(no-baseline) confirm=confirmed total=Some(14000) confirmed_delta=2000 (authoritative 12000)
P2e(no-baseline) after two more authoritative 12000 reports: total=Some(14000) confirmed_delta=2000
```

Order: register adapter → `plan_and_request` → `dispatch` (the effect mutates the game) →
`accept_environment(post-effect 12 000)` → `confirm`. The host simply had not synced that stock
before it applied the effect. The credit is added on top of the game's own post-effect report and
the observation rule can never retire it: `previous_total = 12 000 + 2 000 = 14 000 ≠ 12 000`, so
`total()` stays 14 000 for as long as the game's stock is the true 12 000 — i.e. permanently.
This is exactly PT-05 ("se o jogo fornece uma produção de 10, FDE não adiciona outros 10 pela mesma
fonte"). `pt_05_native_production_is_never_counted_twice` passes because it only covers
`credit_fde_production` refusal and intent redelivery, never this order.

*(b) The ordinary expired-observation path triggers the same branch*

```
P2i(stale baseline) authority state = Stale { last: Quantity(10000) }
P2i(stale baseline) confirm=confirmed total=Some(14000) confirmed_delta=2000 (authoritative 12000)
```

Order: observe 10 000 with `expires_at 10`, `advance_to(12)` (the value is now `Stale { last:
10 000 }`), `plan_and_request` → `dispatch` → `accept_environment(post-effect 12 000)` → `confirm`.
The pipeline *does* hold the pre-effect quantity (10 000) in `Stale.last`; the observation rule
already uses `Stale.last` as the reported quantity (`authority.rs:120-122`) and the fix report §5.3
says "Stale { last } keeps the last quantity, so the consistency rule still works across expiry".
The baseline capture does not follow that rule, so this is not an unavoidable information gap: it
is an internal inconsistency between the two halves of the same reconciliation, and it needs no
adversarial host behaviour — only an observation that expires before the effect request.

*(c) Same branch, liveness variant*

```
P2h(never-observed) confirm = Err("Authority(UnknownSource)") journal=applied
```

With no baseline and no `Known` held quantity, `should_credit` is `true` and
`credit_confirmed_effect` fails because the state is `Absent`/`Unknown`; `confirm` returns
`Err(PipelineError::Authority(..))`, the journal stays `Applied`, and `resume`/`submit_effect`
will keep failing at the same point until the host observes the stock. An applied native effect is
therefore not confirmable (and its receipt never settles) in the same missing-baseline branch.

`(Some(baseline), None) => false` is correct and does not have this problem: a `Some` baseline with
a non-`Known` held quantity confirms with no credit.

## 3. Other order permutations tried

| Probe | Order | Real output | Verdict |
|---|---|---|---|
| **PD1** redelivery after absorption | confirm +2 000, observe 12 000 (credit retired), then `submit_effect` again, `confirm` again, `submit_effect` again | `submit=confirmed confirm=confirmed submit2=confirmed total=Some(12000) confirmed_delta=0 apply_calls=1` | **PASS** — no re-credit, no re-apply |
| **PE1** double confirmation | `submit_effect`, then `confirm` twice | `first=confirmed second=confirmed total=Some(12000) delta=2000` | **PASS** |
| **PE2** confirmation after a divergent outcome | `plan_and_request` → `dispatch` → divergent verification → `confirm` twice | `first=divergent second=divergent total=Some(10000) delta=0` | **PASS** — no credit, no state change |
| **P2g** control: gate deferral spanning an observation | requirement `Unknown` at request; game grows to 12 000; requirement satisfied; resume applies +2 000 | `resumed_confirmations=1 total=Some(14000) confirmed_delta=2000` | **PASS** — the first-attempt baseline is correct for *gate* deferrals |
| **P2f** fault deferral spanning an observation | first `apply` fails `Unavailable` (nothing mutated), game grows 10 000 → 12 000, resume applies +2 000 | `first=deferred apply_calls=2 resumed_confirmations=1 total=Some(12000) confirmed_delta=0` (authentic stock after the apply = 14 000) | **NOTE (N-08)** — the delta is absorbed although the game never received it; self-heals on the next 14 000 report, but the fix report's "the first attempt is the true last pre-effect moment" only holds when the attempt did not happen (gate) or mutated (absorption is then correct) |
| **PG1/PG2** two maximum-size credits on one source, ingested from a persisted document | two `Confirmed` native effects of `MAX_EFFECT_AMOUNT_SCALED` (2^62) each | `total=None`, `confirmed_delta()` = **panic (i64 overflow in `.sum()`)** in a debug build | **NOTE (N-06)** — `total()` is checked; `confirmed_delta()` is not |

## 4. Findings

Severity follows the archived acceptance review: **High** = a §3-C invariant fails, **Medium** =
a claim in the report is not true or a recovery/audit path is broken, **Low** = contract hygiene,
narrow threat model or dead surface.

### F-1 (High) — Native production is still double counted when no `Known` pre-effect baseline was captured

`pipeline.rs:1132-1139` credits unconditionally when `native_authority_baseline` is `None`, and
`authority.rs:140-149` returns `None` for `Stale { last }` as well. Evidence: **P2e** (14 000 vs an
authoritative 12 000, permanent) and **P2i** (same, from an observation that merely expired before
the request). This is the same class as the finding the re-review closed and violates PT-05 /
§3-C "autoridade nativa": the game supplies the production and FDE adds it again. Reachable only
through documented public calls, no forged state required.

Fix direction (test-first): (1) treat `Stale { last }` as a usable pre-effect baseline — it is
already the reported quantity in `observe`, so the two halves agree; (2) for a genuinely absent
baseline, do not credit (and record the reason) instead of crediting unconditionally, or refuse the
native intent at `plan_and_request`/`submit_effect` with a typed error, which also removes the
`UnknownSource` liveness failure in P2h. Re-run P2e/P2i/P2h and assert `total() == 12 000` (or a
typed refusal), and add them to `pt_05_native_production_is_never_counted_twice`.

### F-2 (Low-Medium) — `validate_native_credits` matches the journal but never re-derives the absorption rule

The N-01 ingress check verifies effect id, intent stock, summed delta, journal `confirmed_at` and
"not in the future" (`pipeline.rs:1434-1483`). It never checks that the credit is one the
confirm-time rule could have produced, so a **journal-consistent** forged state reloads:

```
P10 journal-consistent credit for an already-absorbed delta reloaded: total=Some(14000)
     (authoritative 12000, baseline 10000 + delta 2000)
```

The document carries `authority.state = Known 12 000` plus a credit of 2 000 whose journal entry
has `native_authority_baseline = 10 000` and delta 2 000. The runtime can never produce that pair
(confirm would have absorbed the delta, and a later 12 000 observation would have retired the
credit), yet restore accepts it and `total()` is 14 000. Same "persisted state must be
re-derived" rule F-03/N-01 established. Fix direction: in `validate_native_credits`, refuse (or
absorb) a credit whose journal baseline plus delta equals the persisted held quantity for that
source, with an ingress test that asserts the `NativeCreditMismatch`.

### F-3 (Low) — `AdapterPipelineV1::credit_confirmed_effect` bypasses the reconciliation

The public host method (`pipeline.rs:875-911`) is keyed by effect id and journal-checked, but it
does not apply the confirm-time absorption rule:

```
PD2 public credit_confirmed_effect after absorption = Ok(2000) total=Some(14000)
```

After the pipeline correctly absorbed the delta, one call re-adds 2 000 and the observation rule
cannot retire it again (14 000 ≠ 12 000). The method is unused inside the pipeline, so it is dead
surface that still exposes the pre-fix semantics to a host implementing its own loop. Either route
it through the same decision (and return "absorbed" instead of a delta) or remove it.

### F-4 (Low) — `confirmed_delta()` is unchecked and panics on an ingress-accepted document

`authority.rs:171-178` sums credits with `.sum()`, while `total()` uses `checked_add`.
`MAX_EFFECT_AMOUNT_SCALED` (2^62) is documented as "Chosen so checked accumulation of several parts
cannot overflow i64", but that guarantee is per effect: two confirmed native effects of 2^62 on one
source pass journal ingress, pass `validate_native_credits`, and reload (PG1: `total()` = `None`);
`confirmed_delta()` on the same state panics in a debug build (PG2) and wraps in release. No false
total is exposed (`total()` is `None`), so this is robustness, not corruption. Bound the cumulative
credit sum per source at ingress and/or use `checked_add`/`saturating_add` in the accessor.

### N-08 (Low, note) — fault deferral locks the baseline to the failed attempt

See P2f. A failed attempt that did not mutate the game still counts as the "last pre-effect
moment", so a retry that applies after an unrelated authoritative change can absorb a delta the
game never received (12 000 reported vs an authentic 14 000). Nothing is corrupted, an effect was
applied exactly once, and the next authoritative 14 000 report corrects the total. Refreshing the
baseline on every attempt would double count when the failed attempt actually did mutate, so this
is a trade-off, not an obvious bug; it should be stated as such in the authority contract and in
§5.2 of the fix report ("absent baseline" currently covers only the no-baseline case, not the
stale-baseline one and not the wrong-baseline one).

## 5. New-surface assessment

| Item | Result |
|---|---|
| `JournalEntryV1.native_authority_baseline` ingress | Non-negative, native and `native_stock == Some` at both `request` and journal ingress; refreshed only while `attempts == 0`; consumed with `checked_add` at confirm. No cross-check against the persisted authority state (F-2 is the matching gap). |
| `validate_native_credits` | Runs before `authority.observe` (correct order, so a forged credit cannot be hidden by retirement); id/stock/delta/`confirmed_at`/tick bound all checked; iteration is over a `BTreeMap`, so the first error is deterministic. Incomplete against the confirm-time rule (F-2) and unbounded in cumulative magnitude (F-4). |
| `SchemaVersionProbeV1` (journal + pipeline) | Private one-field struct; version is read before the typed body. Genuine schema 1 and 2 documents are `UnsupportedSchema(n)` (P6/P6b/P6c) including an embedded journal (P6e); a missing or non-`u16` version is `Invalid` (PF1/PF2), which is the right classification (malformed, not skew). |
| `from_json_with_log` | Successful restore ⇒ empty log; rejected restore ⇒ exactly one typed record with sequence 1 (PF3/PF4); repeated identical calls produce identical logs (PF5); a rejected journal keeps `InvalidJournalEntry` instead of collapsing to `InvalidPersistedState` (PF6). `from_json` still discards the log as documented. |
| Idempotence | Credit keyed by effect id; redelivery, double confirmation and restore are all no-ops (PD1, PE1, P2d). |
| Deterministic ordering | `sources`, `confirmed`, journal entries and availability are `BTreeMap`s; the validation log is ordered and bounded (32). Nothing in the new code iterates a hash map. |
| Checked arithmetic | `total()`, the credit chain in `credit_confirmed_effect`, the outcome delta fold and `baseline + delta` are checked; `confirmed_delta()` is not (F-4). |
| Version skew | Journal and pipeline schemas are 3 at HEAD (P6d); canonical inputs still share `ADAPTER_PIPELINE_SCHEMA_VERSION`, so their version moved 2 → 3 without a shape change — pre-existing hygiene note, unchanged. |

## 6. Regression evidence (HEAD `18bfe51`, `-j 1`, no concurrent cargo job)

```
$ cargo test -j 1 -p fde-environment-api -p fde-environment -p fde-host
EXIT=0
  fde_environment unit            0 passed, 0 failed
  tests/fake_adapter.rs           5 passed, 0 failed
  tests/laboratory.rs             5 passed, 0 failed
  tests/semantic_graph.rs        12 passed, 0 failed
  fde_environment_api unit        7 passed, 0 failed
  fde_host unit                  21 passed, 0 failed
  tests/adapter_journal.rs       24 passed, 0 failed
  tests/adapter_protocol.rs      17 passed, 0 failed
  tests/ingress.rs                2 passed, 0 failed
  tests/naming.rs                13 passed, 0 failed
  doc-tests (three crates)        0 passed, 0 failed
  TOTAL: 106 passed, 0 failed   (adapter tests 5 + 24 + 17 = 46; host lib 21)
```

This reproduces the fix report's 106 exactly (98 before + 8 new). `cargo clippy -j 1 -p fde-host
-p fde-environment -p fde-environment-api --all-targets -- -D warnings` → `CLIPPY_EXIT=0`
(20.47 s). `cargo fmt --all -- --check` → `FMT_EXIT=0`. No workspace-wide suite was run, per the
brief. Individual names re-run for this review: `post_effect_observation_before_confirmation_is_
absorbed_not_double_counted`, `reaccepting_the_pre_effect_snapshot_does_not_retire_a_verified_
credit`, `crash_recovery_absorbs_a_post_effect_observation_before_resume_confirms`,
`pipeline_ingress_rejects_a_native_credit_without_a_matching_confirmation`,
`journal_ingress_checks_receipt_and_verification_schema_versions`,
`requirement_availability_is_validated_when_set_and_at_restore`,
`validation_log_records_ingress_and_restore_rejections`,
`a_deferred_native_effect_records_its_baseline_at_the_first_application` — all pass and all
assert the strong value.

## 7. Remaining gaps / notes for the coordinator

1. **F-1 is the blocker.** Every order that reaches confirmation with a `Known` baseline is now
   correct (P2/P2b/P2c/P2d/P2f/P2g). The `Stale→None` baseline path (P2i, the realistic one) and the
   never-observed path (P2e, plus the P2h liveness failure) still produce PT-05 failures. Closing
   it needs one test-first change in `native_authority_baseline` (accept `Stale.last`) *and* a
   decision on the truly-absent case (credit vs typed refusal).
2. F-2 is the same "persisted state must be re-derived" rule already accepted for verifications
   (F-03) and credits (N-01); it is narrower (the document must be internally plausible) but
   uncovered by any test.
3. F-3/F-4 are Low; F-3 is dead surface, F-4 is a debug-build panic only.
4. N-02..N-05 are genuinely closed at HEAD; P7/P6/P6b/P9 all behave as the fix report claims,
   including the version-first parse that N-03 asked for.
5. PT-10 remains the separately recorded UI-evidence gap; no test claims it at HEAD (re-checked).
6. `crates/fde-host/tests/support/mod.rs` still duplicates `FakeAdapterV1` (structural note, not a
   finding).
7. The gate ledger (`docs/progress/g17-ledger.md`) still stops at "Review fixes dispatched" and
   does not record the round-1 merge, this re-review round or PT-10; that update is owed by the
   coordinator.

## 8. Files changed in the worktree

- `WORKER_REPORT.md` (this file, untracked). No tracked file was modified; no commit was made.

Agent completion is not coordinator acceptance.
