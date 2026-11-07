# Independent review of latest G07 integrations

Reviewed HEAD `8dd20f1cb4727dea1ee11207d6f036a14ef9ea3a`, against `REVIEW_BRIEF.md`, `AGENTS.md`, and the authoritative plan §3.B. Read-only review: no tracked files changed, no commits or pushes. Temporary probe tests were removed. This report is the sole deliverable.

## Verdicts

| Integration | Verdict | Basis |
| --- | --- | --- |
| Parallel round 1: contracts, remote arrivals, scheduled-work UI (`b075f75`, `a05c463`) | **HOLD** | Reproduced arithmetic failure committed as an arrival rejection (F1). Local settlement has the same reproduced defect. UI review is bounded by missing frontend dependencies. |
| justice-schedule (`9f43340`) | **HOLD** | Reproduced loss of activity interruption causality through the new custody-order entry point (F2). Fatal-error classification also needs correction/coverage (F3). |
| maintenance-fuel-lab (`1d59105`) | **ACCEPT WITH FOLLOW-UPS** | No new blocking defect found in this integration. Its overflow rollback regression passes, merge wiring retains both cursors, and phase order is correct. Acceptance is for this bounded component, with the already documented resource-consumption and scenario limitations; it does not accept G07. |

## CONFIRMED findings — reproduced

### F1 — High: scheduled contract arithmetic errors commit the tick as domain rejections

**Locations:** `crates/fde-runtime/src/lib.rs:1476` (`arrive_shipment`), `crates/fde-runtime/src/lib.rs:1380` (`settle_local_contract`).

Both functions catch every `WorldError`, wrap it in `RuntimeError::World`, emit a rejection with empty effects, and return success. For example:

```rust
Err(error) => {
    let error = RuntimeError::World(error);
    // ... contract_arrival_rejected / contract_period_rejected ...
}
```

**Concrete scenarios:** use the existing remote-arrival fixture with one contract, or the existing local `supply(500)` fixture. Before constructing the runtime, inject food into the receiving customer account until exactly 500 scaled units of headroom remain: `q(i64::MAX - held.scaled() - 500)`. Both scenarios pass `Runtime::new`. A scheduled delivery of 1,000 food overflows the destination balance. Local settlement is due at tick 2; remote dispatch at tick 4 produces an arrival due at tick 7.

**Evidence:** both probes expected `step().is_err()` and checked whether the save was unchanged. Instead, `step()` succeeded, changed canonical state, and recorded `World(Economy(Overflow))` as a rejection. Core rolled back the transfer, but runtime committed the tick, its other work, and its audit. The shipment remains due. This violates the explicit requirement that arithmetic failure discard the tick; deterministically replaying the incorrect result does not repair it.

**Suggested fix:** audit only explicitly recognized domain refusals, propagating arithmetic/invariant errors as maintenance now does. Cover `WorldError::Overflow` and wrapped `EconomyError::Overflow` as well as invariant failures. Add destination-overflow regressions for arrival and local settlement asserting error plus byte-identical save, including pending commands/events. The local-settlement defect predates round 1, but the new arrival path repeats it and is directly in scope.

### F2 — High: justice custody bypasses activity cause-cursor maintenance

**Locations:** `crates/fde-runtime/src/lib.rs:1551` (actor extraction), `crates/fde-runtime/src/lib.rs:1711` (activity transition detection), `crates/fde-runtime/src/lib.rs:1809` (cursor update); scheduled counterpart `crates/fde-runtime/src/justice.rs:340`.

`apply_command` identifies actors for Status, Relocation, StartTravel and ResumeAction; Justice falls through to `None`. Its activity-transition match also only recognizes Status and ResumeAction. `JusticeCommand::ExecuteOrder` can call core custody logic and suspend an admitted activity, but the runtime never records that interruption in `action_causes` or links the justice event back to admission. Scheduled justice publishes its cloned World without equivalent actor/cursor handling either.

