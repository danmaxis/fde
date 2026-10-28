# FDE implementation

Read `FDE_Documentacao_v0.2/docs/` and `IMPLEMENTATION.md` before changing contracts.

- Implement in gated order 11 -> 12 -> 13 -> 08 -> 07 -> 17. Full domain MVP, not placeholder handlers.
- Core is synchronous and deterministic, with no required environment, tiles, UI, HTTP, async runtime, filesystem, or game API.
- World-specific external-observation authority, precedence, tie-breaking and protected-character policy belong in the host, not core. Core validates already ordered canonical inputs and domain invariants.
- Keep environment contracts and concrete environment addon separate from core. Shared IDs/quantities live in `fde-types`; avoid dependency cycles.
- Suspension preserves the titular assignment; use an existing active co-holder or appoint an eligible temporary holder. Guilt removes; proven innocence restores and ends temporary service. Preserve history.
- Scenario tuning is validated/versioned configuration. UI sliders/presets/buttons are consumers; changing configuration must be auditable and replayable. Never make invariants configurable.
- Unknown, unsupported, temporary unavailability, stale, and known zero are distinct. Features are not stocks; native production must not be counted twice.
- Checked integer/fixed-point quantities, integer ticks, stable IDs, ordered collections and explicit versions. No wall time in canonical state.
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
