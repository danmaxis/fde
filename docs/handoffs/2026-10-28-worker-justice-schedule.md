# WORKER_REPORT — justice-schedule (plan step 8)

Base: 196508d (`g07-integration`). Uncommitted diff is the deliverable. Agent completion is not coordinator acceptance.

## Design (written before coding)

### What core already makes time-driven
Surveyed `cases.rs`, `justice.rs`, `institutions.rs`, `legal.rs`. Core makes **almost nothing time-driven by itself**:

| Work | Finding |
|---|---|
| Custody / death / release → suspension, temporary cover, succession, restoration of the holder | **Synchronous**, inside `World::apply_status` (`apply_office_availability`, `restore_pending_case_assignments`). A `Status` command already triggers all of it. Nothing to schedule. |
| Elapsed case deadlines ("only archival allowed") | `Justice::set_deadline` exists but `World` exposes **no** way to set a deadline, so no `World` case ever has one. Nothing can elapse. Archival also needs a named authority, which is policy. |
| Due legal orders | Order `expiry` only gates a later `execute_legal_order`. No state changes when it passes. |
| `process_queue` / queued cases | Not exposed by `World`; `queued_cases` is read-only. Moving a case to Investigating is a host transition. |
| Appeal period (`appeal_duration`) | A precondition on a host-requested `Appeal → Hearing` transition, not an autonomous step. |
| Pending succession / temporary service | Appointed and ended synchronously by the status/finding calls above. |

### What the runtime schedules, and what stays host
The only step-8 work the runtime can schedule **without inventing policy** is a justice input the host has *already resolved* and declared due at a later tick (a hearing set for tick T, a verdict handed down at T). The runtime does not decide who is accused, what the evidence is, the verdict, or which authority acts: those are in the input.

- **Immediate host command:** `CommandPayload::Justice { input: JusticeInput }`.
- **Scheduled form:** the same input with `due: Some(t)`, `t > observed_at`. Applied on its due tick, exactly once.
- **Not scheduled (stays host):** verdicts, accusations, authority choice, archival after a deadline, custody/release facts (existing `Status` command).

## Changed files
- `crates/fde-runtime/src/lib.rs` (+36/−1): `mod justice` + re-export; `CommandPayload::Justice`; canonical `justice_pending` (serde default, omitted when empty, in `HashView`, set in `new_epoch`); `apply_command` arm + post-emit `justice::track`; one call `justice::run_due` after journeys; `scheduled_work` count adds `justice::due_count`.
- `crates/fde-runtime/src/justice.rs` (new): `JusticeInput`, `JusticeCommand` (8 variants), `PendingJustice`, `apply_host`, `run_due`/`fire`.
- `crates/fde-runtime/tests/justice_commands.rs` (new, 11 tests), `tests/justice_schedule.rs` (new, 8 tests).

