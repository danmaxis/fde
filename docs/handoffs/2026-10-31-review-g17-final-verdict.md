VERDICT: FINDINGS

# WORKER REPORT — G17 final verdict review (round 3 fixes)

Worktree: `/home/ai-debian/orca/workspaces/fde/g17-final-verdict`
HEAD reviewed: `434eb1c` (code from fix commit `9b24766`, merged `b9fb219`; archived
report `434eb1c`). `git status --short` at HEAD is empty apart from this untracked
report. Scope: read-only review; no tracked file was modified.

Probes live outside the repo in `/tmp/opencode/g17fv/probe` (path dependencies on
`fde-host`, `fde-types`, `fde-environment-api`, own `src/main.rs` + `src/bin/pd2.rs`).
Full capture: `/tmp/opencode/g17fv/probe-final.txt`; test log
`/tmp/opencode/g17fv/test.log`; clippy/fmt logs beside it.

## 1. Bottom line

The round-3 fix is real and closes the *literal* F-1/F-2/F-3/F-4/N-08 findings:
P2/P2b/P2c/P2d still total 12 000, P2e/P2h are now typed refusals with no journal
entry and no application, P2i totals 12 000, PD2 no longer compiles, PG1/PG2 are
refused at ingress instead of panicking, and the forged P10 credits (including the
journal-consistent one) are refused.

It is **not** closed for a second, ordinary order. `Stale.last` as a full crediting
baseline still permits the exact PT-05 double count, in a permanent form: when the
game's own stock moved during the expiry gap (or during a fault deferral) and the
host has not re-synced, confirmation adds the credit, and the later authoritative
report that *does* include the delta is never equal to `held + credits`, so the
credit is never retired. A gate deferral that spans an expiry produces
`total() == 19 000` against an authoritative 17 000, permanently. The N-08 no-sync
order produces `16 000` against 14 000. The new ingress rule also refuses to reload a
runtime-produced stale state. Details and repros below.

This is a residual of F-1, not a regression: before the fix the same order already
over-counted (the `None` baseline credited unconditionally); the fix closes the
equality order (P2e/P2i) but leaves the divergent order open, and the stale path is
now the ordinary way to reach it.

## 2. Per-probe table (re-derived at HEAD)

Native stock 10 000, native effect +2 000 unless stated; `total` is
`authority().total(1, 7)`.

