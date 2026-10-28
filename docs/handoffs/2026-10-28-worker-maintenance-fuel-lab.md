# WORKER_REPORT — maintenance as real work + fuel-shortage laboratory

Worktree `maintenance-fuel-lab`, branch `Danilo/maintenance-fuel-lab`, based on
`196508d` of `g07-integration`. Uncommitted diff is the deliverable. No commit,
no push, core/other crates/docs untouched.

## Changed files

| File | State | Purpose |
|---|---|---|
| `crates/fde-runtime/src/maintenance.rs` | new | `MaintenanceSchedule`, canonical job record, validation, due-job execution, derived availability, typed block reasons |
| `crates/fde-runtime/src/lib.rs` | modified (minimal) | `RuntimeConfig.maintenance` + validation, `Canonical.maintenance_jobs`, `HashView`, the `scheduled_work` call site, `run_production` derived-availability parameters, module/doc wiring |
| `crates/fde-runtime/src/scenario.rs` | modified | `Scenario::fuel_shortage_laboratory`; `build_laboratory` gained a `fuel_shortage: bool`; scarcity resources/accounts/recipe/schedules |
| `crates/fde-runtime/tests/maintenance_schedule.rs` | new | 7 tests: real stock issue, causal link, period persistence/replay, block→deny→resupply, declared-vs-derived, validation, wire form |
| `crates/fde-runtime/tests/fuel_shortage.rs` | new | 3 tests: full scarcity chain + recovery, reset fail-closed, default lab unchanged |

## Test-first evidence

### RED (before implementation)

`cargo test -p fde-runtime --test maintenance_schedule --test fuel_shortage -j2`

```
error[E0432]: unresolved import `fde_runtime::MaintenanceSchedule`
  --> crates/fde-runtime/tests/maintenance_schedule.rs:15:62
15 |     CausalEvent, Command, CommandPayload, LaboratoryOptions, MaintenanceSchedule,
   |                                                              ^^^^^^^^^^^^^^^^^^^ no `MaintenanceSchedule` in the root

error[E0609]: no field `maintenance` on type `RuntimeConfig`
   --> crates/fde-runtime/tests/maintenance_schedule.rs:105:21
105 |     scenario.config.maintenance = vec![overhaul(shop, provider)];
    |                     ^^^^^^^^^^^ unknown field

error[E0599]: no associated function or constant named `fuel_shortage_laboratory` found for struct `Scenario`
  --> crates/fde-runtime/tests/fuel_shortage.rs:37:19
37 |         Scenario::fuel_shortage_laboratory(19, LaboratoryOptions { population: 3 }).unwrap(),
   |                   ^^^^^^^^^^^^^^^^^^^^^^^^ associated function or constant not found in `Scenario`
```

Compiler also reported: "could not compile `fde-runtime` (test `fuel_shortage`)
due to 1 previous error" and "(test `maintenance_schedule`) due to 8 previous
errors". Full log: `/tmp/opencode/red-maintenance.txt` (session-local).

Second RED, observed while implementing, from my own fixture mistake:

```
failures:
---- completed_maintenance_issues_stock_and_causes_production stdout ----
thread ... panicked at crates/fde-runtime/tests/maintenance_schedule.rs:123:5:
assertion `left == right` failed
  left: Quantity(200000)
 right: Quantity(199000)
```

