# Worker report: O4 and O5, memory (Claude Opus 5.5, 2026-12-19)

Worktree `<worktree>` (branch `Danilo/perf-o4-o5-memory`), from `a81bb9b`.
Three commits, nothing pushed:

| Commit | What |
|---|---|
| `722fd6e` perf(fde-runtime): a batch keeps only the archives its caller asked for (O4) | runtime, CLI, server |
| `d7a07cd` perf(fde-core): copy only the accounts an actor writes in action progress (O5) | core |
| `967d633` perf(fde-cli): write the run document one event at a time | CLI, runtime (one read API) |

The third commit was not in the brief. The memory profile showed that the peak was somewhere the investigation did not expect. Without it, O4 and O5 do not move the measured peak at all (see "Measured"). It is small, it keeps every byte (compared below), and it is its own commit, so it can be dropped or reviewed apart.

## 1. Memory profile (done first)

**How:** a scratch binary under `target/scratch/memprof/` (git-ignored, its own `[workspace]` and lock file; not committed). It is the unchanged `fde-cli` `main.rs` with the DHAT heap profiler (`dhat` 0.3.3, downloaded from crates.io for the scratch crate only), full backtraces, and heap marks printed at phase boundaries. Root `Cargo.toml`/`Cargo.lock` were not touched. heaptrack, valgrind and perf are not installed here. The command was the bench's: `run --seed 1 --ticks 24 --population N --laboratory-kind standard --profile --process-metrics`, release build with debug info. The figures are heap bytes as DHAT counts them (live requested bytes), not RSS. Allocator slack comes on top.

**Base (`a81bb9b`), 1,000 people, 24 ticks.** Heap peak (t-gmax) was 1,486 MB (1,417 MiB) in 11.97 M blocks. Total allocated over the run was 16.97 GB.

| Phase mark | live heap |
|---|---:|
| before the batch | 8.5 MB |
| batch returned (24 `StepResult`s still held) | 1,135 MB; peak so far 1,347 MB |
| results dropped | 578 MB |
| run document built | 962 MB; **peak 1,486 MB** |

**The global peak is not in the batch. It is while the CLI builds its stdout document.** Live at that peak, grouped by call path:

| MiB | Where |
|---:|---|
| 547 | canonical runtime state allocated during the batch (events with their `inputs`/effects, World, the cached World JSON view, the event-JSON hash prefix) |
| 498 | `serde_json::json!` tree of every event for stdout (`main.rs` `"events": runtime.events()`) |
| 302 | `Runtime::events()`, which builds a contiguous clone of the whole history (`History::as_slice`) |
| 64 | the stdout byte buffer (52 MB used) |

Inside the canonical part, the largest sites were these. One World JSON view per tick (`lib.rs` `after_world = to_value(&world)`): 135 MiB. Decision `inputs` stored as JSON in events: 119 MiB. The serialized event prefix kept for hashing: 70 MiB. Changes and effects: the rest.