| Probe | Real output at HEAD (`434eb1c`) | Expected | Status |
|---|---|---|---|
| **P2** post-confirm re-observation | `confirmed total_after_credit=Some(12000) total_after_reobserve=Some(12000) confirmed_delta=Some(0)` | 12 000 | **PASS** |
| **P2b** post-effect observation before confirmation | `confirmed total=Some(12000) confirmed_delta=Some(0)` | 12 000 | **PASS** |
| **P2c** pre-effect snapshot re-accepted | `total=Some(12000) confirmed_delta=Some(2000)` | 12 000, credit kept | **PASS** |
| **P2d** crash recovery | `resume_confirmations=1 total=Some(12000) confirmed_delta=Some(0)` | 12 000 | **PASS** |
| **P2e** no baseline (plan + dispatch) | `plan_and_request=Authority(NativeBaselineUnknown) dispatch_after=Journal(UnknownEffect("fx")) apply_calls=0 journal_len=0` | typed refusal before application | **PASS** |
| **P2e** no baseline (`submit_effect`) | `submit_effect=Authority(NativeBaselineUnknown) apply_calls=0 journal_len=0` | typed refusal | **PASS** |
| **P2e** refusal released when observable | after observing 9 000: `submit_effect=Ok total=Some(11000) apply_calls=1` | accepted, 9 000 + 2 000 | **PASS** |
| **P2h** never observed | `plan_and_request=Authority(NativeBaselineUnknown) journal=0 apply_calls=0` | typed refusal, no `Applied` limbo | **PASS** |
| **P2i** stale baseline | `state=Stale{last:10000} confirm=confirmed total=Some(12000) confirmed_delta=Some(0)` | 12 000 | **PASS** |
| **P2f** fault deferral spanning a reported observation | `first=deferred apply_calls=2 resumed_confirmations=1 total=Some(12000) delta=Some(0)`; after 14 000 report `total=Some(14000)` | characterized under-report | **PASS (N-08)** |
| **P2g** gate deferral | `first=deferred resumed_confirmations=1 total=Some(14000) delta=Some(2000)` | 14 000 | **PASS** |
| **PD1** redelivery after absorption | `submit=confirmed confirm=confirmed submit2=confirmed total=Some(12000) delta=Some(0) apply_calls=1` | no re-credit/re-apply | **PASS** |
| **PD2** public `credit_confirmed_effect` | compile of `src/bin/pd2.rs`: `error[E0599]: no method named credit_confirmed_effect found for &mut AdapterPipelineV1` | method gone | **PASS** |
| **PE1** double confirmation | `first=confirmed second=confirmed total=Some(12000) delta=Some(2000)` | idempotent | **PASS** |
| **PE2** confirmation after divergence | `first=divergent second=divergent total=Some(10000) delta=Some(0)` | no credit | **PASS** |
| **PG1/PG2** two max-size credits on one source | `refused at ingress: Authority(Overflow)`; accessors never read; no panic | typed refusal, no panic | **PASS** |
| **PG1** one max-size credit | `total=Some(4611686018427397904) confirmed_delta=Some(4611686018427387904)` | accepted, checked | **PASS** |
| **P10a** forged credit, no journal entry | `Err(NativeCreditMismatch{effect_id:"forged-effect"})` | refused | **PASS** |
| **P10b** forged credit delta | `Err(NativeCreditMismatch{effect_id:"fx-native"})` | refused | **PASS** |
| **P10c** credit confirmed in the future | `Err(NativeCreditMismatch{effect_id:"fx-native"})` | refused | **PASS** |
| **P10d** journal-consistent absorbed credit (Known held) | `Err(NativeCreditMismatch{effect_id:"fx-native"})` | refused | **PASS** |
| **P10d'** same, `Stale{last:12000}` held | `Err(NativeCreditMismatch{effect_id:"fx-native"})` | refused | **PASS (see F-2R)** |
| **P10e** credit whose journal entry has no baseline | `Err(NativeCreditMismatch{effect_id:"fx-native"})` | refused | **PASS** |
| **P6** genuine schema-1 journal | `Err(UnsupportedSchema(1))` | `UnsupportedSchema(1)` | **PASS** |
| **P6b** genuine schema-1 pipeline (v1 journal body) | `Err(UnsupportedSchema(1))` | `UnsupportedSchema(1)` | **PASS** |
| **P6c/P6e** schema 2 / embedded v1 journal | `Err(UnsupportedSchema(2))` / `Err(Journal(UnsupportedSchema(1)))` | typed skew | **PASS** |
| **P7** future / over-confidence requirement availability | `Environment(FutureObservation)` / `Environment(ConfidenceOutOfRange)` | refused | **PASS** |
| **P7** same through `validated_at` / `accept_environment` | `Err(ConfidenceOutOfRange)` / `Err(Environment(ConfidenceOutOfRange))` | refused consistently | **PASS** |
| **P7** forged future availability at restore | `Err(Environment(FutureObservation))` | refused | **PASS** |
| **P7** persisted availability with unknown field | `Err(Invalid("invalid type: map, expected unit ..."))` | refused | **PASS** |
| **P9** receipt / verification schema 99 | `Err(Invalid("unsupported receipt schema version 99"))` / `Err(Invalid("unsupported schema 99"))` | refused | **PASS** |

## 3. Attempts to break the new baseline semantics

