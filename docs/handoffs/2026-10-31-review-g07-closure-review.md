# WORKER_REPORT — independent G07 closure review + v1 freeze verification

VERDICT: FINDINGS

1. **F1 (Medium, coverage — non-defect):** the rewritten per-tick *streaming* state hash has no oracle and no consumer. `StepResult::state_hash` is the only value produced by the cached path, and nothing in the CLI, server, save format or test suite ever compares it with `Runtime::state_hash()` (the full-render path used by the freeze). I proved it is currently correct on 4 laboratory kinds × 30 ticks (probe P1), but a future regression in the cache would pass every existing check. Add a permanent regression or drop the field.
2. **F2 (Low, latent defect):** the defensive branch `if self.event_json_count > event_start { clear(); count = 0 }` in `Runtime::step` invalidates the cached event prefix without rebuilding it. If it ever fires with `event_start > 0`, the next hash silently duplicates/re-orders the event array. It is unreachable today (canonical history only grows; rollback and reset reset the whole runtime/cache), so there is no observable defect now.
3. **F3 (Low, inaccurate claim):** `spare.clone_from(&self.canonical)` does not reuse allocations. `Canonical` derives `Clone` and overrides neither `clone_from` nor any field's `clone_from`, so it is exactly `*self = self.canonical.clone()`. The two-buffer design is still correct for rollback, but the stated allocation-reuse benefit does not exist.
4. **F4 (Low, documentation):** `scenarios/frozen_v1/README.md` misdescribes the frozen payload. `fde-cli run` stdout has no `changes` key, and `pipeline_version` is not emitted in stdout at all (it lives in the canonical save and the hash input).
5. **F5 (Low, freeze coverage):** all 3 pinned cases are 24-tick runs and every optional canonical cursor except `maintenance_jobs` is empty in them, so non-empty `travel_causes`, `shipment_causes`, `justice_pending`, `operation_pending` and `institution_pending` are not pinned by any pre-change oracle.
6. **F6 (Low, performance):** `progress_actions(&[])` still opens a core transaction, i.e. a whole-World clone plus a full validation on any tick with no pending activity; the runtime's own cost counter skips that case, so `tick_cost` under-reports it.
7. **F7 (Low, performance wording):** `World::progress_actions` still clones the *entire* account map once per progressed actor (`accounts_before_all`) before narrowing to the touched accounts; only the diff is narrowed, not the snapshot.

No functional defect was found in the reviewed code. Every required check passes and the frozen v1 bytes are independently reproduced, including against a binary built from the pre-optimization commit. F1 and F5 are verification-coverage items the coordinator should weigh before calling the freeze final; F2–F4, F6, F7 are non-blocking.

---

## 0. Object under review, environment, boundary

- HEAD `7e87928` (`test(freeze): freeze v1 canonical bytes with three pinned cases`), worktree
  `/home/ai-debian/orca/workspaces/fde/g07-closure-review`, branch `Danilo/g07-closure-review`,
  working tree clean at start and end.
- Reviewed range: `git diff e58df3e^..fbb245b` (G17 adapter merge + G07 tick-cost merge), reviewed
  adversarially for `crates/fde-core` and `crates/fde-runtime`.
- Files in that range for the reviewed crates: `fde-core/src/{lib.rs,cost.rs,world.rs,world/actions.rs}`,
  `fde-core/tests/world_cost.rs`, `fde-runtime/src/{lib.rs,cost.rs}`, `fde-runtime/tests/tick_cost.rs`.
- Toolchain `cargo 1.99.1`; host 8 vCPU, 8.8 GiB RAM (shared with other agents; swap nearly full),
  147 GiB disk.
- No repository file was edited. All probes are throwaway crates under `/tmp/opencode/hashprobe`
  and logs under `/tmp/opencode/`. The only file added to the worktree is this report (untracked).

---

## 1. Freeze integrity — PASS

### 1.1 Release build

```
$ CARGO_INCREMENTAL=0 cargo build --release -p fde-cli -j2
   Compiling fde-cli v0.1.0 (/home/ai-debian/orca/workspaces/fde/g07-closure-review/crates/fde-cli)
    Finished `release` profile [optimized] target(s) in 2m 00s
EXIT=0
```

### 1.2 Freeze harness

```
$ scripts/check-v1-freeze.py target/release/fde-cli
PASS v1 {'seed': 42011, 'population': 30, 'ticks': 24, 'kind': 'standard'}
PASS v1 {'seed': 42011, 'population': 30, 'ticks': 24, 'kind': 'daily_life'}
PASS v1 {'seed': 42011, 'population': 30, 'ticks': 24, 'kind': 'standard', 'spatial': True}
PASS 3 frozen cases; separate resume/replay; profiler invariance
real 0m8.095s
```