**The 24 retained `StepResult`s (O4's target) were 557 MB (531 MiB).** They were live only inside the batch. The batch-phase peak (1,347 MB) was below the output-phase peak, so dropping them alone could not lower the process peak.

**The all-accounts clone in `progress_actions` (O5's target) is churn, not peak.** At 1,000 people it allocated 3,662 MiB over the run, 22.6% of every byte allocated (7.55 M blocks). At 300 people it was 330 MiB, 8.1%. It grows faster than the population and is never live at the peak.

At 300 people the profile looked the same. The peak was 443 MB in the output phase: 165 MiB state, 149 MiB event tree, 90 MiB flattened history, 16 MiB bytes. The `StepResult`s were 166 MB inside the batch.

**Where this contradicts the investigation:** the investigation ranked O4 as "the strongest memory lead". The profile says O4 is necessary but not sufficient. The CLI peak was the output build (its change 6, "render events once / avoid flattened slices"). I followed the profile and also built the CLI half of change 6 (commit 3), the half that was small and clearly safe.

**After all three changes (`967d633`), 1,000 people.** Heap peak was 814 MB (776 MiB), now inside the batch's last tick. Total allocated was 12.80 GB (−25%). The phase marks were: batch returned 578 MB, document built 645 MB. Live at the new peak:

| MiB | Where |
|---:|---|
| 266 | two whole World JSON trees (`before` view kept from the last tick plus the new `after_world`) |
| 119 | decision `inputs` JSON inside events (canonical) |
| 70 | serialized event prefix for the hash |
| ~320 | the rest of canonical state, the candidate copy, changes and needs views |

The progress account copies fell from 3,662 MiB to 10.6 MiB allocated (`note_account_write`). `Runtime::events` copies fell from 320 MiB to 0.

## 2. O4: a batch keeps only what was asked

- `Runtime::step_n_atomic_archived(count, sample) -> (BatchArchives { sealed, folded }, Vec<T>)` is new. It runs the same all-or-nothing loop (`step_n_atomic_each`, private, shared with `step_n_atomic_sampled`) and drops each tick's events and changes as soon as its segments are taken. Limits, commit, rollback (canonical restored, world view and event JSON cache cleared), samples and segment order are unchanged. Nothing gathered is returned on error. The limit check still runs before any allocation.
- The public full-result batches (`step_n`, `step_n_atomic`, `_sampled`, `_observed`) are unchanged.
- CLI (`execute`) and server (`Control::Step`) now call it. The server appends the sealed segments to the event archive and the folded ones to the World archive, as before. They are separate stores, so the old interleaving per tick did not matter.
- Test-only counter `fde_runtime::cost::RuntimeCostSnapshot::step_results_held_peak`. It is a peak, so `since` keeps the later value.

## 3. O5: copy only touched accounts

- `Economy` gains a private `account_journal: AccountJournal`. It holds `Option<BTreeMap<AccountId, Option<Account>>>`. It is `#[serde(skip)]`, its `PartialEq` is always true, and it is inactive (`None`) except while `progress_actions` gathers one actor. Every account write in core goes through one of three private points, and each now calls `note_account_write` first:
  - `balance_mut` (all balance changes)
  - `stage_account` (creation, noted as `None`)
  - the ownership remap
  
  I checked that no other code mutates `economy.accounts`. Elsewhere there are only reads. Attempts are `self.clone()` then `*self = c`. The journal travels with the clone, so committed attempts keep their notes and discarded attempts drop them with their writes.
- `progress_actions` begins the journal before each actor and takes it after (also on error). It then builds `accounts_before` for the ledger-touched set. A noted account gives its first-write value. An account noted as absent (created by the actor) is skipped, as `filter_map` did before. An account not noted was not written, so its current value is used. If the journal was lost (the economy was replaced), the result is `WorldError::InvalidEconomy` rather than a guess. This cannot happen today. It is the only new error path, and it is reached only after the actor succeeded.
- Test-only counter `fde_core::cost::CostSnapshot::progress_accounts_copied`.

## 4. Commit 3: the run document one event at a time

- `Runtime::events_iter()` is new: the retained events read in place, with no contiguous copy.
- The CLI's `run_output` builds the same `json!` object with `events: null` as a placeholder, so the key order is exactly the object's own. It then writes each key. For `events` it writes one `to_value(event)` tree at a time from `events_iter()`. The bytes are the whole-tree document's: each element of a `json!` array is `to_value` of that element, and the profile value is computed after the events, as before.

## 5. Test evidence (failing first, then passing)

**O4.** `crates/fde-runtime/tests/batch_archives.rs` (5 tests). The API was first added as a stub over the full batch, with the counter recorded in the existing loop:

```
test an_archived_batch_holds_one_step_result_at_a_time ... FAILED
assertion `left == right` failed: each tick's events and changes are dropped before the next tick
  left: 24
 right: 1
test result: FAILED. 4 passed; 1 failed
```

After the change: `test result: ok. 5 passed; 0 failed`. The other four tests:
- the full batch still holds 24 (the counter is honest);
- the archived batch equals the full batch over 40 + 17 ticks with sealing and folding (segments, samples, `save_json`, `state_hash`, events);
- a refused tick 21 of 21 under `max_ticks = 20` gives the same error, leaves save and hash unchanged, and the rerun equals the full batch;
- the 0-tick limit.

**O5.** `crates/fde-core/tests/progress_accounts.rs` (4 tests), against the old code with only the counter added:

```
test progress_copies_no_account_it_does_not_touch ... FAILED
assertion `left == right` failed: forty untouched accounts must not be copied for each actor
  left: 132
 right: 12
test result: FAILED. 3 passed; 1 failed
```

The three equivalence tests passed on the old code, so they pin its behaviour:
- batched evidence equals one `progress_action` at a time with a full account copy, over two ticks, including an actor that moves nothing;
- a shared payer, where the second actor's before equals the first's after;
- a failing actor gives the same error and rolls back.

After the change: `test result: ok. 4 passed; 0 failed`. `world_cost` (10) and `binding_lookup` (2) also pass.

**Commit 3.** Unit tests in `crates/fde-cli/src/main.rs`. First the old formula was extracted unchanged into `run_output`:

```
test tests::the_run_document_copies_no_history ... FAILED
assertion `left == right` failed: the events are written from the retained chunks in place
  left: 360
 right: 0
test tests::the_run_document_is_byte_for_byte_the_whole_tree ... ok
```

After the change both pass. The byte test compares against the old whole-tree formula for standard, standard with profiling, daily_life, and daily_life_regional with a sealing window and profiling. `crates/fde-runtime/tests/events_in_place.rs` (1 test) passes: `events_iter` equals `events()` forwards and backwards, with and without retention, and copies nothing.

**Every output byte compared, old binary against new (release, no `--profile`).** Every file was identical (sha256):

| Run | Files compared | Largest file |
|---|---|---|
| standard, 300 people, 24 ticks | stdout, `--save`, `--export-input-log` | save, 22,201,761 bytes |
| daily_life, 100 people, 24 ticks | stdout, save, log | save, 8,139,744 bytes |
| daily_life_regional, 30 people, 40 ticks, `--seal-every 8 --keep-ticks 4` | `--archive`, `--world-archive`, save, stdout | event archive, 2,509,254 bytes |
| standard, seal 6 / keep 3 | archive, log, stdout | archive, 1,835,402 bytes |
| daily_life_factions, 30 ticks | stdout, save | save, 3,569,660 bytes |
| a refused run (`--max-people 5`) | stdout (empty), stderr, exit code 1 | — |

The script is `compare.sh` in the session scratchpad (not committed). Outputs are in `<worktree>/target/bench/o4o5/compare/`.

**Suites:**
- After O4 (with the O5 counter only), `cargo test -p fde-cli -p fde-server`: all passed (19 binaries, 0 failed, 7 ignored). This includes `lab_replay_export`, whose recordings are compared byte for byte.
- After O5, `cargo test -p fde-core -p fde-runtime`: 1,787 passed, 0 failed, 21 ignored.
- Final run on `967d633`, `cargo test -p fde-core -p fde-runtime -p fde-cli -p fde-server`: **1,970 passed, 0 failed, 28 ignored** (exit 0; this includes `lab_replay_export`, `state_hash_oracle`, `stories` and `history_checkpoint`).
- On `967d633`, `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings` are clean.

## 6. Measured before/after (release, `scripts/bench-pipeline.py --skip-id-bias --kinds standard`, 24 ticks, seed 1)

On this VM, which was shared: another session compiled in the main checkout during part of the runs. Load before each run is in each `run.json`. Each figure is the median of three runs. Peak RSS is GNU time's maximum.

| People | Binary | s/tick | Peak RSS |
|---:|---|---:|---:|
| 1,000 | base `a81bb9b` | 0.720 | 1,644 MiB |
| 1,000 | O4 only `722fd6e` | 0.708 | 1,641 MiB |
| 1,000 | O4+O5 `d7a07cd` | 0.702 | 1,643 MiB |
| 1,000 | all three `967d633` | 0.705 | **961 MiB (−42%)** |
| 3,000 | base `a81bb9b` | 3.765 | 4,935 MiB |
| 3,000 | all three `967d633` | 3.606 | **2,861 MiB (−42%)** |

- The O4-only and O4+O5 rows confirm the profile: neither moves the peak while the output build stays as it was.
- The time differences are within the noise of this shared machine. I claim no speedup. O5 removes 22.6% of the allocated bytes at 1,000 people, but the measured s/tick did not change beyond noise.
- The first base run at 3,000 was discarded: 433.6 s, 46% CPU, 285,171 major page faults (swapping while another session was compiling). The base at 3,000 was rerun at load 0.35 to 1.3. That rerun is the row above.
- stdout has the same size, within a few bytes, between base and new at each size. Under the bench's `--profile` it varies by a few bytes from run to run because of the timing numbers. Byte equality was checked without `--profile` (section 5).
- Raw results: `<worktree>/target/bench/o4o5/bench-{base,base-3000b,722fd6e,d7a07cd,new}/`, binaries `fde-cli-{base,722fd6e,d7a07cd,new}`. `fde-cli-new` was built from the tree that became `967d633`. A release rebuild at `967d633` is byte-identical to it (`cmp`).
- DHAT profiles and the phase marks: `<worktree>/target/scratch/memprof/out/` (`dhat-300.json` and `dhat-1000.json` for base, `dhat-1000-new.json` for `967d633`). The scratch crate is `<worktree>/target/scratch/memprof/`.
- The 10,000 estimate is inferred, not measured. At about 0.95 GiB per 1,000 people, 10,000 would need roughly 9–10 GiB. That is still close to this machine's 11 GiB, so whether it fits is for VO2 to try.

## 7. Decisions

- The journal is a field of `Economy`, not a thread-local. A thread-local would also record writes to economies that do not derive from the candidate (for example one rebuilt inside validation). A field travels exactly with the clones that carry the actor's writes.
- I did not use a "superset of movements" capture: it is not exact if progress ever touches an account outside the predicted set. I did not use "reverse the ledger": `balance_mut` can insert a zero balance with no ledger row. The journal is exact by construction.
- The public full-result batches are kept, so library users and tests lose nothing. Only the two callers that discard results changed.
- `run_output` derives key order from the `json!` object itself. It does not hard-code the sorted order, so it stays exact even if `serde_json`'s `preserve_order` were ever enabled.

## 8. Known gaps and further leads (from the profile; not built)

- **The new peak** is two whole World JSON trees held at once in `step` (`before`, kept from the previous tick, and `after_world`): 266 MiB at 1,000. This is the investigation's change 7 (diff without trees). It is medium-to-large and not small or safe enough for this stage.
- Decision `inputs` stored as JSON values inside events: 119 MiB at 1,000. They are canonical, so changing their representation needs a careful byte-equivalence proof. Not attempted.
- The server's `snapshot()` still calls `runtime.events()`, which builds and caches a contiguous history copy. It could read the last `MAX_RECENT_EVENTS` through `events_iter().rev()`. Small, but the profile did not cover the server, so it was not done.
- After the batch the CLI keeps the cached World JSON view (`world_view`, about 135 MiB at 1,000) until exit. Dropping it would make `state_hash()` rebuild it, so it is left alone.
- `step_results_held_peak` counts results held by the batch loop, not inside a caller's own vector. It is the batch's own retention that it guards.

## 9. Not run

- `scripts/verify.sh` as one command (the coordinator runs it). In particular these were not run: the tests of the crates other than core, runtime, CLI and server (`fde-types`, `fde-profiler`, `fde-environment*`, `fde-host`), and `cargo test -p fde-core --no-default-features`. fde-core has no features, so the default-features run above should be equivalent. None of those other crates was changed.
- `scripts/check-v1-freeze.py`, the viewer tests and the Python tests.
- 10,000 people (left to the coordinator, as the brief says). `daily_life` was not benchmarked: the brief named `standard`.
- No DHAT profile of the server, and none at 3,000 people.
