# Independent review — daily-life generic service core

Worker: `task_a36cff097f2a` · dispatch `ctx_ee74ef86f007`
Repo: `/home/ai-debian/orca/workspaces/fde/daily-life-services-review` (worktree of `/home/ai-debian/projects/fde`, branch `Danilo/daily-life-services-review`)
Scope: read-only review of Stage 1 facility-backed services in `fde-core`. Plan: `docs/plans/2026-10-29-daily-life-recovery.md` (Stage 1), `AGENTS.md`, `IMPLEMENTATION.md` and the original domain docs.

## Reviewed revisions

| Revision | Role |
| --- | --- |
| `434210a` | original implementation `feat(fde-core): add facility-backed service admission` |
| `20db67c` | first integrated review point (`merge(core): integrate daily life facility services for verification`); focused `world_services` 14 GREEN |
| `4719b55` | `fix(fde-core): suspend services on asset novation` (coordinator-approved follow-up) |
| `d602adb` | `test(fde-core): cover service lifecycle provenance` |
| `12b641d` | `test(fde-core): harden service capacity ingress checks` — **final reviewed revision** |
| `595be35` | local review merge `merge(core): review revision 12b641d into review worktree` (= `20db67c` + `4719b55` + `d602adb` + `12b641d`) |

The review worktree was moved to the merged revision on explicit coordinator instruction ("assigned exception solely to update reviewed revision"). No source, test or manifest file was edited; the only committed artifact is the merge commit `595be35`, which contains upstream commits unchanged. `WORKER_REPORT.md` is the only file this review adds. Nothing was pushed.

Changed core files reviewed: `world/services.rs` (new), `world.rs`, `world/actions.rs`, `world/legal.rs`, `world/operations.rs`, `world/rules.rs`, `people.rs`, `tests/world_services.rs`; the follow-up delta in `world/lifecycle.rs`.

## Verification commands and evidence

All builds and tests used this worktree's private directories (`.task-target`, `.task-tmp`), `--jobs 1`, `CARGO_INCREMENTAL=0`, `CARGO_PROFILE_DEV_DEBUG=0`; no other worktree's target, no `/tmp` builds.

```sh
CARGO_TARGET_DIR=.task-target CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 \
  cargo test -p fde-core --test world_services --jobs 1
# at 20db67c (base review point): 14 passed; 0 failed
# at 595be35 (= 12b641d merged):  19 passed; 0 failed
```

```sh
CARGO_TARGET_DIR=.task-target CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 \
  cargo test -p fde-core --jobs 1
# at 20db67c: 80 test binaries, every "test result: ok",
#            906 passed / 0 failed / 1 ignored
# at 595be35: 80 test binaries, every "test result: ok",
#            911 passed / 0 failed / 1 ignored (includes the 19 world_services tests)
```

Reproduction harness (scratch, untracked, not part of the crate): `.task-tmp/repro.rs` + `.task-tmp/repro-12b641d`, compiled directly with `rustc --edition 2024 -L .task-target/debug/deps --extern fde_core=…` against this worktree's `libfde_core` at the merged revision. Every JSON-mutation probe first proves the unmodified `World` round-trips (`serde_json::from_value::<World>` → `Ok`) before mutating an existing path; every behavioral probe uses only public builder/runtime APIs and reports the observed return value. Baseline controls are included for each candidate finding.

## Findings

Severity reflects domain correctness for Stage 1, not style. "Changed-code causal" means the failure disappears when the service declaration/bindings are absent.

### F1 — HIGH — an interrupted service action has no terminal path; the actor is permanently busy