### 1.3 Independent recomputation (not trusting the script)

I ran each case myself into a fresh directory, hashed the artefacts with `sha256sum`/Python, and
compared against `scenarios/frozen_v1/manifest.json`; I also ran `resume` and `replay` as separate
processes and `cmp`'d the bytes.

| case | stdout_sha256 (recomputed = manifest) | snapshot_sha256 | input_log_sha256 | state_hash | events |
|---|---|---|---|---|---|
| standard 24 | `0e642cd1…e9b150` | `df64ae2b…ead2b139` | `fde6bd6d…88b0da6f` | `700627c4…2ace5bcf` | 2160 |
| daily_life 24 | `735eb875…bbe7a034` | `d00bcc7d…5170e4648` | `21735737…2b8e27bf` | `fb63c480…16ef443d` | 2172 |
| standard+spatial 24 | `4fc1e101…c214e49a62` | `f3ab060b…c96891f3b76` | `aff0a6d9…af3c6ae7f9e` | `31ee3054…26fd59bc` | 2160 |

Every digest and both counts match the manifest exactly. `resume --ticks 0` and `replay
--input-log` produced byte-identical stdout (`cmp` silent).

### 1.4 Pre-optimization differential (stronger than the manifest)

The manifest was generated *after* the change, so it cannot by itself prove "byte-identical to the
pre-optimization baseline". I built the pre-change commit in a temporary worktree and compared
binaries directly:

```
$ git worktree add /tmp/opencode/base-e58df3e e58df3e
$ CARGO_TARGET_DIR=…/target/base-e58df3e cargo build --release -p fde-cli -j2   # EXIT=0, 104 s
sha256(base e58df3e binary) = f16f13510c38ceef80d70cdb012ad55d5e5e03ecb5cb42ef385e3d9490f57241
sha256(merged 7e87928 binary) = 9b3af4c441f46c4951688a75f24f0cf2315a7eea471fb465aa21dd3b0438b988
```

Same args, separate `run` processes, comparing full stdout + `--save` + `--export-input-log` bytes:

```
std24      IDENTICAL (0e642cd1a3a561b0 stdout, 1616887 bytes)
daily24    IDENTICAL (735eb875d4da9c07 stdout, 1627057 bytes)
spatial24  IDENTICAL (4fc1e101862c0a15 stdout, 1616887 bytes)
golden12   IDENTICAL (db5f1eafbf1095f7 stdout, 791568 bytes)
fde15-24   IDENTICAL (02901e03e3b85c07 stdout, 1687941 bytes)
fuel24     IDENTICAL (73b1e9a3c5898b2b stdout, 1679575 bytes)
std40      IDENTICAL (da754a2add568911 stdout, 2720719 bytes)
DIFF_FAIL=0
```

This is a real before/after byte comparison for 7 configurations, 3 kinds, spatial and non-spatial,
12/24/40 ticks. The base worktree was removed with `git worktree remove` afterwards.

---

## 2. 240-tick acceptance — PASS

```
$ cargo test -p fde-runtime --release --test runtime two_hundred_forty_ticks -- --nocapture
test two_hundred_forty_ticks_preserve_world_and_finite_credit_stock ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 17 filtered out; finished in 51.52s
EXIT=0  WALL=56s   (wall includes cargo's 4.36 s incremental link)
```

The test is not weakened (read in full, `crates/fde-runtime/tests/runtime.rs:271`): 240 real `step()`
calls plus a full `World::validate()` per tick, 30 people, all of Eat/PurchaseFood/Work/Rest/Socialize
receipts present, opening/closing credit stock equal, and food conservation
`opening_food == closing_food + consumed`. 51.52 s is consistent with the worker's 51.00 s and the
merge message's "~47 s" (host variance under a fully swapped 8 GiB machine).

---

## 3. Rollback preservation — PASS on (a)–(d)

### (a) `self.validate()` removed from `World::transaction` cannot publish an invalid World

`transaction` still validates the candidate immediately before publication
(`world.rs:972-989`: clone → `apply` → `refresh_resources` → `validate` → `*self = candidate`), so
the removed call only repeated the input-side scan of a state that was already published valid.

Publication audit:
- `World` fields are all private (`world.rs:142-…`) and there is no accessor returning `&mut` to a
  store (`grep "-> &mut "` over `world.rs` and `world/*.rs`: no matches), so nothing outside the crate
  can mutate a World behind the validator.