**Concrete scenario and evidence:** a temporary probe reused `runtime.rs::work_scenario(3)`, reconstructed its World with the same actors/action bindings and a legal-staff capacity plus IssueOrder/ExecuteOrder authority for organization 1, and issued a custody order before runtime creation. Tick 1 admitted work. At tick 2 a confirmed immediate Justice ExecuteOrder detained person 1. The probe verified that `suspended_activity.is_some()`; then it observed:

```text
justice custody: admission=31, command=35, active_cursor=31, command_causes=[34]
assertion `left == right` failed: custody must advance the activity cause
  left: 31
 right: 35
```

The successful custody event has only its command root (34) as parent; the cursor remains admission (31). Subsequent release/resumption therefore cannot recover the custody interruption through that cursor. Existing causality tests exercise Status inputs, and justice fixtures have no ongoing actions, so neither catches this combination. The immediate path is reproduced; the scheduled counterpart is established by code inspection, not a separate executed probe.

**Suggested fix:** share runtime cause maintenance across all entry points that actually change a person's status/activity/journey. For confirmed custody, link the prior admitted activity to the custody event and advance the cursor; preserve no-op/rejection isolation. Apply equivalent handling after scheduled justice. Add immediate and scheduled custody → release → resume → completion ancestry tests, including save/load continuation and an unrelated actor.

## PLAUSIBLE findings — static evidence, no executed failure scenario

### F3 — High: justice's fatal filter misses wrapped core arithmetic failures

**Locations:** `crates/fde-runtime/src/justice.rs:204`, `crates/fde-runtime/src/justice.rs:335`, `crates/fde-runtime/src/justice.rs:346`; immediate shared handler `crates/fde-runtime/src/lib.rs:1682`.

`fire` wraps command errors with `.map_err(RuntimeError::World)`. `is_fatal` recognizes selected World invariant variants and **top-level** `RuntimeError::Overflow`, but does not recognize `RuntimeError::World(WorldError::Overflow)` or `RuntimeError::World(WorldError::Economy(EconomyError::Overflow))`. The immediate command handler has the same omissions. Core justice composition can return wrapped arithmetic errors; for example, `world/cases.rs:421` uses checked sequence arithmetic and returns `WorldError::Overflow`.

If such an error reaches scheduled justice, it is audited as rejection and the pending item is consumed instead of rolling back the tick. The type mismatch is certain from the match expressions, but I did not reproduce an arithmetic failure reachable from a practical valid justice fixture; sequence exhaustion is not an executable small fixture. This distinction matters: F1 proves the class in contract code, not reachability of every justice variant.

**Suggested fix:** use an explicit domain-refusal classification shared by immediate and scheduled execution, rather than an incomplete fatal denylist. Add a focused regression exercising actual core error wrapping; do not count a test of only a top-level runtime overflow as sufficient coverage.

### F4 — Low: causal buttons silently do nothing for parents outside the filtered panel list

**Locations:** `lab/replay/src/components/ScheduledWorkPanel.vue:80`, `lab/replay/src/model/projections.ts:992`.

`selectEventById` searches only `view.events`, which contains production/contract rule events. The runtime's dispatch `command_applied` parent is a runtime-command event, excluded by that filter. Clicking its displayed “event N” causal button finds no index and emits nothing. The same applies to same-tick command parents. This does not corrupt domain state, but makes the primary arrival explanation link inert.

**Evidence:** `if (index >= 0) setSelection(index)` has no fallback; the event projection filters by `SCHEDULED_WORK_RULES`. No browser/DOM execution was possible here. The helper's comment acknowledges “when it is listed”; that limits the implementation but does not make an enabled inert button useful.

**Suggested fix:** resolve against the complete supplied event set and emit a parent selection, or explicitly render unavailable parents as noninteractive with an explanation. Add a component test using a real arrival and its dispatch parent.

## Checks that held, decisions, and coverage limits