| Probe | Order | Real output | Verdict |
|---|---|---|---|
| **N-expiry** gate deferral that spans an expiry, with a sync before resume | observe 10 000 exp 10 → stale at 12 → gated request → game reports 12 000 → resume at 14 | `resumed_confirmations=1 total=Some(14000) delta=Some(2000) journal_baseline=Some(12000)` | **PASS** — baseline refreshed at the first attempt (`attempts == 0`) |
| **N-expiry-growth** same, but the game's growth is *not* synced before the resume | observe 10 000 exp 10 → stale at 12 → gated request → game moves to 15 000 unreported → resume at 14 (applies +2 000, authentic 17 000) | `resumed_confirmations=1 total=None delta=Some(2000) journal_baseline=Some(10000)`; after a 17 000 report observed at tick 15 (after the effect): `total=Some(19000) delta=Some(2000)`; three more 17 000 reports: still `Some(19000)` | **FAIL (F-1R, High)** |
| **N-stale-growth** direct `plan_and_request`/`dispatch`/`confirm` while stale | observe 10 000 exp 10 → advance 12 → game moved to 15 000 → effect +2 000 → confirm while stale → 17 000 report observed at 15 | confirm `total=None delta=Some(2000)`; after report `total=Some(19000)` permanent | **FAIL (F-1R)** |
| **N-known-growth** control with a fresh `Known` baseline | observe 10 000 (fresh) → game moved to 15 000 unreported → effect +2 000 → confirm → report 17 000 | `total=Some(19000) delta=Some(2000)` | pre-existing same root cause (see F-1R) |
| **N-report-before-confirm** control | report 17 000 *before* confirm | `total=Some(17000) delta=Some(0)` | **PASS** — the correct order |
| **N-fault-growth** N-08 fault deferral with no sync before the retry | observe 10 000 → apply fails `Unavailable` (baseline locked 10 000) → game moves to 12 000 unreported → resume applies +2 000 (authentic 14 000) | after resume `total=Some(12000) delta=Some(2000)`; after report 14 000 `total=Some(16000) delta=Some(2000)` permanent | **FAIL (same root cause; contradicts “self-heals”)** |
| **N-stale-credit** credit confirmed while stale, then a fresh 12 000 report | observe 10 000 exp 10 → advance 12 → apply +2 000 → confirm while stale → report 12 000 | confirm `total=None delta=Some(2000)`; after report `total=Some(12000) delta=Some(0)`; export/reload → `total=None delta=Some(2000)` accepted | **PASS** |
| **N-two-adapters** A confirms+report 12 000, B planned before the report applies later | A credit, report 12 000 retires A (total 12 000), B dispatch refreshes its baseline to 12 000, B confirms | `B_confirm=confirmed total=Some(14000) delta=Some(2000)` | **PASS** (the `attempts == 0` refresh is what saves it) |
| **N-two-adapters** both confirm before any report | both +2 000 on one source | `total=Some(14000) delta=Some(4000)` | **PASS** (authentic 14 000) |
| **N-two-adapters** both apply, one 14 000 report, then both confirm | — | `total=Some(14000) delta=Some(0)` | **PASS** |
| **N-refusal** `Unknown` / `Unsupported` / `TemporarilyUnavailable` source | `submit_effect` | `Authority(NativeBaselineUnknown)`, `apply_calls=0`, `journal_len=0` for all three | **PASS** |
| **N-resume** resume while the source is temporarily unavailable | plan at Known, then `TemporarilyUnavailable`, `resume` | `resume=Authority(NativeBaselineUnknown) journal_state=requested attempts=0 apply_calls=0`; after 9 000 returns: `Ok(confirmations=1) total=Some(11000)` | **PASS with a note** — the pass returns `Err` instead of a per-effect `Deferred`; state is preserved and recovers |
| **N-ingress** reload of a runtime-produced stale state whose held quantity equals `baseline + delta` | credit 2 000 confirmed while stale 10 000, then `accept_environment(Stale{last:12000})`, export/reload | runtime `state=Stale{last:12000} total=None delta=Some(2000)`; `reload=Err(NativeCreditMismatch{effect_id:"fx"})` | **FAIL (F-2R, Low)** |
| **N-ingress** pre-fix `Applied` entry with a null baseline | reload, then confirm | `reload=Ok confirm=confirmed total=Some(10000) delta=Some(0)` | **PASS** — no stall, no credit |
| **N-precedence** unsupported capability with no baseline | `submit_effect` | `Authority(NativeBaselineUnknown) apply_calls=0 journal_len=0` (with a baseline: `Rejected("capability is unsupported") journal_len=1`); a requirement-gated intent with no baseline is likewise refused (`journal_len=0`) | **NOTE/FINDING (F-3R)** — the refusal masks the gate decision |

