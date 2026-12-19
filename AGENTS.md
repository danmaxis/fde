# FDE implementation

Read `FDE_Documentacao_v0.2/docs/` and `IMPLEMENTATION.md` before changing contracts.

These rules are binding. The section "Where things are" at the end is
information, not rules.

## Order of work

- Implement in gated order 11 -> 12 -> 13 -> 08 -> 07 -> 17. Full domain MVP, not placeholder handlers.

## Design rules

- Core is synchronous and deterministic, with no required environment, tiles, UI, HTTP, async runtime, filesystem, or game API.
- World-specific external-observation authority, precedence, tie-breaking and protected-character policy belong in the host, not core. Core validates already ordered canonical inputs and domain invariants.
- Keep environment contracts and concrete environment addon separate from core. Shared IDs/quantities live in `fde-types`; avoid dependency cycles.
- Suspension preserves the titular assignment; use an existing active co-holder or appoint an eligible temporary holder. Guilt removes; proven innocence restores and ends temporary service. Preserve history.
- Scenario tuning is validated/versioned configuration. UI sliders/presets/buttons are consumers; changing configuration must be auditable and replayable. Never make invariants configurable.
- Unknown, unsupported, temporary unavailability, stale, and known zero are distinct. Features are not stocks; native production must not be counted twice.
- Checked integer/fixed-point quantities, integer ticks, stable IDs, ordered collections and explicit versions. No wall time in canonical state.

## Working rules

- Write a failing test first for behavior changes, observe it fail, implement, and run tests. Never weaken tests to obtain a pass.
- Parallel workers edit only assigned files. Request shared-contract changes from the coordinator. Do not edit root Cargo.toml/Cargo.lock, AGENTS.md, or IMPLEMENTATION.md unless explicitly assigned.
- Use the patch tool for file edits.  No destructive commands or changes to original documentation. Use Conventional Commits; push only when explicitly requested.
- Return changed files, exact failing/passing test evidence, decisions, and known gaps. Agent completion is not coordinator acceptance.

## Commit conventions

- When commits are permitted, use Conventional Commits:
  `<type>(<scope>): <summary>`.
- Keep commits focused and run relevant verification before committing.

## Parallel worktree routine

For each round of parallel worker tasks:

1. **Commit the integrated state first** (locally; push only when explicitly requested), so every worktree branches from a real commit. Never seed worktrees by copying uncommitted files.
2. **One fresh worktree and one fresh agent session per task.** Name the worktree after the task, branch it from that commit (pass the base explicitly; Orca defaults to `origin/master`), and deliver a self-contained brief: authoritative plan, assigned files, test-first rules, verification commands, and a `WORKER_REPORT.md` deliverable. Do not hand a new task to an earlier worker's session or worktree; reuse one only for a direct follow-up on the same task.
3. **Coordinator review and merge.** Review each diff, fix what review finds (test-first), merge into the integration branch, and re-run the full verification there. Agent completion is not acceptance.
4. **Clean up after merge.** Save the worker report to `docs/handoffs/`, record the round in the gate ledger, close the worktree's terminals, remove the worktree with `orca worktree rm` (or `git worktree remove`, never `rm -rf`), then `git worktree prune` and delete the merged branch.

`scripts/worktree.sh create|status|remove` performs steps 2 and 4 with these guards: it refuses a dirty checkout, verifies the base commit, and removes only work already present in the integration branch with its report committed.

## Where things are

Information as of 2026-12-19.

- **Gates:** 11, 12, 13, 08, 07 and 17 are accepted (07 by the user on
  2026-12-18). There is no v1 freeze. See the table in `IMPLEMENTATION.md`.
- **Current plan:** `docs/plans/2026-12-19-simul-tick.md` (branch
  `simul-tick`); its ledger is `docs/progress/simul-tick-ledger.md`. The plan
  before it, `docs/plans/2026-12-02-arrears-and-debt-recovery.md`, is built.
- **Current ledger:** `docs/progress/stage2-ledger.md`. New entries go at the end.
- **Contracts beside the specification:** `docs/world-execution-contract.md`
  (core World), `docs/g07-live-protocol.md` (HTTP API),
  `docs/replay-recorded-file.md` (recordings) and `docs/decisions/`.
- **All documents:** `docs/README.md` says which are current and which are history.
- **Crates:** `fde-types`, `fde-core`, `fde-runtime` (ticks, regime rules,
  scenarios), `fde-environment-api` (environment contracts), `fde-environment`
  (the concrete addon), `fde-host`, `fde-profiler`, `fde-cli` and `fde-server`.
  The viewer is `lab/replay`.

Commands:

| Purpose | Command |
|---|---|
| Full Rust verification (`$TMPDIR` must exist; default `/tmp/opencode`) | `bash scripts/verify.sh` |
| One test file | `cargo test -p fde-runtime --test stories` |
| Viewer: tests, then type check and build | `npm test`, `npm run build` in `lab/replay` |
| Python script tests | `python3 -m unittest scripts.test_serve_replay scripts.test_profile_sim` |
| Pinned v1 output | `python3 scripts/check-v1-freeze.py target/release/fde-cli` |
| Search seeds for the coverage tests | `scripts/sweep-seeds.sh` (usage in its header) |

`scripts/verify.sh` does not run the viewer or Python tests.

Tests in `crates/fde-server/tests/lab_replay_export.rs` compare the recordings in
`lab/replay/public/`, except `replay.json`, byte for byte with a fresh export. A
change to a recorded world needs its recording regenerated with the matching
ignored `export_` test.
