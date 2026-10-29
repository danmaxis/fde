# WORKER_REPORT — budget-preflight (F5)

Base 948ca8a. Uncommitted diff only. Not committed, not pushed. Agent completion is not coordinator acceptance.

## Changed files
- NEW `crates/fde-runtime/src/budget.rs` — versioned estimator, retention check.
- NEW `crates/fde-runtime/tests/budget_preflight.rs` — 11 tests.
- `crates/fde-runtime/src/lib.rs` — `mod budget` + re-exports; `RuntimeError::BudgetTooSmall { required, available }`; `RuntimeConfig::validate` ends with `budget::check_retention`; read-only `Runtime::tick_budget()`.
- `crates/fde-runtime/src/scenario.rs` — the three copies of the `pop×240×8+100000` heuristic and the one in `resize_with_space` now call one function, `laboratory_default_events` (same value).
- `crates/fde-server/src/runtime_backend.rs` — one added arm in `runtime_error`: `BudgetTooSmall` -> `RUNTIME_BUDGET_TOO_SMALL` (required: the match is exhaustive).

## Estimator (BUDGET_ESTIMATOR_VERSION = 1)
`estimate_tick_budget(&World, &RuntimeConfig) -> Result<TickBudget, BudgetError>`; pure core `TickBudget::from_inputs(&BudgetInputs)`. All u64 checked; overflow -> `BudgetError::Overflow` (maps to `RuntimeError::Overflow`). Per-phase events (work in the struct):

| phase | events |
| --- | --- |
| commands | `max_pending` |
| scheduled_work | `(shipments + max_pending) + maintenance + production + 2*(contracts + max_pending)` |
| needs | `people` |
| decisions_and_admissions | `2*actors` |
| prior_activities | `actors` |
| prior_journeys | `people` |
| justice (step 8) | `max_commands` (pending justice only comes from accepted commands) |
| validation_hash_diff | 0 (work = `people`) |

`+ max_pending` terms cover shipments/contracts a command can create in the same tick. A test pins each phase value for a fixed input, so any formula change must bump the version.

## Preflight
`RuntimeConfig::validate` (called by `Scenario::validate`, hence by `Runtime::new*`, `replay`/`load_json`, and every reset/rebuild) refuses `max_events < bound` with `BudgetTooSmall`. Resets build the new `Runtime` fully before swapping, so a refusal leaves the old one byte-identical (tested through `save_json` and epoch). An explicit `max_events` is never enlarged; `resize` only regenerates `max_events` when it equals the old *default*. Three limits stay separate: per-tick bound (estimator), retained history (`config.max_events`), transport (host, not core). I did **not** add fields to `ExecutionLimits`: fde-cli, fde-server and tests build it with struct literals, so a new field would break files outside my assignment.

## Wire/hash decision
`max_events` is serialized in `RuntimeConfig` and so in the scenario hash. I therefore kept the declared default value (`pop×240×8+100000`) unchanged and made the estimator a validation floor, not a new default. Nothing new is serialized (the estimator version is not in canonical state; it is reported by `tick_budget().version`). Golden 12-tick hash test (`admission_batch`) passes unchanged. A test proves default >= bound for populations 1, 2, 30, 500, 3000. "Estimator × horizon" as the default would change the hash; it is possible only with a deliberate freeze-time hash change.

## RED
`cargo test -p fde-runtime --test budget_preflight` before implementation: compile errors, e.g.
`error[E0599]: no variant named BudgetTooSmall found for enum RuntimeError`,
`error[E0599]: no method named tick_budget found for struct Runtime`,
unresolved imports `BUDGET_ESTIMATOR_VERSION, BudgetError, BudgetInputs, TickBudget, estimate_tick_budget` (could not compile; API absence only).
Behaviour RED via mutation (preflight call replaced by `Ok(())`): `budget_one_below_the_bound_is_refused`, `one_event_budget_is_refused_at_construction`, `reset_to_a_population_that_no_longer_fits...` FAILED; `refused_budget_is_also_refused_through_save_restore` passed under the mutation, so I tightened it to assert `BudgetTooSmall { available: 1, .. }`. Restored afterwards.

## GREEN
- `budget_preflight`: 11 passed (incl. exact-bound tick executes; bound-1 refused; reset byte-identical; determinism/version; overflow; default >= bound; standard/fuel-shortage/FDE-15 construct and run).
- `fde-runtime -j2 --no-fail-fast -- --skip two_hundred_forty...`: every binary ok (admission_batch golden 4 passed) **except** one test, below.
- `fde-server` + `fde-cli`: all ok. `cargo clippy --workspace --all-targets -D warnings`: clean. `cargo fmt --all -- --check`, `git diff --check`: clean.

## Requested change (blocking: needs coordinator)
`crates/fde-runtime/tests/runtime.rs::limits_fail_atomically_without_losing_history` now FAILS at `Runtime::new(s).unwrap()` (line 246): it builds a runtime with `max_events = 1`, exactly the case this task requires to be refused at construction. I was not allowed to edit that file and did not weaken it. Its intent (exhaustion fails atomically, no trimming, `step_n(10_001)` rejected, save unchanged) is preserved in my new `retention_exhausted_after_preflight_fails_atomically`. Suggested resolution: change `runtime.rs` to assert `Runtime::new` returns `BudgetTooSmall` for `max_events = 1`, and drop the now-duplicated exhaustion half, or point it at the new test.

## Known gaps
- Bound is a worst-case upper bound driven by `max_commands`/`max_pending` ceilings (justice term = `max_commands`), so it is loose (~11k for the default laboratory); tight "estimate vs actual consumption" comparison per phase (plan §2) is not done. I only assert actual <= bound for the exercised ticks.
- Floor covers one tick; horizon-scaled default and a host retention/transport budget (`ExecutionLimits` fields) are not implemented (see above).
- New pipeline phases/jobs from the other workers will need `BudgetInputs` entries and a version bump.
- 240-tick test skipped as instructed.
