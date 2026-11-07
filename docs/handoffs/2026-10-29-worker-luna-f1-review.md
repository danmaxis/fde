# Independent review — G07 F1 operations/institutions scheduler

Reviewed target worktree `/home/ai-debian/orca/workspaces/fde/operations-institutions-schedule` read-only, against committed integration `3324b5b`, the approved G07/G17/simul-tick plan, F1/F5 acceptance review, and FDE-04/FDE-07/FDE-08/FDE-14/FDE-17 source documents. The target's added scheduler code and report are uncommitted in that checkout; this review worktree contains only this report.

## Verdict

**HOLD complete G07/F1 acceptance; no demonstrated correctness defect in the implemented schedule paths.** The new code gives `World::execute_operation`/`cancel_operation` and the listed lifecycle/split/departure APIs deterministic due-tick scheduling, replayable cursors, one event per fired item, and atomic candidate-tick behavior. The remaining concrete scope gap is that public state-changing governance APIs for internal-group formation and strategic-conflict opening/resolution have no runtime command/schedule; FDE-04 calls for internal dissent / lifecycle behavior, and G07 step 8 names governance. This is a G07 completeness blocker unless the coordinator explicitly scopes those APIs outside F1. The accepted-plan budget preflight obligation remains a known integration task, as instructed, and is not counted as a newly discovered defect here.

## Findings

### F1 — Governance surface is incomplete for G07 step 8

In the target, `InstitutionCommand` supports merge, dissolve, split, `AttemptSplit`, form and depart (`crates/fde-runtime/src/institutions.rs:53-85`). The `World` also exposes state-changing APIs not represented by this or another runtime command: `World::create_internal_group` (`crates/fde-core/src/world/groups.rs:49-56`), `World::open_strategic_conflict` (`crates/fde-core/src/world/conflicts.rs:126-155`) and `World::resolve_strategic_conflict` (`:157-175`). These cannot be replayed or scheduled as canonical runtime inputs through this implementation. The worker report acknowledges the omissions at its §1/§7 inventory, but classifies them as out of scope without evidence that G07's step-8 contract excludes them.

Action: coordinator should either add explicit runtime scheduling coverage (with due-tick, replay, causal and rejection tests) for the APIs required by the approved domain scope, or record a scope decision that excludes them from F1/G07 acceptance. This holds complete governance-scheduler acceptance, but does not invalidate the implemented lifecycle command behavior by itself. `AttemptSplit` is implemented at `institutions.rs:68-71,135-143` and routed through the shared fire path, but lacks a dedicated outcome test; add direct applied/downgraded/denied test coverage before claiming all command kinds are individually covered.

### F2 — Existing cursor bounds are per-kind, not aggregate

Both schedulers cap their own map against `max_pending` (`operations.rs:144-146`; `institutions.rs:227-229`), while the global accepted input log is separately bounded by `max_commands`. Thus up to `max_pending` operation items and `max_pending` institution items can be retained concurrently, in addition to justice pending work, subject to the global input cap. This is explicit and does not create an unbounded map; however, a single combined pending-work limit is not enforced. Treat this as a configuration semantics decision / follow-up, not a correctness defect if `max_commands` is the intended aggregate guard. The required versioned estimator and pre-execution retention admission from approved plan §2 remain outstanding integration obligations (known F5).

## Correctness review

- **Scheduling and bounds:** inputs reject blank/oversized IDs, reserved prefixes, blank source/proof, stale `observed_at`, nonfuture due ticks, due beyond configured `max_ticks`, embedded tick mismatch, and a full per-kind pending map. The institution tick validation covers request and authorization ticks (`institutions.rs:101-112`); operation execute covers its request tick. `Cancel` and `Depart` have no caller-provided command tick and correctly use the actual fire tick.
- **Replay/idempotency:** exact applied-input retry compares the complete original typed input and returns a no-op; same ID with a different payload conflicts. Pending records persist original input, due and scheduling cause. The canonical cursor is serialized and hashed; fire removes the cursor once. Tests cover pending save/load/replay equality and forged/dropped cursor refusal. I found no path where a normal step fires an item early or more than once.
- **Deterministic order and causality:** `BTreeMap` key order determines same-kind fire order. Operation work runs after prior activities and journeys and before justice (`lib.rs:1184-1195`); institutions run after justice. Scheduled audit events include their scheduling cause and same-tick applied command causes. This is deterministic; justice-before-institutions is a material phase decision and is correctly recorded in the worker report for coordinator acceptance.
- **Fatal versus domain rejection:** each fire stages a cloned `World`, validates successful results, commits only on success, audits domain refusals with no effects, and propagates fatal arithmetic/integrity/serialization errors (`operations.rs:203-225`; corresponding institution path). The shared fatal classifier includes wrapped world/economy/people integrity/arithmetic errors plus serialization/runtime overflow (`lib.rs:1930-1953`). Unit tests and recorded mutations exercise the classifier and order. Limitation: no public scheduled input was found that forces a fatal error end-to-end; fatal classification is unit-tested, not integration-tested.
- **Coverage claims:** dedicated tests exercise execute/cancel and form/split/merge/dissolve/depart, stable order, exact/conflicting retries, invalid due/ticks, rejection atomicity over domain stores, cursor tamper detection, pending replay/save-load, profiler work count and phase order. The claimed “all command kinds” coverage is overstated for `AttemptSplit`; it is only implied by the common dispatch path. Governance API omissions are the scope finding above.
- **Immediate judicial behavior:** unchanged, as required by the brief; defer semantics to the pending user decision. No v1 freeze recommendation is made here.

## Verification evidence

Preflight disk check: `df -h .` showed 47G available on `/dev/vda2` (67% used). Attempted:

```sh
cargo test -p fde-runtime --test operations_schedule --test institutions_schedule --test admission_batch -j2
```

The test build did not complete: while compiling `fde-core`, rustc exited with signal 9 (`SIGKILL`), and the concurrently active workspace builds in other worktrees were also compiling `fde-core`. The output ended `error: could not compile fde-core (lib) ... signal: 9, SIGKILL: kill`; therefore this review claims **no new passing test evidence**. Target `WORKER_REPORT.md` records worker-run RED/GREEN and broader verification claims, but they were not independently rerun here. Source inspection and existing test assertions were used for this read-only assessment. No formatter, code edit, probe, or build was run in the target checkout beyond the permitted targeted Cargo invocation.

## Files changed

- `WORKER_REPORT.md` (this review worktree only).
