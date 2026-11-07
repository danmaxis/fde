# WORKER_REPORT — runtime-followups (from a33e7f3)

Nothing is committed. Agent completion is not coordinator acceptance.

## Changed files
- `crates/fde-runtime/src/justice.rs`: `fire` maintains the travel cursor (task 1).
- `crates/fde-runtime/src/lib.rs`: step 8 times justice via `Profiler::extend` (task 3).
- `crates/fde-profiler/src/lib.rs`: new `Profiler::extend`, shared `elapsed_since`, 4 unit tests.
- NEW `crates/fde-runtime/tests/followup_custody_travel.rs` (2 tests)
- NEW `crates/fde-runtime/tests/followup_arrears.rs` (2 tests)
- NEW `crates/fde-runtime/tests/followup_profile.rs` (3 tests)

Not touched: scenario.rs, core, other crates, Cargo files, docs, AGENTS.md, IMPLEMENTATION.md.

## Task 1: travel cursor for scheduled custody

Finding: core custody does change an in-transit journey. `execute_legal_order(Custody)`
calls `apply_status_inner(Detained)`, which calls `interrupt_travel_after_status`. The journey
becomes `Interrupted` and the position becomes `Unknown`. So the change was real.

Immediate path, for reference (`apply_command`):
- A position change out of `InTransit` cites the prior `travel_causes` entry.
- The cursor is only inserted by `StartTravel`.
- It is removed once the actor is no longer in transit.

Scheduled path (`justice::fire`), now identical:
- It records the target's position and travel cursor before the call.
- On an applied order whose position left `InTransit`, it adds the cursor to the event causes.
- On an applied order, the cursor is removed if the target is no longer in transit, and kept otherwise.
- A rejected order changes nothing.

Fixture: `Scenario::laboratory_with_space` economy (located accounts, as in `spatial_laboratory.rs`).
It is rebuilt with an org that holds Issue/Execute authority and a custody order, plus
`with_initial_positions`. A 4-tick route starts at tick 1. Custody lands at tick 3, immediately or
scheduled at tick 2 for tick 3.

RED (before the `justice.rs` change):
```
test an_immediate_custody_order_cites_and_clears_the_travel_cause ... ok
test a_scheduled_custody_order_cites_and_clears_the_travel_cause ... FAILED
custody [7] must cite the journey cause 13
```
GREEN: `followup_custody_travel` 2 passed. The `justice_activity` (3) and `justice_schedule` (8) targets still pass.

Each test checks:
- The custody event cites the latest journey cause.
- The journey is `Interrupted`, the position is `Unknown`, and the person is detained.
- The `travel_causes["1"]` cursor is absent in the save.
- A save/load copy matches 5 further steps exactly.
- No `journey_progressed` event follows after tick 3.

Note on "agree": the immediate order cites the tick-2 progress, because commands run before journey
progress. The scheduled order cites the tick-3 progress, because step 8 runs after journeys. Both
cite "the then-current cursor", which is what the test asserts. The event IDs legitimately differ.

## Task 2: local arrears — unreachable through valid inputs (no forced test)

Core records a local `Arrears` event (`settle_contract_period`, economy.rs ~3030) only when
`elapsed + arrears > number of standing holds`.

Why that cannot happen through the runtime:
- Creation takes one goods hold and one payment hold. Every settlement takes the next hold, or
  fails the contract with `next_period_unfunded`. An active contract therefore always holds one
  period. An uninterrupted period has `elapsed == 1`, so it needs no extra funds.
- A shortfall therefore needs a skipped period. The runtime visits each period on its first tick.
- The only skip is an audited `contract_period_rejected`. For a local contract the only repeatable
  rejection is `ensure_controls`: an owner that is not alive, or a dissolved org.
- That state is terminal:
  - No code path revives a person or undissolves an org.
  - `Released`/`Detained` on a dead person is `InvalidObservation`.
  - Local contracts have no suspend or resume. Those controls require `route.is_some()`.
  - `DeferPeriod` and the shipment-failure Arrears rows are remote-only. They have a route, so
    `due_local_contract_periods` excludes them.
  - Host `SettleLocalPeriod` and the `contract:settle:` ID prefix are rejected by `apply_command`,
    so a host cannot force a conflict-skip.
