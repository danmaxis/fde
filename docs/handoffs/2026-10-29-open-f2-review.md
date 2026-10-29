# G07 final verification checkpoint

F2 is now merged and independently reviewed. G07 remains RUNNING only pending
final full Rust verification and the explicit user approval required before
the proposed sequential v1 freeze. G17 has not started. Nothing is pushed.

Source revision reviewed and browser-tested:
`2cea34779059dcbbb04825ead9cdb2d3d65da547`.
Subsequent commits only archive reports and evidence. Current branch:
`g07-integration`.

## Completed

- Flash connected Rust work committed `4495c0e`, merged `1a20913`.
  All autonomous actors retained, narrow away-wallet evaluation preserves
  configured weights and canonical rejection order through the ordinary
  decision path. Mutation RED/GREEN in worker report. Direct action guards
  remain strict; stock does not travel; finite JS-safe route expiry 100000.
- Connected browser UI committed/merged earlier; integrated frontend **312**
  tests, typecheck and scratch production build PASS.
- Integrated real Chromium `smoke:connected`, `smoke:fde15`,
  `smoke:live` PASS. Connected: one arrival, delivery tick5, conserved
  power3000/wage8000, 59 autonomous decisions, post-resupply production,
  finaltick16, zero navigation mutations/page errors. Live: population101
  reset/identity rotation and CLI hash parity.
- Actual listener restart probe PASS: connection loss gates controls,
  explicit authoritative resnapshot observes new instance/re-enables controls,
  SSE reconnects, zero mutation retries/page errors; SIGTERM exits [0,0].
- Independent fresh Codex Luna review at source revision: no new blocking
  semantic defect, F1-F5 resolved, **74** focused Rust tests pass. HOLD only
  because full verification was still running and freeze approval remains.
- Strict integrated workspace Clippy and fmt PASS.
- Final integrated release 240-tick regression PASS, **1 test**, **105.80s**.
- Both Flash worktrees and final Luna review worktree released/closed/removed,
  branches pruned after reports archived. No active/reclaimable worker remains.

## Still running

`scripts/verify.sh` launched at the source revision, one Cargo job,
incremental/debug symbols off, private target `target/codex-coordinator` and
TMPDIR `target/codex-tmp`. Unified exec session **71693**. Log:
`/tmp/fde-integrated-final-rust.log`.

It has passed >1000 tests with no failure, currently the long debug runtime
tests (including 240 ticks and atomic limit exhaustion). After workspace it
runs core-only then dependency audit. Do not cancel or report final PASS yet.
Release session 89895 has completed; log:
`/tmp/fde-integrated-final-release240.log`.

## Next

Finish full script, collect exact workspace/core-only totals, preserve any
failure and fix test-first if found. Confirm source remains unchanged from the
reviewed revision, diff/fmt clean, and no reclaimable workers. Record final
acceptance evidence/exact revision and ask user before byte freeze per
`docs/decisions/0006-v1-freeze-policy.md`; do not start G17 before that gate.

Authoritative reports:
`docs/handoffs/2026-10-29-worker-luna-connected-laboratory.md`,
`docs/handoffs/2026-10-29-worker-luna-connected-browser.md`,
`docs/handoffs/2026-10-29-worker-luna-g07-final-review.md`.
Full history and logs in `docs/progress/g07-ledger.md`.
Browser/frontend logs: `/tmp/fde-integrated-final-{connected,story,live,reconnect,ui,types,build}.log`.
Standalone restart probe: `target/codex-tmp/reconnect-smoke.cjs`.
