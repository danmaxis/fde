# Runtime scenario repair report

## Changed files

- `crates/fde-runtime/src/scenario.rs`
- `crates/fde-runtime/tests/daily_life.rs`
- `crates/fde-runtime/tests/kind_reset.rs`
- `crates/fde-runtime/tests/connected_laboratory.rs`
- `WORKER_REPORT.md`

The implementation is in commits `a476798` and `8ba2e9b`. The task changes are limited to the assigned runtime scenario and runtime scenario test files.

## RED/GREEN evidence

Commands below used a worktree-private `.task-target` and `.task-tmp`, with `CARGO_INCREMENTAL=0`, `CARGO_BUILD_JOBS=1`, and debug info disabled.

- Headless services: before the default logical-space repair, the focused debug test `daily_life_without_host_space_gets_canonical_local_services` failed because the scenario had no deterministic space. After the repair, `cargo test -p fde-runtime --test daily_life -- --skip daily_life_supports_every_actor_and_keeps_all_needs_above_zero_for_240_ticks --nocapture` passed all 5 selected tests.
- Daily Life paid work: at `economic_value = 250`, the 24-tick characterization failed with `actor PersonId(1) has no paid Work settlement within 24 ticks`. At `5_000`, `cargo test -p fde-runtime --test daily_life every_daily_life_actor_settles_paid_work_within_24_ticks -- --nocapture` passed (1 passed; 5 filtered out).
- Connected FDE-15 paid work: the newly added 30-actor/24-tick receipt test was RED at `250` with `connected FDE15 actor 1 has no paid Work settlement within 24 ticks`. At `5_000`, `cargo test -p fde-runtime --test connected_laboratory connected_fde15_all_30_actors_settle_paid_work_within_24_ticks -- --nocapture` passed (1 passed; 7 filtered out).
- Both paid-work paths use `action_settled` events for action 3, so the assertions require actual settlements for all 30 actors. The increase applies only when a spatial scenario is built; standard and nonspatial FDE-15 keep their previous value and behavior.
- The post-checkpoint finite-horizon acceptance command was `cargo test --release -p fde-runtime --test daily_life daily_life_supports_every_actor_and_keeps_all_needs_above_zero_for_240_ticks -- --nocapture`. Result: 1 passed; 5 filtered out; 156.04 seconds. This acceptance test checks all 30 actors' food and work settlements, all six needs staying positive through 240 ticks, and selection of the three local restorative service actions.
- `cargo fmt -p fde-runtime -- --check` passed. Earlier focused checks also passed the 8 `kind_reset` tests, 10 nonspatial FDE-15 scenario tests, 7 connected FDE-15 tests, and focused service/capacity, scarcity, replay, save/load, and profiler invariance checks.

## Decisions and remaining limits

- `daily_life` serializes as `daily_life`; headless Daily Life receives deterministic logical sites so local capabilities and service bindings remain explicit. Explicit host-provided locations continue to be validated. Actors lacking a local binding receive `MissingBinding` and do not receive restorative action bindings.
- Three real service definitions per site bind SeekSafety, Comfort, and Wellbeing to declared facility capability, finite capacity, and explicit availability. Self-service is declared with minimum staffing zero; no free stock or suppressed need decay is introduced.
- Stable account IDs and total opening food/credits are preserved when stocks move into appended site accounts. Generator fuel/parts remain finite and intentionally short beyond the declared 240-tick operating/maintenance horizon; no automatic dispatch or stock refill was added.
- The requested 1,000-tick characterization and Stage 2 automatic dispatch remain outside this runtime repair and can be handled by the coordinator later.
