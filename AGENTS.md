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