## 4. Findings

### F-1R (High) — The stale-as-baseline rule still double counts authoritative production, permanently, when the stock moved before the effect

`should_credit` is `held != absorbed && held == baseline` (`pipeline.rs:1128-1135`).
When confirmation happens while the authority still holds the pre-movement quantity
(the ordinary expired-observation path, or an N-08 deferral with no sync), the
credit is added. The later authoritative report is `actuality = baseline + growth + delta`,
which is neither `held` nor `held + credits`, so `observe` (`authority.rs:134-157`)
never retires the credit, and `total()` is `actuality + delta` forever.

Reachability: `native_authority_baseline` accepts a `Stale` quantity as authoritative
for dispatch and `confirm` has no freshness gate, so no host misuse is required —
only an observation that expired before the effect, which is exactly what `Stale`
means. The game advancing between observations is the normal case doc 14 §8 describes
("um jogo pode ... avançar ao dormir ou viajar").

Repro (explicitly requested order: a deferral that spans an expiry):

```
observe Known 10 000, expires_at 10            authority = Known 10 000
gate the request (requirement Unknown)         journal baseline 10 000
advance_to(12)                                 authority = Stale{last:10 000}
game's own economy moves to 15 000             (not synced)
satisfy requirement, advance_to(14), resume    applies +2 000 -> authentic 17 000
confirm                                        credit 2 000, total None (stale)
advance_to(15), accept Known 17 000            total = 19 000  <-- permanent
             (observed_at 15, after the effect)
accept Known 17 000 x3                         total = 19 000
```

The 17 000 observation is provably after the effect (`observed_at` 15, effect at 14),
but `NativeAuthorityV1::observe` ignores the observation tick and only retires on
exact equality, so the credit is never dropped. The same root cause reproduces with
a direct `confirm` while stale (19 000 vs 17 000) and, without any expiry, with the
N-08 fault-deferral order when the host does not report the growth before the retry
(`16 000` vs `14 000`). The `Known` control shows the same minimum: it is the
equality-only retirement rule that never drops a credit once the stock diverges; the
round-3 change makes the **stale** path (an observation that is knowingly out of
date) a mainline trigger, so the PT-05 class F-1 was about remains reachable.

Recommendation: at minimum, do not credit while the held state is `Stale` — a stale
held quantity is precisely the evidence that the pre-effect stock is unknown, and the
later fresh report is then authoritative (12 000 when the effect is reflected; a
self-healing under-count when it is not). That single change removes both stale repros
and keeps every value the round-3 tests assert (P2/P2b/P2c/P2d/P2i still 12 000).
The `Known`+unsynced-growth control and the N-08 no-sync order are the same root
cause (equality-only retirement) and pre-date this round; they need a design decision
(retire/absorb on a fresh post-effect report versus keeping the provisional credit),
not a mechanical patch. Add the divergent order to
`pt_05_native_production_is_never_counted_twice` test-first.

This also falsifies the fix report's §3.1 claim "a credit confirmed while stale is
stored and retired by the same consistency rule when the next Known report includes
it": a report that includes the delta **and** independent growth does not retire it.
The N-08 rustdoc's "the next authoritative report, which self-heals it" is only true
when the growth was reported before the retry; the unreported order over-counts
(16 000 vs 14 000), it does not heal.

### F-2R (Low) — Ingress refuses a runtime-produced stale state (reload denial)

