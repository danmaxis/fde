> Worker report from the Orca worktree `g07-contract-commands`, branch `Danilo/g07-contract-commands`, baseline `f1e810a`.
> Kept verbatim for history. Coordinator review, fixes and re-verification are in `docs/progress/g07-ledger.md`.

# WORKER_REPORT — g07-contract-commands (phase B.2 deliveries + B.4 contracts)

Worker: Sonnet 5.5, branch `Danilo/g07-contract-commands`, baseline `f1e810a`.
Nothing committed or pushed. Agent completion is not coordinator acceptance.

## Changed files
- `crates/fde-runtime/src/lib.rs` (modified)
- `crates/fde-runtime/tests/contract_commands.rs` (new, 7 tests)
- `crates/fde-runtime/tests/remote_arrivals.rs` (new, 8 tests)

No core, scenario.rs, other crate, Cargo.toml/Cargo.lock, docs, AGENTS.md or IMPLEMENTATION.md edits.

## What was implemented
1. `CommandPayload::Contract { input: ContractInput }`. It is applied in `apply_command` in acceptance order (non-status
   phase, so after Status). `input.observed_at != world.tick()` is rejected as `InvalidCommand` (reason `InvalidInput`),
   and so is a host command carrying `SettleLocalPeriod` or `Arrive`. Rejections are audited `command_rejected`
   events with no domain mutation (the command runs on a World clone that is only committed on success). Exact
   replays reuse the core's input-ID journal (same input returns the original receipt, no new effects; different
   content is `ConflictingInput`). Command-level retries are the existing `enqueue` idempotency
   (`CommandIdConflict` on a changed payload).
2. `arrive_shipment`: in `Runtime::step`, before production, each `World::due_contract_arrivals()` (shipment-ID
   order) is applied as `ContractCommand::Arrive`, with input_id `contract:arrive:<shipment>:<tick>` and source
   `runtime.contracts.v1`. It emits `contract_shipment_arrived` (rule `world.contracts.v1`) with effects, or an
   audited `contract_arrival_rejected` with no effects, and the tick continues. A rejected shipment stays due and is
   re-attempted (and re-audited) next tick under a new input ID.
3. Canonical cursor `Canonical.shipment_causes: BTreeMap<ShipmentId, u64>` (serde default, skip-if-empty, same
   treatment in `HashView`, so the replay/`load_json` comparison covers it). Set at the first applied
   `DispatchPeriod` command (the `command_applied` event id, `entry().or_insert` so replays never re-point it).
   After every applied Contract command, entries whose shipment is no longer `InTransit`/`Blocked` are dropped
   (cancel, lose, suspend, cancel/fail contract). Removed on arrival.
4. Causes of an arrival: cursor event plus same-tick `command_applied` events (ascending, deduplicated).
5. Profiler: arrivals are added to the `scheduled_work` work-item count. No new phase.

## RED / GREEN evidence

### Task 1 (`contract_commands`)
RED (before the variant existed), `cargo test -p fde-runtime --test contract_commands -j2`:
```
error[E0599]: no variant named `Contract` found for enum `CommandPayload`   (x5)
error: could not compile `fde-runtime` (test "contract_commands") due to 5 previous errors
```
After adding the variant, 4 of 6 failed, all because of MY fixture, not runtime defects. I corrected them to
the real core rules instead of weakening anything:
- local contract on non-co-located accounts: `Economy(InvalidLocation)` (CreateLocal needs co-located accounts;
  the local customer is now the origin-side escrow account of person 1);
- `Suspend` by the customer: `Rejected, DomainRejected (World(InvalidReference))` (whole-contract controls assert
  control of the PROVIDER account; the test now uses person 2);
- `DeferPeriod` right after a loss was rejected (core defers periods that elapsed uncovered; period 2 ends at
  tick 8, test now applies it at tick 8).

GREEN: `test result: ok. 7 passed; 0 failed` (contract_commands). Tests: create-local-then-scheduler-settles,
wrong-tick rejected (stamped 0 and 2) with no mutation, exact/conflicting retries, scheduler-owned verbs
rejected as `InvalidInput` (and the period is settled exactly once by `contract:settle:..`), Status resolves
before an earlier-accepted Contract, create/suspend/resume/dispatch/block/delay/cancel-shipment with
save/`load_json` lockstep equal `StepResult`s and hash, and loss/defer/cancel/fail/cancel-local.

