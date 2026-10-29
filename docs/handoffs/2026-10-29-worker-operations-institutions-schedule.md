# WORKER_REPORT — G07 F1: scheduled step 7 (operations) and step 8 (institutions)

Worktree `operations-institutions-schedule`, base `948ca8a`. Uncommitted, not pushed. Agent completion is not coordinator acceptance.

## 1. API inventory (core, step 7 / 8 domain behaviour)

| Core API | Step | Scheduled? | Via |
|---|---|---|---|
| `World::execute_operation` (+ `apply_operation`) | 7 | **yes** | `OperationCommand::Execute { request }` |
| `World::cancel_operation(sequence, tick)` | 7 | **yes** | `OperationCommand::Cancel { sequence }` |
| `World::assess_operation` | 7 | no | read-only; no state change to schedule |
| `World::configure_operations` | 7 | no | scenario/tuning config (other worker's area; versioned rules revision) |
| `World::merge_organizations` | 8 | **yes** | `InstitutionCommand::Merge` |
| `World::dissolve_organization` | 8 | **yes** | `InstitutionCommand::Dissolve` |
| `World::split_organization_with_holdings` (also `split_organization`, `_with_capacity`, which delegate to it with default holdings) | 8 | **yes** | `InstitutionCommand::Split` |
| `World::attempt_split` | 8 | **yes** | `InstitutionCommand::AttemptSplit` (denied/downgraded receipts are applied outcomes) |
| `World::form_organization` | 8 | **yes** | `InstitutionCommand::Form` |
| `World::record_departure` (member leaves; runs office succession via `Organization::succession_with_reason`, co-holder / temporary cover, vacancy) | 8 | **yes** | `InstitutionCommand::Depart` |
| `Organization::succession`, `succession_with_reason` (`institutions.rs`) | 8 | **indirectly** | Not callable through `World` (it owns the organizations; `institutions()` is `&`). Reachable only via `record_departure` (scheduled now), `apply_status` death (already a Status command) and justice guilt (already Justice). |
| `World::apply_status` | 8/1 | already a command | host status, phase 1, unchanged |
| justice APIs | 8 | already scheduled | `justice.rs`, unchanged |
| `World::configure_lifecycle` | – | no | config, not a lifecycle event |
| `World::create_internal_group` | 8-ish | **no** | governance-shaped (group formation); not in the task's list |
| `World::open_/resolve_strategic_conflict` | 8-ish | **no** | governance-shaped; same |
| `World::record_native_confirmation` | – | no | G17 native adapter reconciliation (plan: G17) |
| `World::register_capacity_pool`, `register_funding`, `settle_funding` | – | no | finance/capacity, not step 7/8 |
| `World::apply_social`, `apply_offer` | – | no | social/offers, not step 7/8 |

Authority, authorization, votes, leadership, template, staffing and funding accounts stay host-supplied inside the input. Nothing moved into core.

## 2. Changed files

- `crates/fde-runtime/src/lib.rs` (localized): module decls and re-exports; `CommandPayload::{Operation, Institution}`; `Canonical::{operation_pending, institution_pending}` (`#[serde(default, skip_serializing_if = "BTreeMap::is_empty")]`) and `HashView` fields (skipped when empty); `apply_command` arms and cursor tracking; step-7 and step-8 pipeline lines; `due_count` additions to the existing `scheduled_work` sample; new `is_fatal_runtime` helper next to `is_fatal_scheduled`.
- NEW `crates/fde-runtime/src/operations.rs`, `crates/fde-runtime/src/institutions.rs`.
- NEW `crates/fde-runtime/tests/operations_schedule.rs` (12 tests), `institutions_schedule.rs` (15 tests).
- No fde-core change. No fde-server change: the HTTP subset is an allowlist (`matches!(Inject|Status|Justice)` at `crates/fde-server/src/lib.rs:701`), so the two new variants are already refused there. Nothing in `scenario.rs`, the budget validation or other tests needed a mechanical edit.

## 3. Design

- Inputs mirror `JusticeInput`: `input_id`, `observed_at`, `source`, `proof`, optional `due`, typed `command`. Host-resolved; the core validates.
- Cursors `operation_pending` / `institution_pending`: `BTreeMap<input_id, {due, cause, input}>`, replay-checked (a forged cause or a dropped cursor fails `load_json`; tested).
- Reserved prefixes `operation:` (events/audit) and `institution:` (events and the core departure-journal input ID). A host input claiming either is refused (`InvalidInput`). Note: core operation idempotency is a `u64` `request.input_id`, which has no string namespace, so for operations the prefix protects the audit IDs only.
- Scheduling check: `due` must be > `observed_at`, ≤ `max_ticks`, below `max_pending` per cursor, and **every tick embedded in the command (request, authorizations) must equal `due`**, because core requires them to equal the World tick. Mismatch is refused at scheduling time, not discovered at firing time.
- Exact retry (same input ID and payload, including the original `observed_at`) is an applied no-op replay, before as well as after firing; a different payload under the same ID is `ConflictingInput` (rejected). Same logic and scan as justice.
- Firing: stable input-ID (BTreeMap) order, exactly once, on a cloned world, then `validate()`. Domain refusal → audited `*_rejected` event, no effects, cursor consumed. `is_fatal_runtime` (invariant, arithmetic, serialization) → the whole tick is discarded. Events: `operation_<execute|cancel>_<applied|rejected>` (rule `world.operation.v1`), `institution_<merge|dissolve|split|attempt_split|form|depart>_<applied|rejected>` (rule `world.institution.v1`); `caused_by` = same-tick `command_applied` events + the scheduling event, as justice.
- Profiler: work counted in the existing `scheduled_work` sample (`due_count`), wall time via `extend`. No new phase (tested: `phases.len() <= 8`; `work_items == 1`).

### Step order (declared)
Step 7 runs **after** activities and journeys progress (after the `prior_journeys` phase) and **before** step 8. Step 8 runs **justice first, then institutions**, each in stable input-ID order. Rationale: legal facts (suspension, removal, restoration) precede structural change, so a merge/dissolution/departure acts on post-justice office holders and custody. Tests assert `journey < operation < justice` and `journey < justice < institution` in one tick. Swapping justice and institutions makes the step-8 test fail (mutation below). If you prefer institutions-before-justice, it is a one-line swap plus that test's assertion.

## 4. RED / GREEN evidence

### RED 1 — API absent (compile errors, before any implementation)
`cargo test -p fde-runtime --test operations_schedule --test institutions_schedule --no-run`:
```
error[E0432]: unresolved imports `fde_runtime::InstitutionCommand`, `fde_runtime::InstitutionInput`
error[E0432]: unresolved imports `fde_runtime::OperationCommand`, `fde_runtime::OperationInput`
error[E0599]: no variant named `Institution` found for enum `CommandPayload`
error[E0599]: no variant named `Operation` found for enum `CommandPayload`
error: could not compile `fde-runtime` (test "institutions_schedule") due to 2 previous errors
error: could not compile `fde-runtime` (test "operations_schedule") due to 2 previous errors
```
Compile-error REDs only prove API absence (the review's own caveat). The behaviour REDs are the mutations below.

### Behaviour REDs (temporary mutations, all reverted)
1. **Fatal classifier** (`is_fatal_runtime` never fatal): 
```
test institutions::tests::wrapped_arithmetic_and_integrity_failures_are_fatal_for_scheduled_institutions ... FAILED
test operations::tests::serialization_failures_are_fatal ... FAILED
test operations::tests::wrapped_arithmetic_and_integrity_failures_are_fatal_for_scheduled_operations ... FAILED
test result: FAILED. 4 passed; 3 failed
```
2. **Step-8 order** (institutions before justice): `step_eight_institutions_run_after_journeys_and_after_justice` FAILED — `journeys 2 < justice 4 < institutions 3`.
3. **Reserved prefix not enforced** (institutions): `the_scheduler_owned_institution_prefix_cannot_be_claimed_by_the_host` FAILED (`assertion left == right`).

### GREEN (final tree)
```
operations_schedule   test result: ok. 12 passed; 0 failed
institutions_schedule test result: ok. 15 passed; 0 failed
fde-runtime (all, --skip two_hundred_forty_ticks_preserve_world_and_finite_credit_stock): every target ok,
  incl. admission_batch 4 passed (12-tick golden hash unchanged), batch_profile 5, justice_schedule 8, runtime 17 (1 filtered)
fde-server + fde-cli: all ok (cli 10, host_controls 11, runtime_backend 13, transport 13)
cargo clippy --workspace --all-targets -j2 -- -D warnings: clean
cargo fmt --all -- --check: ok; git diff --check: ok
```
Test fixes made along the way (not weakened): the rejection tests compare institutions/economy/justice/journals/receipts (not the whole World, since a stepped tick also advances per-tick people state); the operations stable-order test asserts the stronger "alpha wins the single vehicle, zeta is refused" outcome instead of two applied; one initial unit test had a type error (`Serialization(String)`) so never compiled, fixed before its RED/GREEN.

Mapping to the requested coverage: real outcome per kind (execute, cancel, form, split, merge, dissolve, depart); due-tick exactly once; order vs journeys and justice; rejection without effects; fatal classification (unit + mutation); exact vs conflicting retry (before and after firing); reserved prefix; save → `load_json` → continuation equality and replay with pending work, forged cursor; history preserved after merge, split, dissolution and departure (source org kept, `dissolved` flag, journal, ended titular row with `Departure` reason). `AttemptSplit` has no dedicated test (it shares the `apply` path with `Split`).

## 5. Judicial phase (not changed)
Immediate justice inputs still apply in the command phase (phase 1) and due ones in step 8. If immediate judicial inputs moved to step 8: (a) they would run after arrivals/production/needs/activities/journeys instead of before, so same-tick custody, release and findings would no longer pre-empt production, needs and actions; (b) the activity/travel cause-cursor logic in `apply_command` (custody maintaining `action_causes`/`travel_causes` and citing the journey cause) would have to move into the step-8 path; (c) `Status` custody observations would then act before justice, reversing their relative order; (d) event IDs and order, hence all justice goldens, FDE-15 and `justice_*` tests, and the state hash, would change; (e) command receipts would be "queued until step 8", changing `CommandOutcome` timing and the server's inject/status/justice response. A cleaner split would be: authoritative observations (findings of fact, custody) stay in phase 1; judicial/governance *decisions* (transition, finding, order issue/execute) go to step 8. Needs a contract decision.

## 6. Requested core / contract changes
- None required. Optional: expose a `World`-level office-succession call if a host ever needs succession without a departure; today `record_departure` is the only way to run it.
- Contract: pick the final step-8 order (justice → institutions chosen here) and the immediate-vs-due judicial semantics before freeze.

## 7. Known gaps
- No integration test drives a *fatal* scheduled institution/operation failure end-to-end: I found no public input that makes core return an invariant/overflow error (their preconditions are checked first, returning domain refusals). Classification is covered by unit tests plus the mutation above; the fire paths use the same `is_fatal_runtime` shape as justice's tested path.
- `max_pending` bounds each cursor separately (justice, operations, institutions), not their sum; the per-tick event budget is still `max_events`.
- Not scheduled: `create_internal_group`, strategic conflicts, native confirmation, funding/capacity, social, offers (see inventory); `AttemptSplit` untested in isolation.
- `justice.rs` keeps its private duplicate `is_fatal`; I did not touch it (outside assigned files). `is_fatal_runtime` could replace it later.
- The scheduled operation's `Execute` carries the core `OperationRequest` verbatim, so the host chooses the `u64` core input ID; two differently named pending items with the same core ID resolve at firing (second is a replay or `ConflictingInput` refusal), not at scheduling.