- I enumerated all 81 `pub`/`pub(super)` `&mut self` methods on `World` across `world.rs` and
  `world/*.rs`. Each one either calls `self.transaction` directly, delegates to a helper that does
  (`start_action`→`start_action_at`, `form_organization`/`merge_organizations`/… →`split_or_form`/
  `apply_lifecycle`, `apply_status`→`_inner`, `apply_offer`→`_inner`, `apply_contract`→`_inner`,
  `apply_social`→closure), or is a crate-internal `pub(super)` step invoked inside an admission
  transaction (`admit_service`, `finish_service`, `suspend_service`, the `interrupt_*_after_*`
  hooks). `set_tick` validates in place (see (b)); `Deserialize` rebuilds derived indexes and
  validates before returning; constructors validate.
- The previous input-side call could only have caught a World that was already invalid at entry,
  which the published-state invariant forbids. Existing regressions
  (`world_cost::rejected_transaction_does_not_publish_a_candidate`,
  `world_native_confirmation::rejects_invalid_inputs_with_byte_equal_rollback`) pass.

### (b) in-place `set_tick` matches the old clone semantics

```
pub fn set_tick(&mut self, tick: Tick) -> Result<(), WorldError> {
    if tick < self.tick { return Err(WorldError::RetrogradeTick); }
    let previous = self.tick;
    self.tick = tick;
    if let Err(error) = self.validate() { self.tick = previous; return Err(error); }
    Ok(())
}
```

`validate` takes `&self`, so `tick` is the only field that can be touched between assignment and
restore. Success and failure are therefore byte-identical to the clone-and-swap version; the
retrograde path is unchanged (early return, no clone).
`world_cost::set_tick_rolls_back_in_place_without_cloning_or_validating_on_retrograde` passes.

### (c) streaming `hash()` reproduces the old `HashView` byte order

Mechanism: `serde_json`'s map is a `BTreeMap` here (no `preserve_order`/`indexmap` in `Cargo.lock`),
so `to_value(HashView)` used to sort keys; the streaming writer emits the same keys in the same
sorted order, each value still via `to_value` + `to_writer`, and the six `skip_serializing_if` cursors
are emitted only when non-empty, in sorted position:

```
action_causes, config, events, inputs, institution_pending?, justice_pending?, maintenance_jobs?,
needs_revision, operation_pending?, pending, pipeline_version, scenario, schema_version, seed,
seed_strategy_version, shipment_causes?, state_version, travel_causes?, world
```

Evidence:
- **Pre-change oracle, pre-dating both the admission refactor and this streaming change:**
  `target/release/fde-cli run --seed 42011 --population 30 --ticks 12` → `d885ba8d778894a9…66685647`,
  1080 events — exactly the hash recorded in `docs/progress/g07-ledger.md:1075` (2026-10-28) and
  pinned by `admission_batch::admission_batch_preserves_the_measured_pre_refactor_twelve_tick_hash`
  (which also passes, see §3(d)).
- **Independent Python re-implementation** of the old `HashView` (sorted keys, compact separators,
  `ensure_ascii=False`, omit absent cursors) over canonical saves: MATCH for standard 24, standard 40,
  daily_life 24, standard+spatial 24, fuel_shortage 24 and fde15 24. The daily_life, fuel_shortage and
  fde15 saves carry a non-empty `maintenance_jobs`, so at least one non-empty skip-when-empty field is
  exercised at its sorted position; the others exercise the omission of all six cursors.
- **Bidirectional differential** against the base binary over 7 full stdout/save/input-log artefacts
  (§1.4).
- The cached-prefix variant used inside `step()` is covered by probe P1 (§5).

### (d) atomic-batch rollback restores canonical state and drops the noncanonical views

`step_n_atomic` restores `self.canonical = before` **and** sets `world_view = None`,
`event_json.clear()`, `event_json_count = 0` (`lib.rs:876-891`), so the next tick rebuilds its delta
base and event JSON from the restored state. `step()` works on a spare candidate and never mutates
committed state before the commit point. Tests:

```
$ cargo test -p fde-runtime --release --test batch_profile
test atomic_batch_restores_save_hash_and_controls_while_partial_batch_commits ... ok
test atomic_batch_restores_pending_input_outcome_ledger_events_and_causes ... ok
test successful_atomic_batch_matches_individual_steps ... ok
test profiler_configuration_is_noncanonical_and_process_sampling_is_opt_in ... ok
test invalid_profiler_configuration_preserves_diagnostics_and_canonical_state ... ok
test result: ok. 5 passed; 0 failed
```

The existing tests only compare state *immediately* after the rollback, so I added probe P2 (§5):
after `step_n_atomic(2)` fails on `max_ticks`, the next real tick is byte-identical (events, changes,
streaming hash and full save) to a runtime that never attempted the failed batch — the exact
"restored state diffed against a later candidate" / stale-cache failure mode.