### Task 2 (`remote_arrivals`)
RED (variant existed, scheduler absent): `6 failed; 1 ok`. Examples:
```
several_due_shipments_arrive_in_shipment_id_order: left: []  right: [1, 2]
blocked_and_delayed_...: assertion `left == right` failed  left: 0  right: 1
arrivals_count_inside_the_existing_scheduled_work_phase: left: 0  right: 1
the_dispatch_cause_cursor_is_canonical_...: called `Option::unwrap()` on a `None` value
```
One test (`a_due_shipment_arrives_once_before_production...`) first failed with `World(InvalidObservation)` because
my production schedule used `labor: q(0)`; I fixed the fixture (`q(1_000)`) and re-observed the real RED
(`left: 0 right: 1`). The cancelled-shipment test passed in RED because it only asserted absence; I then added
the pre-cancel assertion that the cursor exists (`shipment_causes` in the save) so it is meaningful.

GREEN: `test result: ok. 8 passed; 0 failed` (remote_arrivals): arrival once, before production, with
dispatch + same-tick-command causes; several shipments in ID order each caused by its own dispatch; blocked
shipment silent past its original due tick, delayed shipment arrives at the new tick exactly once; audited
rejection without effects and tick continues, then lands next tick; death in transit does not block arrival;
cursor omitted when empty, present in save, replay-equal, tamper fails `load_json`; cancelled shipment never
arrives and drops the cursor; profiler `scheduled_work` counts the arrival and has <= 8 phases.

### Verification run in this worktree
```
cargo test -p fde-runtime --test contract_commands --test remote_arrivals --test contract_schedule \
  --test production_schedule --test admission_batch --test spatial_laboratory -j2
  admission_batch 4, contract_commands 7, contract_schedule 4, production_schedule 4,
  remote_arrivals 8, spatial_laboratory 9: all ok, 0 failed
cargo test -p fde-runtime --test runtime -j2 -- --skip two_hundred_forty_ticks_preserve_world_and_finite_credit_stock
  17 passed; 0 failed; 1 filtered out
cargo clippy --workspace --all-targets -j2 -- -D warnings   -> Finished, no warnings
cargo fmt --all -- --check -> clean; git diff --check -> clean
```
The 12-tick golden hash in `admission_batch` is unchanged (test passes untouched). Formatting was applied with
`rustfmt --edition 2024` to the three assigned files only (not `cargo fmt`).

## Decisions
- Scheduler-owned verbs and a wrong `observed_at` are rejected at APPLY time as audited `command_rejected`
  (reason `InvalidInput`), not refused at `enqueue`, matching Relocation/Status and keeping an audit trail.
- `Contract` commands have `actor: None`; they do not touch the per-actor cursors.
- A rejected arrival keeps the cursor and the shipment stays due; each tick is a new input ID, so it recovers.
- Wire form: `shipment_causes` appears only when non-empty. Scenarios without contracts are byte-identical.

## Findings (core rules that contradicted my expectations, followed as-is)
- Core `Arrive` asserts no owner control: a customer who dies in transit does not block delivery (property
  obligations survive death). A refusal at arrival is therefore hard to reach with valid state; the test provokes
  it via an input-ID clash.
- Whole-contract controls (`Suspend`, `DeferPeriod`) assert control of the provider account.

## Requested shared-contract changes
None required. Optional for the coordinator:
- A host could squat a scheduler input ID (`contract:arrive:<s>:<t>`, `contract:settle:<c>:<t>`) with different
  content, forcing a one-tick `ConflictingInput` refusal. Consider reserving the `contract:settle:` and
  `contract:arrive:` prefixes for the scheduler (in core or in the host). I left it as is (outside my files), and
  the refusal test uses exactly this path.

## Known gaps
- Remote dispatch is still host-driven (no scheduled `DispatchPeriod`; route evidence is host-resolved by design).
- A shipment imported into the scenario already in transit has no cursor entry, so its arrival has only
  same-tick command causes.
- A permanently refused arrival is re-audited every tick while it stays due (same policy as local periods).
- No runtime-level test yet for local arrears reached through a rejected period (pre-existing gap).
