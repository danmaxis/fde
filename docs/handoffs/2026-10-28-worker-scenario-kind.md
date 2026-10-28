# WORKER_REPORT: scenario-kind (validated laboratory-kind marker)

Base 7db2ac1. Uncommitted diff is the deliverable. Not committed, not pushed.

## Changed files
- crates/fde-runtime/src/scenario.rs: `LaboratoryKind { Standard (default), FuelShortage, Fde15 }`; `Scenario.laboratory_kind`; `validate_kind`; `rebuild` dispatch used by `reseed`/`resize_with_space`; builders record their kind; doc comments no longer say "fails closed".
- crates/fde-runtime/src/lib.rs: re-export `LaboratoryKind` only. Reset paths needed no change: they already go through `reseed`/`resize`/`resize_with_space`.
- NEW crates/fde-runtime/tests/laboratory_kind.rs (14 tests).
- Replaced the two assigned tests: tests/fuel_shortage.rs (`a_fuel_shortage_reset_rebuilds_the_same_kind_and_continues_equally`) and tests/fde15_scenario.rs (`an_integrated_scenario_reset_rebuilds_the_same_kind_and_continues_equally`). Plus an import line in each.
- Mechanical `laboratory_kind: Default::default(),` in the `Scenario { .. }` literals: contract_commands, justice_commands, remote_arrivals, justice_schedule.

## RED (before the implementation; type and field stubbed, no behaviour)
`cargo test -p fde-runtime -j2 --test laboratory_kind`: 2 passed, 12 failed:
```
test a_fuel_shortage_keeps_its_kind_in_a_spatial_resize ... FAILED
test a_kind_that_does_not_match_what_was_generated_is_rejected ... FAILED
test a_custom_scenario_cannot_claim_a_scarcity_kind ... FAILED
test a_resize_rebuilds_the_same_kind_with_absolute_stocks_and_scaled_derived_fields ... FAILED
test a_reset_preserves_declared_tuning ... FAILED
test an_integrated_scenario_cannot_carry_a_space ... FAILED
test the_standard_reset_is_still_the_standard_laboratory ... ok
test the_constructors_record_their_kind ... FAILED
test scarcity_kinds_are_recorded_on_the_wire_and_round_trip ... FAILED
test a_kind_without_spatial_support_rejects_a_spatial_resize ... FAILED
test the_standard_laboratory_keeps_its_exact_wire_form ... ok
test an_integrated_resize_below_its_cast_is_a_typed_error_and_changes_nothing ... FAILED
test a_fuel_shortage_reset_with_another_seed_rebuilds_the_same_kind ... FAILED
test an_integrated_reset_with_another_seed_rebuilds_the_same_kind ... FAILED
test result: FAILED. 2 passed; 12 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s
```
Typical assertions: `left: Standard right: FuelShortage` (constructors), `left: None right: Some(InvalidScenario)` (space on fde15), `left: Err(InvalidConfig) right: Err(InvalidScenario)` (resize below cast).
The two old fail-closed tests, once the implementation existed, correctly failed: `fde15_scenario.rs:703 left: Ok(()) right: Err(InvalidConfig)` (the fuel_shortage one is masked by cargo's fail-fast across binaries in that run, same expectation).

One RED-run mistake of mine, fixed: my first `assert_reset_rebuilds_the_same_kind` took the "before" snapshot after 2 ticks (fuel already consumed). Fixed to snapshot the opening state and assert the run consumed stock. Another: expected FDE-15 opening power available == 3000, but it is held by the first contract period (available 0, same as a freshly built scenario); the replacement test now compares the post-reset state hash to a fresh scenario with the new seed.

## GREEN
- `cargo test -p fde-runtime -j2 -- --skip two_hundred_forty_ticks_preserve_world_and_finite_credit_stock`: all binaries ok. Includes laboratory_kind 14/14, fde15_scenario 10/10, fuel_shortage 3/3, admission_batch 4/4 (12-tick golden hash `d885ba8d…5647` unchanged), maintenance_schedule, and `the_default_laboratory_is_unchanged…`.
- `cargo test -p fde-server -p fde-cli -j2`: all ok (9, 12, 13 tests).
- `cargo clippy --workspace --all-targets -j2 -- -D warnings`: clean.
- `cargo fmt --all -- --check`: clean (after hand-fixing my block in fde15_scenario.rs; rustfmt run on the new test file only). `git diff --check`: clean.

## Decisions
1. Wire: `#[serde(default, skip_serializing_if = "LaboratoryKind::is_standard")]`, variants snake_case (`fuel_shortage`, `fde15`). Standard and custom scenarios serialize with no new key: byte-identical wire and hash (test + golden hash). "Versioned" is carried by `schema_version` plus append-only variant names; no separate version number.
2. Validation (`validate_kind`): non-laboratory must be Standard. A laboratory must carry its kind's identity: scarcity catalogue (resources 3/4/5 = fuel/spare parts/power) iff kind is scarcity, and organization count 1/1/3. Fde15 also requires population >= 5, organizations 1..=3 present, and no `laboratory_space`. I first tried exact counts (resources, recipes, accounts) but `maintenance_schedule.rs` legitimately extends a standard laboratory with a recipe, so only identity markers are checked (extended laboratories stay valid).
3. `reseed`/`resize`/`resize_with_space` call `rebuild(kind, ..)`. Population, tuning (`config`) and explicit actor selection are preserved; derived fields (actors, accounts, bindings, budget, space-derived limits) are rebuilt.
4. Spatial support: Standard and FuelShortage support a space (the shared builder already placed people/market). Fde15 rejects `resize_with_space` (and `reset_laboratory_with_space`) with `InvalidScenario`; state is unchanged (test compares save_json). Never falls back to the standard laboratory.
5. Minimum population: Fde15 below 5 on reseed/resize gives `InvalidScenario`, state unchanged.
6. Typed errors reuse `RuntimeError::InvalidScenario` (see requested changes).

## Requested shared-contract changes
- Optional: dedicated `RuntimeError` variants (e.g. `PopulationBelowKindMinimum`, `KindWithoutSpace`) for sharper host messages. Not done: `RuntimeError` is matched exhaustively in fde-server/src/runtime_backend.rs:254, which I may not edit.
- fde-server/fde-cli expose no kind today. To let a UI/CLI pick or display a scarcity laboratory, they need to read `runtime.scenario().laboratory_kind` and construct `Scenario::fuel_shortage_laboratory`/`fde15_laboratory`. Server `runtime_backend.rs` labels scenario id as "laboratory"/"laboratory-spatial" regardless of kind.

## Known gaps
- Step 4 (deduplicating the three builders) NOT done: the fde15 builder differs in organizations, justice, contract, memberships and account layout, and merging them risks the standard hash for no behavioural gain. Recorded as a gap.
- No runtime-level rule that tuning edited after construction is reapplied across a kind change (kinds never change; reseed keeps the original scenario config, as before).
- Downgrade not tested: a binary predating the marker ignores the key (Scenario has no deny_unknown_fields) and would read a scarcity scenario as Standard. I did not verify what its validation does with that.
