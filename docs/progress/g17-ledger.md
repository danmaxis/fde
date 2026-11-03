# G17 completion ledger

**Status**: in progress — G17 is not accepted. Binding scope:
`docs/plans/2026-10-28-g07-g17-simul-tick.md` §3-C.

## Adapter slice merged (2026-10-31)

Worker `ctx_bb8c47d33170` (`opencode-go/deepseek-v4.1-flash`, worktree
`g17-adapter-journal`) delivered, outside the core: versioned adapter protocol
v1 with save/epoch-bound identities and capabilities; host pipeline reusing the
existing `ObservationResolver`/`WorldPolicy`; explicit
applied/rejected/deferred/partial outcomes; versioned effect journal with
crash-safe ordering; host native authority with the five distinct availability
states; deterministic executable fake adapter in `fde-environment`; PT-01..PT-12
plus adversarial tests. Coordinator re-ran the focused suite before merge:
90 passed / 0 failed (`fde-environment-api`, `fde-environment`, `fde-host`),
clippy `-D warnings` clean, fmt clean. Disclosed exception accepted: `Cargo.lock`
gained two intra-workspace dependency edges (`fde-host` → `fde-environment-api`,
`fde-environment` → `fde-host`), no external versions changed, no cycle.
Merged `adb6121`; report `docs/handoffs/2026-10-31-worker-g17-adapter-journal.md`.

## Independent acceptance review: FINDINGS (2026-10-31)

`ctx_2b2b55bc0d9d` (report `docs/handoffs/2026-10-31-review-g17-acceptance.md`,
VERDICT: FINDINGS): F-01 high (native delta double-counted after authoritative
re-observation), F-02..F-04 medium (journal sequence gap accepted, forged
persisted verification reloads, multi-adapter resume aborts), F-05..F-10 low
(dead gate helper, dead `native_authoritative` field, baseline `unwrap_or(0)`,
credit-before-journal ordering, PT-01/PT-10 substitutions + PT-12 missing log,
two tests weaker than their names). §3-C mapping otherwise genuine; test counts
reproduced exactly.

## Review fixes dispatched (2026-10-31)

Worker `ctx_082db16c0027` (`opencode-go/deepseek-v4.1-flash`, worktree
`g17-review-fixes`) is correcting F-01..F-10 test-first per coordinator
decisions recorded in its brief (credit retirement on re-observation,
contiguous-sequence ingress, ingress re-verification, per-adapter journal
ownership and resume, gate wiring, dead-field removal, verifier error instead
of `unwrap_or(0)`, journal-first ordering, real PT-01 core-only evidence, PT-10
referenced to the real UI e2e test or recorded as unresolved, deterministic
validation-failure log for PT-12, strengthened precedence and duplicate-sequence
tests). Re-review follows after merge; G17 acceptance requires the resolved
re-review plus the integral verification.

## Review rounds 1–3 (2026-10-31)

| Round | Fix merge | Fix report | Re-review | Verdict |
|---|---|---|---|---|
| 1 (F-01..F-10) | `f611dc8` | `2026-10-31-worker-g17-review-fixes.md` | `2026-10-31-review-g17-rereview.md` | FINDINGS: F-01 converse order, N-01..N-05 |
| 2 (state-consistency reconciliation) | `a60b3c9` | `2026-10-31-worker-g17-review-fixes-2.md` | `2026-10-31-review-g17-rereview-2.md` | FINDINGS: missing-baseline credit (F-1), F-2..F-4, N-08 |
| 3 (baseline refusal, ingress) | `b9fb219` | `2026-10-31-worker-g17-review-fixes-3.md` | `2026-10-31-review-g17-final-verdict.md` | FINDINGS: F-1R high, F-2R/F-3R low, N-1/N-2 |

The coordinator re-ran the focused suite after round 3: 114 passed / 0 failed. Clippy
`-D warnings` and fmt are clean. The literal round-3 probes are closed. F-1R stays open:
a credit is never retired when the game's own stock moved before the effect, so the total
double counts permanently (19 000 vs an authentic 17 000).

## Round 4 dispatched (2026-11-03)

User decision for F-1R: no credit while the held source is `Stale`, and a `Known` report
observed after the credit's confirmation is authoritative and retires it. A lagging report
may under-count briefly and self-heals; it must never over-count. Worker
(`synthetic/hf:deepseek-ai/DeepSeek-V4.1-Flash` via opencode, worktree
`g17-review-fixes-4`) also closes F-2R (stale equality retires at runtime), F-3R (gate
before baseline refusal), N-1 and N-2. PT-10 (UI evidence) remains separately recorded and
unresolved.