`validate_native_credits` refuses a credit whose `baseline + delta` equals the
persisted held quantity (`pipeline.rs:1493-1496`). For a `Stale` held quantity this
is a state the runtime legitimately produces: `observe` does **not** retire a credit
on a stale report (`authority.rs:134-157`), so after
`accept_environment(Stale{last: 12 000})` a `Known 10 000` baseline plus a 2 000
credit persists with `total() == None`. Exporting that document and reloading it is
refused:

```
runtime:  state=Stale{last:12000} total=None confirmed_delta=Some(2000)
reload:   Err(NativeCreditMismatch{effect_id:"fx"})
```

The state has no wrong total (it is stale), so this is a recovery-path denial rather
than corruption. The fix report's known gap §4.1 disclosed a reload denial, but the
trigger it describes ("a later report that happens to land exactly on
`baseline + delta`") cannot happen for a `Known` report (equality with
`previous_total` retires the credit); the reachable variant is the `Stale` one.
Recommendation: absorb (drop the credit, keep the held quantity) when
`held == baseline + delta` and the held state is `Stale`, instead of refusing the
document; keep the refusal for `Known` (where a wrong total would otherwise reload).

### F-3R (Low) — The baseline refusal pre-empts the capability/policy gate

`submit_effect`/`plan_and_request` compute `native_authority_baseline` *before*
`gate_effect` (`pipeline.rs:647` / `727`). A native intent whose stock has no
quantity and whose capability is unsupported now returns
`Authority(NativeBaselineUnknown)` instead of a journaled
`Rejected("capability is unsupported")`:

```
unsupported capability, no baseline  -> Authority(NativeBaselineUnknown), journal_len=0
unsupported capability, baseline     -> Rejected("capability is unsupported"), journal_len=1
requirement gate (Unknown), no baseline -> Authority(NativeBaselineUnknown), journal_len=0
```

