# G17 completion ledger

**Status**: accepted 2026-11-03; the PT-10 known gap was closed the same day (see the end of this ledger). Binding scope:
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

## Round 4 merged (2026-11-03)

Fix `d1d0fa5`, merge `44d1052`. Report: `2026-11-03-worker-g17-review-fixes-4.md`. The
coordinator re-ran the focused suite on the worktree and again after the merge: 123
passed / 0 failed (114 → 123). Clippy `-D warnings` and fmt are clean.

- **F-1R**: confirming while stale stores no credit. A `Known` report observed strictly
  after `confirmed_at` retires the credit.
- **F-2R**: a stale report equal to held + credits retires them.
- **F-3R**: the gate verdict is journaled before the baseline refusal.
- **N-1**: both N-08 orders pinned.
- **N-2**: a native intent requires `native_stock`.
- No schema bump: ingress reads the observation tick already persisted in the
  environment provenance.

Accepted test changes:
- `confirming_while_the_source_is_stale_...` was renamed to `..._stores_no_credit`. Its
  old assertion encoded the over-count the user decision removes; all other assertions
  are kept.
- Two laboratory tests changed from native to virtual scope. N-2 refuses
  `native: true` without a stock, and the laboratory publishes no stocks.

Full workspace suite on `a9de899`: 1355 passed / 0 failed.

Next: an independent re-review of round 4 before G17 acceptance. PT-10 is still open.

## Round-4 independent re-review: PASS (2026-11-03)

Reviewer: Antigravity `gemini-3.8-flash-high` (high effort), worktree `g17-round4-review`
at `1707429`. Report: `2026-11-03-review-g17-round4-review.md` (VERDICT: PASS).

- F-1R, F-2R, F-3R, N-1 and N-2 are closed.
- Every probe in the earlier regression table still holds.
- Eight attacks on the retirement rule found no reachable permanent over-count and no
  under-count that fails to self-correct. The attacks covered same-tick reports,
  multiple credits, interleaved adapters, crash/reload, stale-then-known reports, a
  forged `observed_at`, ingress round-trips and journal terminality.
- The coordinator re-ran the reviewer's probe crate and reproduced the key outputs.

G17 is not yet accepted: PT-10, the UI-evidence gap, remains open. Acceptance needs a
user decision on its disposition.

## G17 accepted with PT-10 as a known gap (2026-11-03)

The user accepted G17 on 2026-11-03. The evidence:
- the round-4 independent re-review: PASS (`2026-11-03-review-g17-round4-review.md`);
- the focused suite: 123 passed / 0 failed;
- the full workspace suite on `a9de899`: 1355 passed / 0 failed;
- clippy `-D warnings` and fmt: clean.

**Known gap PT-10 (doc 17 §PT-10, "UI inerte").** No test opens the laboratory maps, uses
zoom or filters, and asserts that no institutional command is posted. `LabTileMap.vue`
has no test file. PT-10 is UI evidence, outside the G17 crate set. No test claims it;
the former adapter test was renamed to `read_only_pipeline_inspection_is_inert`. Closing
it requires a `lab/replay` test (component or browser smoke) that:
- drives map navigation (world/quadrant switch, region, wheel zoom) and filters;
- asserts that no host or runtime mutation request is sent and the state version is
  unchanged.

It is a candidate for the live-UI UX round (`docs/plans/2026-11-03-live-ui-ux.md`) or a
follow-up task.

## PT-10 closed (2026-11-03)

The known gap is closed by the live-UI round-2 merge `b923731`
(`docs/plans/2026-11-03-live-ui-ux-round2.md`, result section).
`lab/replay/scripts/map-inert-smoke.cjs` (`npm run smoke:map-inert`) runs against a real
paused `fde-server` holding 12 recorded ticks. It drives:
- map world/quadrant and region changes;
- wheel zoom;
- marker and tile selection, Escape, and the person selector;
- event filters and the why view on a recorded event;
- People sorting, all tabs, and a deep-link reload.

It asserts that zero non-GET requests reach `/api/` and that tick, `state_version` and
`state_hash` are unchanged. It passed in the worktree (three of three runs) and on
`g07-integration` after the merge. G17 no longer carries a known gap.