- Files/lines: `crates/fde-core/src/world/services.rs:215-262` (`suspend_service_activity`), `:434-468` (staff selection), `crates/fde-core/src/world/actions.rs:1249-1319` (`resume_action`, the only exit), `:1188-1199` and `:1321-1325` (the only `pending` removals), `services.rs:805-811` (suspended claims stay valid).
- Trigger (public API only): service `minimum = 1`, `eligible_staff = [2]`, duration 4. Tick 0 `start_action(1, 10)` → `Ok`. Tick 1 `apply_status(Dead, 2)`, then `apply_status(Dead, 3)` → both `Ok`. Tick 2 `resume_action(1)` → `Err(InfeasibleAction)`; `progress_action(1)` → `Err(Busy)`; `start_action(1, 10)` → `Err(InfeasibleAction)`; `validate()` → `Ok(())`. `suspended_activity` stays `Some(..)` forever; the same is reproduced at tick 3.
- Cause: once every `eligible_staff` member is dead/unavailable, `assess_service_for` can never satisfy `minimum`, so `resume_service` always fails inside `resume_action`. Because `pending` still exists and `check_action_actor` rejects it (`actions.rs:744-751`), the actor can never start any action again. Core has no cancel/abandon API, and `pending` is only removed by completion or by a terminal life/custody status. The world remains "valid", so nothing surfaces the dead end.
- The novation follow-up produces the same state deliberately: `authorized_merge_suspends_active_service_and_keeps_it_unavailable` asserts `resume_action(...).is_err()` but does not assert that the actor can act again. "Stale declaration stays unavailable" is fine for the facility, but the *person* becomes structurally idle.
- Impact on Stage 1 acceptance: "240-tick daily life avoids structural starvation". A single staff death in a service declared with `minimum == eligible_staff.len()` bricks every actor holding that service.
- Suggested direction (coordinator's call): a terminal interruption path — e.g. when a suspended claim can no longer be staffed (`minimum` unreachable), cancel the pending action and record a `Cancelled` service event with the original intent preserved — or an explicit host-visible cancel. Either way the `Completed`-requires-receipt and event-replay invariants already exist for it.

### F2 — MEDIUM — a service bound to a `requires_freedom = false` template is accepted, then authoritative staff/actor status facts are rejected

- Files/lines: `services.rs:469-516` (`validate_service_bootstrap`) and `:727-790` (`validate_services`) never check `template.requires_freedom`; `services.rs:232-238` (`suspend_service_activity`) refuses non-physical activities; `actions.rs:1201-1213` leaves the claim active when the *actor's* own activity is non-physical; `services.rs:823-830` then rejects an active claim whose actor is detained.
- Trigger A: template `duration = 2`, `requires_freedom = false`; service `minimum = 1`. Tick 0 `start_action(1, 10)` → `Ok`. Tick 1 `apply_status(Dead, 2)` → `Err(InvalidReservation)`; `world` unchanged and `people[2].life == Alive`.
- Trigger B: same world, tick 1 `apply_status(Detained, 1)` → `Err(InvalidReservation)`; the actor is not detained.
- Cause: the builder accepts the declaration (no freedom check anywhere), admission accepts it (`admit_service` → `assess_service_for`), but every interruption helper assumes a physical activity. The authoritative host input is then rolled back by `transaction`'s post-apply `validate()` (`world.rs:978`), so core silently drops a canonical fact.
- Fix direction: reject non-physical action bindings in `validate_service_bootstrap`/`validate_services` (cheapest, matches the documented "core validates domain invariants"), or suspend/handle them in the interruption helper.
- Note: the follow-up's new admission guards (`!resume && actor_state.activity.is_some()`, `:331-332`) do not affect this case.

### F3 — MEDIUM-LOW — a claimed staff member or claim actor cannot be relocated; the authoritative fact fails with `InvalidReservation`

- Files/lines: `services.rs:834-837` (active claim actor at `definition.site`), `:848-860` (active claim staff at `definition.site`), `world/movement.rs:448-522` (`apply_relocation`, no service hook), `world.rs:978` (post-apply validate), `services.rs:322-360` (staff selection requires site).
- Trigger: active claim. `apply_relocation(subject = staff(2), KnownAt(10))` → `Err(InvalidReservation)`. Same for the claim actor. Control without any service declaration: relocation of an actor that holds an ordinary pending action → `Ok(true)`.
- Cause: the active-claim invariants require exact positions, while relocation is an unrelated host authority. Baseline allowed the relocation and let the pending action fail later; services now reject the host fact at transaction validation. `start_travel` has the same shape (the position becomes `InTransit`, rejected by the same invariant) and therefore returns `InvalidReservation` rather than the documented `Busy` for claimed staff.
- Impact: a host-dispatched relocation for a service participant is dropped; no service interruption, no explicit denial. Suggest interrupting the claim (like `interrupt_services_after_staff_status`) or a `Busy`/`InfeasibleAction` admission guard before the mutation.

### F4 — LOW (consistency) — resume is gated by a per-tick quota it never consumes

- Files/lines: `services.rs:420-429` (quota check applies to resume too), `:431-433` (the only resume-specific check), `:558-602` (`admit_service` is the only writer of `tick_use`), `:904-918` (`validate_services` requires `tick_use` == admitted events).
- Probe A: `per_tick = 1`, `minimum = 0`, `concurrent = 2`. Admit actor at tick 0, competitor at tick 1, detain both at tick 2, release and resume both at tick 3 → both `Ok`, `tick_use` unchanged, `validate()` → `Ok`. Two resumes pass with `per_tick = 1`.
- Probe B: `per_tick = 1`, `minimum = 0`, `concurrent = 2`. Actor suspended; competitor admits at tick 2 (consumes the tick-2 quota); actor `resume_action` at tick 2 → `Err(InfeasibleAction)`; at tick 3 → `Ok`.
- Conclusion: `per_tick` is admission-only by construction (validated against `Admitted` events), yet a legitimate resume is blocked by an unrelated same-tick admission and resumes never account for it. Either skip the quota check when `resume == true` or introduce a distinct resume counter/event so the invariant is meaningful.
- `services.rs:431-433` is unreachable today because `:417-419` already returns `CapacityExhausted` for the same condition (dead code, no behavior).

### F5 — LOW (test causation) — the moved-facility ingress test does not pin the service invariant

- File/lines: `crates/fde-core/tests/world_services.rs:417-434`.
- Probe: baseline `World` round-trips (`Ok`); then strip all service state (`service_store` emptied, `service_definitions`/`service_bindings` cleared from every `rules_history` snapshot — round-trip still `Ok`), then apply the exact edit the test uses (`assets.assets.clinic.owner`, extra ownership record, `next_sequence`). Result: `Err(InvalidBinding)` **without any service present**.
- Cause: `validate_asset_registry` replays `asset_bootstrap` + lifecycle journal and requires `replay == self.assets`; editing only `assets` can never pass. The test therefore passes for registry-replay reasons even if the service ownership check were deleted.
- Suggest replacing it with the authorized-merge novation path now that the follow-up has that fixture (or edit both registry copies plus a journal entry so the state is canonically reachable).

### F6 — LOW (code-level, not executed) — split is not covered by the novation suspension hook

- Files/lines: `world/lifecycle.rs:656-663` calls `suspend_services_for_owner_change` for merge/dissolve; `world/split.rs:866-887` (`split_move` with `holdings.assets`) has no such hook; `services.rs:831-834` requires an active claim's facility owner to equal `definition.owner`; `world.rs:978` rejects the candidate.
- Consequence: an authorized split that moves a facility currently providing a service fails the whole transaction with `InvalidReservation` (no partial state, but the split is impossible with no domain-level explanation), exactly the behaviour the merge hook was added to remove.
- Not executed: a valid split request needs catalogue/ledger-backed source funds and governance/support state; my minimal fixture was rejected earlier for unrelated `InvalidReference` reasons (`moved_resources.is_empty()`), so this is reported from the code path only.

## Verified non-issues (checked, no defect found)

- Admission/quota/concurrency accounting at the reviewed revision: finite `concurrent` per service and per facility, shared-facility capacity sum at bootstrap, `per_tick` admissions, immediate-completion still spending the tick's admission, staff double-allocation across claims, staff/actor exclusion from operations (`operations.rs:232-245`), operation receipts excluding service facilities and vice versa.
- Bootstrap is idempotent for identical definitions/bindings (even after admission) and refuses every other re-declaration; rules snapshots capture service declarations once and `validate_rules_history` rejects any later change, so the declared rule and the original intent (`intent_id`, `rules_revision`, events, receipts) are immutable and replayable.
- Ingress validation: overstaffed claims, forged `started_at`/event `action_id` provenance, owner/kind/site/role tampering, explicit `null` store and erased definitions all fail closed.
- Nonspatial compatibility: a service-free world (decoded from a world with service data stripped and re-encoded) reserializes with **no** `service_store` key and no `service_definitions`/`service_bindings` in any `rules_history` snapshot (probe scenario 7: both checks `true`), so the FDE-15/nonspatial JSON shape is unchanged; `ActivityInterruptionReason::ServiceUnavailable` is an additive variant and `#[serde(default)]` keeps old snapshots readable.
- Suspension/resume of a *physical* action preserves the original intent, duration and revision, releases reservations on suspension, reacquires them atomically and re-selects staff; duplicate status observations are idempotent; death cancels the claim and frees staff and capacity.
- Operations tuning cannot remove a facility role under a declared service: rejected with `InvalidReservation` while a claim is active and with `InvalidConfiguration` while it is suspended (`validate_rules_history` per-snapshot roles). This closes the cheap "brick the service by editing operations" path.
- Authorized merge with an active service now suspends the claim on the candidate and rolls the suspension back if authorization fails (`lifecycle.rs:656-663` + the new tests).

## Known gaps / not delivered

- Final integrated verification (whole workspace, CLI/headless/runtime hashes, `daily_life` laboratory) remains the coordinator's; this review only ran `fde-core`.
- F6 was not executed; F2/F4 are only reachable with declarations the current bootstrap permits, so their severity also depends on the scenario profiles the host will declare (a `requires_freedom = false` service or `minimum == eligible_staff.len()`).
- Not reviewed in depth (out of the assigned changed files): host/runtime integration, the `daily_life` laboratory kind, UI reporting and the main host's `DailyLife` references (known pending runtime merge, not a core defect).
- The dead-code check at `services.rs:431-433` and the flattened `KnownUnavailable` reasons in `evaluate_bound_actions` (custody/capacity/staff causes collapse into one rejection reason, while `assess_service` exposes the finer reason) are maintainability/explainability notes, not defects.

## Coordinator disposition

Review completion is accepted as findings, not implementation acceptance. F1-F6
are assigned to fresh Luna task `task_703b70c8a238`, dispatch `ctx_a849051e4c22`,
with explicit cancellation, physical-template validation, relocation interruption,
resume quota accounting, targeted split handling and causal regression coverage.
Earlier provisional probes used another checkout's cached library and malformed
JSON paths; those provisional observations are excluded from acceptance. The
reviewer reran final evidence against its own target and exact reviewed revision.
The review branch subsequently committed its report as `951e190`; that local
artifact commit is integrated, and the report is retained here under handoffs.