### Focused suites actually run (all release, `-j1`)

```
$ cargo test -p fde-core --release --test world_cost
test result: ok. 9 passed; 0 failed        (incl. batched==sequential, rejected transaction,
                                            in-place set_tick, derived binding range, template bound,
                                            deserialization index rebuild, receipt scan boundary)
$ cargo test -p fde-runtime --release --test tick_cost
test result: ok. 2 passed; 0 failed
$ cargo test -p fde-runtime --release --test batch_profile
test result: ok. 5 passed; 0 failed
$ cargo test -p fde-runtime --release --test admission_batch
test result: ok. 4 passed; 0 failed        (incl. the pre-refactor 12-tick golden hash)
$ cargo test -p fde-core --release --test world_native_confirmation \
      rejects_invalid_inputs_with_byte_equal_rollback
test result: ok. 1 passed; 0 failed
```

21 tests, 0 failures. `admission_batch` was added because it carries the only pre-change hash oracle
in the tree.

---

## 4. Plan §3-A evidence re-measured

`fde-cli run --seed 42011 --ticks 40 --profile` (retained window = ticks 9..40, 32 samples/phase):

| phase | total ms | mean ms | work items |
|---|---|---|---|
| `whole_tick` | 884.055 | 27.627 | 960 |
| `validation_hash_diff` | 349.068 | 10.908 | 2880 |
| `decisions_and_admissions` | 83.374 | 2.605 | 658 |
| `needs` | 80.719 | 2.522 | 960 |
| `prior_activities` | 54.171 | 1.693 | 302 |
| `scheduled_work` | 0.152 | 0.005 | 0 |
| `prior_journeys` | 0.018 | 0.001 | 0 |
| `commands` | 0.004 | 0.000 | 0 |

`state_hash = 03dc524f549ecc20…0ff4503fdf29`, 3600 events — **identical** to the worker report's
before/after value for this run. Totals are ~10 % lower than the report (884 vs 982 ms whole-tick,
349 vs 389 ms validation/hash/diff, 54 vs 59 ms prior activities) and preserve the same shape and
ordering, i.e. consistent with host variance rather than a different implementation. `dropped 64` /
`evicted 64` of `capacity 256` matches the documented 8 phases × 32 ticks window with zero headroom.

1-tick and 24-tick horizons also work: `--ticks 1` → `146461ba…896eb52e`, 90 events; the 24-tick cases
are pinned by the freeze. The 240-tick horizon is §2. (Frontend/E2E are coordinator-owned per the
task brief and were not run.)

---

## 5. Throwaway probes (`/tmp/opencode`, no repository file touched)

**P1 — per-tick streaming hash vs full-render oracle** (`hashprobe/src/main.rs`). For standard,
daily_life, fuel_shortage and fde15, 30 ticks each, `step().state_hash` is compared with
`runtime.state_hash()` every tick and the save is reloaded and re-hashed at tick 30:

```
standard tick 30 hash=cd6047343b82f5a4df874d45c26b23c653eb1fcbe13b2b49ae7ac588376d8f3b
daily_life tick 30 hash=e4d9b01c8f061daa991461e53d021c388b948afb6b2296fcda18386019dd1c5f
fuel_shortage tick 30 hash=d3b7d4527e415ec556df647ad3d2f73d9986799a552884a2b3b701c46c606f8a
fde15 tick 30 hash=6a76e8ec86baaa8d69eb9aefe91ac0c27ed71904b376c2a00ea683ff3e8258c7
PROBE PASS
```

This is the only evidence in this review that exercises the cached event-prefix path (F1).

**P2 — rollback then a later tick** (`hashprobe/src/bin/rollback.rs`): failed `step_n_atomic(2)` on a
`max_ticks = 1` runtime, then one real tick compared against a clean runtime:

```
PROBE PASS rollback then tick 1 hash=7549d0439e55fd7a138c30ffe42e13ce8e652c1e4be1afa4feb6cf06ef982fe8
```

**P3 — mid-batch failure, sequential semantics, double progress**
(`hashprobe/src/bin/batchrollback.rs`): `progress_actions(&[a, b])` where `b` has no pending action
fails; the World is unchanged (no partial publication), a following `progress_action(a)` succeeds and
a second one is refused without mutating state:

```
PROBE PASS action 3: mid-batch rollback, single progress, no double progress
```