- So no later settlement can follow the rejection, and the arrears branch is never reached.

Evidence tests (characterisation; they pass on the first run, so there is no RED):
- `skipped_periods_stay_rejected_and_never_become_arrears`:
  - A dead customer over ticks 1..8 produces rejected events on 2..8, all with no effects.
  - The contract stays `active` with `next_period == 1` and `arrears == 0`.
  - There are 0 `Arrears` events.
  - Full input-log replay reproduces the hash.
- `a_dead_party_cannot_be_restored_so_no_later_period_follows`:
  - `Released` and `Detained` on the dead person are `Rejected`.
  - The person stays dead and there are no arrears or `contract_period_arrears` events.

The doc comment in the file says that if any link of this chain changes, the arrears branch becomes
reachable and needs its own end-to-end test (kind, effects, `InsufficientResources`, causes, replay).
The `contract_period_arrears` branch in `settle_local_contract` is left in place as a defensive path.
I did not add a test that forces it, and I did not fabricate state.

## Task 3: justice wall time inside `scheduled_work`

Decision: add `Profiler::extend(phase, tick, started, work_items)`. It adds saturating elapsed and
work to the latest retained sample with the same phase and tick, and never creates a sample.

Why not reorder:
- Finishing `scheduled_work` after step 8 would make the one span include `prior_activities`,
  `prior_journeys` and needs/decisions, which are their own phases.
- Those nested, inclusive phases would then be double counted. That is wrong attribution.
- Time-splitting the span would need a duration API anyway.

Effects of `extend`:
- It shares stale-token and clamp rules with `finish`, through the new `elapsed_since`.
- It is a no-op when disabled, and takes no clock reading then.
- With no matching retained sample, it counts a `stale_span` and records nothing.
- The 8 × 32 = 256 capacity is unchanged, because no sample is added.
- The count stays in the first sample via `due_count`; `extend` adds 0 work.
- Nothing canonical is touched.

RED:
- Profiler tests: `error[E0599]: no method named 'extend' found for struct 'Profiler'`.
- Runtime (before wiring): `scheduled_work at the justice tick (11012 ns) must include the justice
  time, idle median 11683 ns`. The other two runtime tests passed, as they assert unchanged properties.

GREEN:
- fde-profiler lib 11 and integration 4 (+1 ignored).
- `followup_profile` 3 passed, run 6 times (the timing test is a 100-item justice tick against a
  10x idle median, large margin).

## Verification (final)
- `cargo test -p fde-runtime -j2 -- --skip two_hundred_forty_ticks_...`: all targets pass
  (unit 4, admission 4, batch_profile 5, contract_commands 8, contract_schedule 5,
  followup_arrears 2, followup_custody_travel 2, followup_profile 3, fuel 3, justice_activity 3,
  justice_commands 11, justice_schedule 8, maintenance 7, population 10, production 4,
  remote_arrivals 9, runtime 17, spatial 9).
- The 12-tick golden in `admission_batch.rs` is unchanged and passes.
- `cargo test -p fde-profiler -p fde-cli -j2`: all pass.
- `cargo clippy --workspace --all-targets -j2 -- -D warnings`: clean.
- `cargo fmt --all -- --check` and `git diff --check`: clean.
- The 240-tick test was skipped as instructed.

## Requested shared-contract changes
None required. Ledger/plan wording to update (coordinator-owned):
- Close the "scheduled custody does not yet maintain the travel cursor" item.
- Close the justice-duration item (`worker-justice-schedule.md`, "Requested shared-contract changes", item 1).
- Record local arrears as unreachable, with the chain above, instead of "reachable only after rejected periods".

## Known gaps
- The task-3 timing assertion is wall-clock based. It uses a wide ratio, but is theoretically
  sensitive to a pathological scheduler stall inside the idle median ticks.
- Scheduled custody events keep `actor: None`, while the immediate event carries the target as actor.
  I left this as is, because it is outside the assigned fix.
- If core later gains a way to restore a dead owner or suspend local contracts, task 2 needs a real
  end-to-end test.