- All three canonical maps have defaults, are omitted when empty in serialization and HashView, are initialized in new epochs, and participate in `load_json`'s complete replay-state comparison. Existing tamper/replay and continuation tests passed. The unchanged 12-tick golden-hash test passed.
- Arrival cursor creation uses the first dispatch event (`entry().or_insert`), preserving its identity on exact retries. Arrival removes it; terminal contract commands prune it. Prefix checks reject host `contract:settle:` and `contract:arrive:` IDs and the two scheduler-only verbs. Justice reserves `justice:` and compares complete prior applied Justice inputs for exact/conflicting retries. No additional reserved-prefix takeover was found in the reviewed surfaces. The known `legal-order:` Status collision remains documented, not a new finding here.
- Pipeline order is commands → arrivals → maintenance → production → local contracts → needs/admissions/activities → journeys → scheduled justice → validation/hash. Both justice and maintenance constructor/hash/serde hunks survived integration. `scheduled_work` counts arrivals, maintenance, production, contracts and due justice once. The already recorded omission of justice duration remains; it is not presented as newly discovered.
- Justice tests meaningfully check titular preservation, co-holder/temporary cover, guilt removal, innocence/release restoration, and history. Host-resolved deferred justice is a reasonable documented policy boundary; core does not invent verdicts or authorities. F2 concerns explanation continuity across this new route, not the correctness of the custody/office transition itself.
- Maintenance's explicit domain-refusal classification propagates the reproduced class of overflow, and its near-capacity regression passes. Covered availability persists across a maintenance period; uncovered declarations stay typed. Parts transfer rather than destruction is a documented substitution needing a core consume hook, not a hidden second stock debit.
- The fuel-shortage test verifies a real stock/maintenance/recovery chain. It does not verify the plan's entire integrated economic/prison/commander-recovery scenario. Its test name “whole chain” should be read within that bounded fixture. No claim of full G07 acceptance is warranted.
- UI projections keep availability distinctions and scaled quantities. Unknown future event kinds are deliberately rendered generically; missing names for arrival events alone are not a defect. The panel's projected `receiptSequence` reads a top-level field while runtime contract receipts are nested in `inputs.result`; raw JSON still preserves that detail. This is a small presentation follow-up, not grounds for HOLD.

## Process observations

Reports and ledger provide explicit RED/GREEN evidence, coordinator corrections, and rerun commands. Compile-failure REDs prove absent APIs, while the reported behavior/mutation failures provide stronger evidence for selected behavior. I did not independently replay historical RED states. Fixture corrections described in the reports are consistent with the core rules inspected; I found no evidence of deliberate test weakening. F1/F2 show missing adversarial/compositional coverage despite green suites.

Round 1 used real local baseline commit `f1e810a`; `git show -s` confirms its existence. Round 2 reports fresh task worktrees from committed `196508d`. Reports identify assigned files and shared `lib.rs` integration ownership; the coordinator documented its conflict resolution and test-first overflow fix. Actual round-1/round-2 code was integrated as patches/bundled commits rather than ordinary worker-branch merge commits. Consequently the final graph alone cannot prove each worker's reviewed diff ancestry or that every task received a fresh session; that evidence remains report-based.

At review time `git worktree list` shows only the integration checkout and this review checkout; no matching justice/maintenance/round-1 branches remain. Thus there is no observed cleanup leak. The reports are archived. Historical terminal closure, explicit launch briefs, and the exact order of cleanup actions cannot be verified from these artifacts. Round 1 precedes the later committed parallel-routine instructions; I do not apply those retroactively as a process failure.

The ledger's round-1 assertion that the arrival-rejection branch has no reachable path in valid state is too broad: F1 constructs a valid accepted scenario reaching it through overflow. Its acceptance decision should be revised accordingly. The older “Gaps” paragraph immediately before round 2 also still says host contract commands and remote scheduling are absent, despite recording them above; it is stale status text.

## Verification commands and results

Run from the worktree root unless stated otherwise. Logs are local scratch evidence, not additional deliverables.

```sh
cargo test -p fde-runtime -j2 -- --skip two_hundred_forty_ticks_preserve_world_and_finite_credit_stock > /tmp/fde-review-tests.log 2>&1
```

