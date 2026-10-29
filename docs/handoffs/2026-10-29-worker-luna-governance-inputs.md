# G07 step-8 governance scheduler coverage

## Change

Added typed `CreateInternalGroup`, `OpenStrategicConflict`, and
`ResolveStrategicConflict` institution commands using the existing synchronous
World APIs. The runtime still accepts host-resolved requests, validates
request/authorization/commitment ticks against `due`, and applies due work in
the existing step-8 institution phase with the established cursor, causal,
retry, staging, and fatal-error behavior.

Tests cover scheduled group creation and replay continuation, committed
strategic operation cost during conflict resolution, direct applied/denied/
downgraded split-attempt outcomes, and nested operation tick mismatch refusal.
Immediate and due semantics remain as before; governance stays after justice
in step 8, and one event is emitted per fired item.

## Verification

- RED observed first: `CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/home/ai-debian/projects/fde/target cargo test -p fde-runtime --test institutions_schedule -j1` failed to compile with absent `CreateInternalGroup`, `OpenStrategicConflict`, and `ResolveStrategicConflict` variants. The initial test also had a `causes`/`caused_by` assertion typo, corrected before implementation.
- Intermediate run: 17 passed, 1 failed; the proposed split denial fixture actually produced a valid split. Replaced it with a genuine insufficient-capacity case and added explicit `Denied`, `Downgraded`, and applied receipt assertions.
- Shared-target rerun hit a stale cross-worktree artifact missing the preexisting institution exports. The coordinator authorized an isolated worktree target; no cache was cleaned.
- GREEN: `TMPDIR=/home/ai-debian/orca/workspaces/fde/luna-governance-inputs/target/tmp CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/home/ai-debian/orca/workspaces/fde/luna-governance-inputs/target CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 cargo test -p fde-runtime --test institutions_schedule -j1` passed: **21 passed, 0 failed, 0 ignored** (0.36s).
- `git diff --check` passed. `rustfmt --check --edition 2024` reported formatting diffs; no formatting pass is claimed. No workspace build or Clippy result is claimed.

## Files

- `crates/fde-runtime/src/institutions.rs`
- `crates/fde-runtime/tests/institutions_schedule.rs`

## Decisions and gaps

- Core remains responsible for domain validation; the host supplies all request
  authority, authorization, conflict choices, operation commitments, and ticks.
- Conflict commitments with real operations are passed through the core API;
  their operation ticks must equal the enclosing scheduled due tick.
- The judicial phase choice remains unchanged. The runtime does not synthesize
  native effects, authority, or costs.
- No broader workspace, format, or Clippy claim is made here.
