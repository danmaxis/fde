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