## Behaviour
- **Immediate:** `observed_at` must equal the apply tick (else `InvalidInput`, no mutation). An exact retry of an already applied `input_id` (any command id, any later tick) is an idempotent no-op; a different input under that ID is `ConflictingInput`. Idempotency reads the existing input log (applied records before this one), so no extra journal state exists. Rejected inputs are not recorded, so a corrected resubmission is allowed.
- **Reserved:** any input ID starting `justice:` is rejected (`InvalidInput`). This is the "scheduler-owned" surface: the scheduler's derived IDs (also used in the core order-input journal for `ExecuteOrder`) cannot be claimed or pre-empted. There is no scheduler-only *command variant* because core defines none; the only scheduler-owned operation is firing a pending item.
- **Scheduled:** applied scheduling input stores `{due, cause, input}` in `justice_pending[input_id]`; `cause` is the `command_applied` event that created it. At the due tick, in stable ID order, each item is removed first (exactly once), then applied on a cloned World with `input_id = justice:<kind>:<id>:<tick>`, source/proof from the original input. Events `justice_<kind>_applied` / `justice_<kind>_rejected`, source `runtime.justice.v1` (in the derived ID's input), rule `world.justice.v1`, causes = cursor cause + same-tick `command_applied` events. A domain refusal → `*_rejected`, no effects, tick continues, item consumed (no retry). Invariant failures (`InvalidJustice`, etc.), serialization, overflow discard the tick, like `apply_command`.
- **Bounds:** due must be `> tick` and `<= max_ticks`; pending count `< config.max_pending` (else `LimitExceeded` → rejected).
- **Wire form:** no `justice_pending` key when empty; the 12-tick golden hash (`admission_batch`) is unchanged.

## RED / GREEN evidence
Both test files were written first; RED = compile failure (types did not exist):

```
$ cargo test -p fde-runtime --test justice_commands
error[E0432]: unresolved imports `fde_runtime::JusticeCommand`, `fde_runtime::JusticeInput`
error[E0599]: no variant named `Justice` found for enum `CommandPayload`  (x4)
error: could not compile `fde-runtime` (test "justice_commands") due to 5 previous errors
$ cargo test -p fde-runtime --test justice_schedule
error[E0432]: unresolved imports `fde_runtime::JusticeCommand`, `fde_runtime::JusticeInput`
error[E0599]: no variant named `Justice` found for enum `CommandPayload`  (x6)
error: could not compile `fde-runtime` (test "justice_schedule") due to 7 previous errors
```

First behavioural run after implementing: **8/11** passed; three failures were *my fixture/expectation errors against core rules*, fixed without weakening any assertion:
1. `accused` → `(Rejected, DomainRejected)`: core counts evidence only when `evidence.allegation == case.allegation` (the case ID by default). Fixture evidence now names the case's allegation.
2. `filings.len()` expected 6, core says 5 (reported, investigating, accused, hearing, convicted). Corrected to 5 (core fact).
3. The save/load test failed only as a consequence of (1).

GREEN (final): `justice_commands` 11 passed, `justice_schedule` 8 passed.

Mutation checks (tests have teeth), then restored:
- removed the `justice:` prefix guard → `scheduler_reserved_input_ids_cannot_be_claimed_by_a_host_command` FAILED `left: (Applied, Applied) right: (Rejected, InvalidInput)`.
- kept fired item pending (`get().cloned()` instead of `remove`) → `a_scheduled_guilty_finding_fires_once_...` FAILED (exactly-once assertion).

Full verification, final state:
- `cargo test -p fde-runtime --test justice_commands --test justice_schedule --test contract_commands --test remote_arrivals --test contract_schedule --test production_schedule --test admission_batch --test spatial_laboratory -j2`: **11 + 8 + 8 + 8 + 4 + 4 + 4 + 9 passed**, 0 failed.
- `--test runtime -- --skip two_hundred_forty_ticks_...`: 17 passed. `--lib`: 2 passed.
- `cargo clippy --workspace --all-targets -j2 -- -D warnings`: clean. `cargo fmt --all -- --check`: clean (own files formatted with `rustfmt --edition 2024` on `justice.rs` and the two test files only; the one `lib.rs` hunk by hand). `git diff --check`: clean.

## Domain invariants and the tests that prove them
- Custody suspends, never removes, implies no guilt: `custody_suspends_but_never_removes_and_implies_no_guilt` (no cases/effects; titular kept, `suspended`, `end: None`), `a_confirmed_custody_order_is_a_host_input_and_only_suspends`.
- Titular preserved; cover from an active co-holder or an eligible temporary holder: `an_active_co_holder_covers_...` (no acting appointed), custody test (person 2 appointed temporary).
- Guilty removes, history kept: `a_guilty_finding_removes_the_holder_and_preserves_history`, `a_scheduled_guilty_finding_fires_once_...` (assignment ended `GuiltyFinding`, still listed; guilt does not change host custody).
- Innocence + release restores and ends temporary service: `proven_innocence_restores_...`, `scheduled_innocence_then_release_restores_...` (acting assignment kept with `TemporaryServiceEnded`).
- Save / `load_json` / continuation equal: `committed_justice_state_survives_...`, `pending_justice_survives_save_load_...` (incl. a second restore after firing); forged cursor rejected: `a_forged_justice_cursor_is_rejected_by_replay`.

## Decisions
- Scheduled = host-declared deferred input (see Design). No invented policy.
- Cause cursor is one map `justice_pending` carrying `{due, cause, input}` (pending set and cause together) rather than two maps.
- Idempotency derives from the input log instead of a new canonical journal.
- Core `Finding` has two enums (`justice::Finding` used); `ExecuteOrder` takes ID/tick/source/proof from the enclosing input and builds the core `OrderExecutionInput`.

## Requested shared-contract changes / known gaps
1. **Profiler duration:** `scheduled_work` is finished before needs/decisions, so justice *work_items* are counted in that phase (via `due_count`) but justice *wall time* is not (a second `finish` would add a second sample per tick and break the exact 8×32 capacity). To time it, the profiler needs an accumulate/extend API, or the finish call must move after step 8. Not done.
2. **Deadline archival** (core rule "only archival after deadline") cannot be scheduled: needs `World::set_case_deadline` (core) and a host-declared archival authority. Request to the coordinator.
3. Host `Status` input IDs starting `legal-order:` can collide with the status IDs core derives inside `execute_legal_order` (core namespace, pre-existing, untouched).
4. `lib.rs` module doc still says governance/legal findings remain open; left unedited to keep `lib.rs` edits minimal.
5. No scenario-config schedule (`RuntimeConfig`) for justice: items are dynamic host commands, so the scenario wire form is unchanged.
6. Scheduled `Transition`/`RecordFinding` are validated only at fire time; a bad item surfaces as `*_rejected`, not at scheduling.