Diagnosis: in that first fixture production *produced* food into the same shop
account the maintenance job debited, so the net balance was zero. The assertion
was kept unchanged; the **fixture** was corrected (production now runs on Person
1's account, maintenance debits the cooperative shop), so the two jobs never
share a balance.

### GREEN (final)

`cargo test -p fde-runtime --test maintenance_schedule --test fuel_shortage --test production_schedule --test contract_schedule --test contract_commands --test remote_arrivals --test admission_batch --test spatial_laboratory --test population -j2`

```
tests/admission_batch.rs     test result: ok.  4 passed; 0 failed
tests/contract_commands.rs   test result: ok.  8 passed; 0 failed
tests/contract_schedule.rs   test result: ok.  4 passed; 0 failed
tests/fuel_shortage.rs       test result: ok.  3 passed; 0 failed
tests/maintenance_schedule.rs test result: ok. 7 passed; 0 failed
tests/population.rs          test result: ok. 10 passed; 0 failed
tests/production_schedule.rs test result: ok.  4 passed; 0 failed
tests/remote_arrivals.rs     test result: ok.  8 passed; 0 failed
tests/spatial_laboratory.rs  test result: ok.  9 passed; 0 failed
```

`tests/maintenance_schedule.rs` (7/7):
`completed_maintenance_issues_stock_and_causes_production`,
`the_granted_state_spans_the_period_and_survives_save_and_replay`,
`blocked_maintenance_denies_production_until_a_host_resupply`,
`a_completed_job_overrides_a_declared_unknown_availability`,
`uncovered_schedules_keep_their_declared_availability`,
`invalid_maintenance_schedules_are_rejected_at_construction`,
`no_maintenance_keeps_the_config_wire_form_unchanged`.

`tests/fuel_shortage.rs` (3/3):
`fuel_shortage_laboratory_shows_the_whole_chain_and_recovers`,
`a_fuel_shortage_reset_fails_closed_instead_of_switching_fixtures`,
`the_default_laboratory_is_unchanged_and_has_no_fuel_shortage_domain`.

`cargo test -p fde-runtime --test runtime -j2 -- --skip two_hundred_forty_ticks_preserve_world_and_finite_credit_stock`

```
test result: ok. 17 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out; finished in 14.08s
```

Extra (not in the required list, run for safety):
`cargo test -p fde-runtime --lib --test batch_profile -j2` → lib 2 passed,
batch_profile 5 passed.

`admission_batch::admission_batch_preserves_the_measured_pre_refactor_twelve_tick_hash`
passes unchanged, so the default laboratory and its 12-tick golden hash are
byte-identical.

Static checks:

```
cargo clippy --workspace --all-targets -j2 -- -D warnings
    Finished `dev` profile ... (no warnings)
cargo fmt --all -- --check      -> exit 0
git diff --check                -> exit 0
```

Observed fuel-shortage sequence (temporary evidence harness, deleted afterwards;
same configuration as the test, parts injected at tick 11):

```
tick 1-3: production_completed "generator"
tick 4:   maintenance_completed "overhaul"; production_blocked "generator"
          Blocked([InputShortage { resource: ResourceId(3), needed: 1000, available: 0 }])
tick 5-6: production_blocked "generator" (same fuel shortage)
tick 7:   production_completed "generator"          <- host fuel resupply
tick 8:   maintenance_blocked "overhaul" insufficient_stock;
          production_blocked "generator" Blocked([Maintenance(Denied)])
tick 9-11: production_blocked "generator" Blocked([Maintenance(Denied)])
tick 12:  maintenance_completed "overhaul"; production_completed "generator"
```

## Decisions

1. **Maintenance consumes through a real core operation, with a documented
   substitution.** Core has no generic stock debit reachable from the runtime:
   `Economy::consume`/`execute_costs` exist but `World` only exposes
   `economy(&self)`, and the only composed hooks are `inject_resource` and
   `transfer_resource`. The job therefore issues `resource × quantity` from
   `account` to an explicit `provider` account with
   `World::transfer_resource` — a real, transactional, ledger-receipted core
   operation. A shortage aborts the core call (no effects) and becomes an
   audited block. This conserves the parts under the provider instead of
   destroying them; see "Requested shared-contract changes".
2. **`MaintenanceSchedule.provider`** is the receiving account (the crew's
   store). This is one field beyond the brief's list; without a core consume
   hook a destination identity is unavoidable for an honest payload.
3. **Fields**: `id`, `by`, `account`, `provider`, `covers: Vec<String>`,
   `resource`, `quantity`, `first_tick`, `every`. `covers` is sorted/unique and
   non-empty; every id must exist in `config.production`.
4. **Validation** (all `InvalidConfig`): sorted unique schedule IDs, non-empty
   trimmed id, `first_tick >= 1`, `every >= 1`, `quantity > 0`, covered
   schedules exist, `account` exists and its owner equals `by`, `provider`
   exists and differs from `account`, the resource exists in the catalogue, and
   **no production schedule is covered by two maintenance schedules** (one
   maintenance authority per schedule, so availability is never ambiguous).
5. **Derived availability** for a covered schedule: before `first_tick` the
   host declaration applies (nothing has been derived yet); at/after it, the
   current period is `first_tick + floor((tick-first_tick)/every)*every`, and
   the latest job of that period yields `Granted` when completed and `Denied`
   when blocked. A period whose job never ran is a missed job → `Denied`. After
   the first job the value is never `Unknown`. Uncovered schedules keep their
   declared value, so `Unknown`/`Unsupported`/`TemporarilyUnavailable`/`Denied`
   stay distinct.
6. **Canonical state**: `Canonical.maintenance_jobs: BTreeMap<String,
   MaintenanceJob { tick, completed, event }>`, `serde(default,
   skip_serializing_if = "BTreeMap::is_empty")` and included in `HashView`. Events
   remain the full audit history; the map holds only the latest job per
   schedule. Replay rebuilds it exactly, and `load_json` compares canonical
   equality plus hash.
7. **Causes**: maintenance events cite same-tick applied commands. Production
   cites same-tick applied commands **plus** the maintenance event of the
   current period (completed or blocked), whether it ran this tick or an earlier
   one.
8. **Phase/order**: arrivals → maintenance → production → contract periods,
   all inside the existing `scheduled_work` profiler phase. The job count is
   added to the phase's `scheduled` work count; no phase was added.
9. **Event vocabulary** per the brief: kinds `maintenance_completed` /
   `maintenance_blocked`, `rule_id = "world.production.v1"`, inputs
   `schedule_id`, `input_id = "maintenance:<id>:<tick>"`,
   `source = "runtime.production.v1"`, `covers`, `account`, `provider`,
   `resource`, `quantity`, and `result`. `result.outcome` is `completed` (with
   `ledger_ids`) or `blocked` (with a typed `reason`:
   `insufficient_stock { resource, needed, available }`, `unknown_account`,
   `unknown_resource`, `not_transferable`, `location_mismatch`,
   `invalid_quantity`, or `other { detail }` as a diagnostic fallback). Blocked
   events have empty `effects`.
10. **Reason codes**: reuses the existing `command_reason` mapping, so a stock
    shortfall is `InsufficientResources`, an unknown reference
    `UnknownReference`, `NotTransferable` `ResourcePolicy`, and a location
    mismatch `DomainRejected`. Arithmetic/serialization failures abort the whole
    candidate tick instead of becoming domain blocks.
11. **Fuel-shortage fixture** reuses `build_laboratory` with a private
    `fuel_shortage` flag, so the default path is bit-for-bit the old code
    (verified by the frozen hash). Resources: credits 1, food 2, fuel 3, spare
    parts 4, power 5; all stock and transferable. Accounts: shop (accounts[0]),
    workshop (accounts[1], empty opening), persons from accounts[2]. Absolute
    opening stocks (fuel 3_000, spare parts 3_000) never scale with population
    (plan §2). Generator: recipe `lab_generator` (fuel → power), production
    schedule `generator` every tick, 1_000 units. Maintenance `overhaul` at
    ticks 4, 8, 12, … issuing 2_000 spare parts.

## Requested shared-contract changes

1. **Core: `World::consume_resource(account, resource, quantity, cause) ->
   Result<Vec<LedgerId>, WorldError>`** in `crates/fde-core/src/world/runtime.rs`,
   composed exactly like `inject_resource`/`transfer_resource` (single
   `transaction`, `stage_consumption`/`consume`, `validate()`). This would let
   `maintenance.rs` destroy the issued parts instead of transferring them to a
   provider account, and would let `provider` be dropped from the schedule. The
   event shape, derived state and tests would not change.
2. **Optional, if core-side dedupe is required**: a journaled maintenance input
   (like `ProductionInput`) instead of the composed transfer. Today the
   `maintenance:<id>:<tick>` id is recorded in the event but is not a core
   journal key; exact-retry safety comes from the scheduler running each due
   tick once, not from core idempotency.
3. **`Scenario` fixture-kind marker** (e.g. `laboratory_profile`) so
   `reseed`/`resize` can rebuild the scarcity fixture. It cannot be added in
   this worktree: `tests/contract_commands.rs` and `tests/remote_arrivals.rs`
   build `Scenario { .. }` literals that a new field would break. Current
   behaviour is fail-closed: `Runtime::reset` on a fuel-shortage scenario
   returns `InvalidConfig` and leaves the runtime untouched (tested).
4. **Nothing else**: `RuntimeConfig`, `ProductionSchedule`,
   `MaintenanceSchedule` are additive and omitted from the wire when empty.

## Known gaps

- Parts are conserved under the provider account; they are not destroyed. See
  request 1. A non-transferable resource or accounts at different stock
  locations cannot be issued: the job blocks with `not_transferable` /
  `location_mismatch` rather than consuming.
- The `missed job` branch (`tick >= first_tick` with no recorded job) is
  unreachable with a validated configuration and immutable config; it stays
  defensive (`Denied`) and has no dedicated test.
- No host command edits maintenance schedules mid-epoch (same gap as production
  schedules: only scenario configuration, no audited runtime edit).
- `Reset`/`reset_laboratory` are unsupported for the scarcity fixture (request
  3). `Runtime::new` is the supported entry point.
- Only the latest job per schedule is kept in canonical state; per-job history
  lives in events (audited, hashed, replayable).
- No runtime/UI projection for maintenance events in this slice (the scheduled
  work panel and projections belong to the UI slice).
- `LocationMismatch` has no dedicated `ReasonCode` and maps to `DomainRejected`.
- The 240-tick release test was intentionally not run (brief filters it).
- `cargo test --workspace` was not run in full; the required runtime targets,
  runtime lib, batch_profile and strict workspace Clippy were.

Agent completion is not coordinator acceptance.
