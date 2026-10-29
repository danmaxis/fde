# Open F2 coordinator checkpoint

G07 remains running; nothing is pushed or frozen. User approved immediate
justice in step 1 and scheduled justice in step 8 (ADR-0005). Freeze policy is
proposed in ADR-0006 and still requires explicit user approval after acceptance.

The user switched two Luna worktrees to OpenCode Go DeepSeek v4.1 Flash.
Orca executable: `/home/ai-debian/.config/orca/cli/bin/orca`.
Run: `run_de6fcfdf0715`.

## Integrated and verified

Inherited operations/institutions, audited tuning, budget estimator v2,
same-kind reset preserving applied tuning, complete governance commands, and
background-refresh control availability are integrated. Reports and exact
RED/GREEN are in `docs/progress/g07-ledger.md` and `docs/handoffs/`.
Inherited baseline: workspace 1156, core-only 891, release 240 ticks pass.

Connected browser UI is committed as `b7043ab` and merged. Its amended report
is `2026-10-29-worker-luna-connected-browser.md`; its worktree is removed.
Coordinator frontend: 312 tests, typecheck/build pass. Actual connected smoke
passes through tick 16: one arrival, delayed conserved power 3000/wage 8000,
one runtime rejection, 59 autonomous decisions, custody/innocence/restoration,
post-resupply production and zero page errors/navigation mutations. Evidence:
`/tmp/fde-connected-coordinator-smoke.log`. It uses the F2 worker binary, so
final integrated Rust verification remains necessary.

## Active Rust follow-up

Worktree `/home/ai-debian/orca/workspaces/fde/luna-connected-laboratory`, branch
`Danilo/luna-connected-laboratory`, base `f54ae6e`, uncommitted diffs.
Task `task_667b35579be9`, Dispatch `ctx_c46868481046`, terminal
`term_102481fa-1fda-4bde-8d22-818e4d19ab77` (same Flash session reused only for
direct F2 follow-up). Initial report is archived with `-initial` suffix.

Initial submission was HOLD because it cleared all autonomous actors. The
approved correction keeps the cast: after a journey, a fixed-site wallet is
not co-located with its owner; core evaluation now returns unavailable
candidates for that precise case instead of aborting every actor's admission.
Direct start/progress/movement guards remain strict; no stock teleportation or
blanket error suppression is allowed. Worker owns core `world/actions.rs` and
the original F2 runtime/server/CLI/environment files, plus an optional new
`core/tests/world_travel_admission.rs`. No reason-enum change is assigned.

Another real-browser RED was `u64::MAX` expiry in new routes/contract evidence,
which safe JSON parsing refuses. Worker replaced it with finite fixture expiry
100000; parsing must not be weakened. Focused connected suite reported 7 passes;
broader workspace/Clippy passed before the latest weights correction.

Remaining review finding: unavailable decisions initially used
`DecisionWeights::default()` instead of configured values. Worker changed it
to `self.decisions.weights.clone()` but MUST add the requested nondefault-weight
regression with observed failure against the old helper and GREEN after the
correction, plus stable rejected-ID order. Review message
`msg_40115612c076` reiterates this requirement. At this checkpoint it is running
broader core/release checks; do not mistake those default-config passes for
the missing focused evidence. Do not merge or accept until this is resolved.

Coordinator canceled one newly repeated workspace Cargo child with SIGINT
(exit 130) to prioritize the queued focused review; this is a canceled check,
not a product-test failure or passing evidence. The agent retried that broad
command, so coordinator also delivered a terminal attention nudge pointing to
the durable inbox messages. Do not waive the focused custom-weight RED/GREEN.
Final integrated full verification is still required after the final fix.

## Next coordinator actions

Process/ack worker mail, review amended report and final diff, run focused
tests for correction, then commit on task branch excluding WORKER_REPORT and
merge `--no-ff`. Update live protocol's old three-kind allowlist documentation
for Route/StartTravel and Contract CreateRemote/DispatchPeriod only. Review
fixture implications; preserve Standard/nonspatial goldens. Run integrated
workspace/core-only/strict Clippy/fmt/boundary/frontend and real browser checks,
plus release 240 ticks, then fresh independent acceptance review. Ask before
v1 byte freeze; G17 remains gated. Archive final report, update ledger and use
guarded worktree removal after acceptance.

Use per-worktree disk targets, incremental off, one build job, debug symbols
off and disk-local TMPDIR. Shared targets caused stale cross-checkout artifacts;
`/tmp` is a small tmpfs. Coordinator cache is `target/codex-coordinator` and
temp path `target/codex-tmp`. No cache deletion or credentials access is needed.