I also confirmed in code that `progress_actions` rejects unordered/duplicate actors before touching
state, and that the runtime's worklist is a `BTreeSet` (strictly ascending, one entry per actor) and
was frozen *before* decisions/admissions, so an actor can never be progressed both in the batch and
singly in the same tick.

---

## 6. Findings (detail, severity, blocking)

**F1 — Medium, verification coverage (non-defect).** The streaming hash is the riskiest part of the
change and nothing pins it. `StepResult::state_hash` is produced by the cached path; every consumer
(CLI stdout, save, both `state_hash()` calls, replay validation, server snapshot) uses the
full-render path, and no test compares the two. P1 shows today's values agree, but this is my probe,
not a repository guarantee. *Not blocking* because no code reads the value, but it should be fixed
before calling the hash contract frozen: either assert `step().state_hash == state_hash()` per tick in
a permanent regression (across kinds), or remove the field.

**F2 — Low, latent defect.** `Runtime::step`: the `event_json_count > event_start` "restored or
rewound history" branch clears `event_json` and the count but does not re-render the retained prefix.
Reached with `event_start > 0`, the next hash would emit the newest events followed by
`events[n_new..]`. Currently unreachable (the only assignments to `self.canonical` that could shrink
history are `step_n_atomic` rollback, which clears both, and `reset_scenario`, which replaces the whole
`Runtime`). Fix by rebuilding the prefix (or `debug_assert!`-ing the branch never fires).

**F3 — Low, inaccurate design claim.** `spare.clone_from(&self.canonical)` is a plain deep clone:
`Canonical` derives `Clone` and neither it nor its fields override `clone_from` (`History` has a manual
`Clone`, no `clone_from`). The `tick_cost` counter measures that the call happens, not allocation
reuse, so the report's "reuses the previous tick's allocations" (design decision 4) is not realized.
No behavioural impact; the speedup comes from the hash/diff/batching work.

**F4 — Low, documentation.** `scenarios/frozen_v1/README.md`: `fde-cli run` stdout contains
`schema_version, tick, state_version, state_hash, events, input_log, profiler` — there is no
`changes` key, and `pipeline_version` is not emitted in stdout (it is in the canonical save and in the
hash input, so it is still pinned indirectly). README should say "events, state hash" and describe
`pipeline_version` as part of the save/hash contract.

**F5 — Low, freeze coverage.** All pinned cases are 24 ticks and, apart from `maintenance_jobs`
(daily_life/fuel_shortage/fde15 saves), every optional cursor is empty. Non-empty `travel_causes`,
`shipment_causes`, `justice_pending`, `operation_pending`, `institution_pending` are verified here
only by inspection + the shared sorted-key mechanism; a case that populates at least one of them (for
example an fde15/justice run) would make the v1 freeze materially stronger. There is also no pinned
240-tick hash, though §3-A acceptance is behavioural/timing, not byte-frozen.

**F6 — Low, performance.** `Runtime::step` calls `progress_actions(&[])` on ticks with no pending
activity, which still enters a core transaction (whole-World clone + full validation). The
`progress_transactions` counter is incremented only for non-empty worklists, so this cost is invisible
to `tick_cost`. Guard the call on `!actors_work.is_empty()`.

**F7 — Low, performance wording.** `progress_actions` clones `candidate.economy.accounts` once per
progressed actor to build `accounts_before`; only the emitted diff is narrowed to the touched
accounts. Correct, but "from a handful of accounts" describes the diff, not the snapshot.

---

## 7. Not verified here (coordinator-owned or out of scope)

- The 125 s base-commit 240-tick timing in the worker report: I did not run the base test binary; only
  the merged 51.52 s is independently measured.
- Workspace-wide suite, 1000-tick characterization, frontend/browser E2E, real server/listener
  checks: excluded by the task boundary and covered by prior rounds.
- Non-empty `travel_causes` / `shipment_causes` / `justice_pending` / `operation_pending` /
  `institution_pending` in a *pinned* artefact: not available (F5).
- Wall-clock profiler numbers are host-dependent by definition; only the ordering/`state_hash`
  equality is a real assertion.

## 8. Files

Changed in the repository: none. Added (untracked): `WORKER_REPORT.md`.
Throwaway probes and logs: `/tmp/opencode/hashprobe/`, `/tmp/opencode/{release-build,t240,focused-*,hashprobe,rollback-probe,batchrollback-probe,profile40,base-build}.log|json`,
`/tmp/opencode/{oracle,v1-manual*,diff-base,diff-merged}/`.
Left in place for reproduction (git-ignored build output, outside the source tree): the base-commit
binary `target/base-e58df3e/release/fde-cli` and its build cache. The temporary worktree
`/tmp/opencode/base-e58df3e` was removed with `git worktree remove`.