**PASS:** 109 tests, zero failures, one intentionally filtered 240-tick test; doc tests zero. Counts: lib 2, admission 4, batch_profile 5, contract_commands 8, contract_schedule 4, fuel_shortage 3, justice_commands 11, justice_schedule 8, maintenance 8, population 10, production 4, remote_arrivals 8, runtime 17, spatial 9. Golden hash passed. I did not rerun the excluded 240-tick release test; ledger results are historical evidence only.

```sh
cargo clippy --workspace --all-targets -j2 -- -D warnings > /tmp/fde-review-clippy.log 2>&1
cargo clippy --workspace --all-targets -j2 -- -D warnings > /tmp/fde-review-clippy-final.log 2>&1
```

**PASS:** both exit 0, no warnings. The second run followed deletion of the temporary probe.

```sh
test -d lab/replay/node_modules
```

**Exit 1:** dependencies missing. `npm test` and `npm run typecheck` were not run; nothing installed. Frontend source/tests were reviewed statically.

```sh
cargo test -p fde-runtime --test review_probes review_ -j2 -- --nocapture > /tmp/fde-review-probes.log 2>&1
```

Final probe run: **expected failure**, exit 101, 0 passed, 3 failed, 30 inherited tests filtered. The temporary file copied existing fixture/helper code plus the three probes described above. Initial harness attempt using `include!` failed with E0753 because fixture files began with inner doc comments; copying those helpers without their module documentation fixed the harness. An intermediate patch construction was rejected for duplicate file operations and changed nothing. No product source was modified to make a probe fail.

Executed probe output (compiler boilerplate and backtrace hints omitted):

```text
running 3 tests
local result: Ok([("contract_period_rejected", Object {"contract": Number(1), "input_id": String("contract:settle:1:2"), "result": Object {"error": String("World(Economy(Overflow))")}})])
overflow must discard tick; unchanged=false
test local::review_local_overflow_must_abort ... FAILED
arrival result: Ok([("contract_arrival_rejected", Object {"contract": Number(1), "input_id": String("contract:arrive:1:7"), "result": Object {"error": String("World(Economy(Overflow))")}, "shipment": Number(1)})])
overflow must discard tick; unchanged=false
test remote::review_arrival_overflow_must_abort ... FAILED
justice custody: admission=31, command=35, active_cursor=31, command_causes=[34]
assertion `left == right` failed: custody must advance the activity cause
  left: 31
 right: 35
test activity::review_justice_custody_retains_activity_cause ... FAILED
test result: FAILED. 0 passed; 3 failed; 0 ignored; 0 measured; 30 filtered out; finished in 0.26s
```

Additional provenance/status commands (successful, read-only):

```sh
git status --short
git log -10 --oneline
git show --stat 9f43340
git show --stat 1d59105
git show 9f43340 -- crates/fde-runtime/src/lib.rs
git show 1d59105 -- crates/fde-runtime/src/lib.rs
git show -s --format='%h %p %s' f1e810a 196508d b075f75 a05c463
git worktree list
git branch --list '*justice*' '*maintenance*' '*g07-contract*' '*g07-ui*'
```

Source inspection used `cat`, `sed -n`, `rg -n`, and `nl -ba` on the brief, binding rules, plan, four worker reports, ledger, scoped runtime/UI files, and referenced core World/economy/justice code. Two exploratory `rg` calls included nonexistent paths (`world/mod.rs`, `justice/*.rs`); subsequent reads used the actual files, with no missing-source conclusion drawn from those errors.

Required Orca checkpoints used `/home/ai-debian/.config/orca/cli/bin/orca skills get orca-cli --json` and `worktree set --worktree active --comment "..." --json`, successfully. The [orca-cli skill](/home/ai-debian/.agents/skills/orca-cli/SKILL.md) supplied the CLI workflow. No messages were sent to other agents or people.

Final integrity check: `git diff --exit-code` and `git diff --cached --exit-code` pass. Only the pre-existing untracked `REVIEW_BRIEF.md` and the requested `REVIEW_REPORT.md` remain untracked; no probe remains.