No mutation happens either way, but the host loses the gate verdict and the
idempotent rejected/deferred-journal record, and a native intent that would be
deferred by a requirement gate is likewise refused as an authority error. This is an
unreported behaviour change of the fix (the report says "before the gate/journal
write" but does not mention masking `Reject`/`Defer`). Either run the gate first and
refuse only on `Allow`, or document the precedence in the authority contract.

### N-1 (note) — N-08 characterization is incomplete

P2f as tested (growth reported before the retry) under-reports and heals. Without
that sync the same order over-counts permanently (`16 000` vs `14 000`). The
authority rustdoc's "self-heals" sentence should be scoped to the reported-growth
order, and the characterization test should pin the no-sync order too. Note that the
"no credit while the held state is `Stale`" fix does not cover this order (the held
state is `Known`); it needs the broader design decision described in F-1R.

### N-2 (note) — A native intent without `native_stock` is applied but never credited

`EffectIntentV1::validate` accepts `native: true, native_stock: None`;
`native_authority_baseline` returns `Ok(None)` and `confirm_effect` only credits when
`native_stock` is `Some`. This is pre-existing (no refusal, no credit) and does not
double count, but it means "every native intent needs a baseline" is not actually
enforced at the protocol level. Contract hygiene only.

## 5. New-surface assessment

| Item | Result |
|---|---|
| `baseline_quantity` / `NativeBaselineUnknown` | `Known` and `Stale.last` both accepted; `Absent`/`Unknown`/`Unsupported`/`TemporarilyUnavailable` refused with the same typed error at all three entry points, before journal and application (P2e/P2h/N-refusal). The choice to credit from `Stale` is what F-1R breaks. |
| Refusal points | `submit_effect`, `plan_and_request`, `dispatch_effect`; a refused `dispatch` leaves the entry `Requested` with `attempts == 0`, no application, and a later `resume` after the source becomes observable applies and confirms (N-resume). |
| `record_attempt` refresh | Refreshes the baseline only while `attempts == 0`, which is why gate deferrals across a *reported* observation are correct (N-expiry: journal baseline 12 000) and why fault deferrals lock it (N-08). |
| Stale crediting | Credit is stored while stale and absorbed by an exact-equality fresh report (N-stale-credit), but not by a divergent one (F-1R). |
| `validate_native_credits` | Runs before `observe`; journal/id/stock/delta/`confirmed_at`/future/`baseline + delta` all checked; null baseline refused; iteration over `BTreeMap` is deterministic. Refuses a runtime-produced stale state (F-2R). |
| Cumulative bound | Per-source credit sum checked at ingress (`Authority(Overflow)`); both accessors checked (`Option<i64>`); single max-size credit still accepted (PG1). No panic path found. |
| Pre-factor documents | Schema 1/2 refused as `UnsupportedSchema(n)` (P6/P6b/P6c/P6e); a pre-fix native credit with a null baseline is refused (`NativeCreditMismatch`); a pre-fix `Applied` entry with a null baseline reloads and confirms without a credit (no stall). |
| Two adapters, one native source | All three orders tried produce the authentic total (14 000); the `attempts == 0` baseline refresh covers the "planned before, applied after a report" order. No adapter-sharing defect found beyond F-1R's root cause. |
| Determinism / checked arithmetic | `total()`, `confirmed_delta()`, the credit chain, the outcome fold and `baseline + delta` are checked; no wall time introduced. |

## 6. Regression evidence (HEAD `434eb1c`, `-j 1`)

```
$ cargo test -j 1 -p fde-environment-api -p fde-environment -p fde-host
EXIT=0
  fde_environment unit            0 passed, 0 failed
  tests/fake_adapter.rs           5 passed, 0 failed
  tests/laboratory.rs             5 passed, 0 failed
  tests/semantic_graph.rs        12 passed, 0 failed
  fde_environment_api unit        7 passed, 0 failed
  fde_host unit                  22 passed, 0 failed
  tests/adapter_journal.rs       31 passed, 0 failed
  tests/adapter_protocol.rs      17 passed, 0 failed
  tests/ingress.rs                2 passed, 0 failed
  tests/naming.rs                13 passed, 0 failed
  doc-tests (three crates)        0 passed, 0 failed
  TOTAL: 114 passed, 0 failed
```

Reproduces the fix report's 114 (24→31 adapter-journal, 21→22 host unit).
`cargo clippy -j 1 -p fde-host -p fde-environment -p fde-environment-api --all-targets -- -D warnings`
→ `CLIPPY_EXIT=0` (16.13 s). `cargo fmt --all -- --check` → `FMT_EXIT=0`.
No workspace-wide suite was run, per the brief.

The passing `confirming_while_the_source_is_stale_keeps_the_credit_until_a_report_absorbs_it`
only covers the exact-equality report (12 000); it does not cover the divergent
report that F-1R exercises, which is why the suite is green with the defect present.

## 7. Remaining gaps / notes for the coordinator

1. **F-1R is the blocker** if PT-05 is interpreted as "never add authoritative
   production twice": the stale path makes a permanent double count reachable from
   the ordinary expired-observation order. The minimal fix (no credit while the held
   state is `Stale`) keeps every value the round-3 tests assert.
2. F-1..F-4 literal probes and N-08 are otherwise closed as the fix report claims.
3. F-2R is a narrow recovery denial, not a wrong total; decide whether to absorb or
   keep refusing, but the reachable trigger should be documented either way.
4. F-3R precedence is a contract question, not a mutation risk.
5. PT-10 remains the separately recorded UI-evidence gap; not re-checked here.
6. `crates/fde-host/tests/support/mod.rs` still duplicates `FakeAdapterV1`
   (structural note, unchanged).
7. The gate ledger (`docs/progress/g17-ledger.md`) still does not record the round-1
   merge, the round-2 re-review, this round, or PT-10; that update is the
   coordinator's.

## 8. Files changed in the worktree

- `WORKER_REPORT.md` (this file, untracked). No tracked file was modified; no commit
  was made.

Agent completion is not coordinator acceptance.
