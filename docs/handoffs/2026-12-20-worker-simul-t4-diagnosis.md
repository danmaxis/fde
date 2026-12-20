# Worker report: T4 — diagnosis of the `simul` pipeline

Worktree: `<worktree>`. Commit: `8acb935`
`feat(fde-runtime): diagnose simul proposal order and per-tick reload`.

## Changed files

- `crates/fde-runtime/src/simul.rs`: added `EvaluationOrder` (`Normal`,
  `Reversed`, `Shuffled(u64)`) and `asking_order`; `decide` now asks people
  for proposals in that order, stores what each said, and then records the
  `decision_skipped` and `proposal` events — and builds `proposed` — in the
  canonical order of the configured actors. Arbitration, the order of the
  tick and the commit are unchanged.
- `crates/fde-runtime/src/lib.rs`: only the diagnosis setting: the
  noncanonical `evaluation_order` field (default `Normal`), re-export of
  `EvaluationOrder`, setter `Runtime::set_evaluation_order`, and passing the
  field to `simul::decide`. It is not in `Canonical`, not in `Scenario`, not
  serialized, not hashed, and resets to `Normal` on load.
- New `crates/fde-runtime/tests/simul_diagnosis.rs`: four tests over the
  worlds of 30 and 100 people, 24 ticks.

No other crate, contract, existing test, root manifest or lockfile was
changed. `WORKER_BRIEF.md` and this report are uncommitted.

## Tests first and seen failing

`simul_diagnosis.rs` was written before the code and run first:

```
error[E0432]: unresolved import `fde_runtime::EvaluationOrder`
error[E0599]: no method named `set_evaluation_order` found for struct `Runtime`
```

After the code, all four tests passed. The existing `simul_pipeline.rs` tests
were not edited and all pass.

## Results and numbers

Both worlds: 30 and 100 people, `Scenario::laboratory_with_options` seed 42,
`household_size: 0`, `Pipeline::Simul`, 24 ticks.

- **Save and reload each tick** (save, drop the runtime, `load_json` after
  every tick): 48 tick comparisons across the two populations — state hash,
  events of the tick in order and phase hashes (`frame`, `commit`, `needs`,
  `progress`) all equal to the run left alone. No difference.
- **Reversed and shuffled evaluation** (reversed plus shuffled with 1, 7 and
  20261219): 192 tick comparisons (4 orders × 2 populations × 24 ticks) of
  state hash, events in order and phase hashes, all equal to normal. No
  difference. The test also asserts the four phase names are present under
  `simul`.
- **Setting not in the save**: after 24 ticks, the save string with shuffled
  evaluation on and with reversed evaluation on equals byte for byte the save
  with it off, for both populations (4 byte comparisons of complete saves).
- **Under `sequential` and `shuffled`**: 288 tick comparisons (2 pipelines × 2
  populations × 3 orders × 24 ticks) of state hash, events and phase hashes
  against normal; no difference.
- Totals: 528 state hash comparisons, 528 event-list comparisons, 528 phase
  hash list comparisons, plus 4 complete-save byte comparisons. No difference
  found in any correct run.

## The measure bites

A temporary mutation to `simul::decide` made the first actor asked lose its
alternatives, so a proposal depended on the order of asking (the real-world
equivalent would be a proposal that reads what an earlier proposal wrote,
rather than only the frame). With it, the reversed/shuffled test failed
immediately at tick 1:

```
thread 'reversed_and_shuffled_evaluation_equal_the_normal_order' panicked at crates/fde-runtime/tests/simul_diagnosis.rs:63:9:
assertion `left == right` failed: 30 people, reversed evaluation: state hash at tick 1
  left: "2690afea192747cecc930cca0bdff89f0fe40420e6f1afb9402402723a5f48ed"
 right: "1a910e73d729ef12127f9f66f491f6d236584d19b531977756b524e9b5c32108"
```

The mutation was reverted before the final verification and commit.

## Verification

With `TMPDIR=/tmp/opencode`, `CARGO_BUILD_JOBS=4`, one cargo command at a time:

- `cargo fmt --all --check`: clean.
- `cargo clippy -p fde-runtime --all-targets -- -D warnings`: clean.
- `cargo test -p fde-runtime --test simul_diagnosis --test simul_pipeline
  --test shuffled_pipeline --test pipeline_field --test budget_preflight`:
  all passed — `simul_diagnosis` 4, `simul_pipeline` 7, `shuffled_pipeline` 4,
  `pipeline_field` 4, `budget_preflight` 12; 31 tests, 0 failed.
  `simul_diagnosis` took 281.83 s in the debug test profile (dominated by the
  100-person reload-each-tick replays).

## Decisions

- Diagnosis shuffle uses `fde_core::draw::drawn_order` with the given number
  as seed, the tick, domain `ORDER`, round 0 and the configured actor IDs as
  entities; hence each tick gets a deterministic shuffle for that number.
- Proposals are computed first in the chosen order and recorded afterwards in
  the canonical actor order. There is no world write during proposing, so the
  normal path asks in the same order, emits the same events with the same IDs,
  and its bytes are unchanged; the unchanged `simul_pipeline.rs` tests pass.
- `EvaluationOrder` is public and re-exported so an integration test can set
  it; it is a runtime-only diagnosis field, never serialized.

## Known gaps

- Only the decisions phase of people is affected; operations, justice and
  institutions due before the frame are not reordered (fine for these worlds,
  which have none of them under `simul`).
- `Shuffled` maps a duplicate-actor draw error to `InvalidSnapshot`; actor
  configurations are already validated strictly ascending and unique, so it is
  not reachable in valid scenarios.
- The test of the bite is a temporary mutation reported above, not left as a
  permanent test (with a correct frame-only `simul` there is no legitimate
  input that should differ).

## Not run

- `scripts/verify.sh` (per the brief, the coordinator runs it).
- Viewer and Python tests.
- `scripts/check-v1-freeze.py`.
- No benchmark of the large populations; only the 30 and 100 person test
  worlds of the brief.
