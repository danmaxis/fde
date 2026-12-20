# Worker report: arbitration fixes after the V3 review

## Files changed
- `crates/fde-core/src/arbitration.rs`
- `crates/fde-core/src/arbitration/resolver.rs`
- `crates/fde-core/tests/arbitration_rules.rs`
- `crates/fde-core/tests/arbitration_resolver.rs`
- `WORKER_REPORT.md`

Every finding was confirmed by a test that failed first (new error variants were
added before the tests ran, so failures are by behaviour, not by compile error).

## Findings
All five were real defects.

| Finding | Test(s) | Failure before the fix | After |
|---|---|---|---|
| F1 | `a_claim_with_its_floor_that_overflows_is_refused_not_spent`, `two_claims_on_one_thing_that_overflow_are_refused_not_undercharged`, `exact_equality_at_the_top_of_the_range_is_admitted_and_charged_whole` | `left: Ok(Resolution { ... Admitted ... free: {..: 0} }) right: Err(Overflow)`; exact-equality test already passed (boundary regression) | pass |
| F4 | `a_bundle_short_from_the_start_is_never_contended`, `a_requirement_made_false_does_not_hide_a_shortage_from_the_start`, `a_pool_counts_what_the_bundle_itself_uses_before_it_is_contended`, `pool_contention_names_only_who_took_what_was_there`, `pool_contention_does_not_name_who_forbade_a_candidate_that_was_never_there` | `left: NotAdmitted { skipped: [(0, Contended {cash 1, by: [1]})] } right: ... ShortFromStart { cash 2 }`; `PoolContended { pool: 0, by: [] }` instead of `PoolShortFromStart`; `by: [1, 2]` instead of `[2]`; `by: [2, 1]` instead of `[2]` | pass |
| F5a | `a_group_is_charged_once_under_the_key_of_its_unit`; changed expectation of `a_member_left_out_or_given_nothing_says_why` (`by: [key(100)]` -> `[key(2)]`, the key of the group's unit) | `by: [100, 101]` instead of `[1]`; `by: [100]` instead of `[2]` | pass |
| F5b | `only_members_with_a_positive_grant_are_charged_for_their_private_claims` | already passed before (zero-share members were already skipped); kept as regression. The double evaluation of private claims is removed in code (not observable by a test) | pass |
| F5c | `a_group_with_a_private_claim_on_the_shared_thing_is_refused`, `a_group_with_private_pools_is_refused`, `an_empty_group_is_refused` | `left: Ok(Resolution { ... Group ... })` instead of `Err(...)` | pass |
| F6 | `host_rank_errors` (rewritten), `part4_host_rank_where_given_draw_elsewhere` (fixture moved to separate phases) | `assertion failed: matches!(order_units(HostPriority, ..[ranked follow-up, unranked regular]), Err(MixedHostRank { phase: 1, .. }))` | pass |
| Pools | `a_pool_that_repeats_a_candidate_is_refused` | `Ok(Resolution { ... Admitted { pools: [[time 1, time 1]] } ...})` instead of `Err(RepeatedPoolCandidate)` | pass |

## Decisions
- New `ArbitrationError` variants: `EmptyGroup`, `GroupPrivateClaimOnSharedThing`, `GroupPrivatePools`, `RepeatedPoolCandidate`. All are checked in `resolve` before the pass. `Overflow` existed.
- `fit` now returns `Result<Result<Take, Reason>, ArbitrationError>`. It builds on `examine`, which judges a bundle against a state with the bundle's own use (claims, then pools) counted. The bundle is examined against the start first; only if it fits is it examined against the present state, and only then can the reason be `Contended`, `PoolContended` or `RequirementFalse { by: Some }`.
- `Contended.by` = all units that took of that thing (each charge records a unit once per thing). `PoolContended.by` = units that took, or made unable, a candidate of the pools up to the failing one that was usable at the start (more free than the bundle's own claims use, and able) and is not now; sorted by position in the order of the tick. For binary candidates this is never empty; for non-binary candidates it is not guaranteed (documented as binary on `Pool`).
- A group is charged once per thing under its unit's key; the debits of all granted members and the shares are summed with checked adds and charged in one call.
- Limits counters use checked adds (`Overflow`). No test: it would need `usize::MAX` entries.
- `saturating_sub(floor)` for a group's supply is kept (clippy insists, and it is a clamp at "nothing above the floor", never a wrong amount); commented in code.
- Host rank (F6): validated per phase over all classes, subphases and priorities; `MixedHostRank.subphase` is the first unit without a rank, `RepeatedHostRank.subphase` is that of the second unit with the rank. Rank may repeat across phases; a phase without ranks is drawn.
- In my own new F6 assertion I first expected the wrong order (class before subphase); corrected to `[1, 0, 2]` (phase, subphase, then class).

## Not done
- Nothing from the brief left undone. The limits counters' checked adds have no test (see above).
- Non-binary pool candidates are not supported beyond documentation.

## Final output lines
- `cargo test -p fde-core --test arbitration_rules --test arbitration_resolver`: `test result: ok. 26 passed; 0 failed` (resolver), `test result: ok. 30 passed; 0 failed` (rules)
- `cargo clippy -p fde-core --all-targets -- -D warnings`: `Finished dev profile [unoptimized + debuginfo] target(s)`
- `cargo fmt -p fde-core --check`: exit 0, no output
