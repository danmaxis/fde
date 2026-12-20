# simul-tick ledger

Plan: [`2026-12-19-simul-tick.md`](../plans/2026-12-19-simul-tick.md). New
entries go at the end.

### D0: plan, research and review recorded (2026-12-19)

- **Recorded:** the plan with the user's answers verbatim, three research
  reports in `docs/research/`, and the review of the first plan in
  `docs/handoffs/`. A note in ADR-0003 points to the plan.
- **Workers and reviewer (user, 2026-12-19):** a mix of DeepSeek V4.1 Flash,
  Claude Sonnet 5.5 and Amazon Ergo; in opencode only models of the Synthetic
  provider. Reviews by Codex GPT-6.3-Astra. Commits and pushes after each
  validation stage.
- **Process:** these files were written by script, not the patch tool.

### R0: the indexed draw (2026-12-19)

- **Built by** a worker (DeepSeek V4.1 Flash) in its own worktree, to the
  brief `simul-tick-r0-indexed-draw`. Report:
  `docs/handoffs/2026-12-19-worker-simul-r0-indexed-draw.md`.
- **What:** `fde_core::draw`: `draw(DrawKey)`, `draw_below` (no modulo bias)
  and `drawn_order`. No state, no dependency. Fields are absorbed one at a
  time, so swapping two fields' values changes the result.
- **Coordinator review:** the construction matches the brief line for line.
  Six of the eleven golden vectors were recomputed independently in Python
  and agree. 12 tests pass; fmt and clippy clean. One doc comment was on the
  wrong item and was moved.
- **Test first:** the worker's report holds the failing output (no module;
  then `draw` returning 0: four tests fail).
- **Not yet:** nothing uses the draw. Full verification runs with C0.

### I0: inventory of the tick and the regime (2026-12-19)

- **Read by** four Claude Sonnet 5.5 readers, read-only, one a family. Their
  reports, unchanged, are `docs/handoffs/2026-12-19-inventory-simul-*.md`
  (planner, prices and travel; employers, lenders and collection; court and
  prison; loyalty). Each lists what it did not read.
- **What they establish, for the contracts:**
  - The tick already works on a copy and publishes once. What is missing is
    that rules read the state the tick began with.
  - A debtor's money is contested in an order fixed in code: tax, then
    lenders by ID, then collection. Each reads the balance the one before
    left, and the code relies on it not to punish a debt paid in the same
    tick.
  - A verdict, its custody order and the detention happen in one call, by
    one actor on one case. That is one compound act, not contention.
  - Shipment, contract, order, organization and group numbers are given in
    the order of creation, and route loss is drawn from the shipment's
    number. Under a simultaneous tick numbers must be given at commit, in a
    canonical order.
  - Where today a lower ID, a rotation or "the first processed" decides:
    hiring, loans, a lender's cash, the subsidy's dust, an investigator, a
    court slot, a cell block, solitary, a bringer of contraband, the
    workshop's wage, a way out, a vacant seat, bystanders' stock.
- **Not verified by the coordinator** beyond the points the contracts cite.


### K1 to K4: the contracts, drafts 1 to 4 (2026-12-19)

- **Document:** `docs/simul-tick-contract.md`, draft 4. **Not approved.** No
  code of the simultaneous tick is written before the user approves it.
- **Reviewed** three times by Codex (GPT-6.3-Astra), read-only. Reports,
  unchanged: `docs/handoffs/2026-12-19-review-simul-tick-contract-round{1,2,3}.md`.
  Verdicts: rework; rework; ready after listed changes.
- **What the reviews changed:**
  - Round 1: arbitration by rounds, each thing with its own priority, can end
    with somebody having lost to a lower priority, and can deadlock. Replaced
    by one pass in one order of the tick.
  - Round 2: the order made strict by a unique key; shares given a closed
    procedure and reduced to one case; a budget of the tick; the constraints
    of dispatch.
  - Round 3: the budget rises only by the host's injection; when a share
    group may form, and how caps count; a debt paid in the tick it would be
    judged; a follow-up and a regular turn doing the same thing; the phase
    table corrected.
- **Not checked after draft 4:** the reviewer has not read draft 4. The
  coordinator verified two of the reviewer's code claims in round 1 (the
  order of phases in `Runtime::step`; ascending IDs in `admit_bound_actions`)
  and read the admission code for K4. The phase table's other line
  references are the reviewer's and are checked again at nodes G1 to G4.
- **Open:** ten decisions for the user, at the end of the document.
- Edits were made by script, not the patch tool.

### V1: the contracts approved (2026-12-19)

- The user answered the ten decisions as interactive questions, chose the
  proposed option in each, and approved the document and the push. The
  answers are recorded word for word at the end of
  `docs/simul-tick-contract.md`.
- Decision 6 (one pass in one order, no ceiling) replaces the plan's answer
  "Exato com teto de segurança".
- The reviewer did not read draft 4; see the entry above for what was and
  was not checked.

### M0: the baseline measured (2026-12-19)

- **Worker:** Amazon Ergo (opencode, Synthetic), worktree
  `simul-m0-baseline` from `e864fed`. Report, unchanged except the worktree's
  path: `docs/handoffs/2026-12-19-worker-simul-m0-baseline.md`. Delivered
  `scripts/bench-pipeline.py`; no Rust source changed.
- **Where measured:** this VM (8 cores, about 11 GiB of RAM, shared; the load
  before each run is in the report, and was high before the small
  `daily_life` runs). Not Zordon.
- **Numbers** (24 ticks, seed 1, release build, sequential tick):

  | People | `standard` s/tick | `daily_life` s/tick | Peak memory, `standard` |
  |---:|---:|---:|---:|
  | 30 | 0.017 | 0.026 | 62 MiB |
  | 100 | 0.058 | 0.088 | 178 MiB |
  | 300 | 0.20 | 0.31 | 504 MiB |
  | 1,000 | 0.92 | 1.70 | 1.6 GiB |
  | 3,000 | 5.3 | 11.3 | 4.9 GiB |
  | 10,000 | did not fit | did not fit | about 9.7 GiB when killed |

- **10,000 did not fit here.** `standard` was killed by signal 9 after 1,078 s
  at about 9.7 GiB (consistent with the system running out of memory; not
  proven from the kernel log). `daily_life` reached the 30-minute limit.
- **What the numbers say:**
  - Time a tick grows faster than the population: 100 times the people cost
    about 320 times (`standard`) and 430 times (`daily_life`).
  - Validation, hash and diff are the largest share at small sizes (about
    57% at 30) and fall to 33% and 23% at 3,000, where decisions, needs and
    prior activities grow.
  - Memory is about 1.6 GiB for each 1,000 people over 24 ticks.
- **ID bias, `standard`, 30 people, seeds 1 to 200:** none seen. Lowest five
  IDs against highest five: ratio 0.9975. No rejection for a contested
  thing in 144,000 actor-ticks: that world has no scarcity, so it cannot show
  the bias. The worlds of scarcity (node S3) are needed for it.
- **Gaps:** neither kind configures the regime, the planner, prices or travel
  policy, so their share of a tick is unknown, not zero. A regime world must
  be measured before the regime's families are converted. The command line
  prints nothing until the last tick, so how far a failed run got is unknown.
- **Checked by the coordinator:** the report's tables against its text; the
  script's `--help`; the Python script tests pass after the merge. The runs
  were not repeated by the coordinator. Raw results are kept, git-ignored,
  in `target/bench/m0/`.

### C0: the `pipeline` field (2026-12-19)

- **What:** `RuntimeConfig.pipeline` (`sequential`, `shuffled`, `simul`),
  apart from `pipeline_version`. Absent means sequential; sequential is never
  written. `shuffled` and `simul` are refused with
  `RuntimeError::UnsupportedPipeline` until they are built (server code
  `RUNTIME_UNSUPPORTED_PIPELINE`). An unknown word is an error.
  `Runtime::pipeline()` reads it.
- **Test first:** `crates/fde-runtime/tests/pipeline_field.rs`, four tests
  over one world of each rules version (1, 2, 3). Seen failing to compile
  (no `Pipeline`, no field, no error variant), then passing.
- **Verification:** `bash scripts/verify.sh` exit 0; 3301 passed, 0 failed,
  30 ignored. It includes the comparison of the recordings byte for byte.
- **Not run:** the viewer and Python tests (nothing of theirs changed);
  `scripts/check-v1-freeze.py`; a resume in a separate process (there is no
  non-sequential mode to resume yet; it belongs to S2).
- Edits were made by script, not the patch tool.

### Time and memory: investigation and stage (2026-12-19)

- Asked by the user. Read-only investigation by Codex (GPT-6.3-Astra):
  `docs/handoffs/2026-12-19-investigation-time-and-memory.md`. Three of its
  code claims checked by the coordinator. Its savings are inferred, not
  measured.
- The user's decision is in the plan ("Beside the waves"): O1 to O3 by
  workers now; O4 and O5 a stage of their own by an Opus 5.5 subagent.

### S1: a batch admitted in the order given (2026-12-19)

- **What:** core `admit_bound_actions_in_order` admits the actors in the
  order the host gives (one transaction, each on the writes of the one
  before; a repeated actor is refused). `admit_bound_actions` keeps its rule
  (ascending IDs) and its bytes; both share one body.
- **Test first:** `crates/fde-runtime/tests/admission_ordered_batch.rs`, four
  tests. Seen failing to compile (no method), then passing, with the four
  existing `admission_batch` tests.
- Commit `5bfa7e6`. By the coordinator. Edits by script, not the patch tool.

### O1 to O3: three changes that keep every byte (2026-12-19)

| Node | Worker | What | Work count, before → after | Commit, merge |
|---|---|---|---|---|
| O1 | DeepSeek V4.1 Flash | historical binding found by binary search (`actions.rs`, five places) | 510 probes → at most 12 | `44a2d2f`, `66a88d0` |
| O2 | Amazon Ergo | ledger totals reconciled by the range of each account (`economy.rs`) | 256 visits → 32 | `da7a5a6`, `50837f0` |
| O3 | Sonnet 5.5 | the World view written into the hash as it is, no second tree (`fde-runtime/src/lib.rs`) | 2 trees → 1 | `cc2e167`, merged |

- Reports: `docs/handoffs/2026-12-19-worker-perf-o1-binding-search.md`,
  `…-o2-ledger-reconcile.md`, `…-o3-hash-world.md`.
- **Checked by the coordinator:** each diff read. O1: `rules.rs` keeps the
  bindings in strict `(actor, action_id)` order and the rules history is
  validated before the actions. O2: same checks in the same order, same
  errors. O3: no crate enables `preserve_order`, so copying a `Value` and
  writing it give the same bytes; `state_hash_oracle` unchanged; digests of
  three worlds pinned from the code before the change
  (`tests/hash_view_bytes.rs`).
- **Weak point, O3:** its work-count test counts by hand at one place and
  cannot fail again after the change; the pinned digests are the real guard.
- **Savings:** inferred until the sizes are measured again (VO1, below).

### VO1: O1 to O3 and S1 integrated, verified and measured (2026-12-19)

- **Verification:** `bash scripts/verify.sh` on the integrated tree
  (`92783ee`): exit 0; 3329 passed, 0 failed, 30 ignored. It includes the
  recordings compared byte for byte. Not run: viewer and Python tests,
  `scripts/check-v1-freeze.py`.
- **Measured again:** this VM (8 cores, about 11 GiB), release, 24 ticks,
  seed and command as in M0; sizes up to 1,000 are the median of three runs.
  Seconds per tick, M0 → now:

| People | `standard` | `daily_life` | Peak memory, MiB (`standard`, `daily_life`) |
|---:|---|---|---|
| 30 | 0.0167 → 0.0138 (−17%) | 0.0258 → 0.0213 (−18%) | 61, 69 (same) |
| 100 | 0.0579 → 0.0475 (−18%) | 0.0875 → 0.0717 (−18%) | 178, 198 (same) |
| 300 | 0.201 → 0.158 (−21%) | 0.313 → 0.248 (−21%) | 504, 557 (same) |
| 1,000 | 0.918 → 0.691 (−25%) | 1.70 → 1.28 (−25%) | 1,646, 1,822 (same) |
| 3,000 | 5.35 → 3.69 (−31%) | 11.27 → 8.01 (−29%) | 4,935, 5,453 (same) |

- The output has the same size in bytes at every size. Peak memory did not
  move: O1 to O3 save time, not memory. Memory is the work of O4 and O5.
- 10,000 people was not tried again here; it is tried at VO2.
- Raw results: `target/bench/vo1/` (git-ignored). The GNU `time` used was a
  copy under `/tmp/opencode/time-pkg`; the one M0 used left with its worktree.
- Worktrees of O1, O2, O3 removed with `scripts/worktree.sh remove --reviewed`.

### S2: `shuffled` in the runtime (2026-12-19)

- **What:** `Pipeline::Shuffled` is built. Each tick one permutation of the
  configured actors is drawn (`drawn_order`, domain `ORDER`, round 0, the
  run's seed). As contract K4 has it, it orders: the bound; the two parts of
  the hiring queue ("after the last hired" read in the permutation); the
  favoured, and the copy that tells who was passed over; the idle handed to
  travel. Core is asked through `admit_bound_actions_in_order`. Decision
  events keep the configured order. `sequential` takes the same code with no
  permutation and the ascending path. `simul` is still refused.
- **Files:** `crates/fde-runtime/src/lib.rs`, `regime.rs`,
  `regime/allegiance/favours.rs`.
- **Tests:** `tests/shuffled_pipeline.rs` (4), three unit tests in `lib.rs`
  (`shuffled_tests`: every part handed to core is in the drawn order, in
  four kinds of world, seen through a test-only record), one in
  `tests/regime_phase.rs` (the one vacancy and the queue), one in
  `fde-cli/tests/cli.rs` (a save continued by a separate process equals the
  straight run, bytes of the save included). `tests/pipeline_field.rs`
  changed with the behaviour: `shuffled` is no longer refused; a save whose
  mode was edited to `shuffled` is refused as an invalid snapshot.
- **Order of work, as it was:** the code was written before the tests were
  run. The tests were then seen failing with the mode still switched off
  (`UnsupportedPipeline`), and two deliberate mutations were each caught:
  the order left ascending (2 tests failed), and the queue compared by id
  under the permutation (1 test failed). Both mutations were undone.
- **Verification:** `bash scripts/verify.sh` exit 0; 3338 passed, 0 failed,
  30 ignored; recordings compared byte for byte. Not run: viewer and Python
  tests, `scripts/check-v1-freeze.py`.
- **Gaps:** no laboratory world leaves two people idle in one tick, and
  none travels by policy with thirty people, so the order of idle travel is
  covered by the unit test of the ordering function and by reading, not by
  a run. No command-line or server switch selects the mode yet (node U1); a
  world declares it in its configuration.
- Edits were made by script, not the patch tool.

### S3: fairness of `shuffled` measured (2026-12-19)

- Worker: DeepSeek V4.1 Flash. Commit `94f3e1a`, merged. Report:
  `docs/handoffs/2026-12-19-worker-simul-s3-fairness.md`. Tests only
  (`crates/fde-runtime/tests/shuffled_fairness.rs`); no source changed.
- **World:** 30 people equal in all but id and name, one funded position a
  tick; who is asked first takes it.
- **Numbers (run again by the coordinator, release, passing):**
  - Fixed order, 256 seeds: person 1 takes the position every time (256 of
    256; about 86 standard deviations from an even share).
  - `shuffled`, 4,096 seeds, first tick: each person between 117 and 168
    times, expected 136.5; the worst is 2.7 standard deviations away, the
    bound is five.
  - One run of 700 ticks: everybody is served; the longest wait is 234
    ticks (person 19, served 9 times, expected about 23).
- **Limits, by the coordinator's reading:** the fairness count is of the
  first tick only. The starvation bound (678 ticks without the position, of
  700) is so wide that it catches only a person almost never served. The
  wait of 234 ticks is inside what the draw gives by chance according to the
  worker's sum, but that sum was not checked independently here.

### V2: `shuffled` reviewed and accepted by the coordinator (2026-12-19)

- Reviewer: Codex gpt-6.3-astra, independent, on S1, S2 and S3. Report,
  unchanged: `docs/handoffs/2026-12-19-review-simul-tick-v2-shuffled.md`.
  Verdict: accept after the listed changes. No blocker, no reachable
  departure from K4, no changed byte found in sequential mode. The reviewer
  reproduced the fairness numbers of S3 with a separate calculation.
- **Changes made after the review (tests and comments; no behaviour):**
  - The queue boundary is tested directly
    (`the_queue_splits_after_the_last_hired_in_the_draw`, a unit test in
    `fde-runtime/src/lib.rs`): reversed places, a last hired who is not
    deciding, and a last hired with no place.
  - The order handed to core is compared with `fde_core::draw::drawn_order`
    called directly, not with the production helper; the sequential
    observation must be non-empty.
  - The bound are asked first whatever the draw
    (`the_bound_are_asked_first_whatever_the_draw`), and the controller's
    people are still hired first under `shuffled`
    (`tests/regime_favours.rs`).
  - The command-line test compares the bytes of the save, not parsed JSON.
  - The starvation sum was rewritten as the reviewer derived it; the bound
    is now 544 ticks, not 678, and the assertion with no content is gone.
  - Comments on the order of travel say "in the tick's order", and the
    header of `tests/shuffled_pipeline.rs` no longer claims a run sees it.
- **Seen failing:** the test of the bound first failed as first written
  because the regime binds people earlier in the same tick; the test was
  wrong, not the code, and now asks that the first part be all bound after
  the tick. With the queue compared by id, the queue test fails.
- **Asked by the review and not done:** a fixture with two idle people
  travelling in one tick (no laboratory world gives one; left for node T2),
  and a worker whose chosen action pays from a different queue than their
  first binding. Left for later, as the reviewer allowed:
  `tests/admission_ordered_batch.rs` and
  `the_drawn_order_changes_who_is_served` compared by recipient; the rule
  "a last hired absent from the draw puts everybody first" written down
  before the roster can change while running.
- **Verification:** `bash scripts/verify.sh` on the tree with these changes:
  exit 0; 3344 passed, 0 failed, 32 ignored. Not run: viewer and Python
  tests, `scripts/check-v1-freeze.py`.

### O4, O5 and VO2: the memory stage (2026-12-19)

- Worker: Opus 5.5, an exclusive stage as the user asked, memory profile
  first. Commits `722fd6e`, `d7a07cd`, `967d633`, merged. Report:
  `docs/handoffs/2026-12-19-worker-perf-o4-o5-memory.md`.
- **What was built:**
  - O4: `Runtime::step_n_atomic_archived`, a batch that keeps only what
    each tick sealed and folded, plus the samples. The command line and the
    server's step use it; the batches that return every result are unchanged.
  - O5: action progress copies only the accounts an actor writes. `Economy`
    notes each account before its first write while a journal is open.
  - Not in the brief, kept: the command line writes its run document one
    event at a time (`Runtime::events_iter`). The profile showed the peak
    there, not in the batch; O4 and O5 alone do not lower the peak.
- **Review:** Codex gpt-6.3-astra, independent, by reading only. Report,
  unchanged: `docs/handoffs/2026-12-19-review-perf-vo2-memory.md`. Verdict:
  accept after the listed changes; no blocker; no path found that writes an
  account without noting it; keep the third commit.
- **Changes made after the review (commit `e67b0b1`):**
  - The archives come back tick by tick, so the server appends a tick's
    sealed events and then its folded rows before the next tick's, as
    before the stage. With the disk nearly full the other order could have
    changed which write fails.
  - The count of tick results a batch holds is observed by a counted
    wrapper made in the shared loop, not declared by the caller. With the
    batch changed on purpose to keep every result the test fails (24, not 1).
  - Core test: an actor that settled is undone when a later actor fails,
    serialized World compared. It passed when first run; it tests behaviour
    that already existed.
  - The copy count of the progress test is exact (four); a batch above the
    limit samples nothing.
- **Asked by the review and not done:** an error injected in the middle of
  a settlement; module tests of the journal (creation, a write returned to
  its first value, trial copies, the ownership remap) and a debug assertion
  against a journal opened twice; fixtures of the run document with an empty
  history, non-ASCII text and extreme numbers. The `accounts` field of
  `Economy` is public: a future direct write to it would pass the journal by,
  and nothing but reading prevents that.
- **Order of work, as it was:** two test files were edited by script, not
  the patch tool.
- **Verification:** `bash scripts/verify.sh` on `e67b0b1`: exit 0; 3363
  passed, 0 failed, 32 ignored; recordings compared byte for byte. Not run:
  viewer and Python tests, `scripts/check-v1-freeze.py`.
- **Sizes measured again.** This VM (8 cores, about 11 GiB), 24 ticks, the
  binary of VO1 (`a81bb9b`) and of this stage one after the other in one
  session, nothing else running on the VM or on its host (load about 1):

  | People | s/tick before, standard / daily life | s/tick now | Peak MiB before | Peak MiB now |
  |---:|---:|---:|---:|---:|
  | 30 | 0.0138 / 0.0208 | 0.0125 / 0.0204 | 61 / 69 | 41 / 50 |
  | 100 | 0.0463 / 0.0717 | 0.0429 / 0.0679 | 179 / 197 | 110 / 134 |
  | 300 | 0.156 / 0.244 | 0.148 / 0.234 | 504 / 557 | 299 / 371 |
  | 1,000 | 0.688 / 1.26 | 0.654 / 1.21 | 1,647 / 1,822 | 963 / 1,198 |
  | 3,000 | 3.51 / 7.96 | 3.37 / 7.55 | 4,940 / 5,455 | 2,863 / 3,562 |

  Peak memory falls 33% to 42% (standard) and 27% to 35% (daily life); time
  falls 2% to 9%. The size of the output is the same to the byte count.
  A first measurement of this stage ran while the run below used the same
  host and showed the standard world 30% slower at 3,000 people; measured
  again alone, it is not slower. That first measurement is discarded.
- **10,000 people, tried.** Measured on Zordon, not on this VM: a container
  limited to 12 GiB and one core, 24 ticks, seed 1, limit 30 minutes.
  Standard: fits; 23 min 1 s (57.5 s/tick), peak 9,288 MiB, output 531 MiB.
  Daily life: did not fit the 30 minutes. Times on Zordon are not comparable
  with the VM's.

### P1: every open action of a person, ranked (2026-12-20)

- **Built (coordinator, `533e396`):** `World::rank_bound_actions` returns
  every bound action that passes preflight with its score, best first (score
  descending, then action id), with the refused ones and the weights.
  `evaluate_bound_actions` now derives from it: the selected action is the
  first alternative. Read-only.
- **Test first:** `crates/fde-core/tests/ranked_alternatives.rs` (5 tests)
  failed to compile before the code (no method `rank_bound_actions`). After
  the code one test still failed because the fixture's score order was its id
  order, which proved nothing; the actions were renumbered so the ranking is
  out of id order. That is a change to the fixture, not to what is asserted.
- **Verification:** `bash scripts/verify.sh`: exit 0; 3373 passed, 0 failed,
  32 ignored. Not run: viewer and Python tests, `scripts/check-v1-freeze.py`.

### A1: the four arbitration rules as pure functions (2026-12-20)

- **Built (worker, Claude Sonnet 5.5, `6b3864b`, merged `97d20ee`):**
  `crates/fde-core/src/arbitration.rs` with `order_units` (the one strict
  total order of contract K2) and `divide_shares` (pro rata by the amount
  owed, largest remainder, ties by the `REMAINDER` draw and then the key);
  30 tests in `crates/fde-core/tests/arbitration_rules.rs`. Nothing calls the
  module yet. Report:
  [`2026-12-19-worker-simul-a1-arbitration.md`](../handoffs/2026-12-19-worker-simul-a1-arbitration.md).
- **Coordinator:** read the module against the contract and found no
  difference; after the merge `arbitration_rules` 30 passed,
  `ranked_alternatives` 5 passed, clippy and fmt clean on `fde-core`. The full
  verification of the merged tree is left to the next node.
- **Six questions of the worker about the contract.** The literal reading
  was taken in each; they go to the review at V3:
  1. the host rank or the draw is compared only after the rule's priority;
  2. host ranks are validated per (phase, subphase, class), not per priority;
  3. under `StableIdOrder` part 4 compares subjects and then origin, and the
     rule only in part 5;
  4. the granularity of "every unit of the phases it names";
  5. the remainder draw uses alternative 0;
  6. a member that asks for nothing is accepted and receives nothing.
- **Gaps the worker states:** serde formats are derived and not pinned; the
  fairness bounds (1,800 to 2,200 of 10,000) were chosen by eye; the vectors
  of the drawn order were pinned from the implementation alone (the entity
  vectors were checked against a separate Python implementation); most tests
  passed on their first run once the module compiled, so they were seen red
  only by the missing module.

### P2: what each alternative claims (2026-12-20)

- **Built (coordinator):** `World::propose_bound_actions` gives the ranking
  of P1 with, for each alternative, its bundle (`arbitration::Bundle`): every
  hold on a balance, a declared wage allowance by amount and by payout, the
  actor's time and their one action of the tick, and for a service action a
  use of the tick, a concurrent place, a place of the facility and a pool of
  staff. The types `Thing`, `Claim`, `Pool` and `Bundle` are in
  `arbitration.rs`; only the things an action needs are there yet. The
  evaluation and the ranking of the sequential tick are not touched: the
  preflight was split in two without changing what it does, and the staff
  test of a service was moved into one helper.
- **Two choices the contract does not spell out; they go to the review at
  V3:**
  1. An action whose payer declared a wage deferral has two forms: the one
     that would start now, and right behind it, with the same score, the one
     where every such payout is owed and nothing of that payer is claimed. So
     a worker who loses the payer's cash to an earlier unit works on credit
     instead of falling to another action, as in the sequential tick. K1 says
     "the action's deferred-payout alternative applies where one is declared".
  2. Staff of a service are claimed as a pool: any N of the eligible staff
     who are free in the state read, taken in the configured order. Claiming
     the first free one by name would refuse a second customer of the tick
     while another staff member stood free. The actor claims their own time
     too, so somebody admitted to act cannot also serve in that tick; today
     that depends on who came first.
- **Test first:** tests added to `ranked_alternatives.rs`,
  `world_wage_allowance.rs` and `world_services.rs`; they failed to compile
  before the code (no `propose_bound_actions`, no `Claim` or `Thing`) and all
  passed on the first run after it. No mutation was tried.
- **Order of work, as it was:** the new tests were appended by a shell
  script, not the patch tool.
- **Verification:** `bash scripts/verify.sh`: exit 0; 3445 passed, 0 failed,
  32 ignored. Not run: viewer and Python tests, `scripts/check-v1-freeze.py`.

### A2: the resolver of bundles (2026-12-20)

- **Built (coordinator):** `arbitration::resolve` in
  `crates/fde-core/src/arbitration/resolver.rs`, a pure function. It takes
  the start of each thing, the floors, who is unable, the limits of the host
  and the entries (a proposal with its alternatives in the order of its
  ranking, or a share group), orders the units with `order_units` and visits
  each once. A unit gets the first alternative that fits whole in what the
  earlier units left; nothing of an alternative that does not fit is taken.
  The reasons of K3 are told apart: short from the start, contended (with
  who took it), requirement false (with who made it so), zero share. Only an
  admitted unit makes the requirement of another false. A floor holds for
  all the debits it applies to, together. A share group divides the free
  lots above the floor with `divide_shares`. Over the limit of the host the
  whole tick is refused (`OverLimit`), not cut. A group where the mode does
  not allow one, a lot of zero and a duplicate key are refused.
- **Choices the contract does not spell out; they go to the review at V3:**
  1. Floors are a map by thing, and each alternative names the things whose
     floor applies to it (`floored`).
  2. A pool has its own two reasons (`PoolShortFromStart`, `PoolContended`).
  3. A group counts as its members against the limit of proposals.
- **Not built here:** the caps on counts (attempts and successes) and the
  things of K2 that only the regime needs (obligation, seats, court staff,
  routes); they come with the families of the regime. Binding the plan to
  the hash of the frame is left to the runtime (T1).
- **Test first:** `crates/fde-core/tests/arbitration_resolver.rs`, 12 tests;
  they failed to compile before the code (unresolved imports, missing error
  variants) and all passed on the first run after it. No mutation was tried.
- **Order of work, as it was:** the source file of the resolver was created
  by copying a draft from the scratchpad, not with the patch tool.
- **Verification:** `bash scripts/verify.sh`: exit 0; 3469 passed, 0 failed,
  32 ignored. Not run: viewer and Python tests, `scripts/check-v1-freeze.py`.

### P3: the executor bound to the frame (2026-12-20)

- **Built (coordinator):** `World::frame` (the tick and the revision of the
  rules) and `World::admit_planned_actions(frame, plans)`. A `PlannedAction`
  is an intent, the form it starts in (which payouts are owed) and, for a
  service action, who serves. The plans are applied in the order given in
  one transaction; nothing is scored and nothing is chosen. A plan of
  another frame is refused with the new `WorldError::StaleFrame`; a plan
  that does not fit refuses them all and the World is unchanged. Each plan
  passes every admission check of `start_action` that is not the choice
  itself: the actor is free and at their wallet, the intent is the
  configured action, the binding is at the site, the bound-labour rule, the
  refusals of the decision that are not a score (through
  `generate_candidates`), a payout owed only under the deferral in force of
  its payer, a payout paid only within a declared allowance, and staff who
  are eligible and free, as many as the service needs. What it takes is
  then held as today, so a budget that does not cover it fails there.
- **The sequential path:** the tail of `start_action_inner` moved into
  `begin_intent`, the bound-labour rule into `work_is_barred`, and
  `admit_service` takes the staff named or, as before, the first who stand
  free. The tests compare a World started by a plan with one started by
  `start_action`: they are equal.
- **Left to the runtime (T1):** binding a plan to the hash of the state
  read, the inputs and the configuration; turning the pools an arbitration
  outcome chose into the staff of a plan.
- **Test first:** tests added to `ranked_alternatives.rs` (5),
  `world_wage_allowance.rs` (2) and `world_services.rs` (1); they failed to
  compile before the code and all passed on the first run after it. Four
  mutations were then tried: staff ignored, the frame not checked, the form
  of the plan ignored (all three caught), and the person's eligibility not
  checked, which no test caught. A test of an injured person planned to
  work was added; it fails under that mutation.
- **Order of work, as it was:** the mutations were made with `sed` on the
  source and undone from a copy.
- **Verification:** `bash scripts/verify.sh`: exit 0; 3485 passed, 0 failed,
  32 ignored. Not run: viewer and Python tests, `scripts/check-v1-freeze.py`.

### V3: the review of wave 3 and its fixes (2026-12-20)

- **Review:** Codex gpt-6.3-astra read P1, A1, P2, A2 and P3 against the
  contract. It ran no test. Verdict: rework. It found no change in the
  order of the checks of the sequential path. It accepted the literal
  readings of the six questions A1 left open, one of them with a scope too
  narrow (finding 6).
- **Findings:**
  1. (blocker) the resolver added with saturation, so a sum that overflowed
     could spend below a floor or charge too little;
  2. (blocker) the executor applied the plans one after another and trusted
     the state as it changed: a plan could spend what another had paid in
     the same tick, or reuse the place or the staff another had released;
  3. the executor skipped the budget of the decision over all payouts;
  4. the resolver could report a contention that nobody caused;
  5. a share group was charged under the keys of its members, its private
     claims were checked twice, and an empty group was accepted;
  6. the rank of the host was validated in one class and subphase only;
  7. a plan could name a form the proposal never offered, and the order of
     the staff named was normalized;
  8. an action was proposed to somebody whose action was cancelled in this
     tick.
- **Fixed by a worker (Sonnet 5.5, worktree `simul-v3-arbitration`, commits
  `b171d20` and `40cdf29`):** findings 1, 4, 5 and 6, and pools with a
  repeated candidate. Report:
  `docs/handoffs/2026-12-20-worker-simul-v3-arbitration.md`. Its report says
  each fix had a test seen failing first. One expectation of an earlier
  test changed with finding 5: a group is charged under the key of the
  group's unit, `key(2)`, where the test said `key(100)`. Left open by the
  worker: the supply of a group still subtracts the floor with
  `saturating_sub`; the checked counters of the limits have no test; one
  branch of finding 5 cannot be observed by a test; pool candidates that
  take more than one are documented only.
- **Fixed by the coordinator:** findings 2, 3, 7 and 8. Every plan is now
  checked against the state read, before anything is applied, and what the
  plans take is counted together: balances, wage allowances, the time of
  people, one action a person, uses and places of services, places of
  facilities. `World::free_of` tells how much of a thing is free;
  `forms_of` tells the forms an intent may start in; a plan must name one
  of them. The budget of the decision is `ActionCandidate::within_budget`,
  taken out of `Individual::decide` without changing it. The staff of a
  plan must be those the service would choose, in its order.
  `propose_bound_actions` returns `Busy` for somebody cancelled in this
  tick.
- **Tests:** added to `ranked_alternatives.rs` (2), `world_services.rs` (3)
  and `world_wage_allowance.rs` (two cases in an existing test). Five
  mutations of the fix were tried and all were caught: no check against
  the state read (four tests fail; this is the code as it was before, so
  the new tests were red against it), no joint count, a proposal for the
  cancelled, any form accepted, no budget check. The test of the order of
  the staff was not seen failing: the code that normalized the order was
  already gone when it was written.
- **Order of work, as it was:** the first tests of this round were appended
  with a script, not with the patch tool; the mutations were made with
  `sed` and undone from a copy.
- **Not done, recorded:** binding a plan to the admitted unit and to the
  hash of the state read (T1); exact remainders of a share in the
  resolution (T1); the things and caps of the families (wave 5); floors
  per debit and overlapping pools; the further tests the review asked for
  P1 (pinned decisions), A1 (forced equal draws) and P2 (aggregated
  provisions, repeated wages).
- **Verification:** `bash scripts/verify.sh` on the merged tree with all
  fixes: exit 0; 3523 passed, 0 failed, 32 ignored. Not run: viewer and
  Python tests, `scripts/check-v1-freeze.py`.

### V3, second read (2026-12-20)

- **Review:** Codex gpt-6.3-astra read the two ranges of fixes and ran the
  five test files they touch (118 passed). Verdict: rework, for two defects
  of the resolver. Findings 1 and 3 closed; finding 2 closed for one batch;
  no change of the sequential path found by reading (bytes not compared).
- **A correction to the entry above:** the staff of a plan need not be
  those the service would choose first. They must be as many as it needs,
  each eligible and free, named in the configured order; a later candidate
  is accepted, as when earlier units took the first.
- **Fixed (coordinator):**
  - a pool that lost its candidates named everybody who took a candidate of
    any pool up to it, and called a ban of a person contention. Now the
    losses of the pool that failed are named; taking and banning are kept
    apart (`PoolContended { by, unable }`); a pool that lost only to bans
    is `PoolUnable`, not contention; one taken is not also blamed on who
    banned the person afterwards. Where the failed pool lost nothing
    itself, its candidates went to earlier pools of the same bundle, and
    the losses of the pools up to it are named;
  - two members of a share group with a private claim on one thing are
    refused (`GroupPrivateOverlap`);
  - `forms_of` treats only `InsufficientAvailable` as "this form is not
    open"; any other error is returned;
  - `check_plan` assesses the service of the action whole in the state
    read;
  - `free_of`: a person on the way somewhere or at an activity has no time
    free; a facility an operation uses has no place free.
- **Tests:** five tests of the resolver were seen failing before the fix
  (three new on pools, one on groups, and one earlier test whose
  expectation changed: it pinned contention where nobody took anything,
  which the contract does not call contention). A sixth, on a candidate
  that went to an earlier pool, was written after the fix and not seen
  failing. The test of the cancelled actor now pins `Busy` where it only
  asserted an error. The three changes of the executor have no test that
  fails without them: the reviewer found no ordinary proposal that reaches
  them, and a plan that passes the count and fails in the commit gives the
  same error.
- **Order of work, as it was:** the shapes of the new reason and error, and
  the three changes of the executor, were written with a script, not with
  the patch tool.
- **Left to T1, as the reviewer asked:** T1 may not publish a tick without
  binding each plan to the exact result of the arbitration (actor, unit,
  alternative, order, each pool choice) and to the inputs of K1; the frame
  of tick and revision does not detect a change of state within the tick.
  The rank of the host is to be validated against the declared set of
  phases, with a test of a named phase whose ranks are all absent. Share
  groups stay off in the runtime until eligibility and exact remainders
  exist; decisions are limited to one binary pool of staff. The count of
  `check_plan` does not reserve room for credits at a destination; an
  overflow there fails the commit whole.
- **Not asked again:** no third read was requested before the push; the
  two defects are local and have tests.
- **Verification:** `bash scripts/verify.sh`: exit 0; 3533 passed, 0
  failed, 32 ignored. Not run: viewer and Python tests,
  `scripts/check-v1-freeze.py`.

### T1: `simul` for the decisions of people (2026-12-20)

- **Where it runs:** `Pipeline::Simul` is built only for a world with no
  regime, planner, prices or travel (`Pipeline::is_built`). Any other
  configuration is still refused by name until wave 5.
- **Order of the tick under `simul`:** operations, justice and institutions
  that are due; the frame; every configured person proposes from the frame
  (needs read before their update); one pass of arbitration in core; one
  writer applies what was admitted; needs advance; progress. The sequential
  and shuffled orders are as they were.
- **Core:** `admit_planned_actions_recorded` returns the transition of each
  plan; the capture of a transition was extracted from `admit_batch` into
  one private function that both paths call, so the sequential path runs
  through moved code. `Reason` and `Outcome` of the arbitration serialize.
- **Runtime:** `simul.rs` (`decide`): a `proposal` event a proposer
  (`people.proposal.v1`), an `arbitration` event a unit in the order of the
  tick (`world.arbitration.v1`, caused by the proposal), then
  `action_started` / `action_settled` caused by both. The bound of events
  of the decisions phase is three an actor under `simul`, two otherwise.
- **Diagnosis:** `set_phase_hashes(true)` makes the runtime tell a hash of
  the World after the frame, the commit, the needs and the progress. Off by
  default; under `simul` only.
- **Tests:** `simul_pipeline.rs`, seven tests. The first five were seen
  failing (the mode refused), the one of the bound was seen failing (60
  against 90). The one of the phase hashes and the core test of the
  recorded transitions were red only because the function did not exist.
- **Expectations changed:** two tests of `pipeline_field.rs` expected
  `simul` refused in the plain world of rules version 1. It is built there
  now; they expect the refusal where it still holds. This follows the
  plan, it does not hide a failure.
- **Order of work, as it was:** the extraction in `actions.rs` was written
  with a script, not with the patch tool. Again.
- **Open, on purpose:**
  - plans are bound to the frame by construction (nothing writes between
    the first proposal and the commit); no hash of the arbitration result
    is kept with the plan, as the second read of V3 asked;
  - no rank of the host, so no validation of it against declared phases;
    the order among people is that of the draw;
  - share groups, floors of accounts and more than one pool of staff are
    off (more than one pool is `InvalidSnapshot`);
  - the limits of the arbitration are `Limits::default()`, not a
    declaration of the host; the mode is the constant `ByKindOfResource`;
  - `decision_skipped` and `proposal` carry no causes;
  - no test with operations or justice due under `simul`, and none that
    forces two people to dispute one thing: the worlds of T2 do that;
  - travel under `simul` is G1.
- **Verification:** `cargo fmt --all --check` clean; `bash
  scripts/verify.sh`: exit 0; 3542 passed, 0 failed, 32 ignored. Not run:
  viewer and Python tests, `scripts/check-v1-freeze.py`.

### T4: diagnosis of `simul` (2026-12-20)

- **Worker:** DeepSeek V4.1 Flash (opencode, Synthetic), worktree
  `simul-t4-diagnosis`, commit `8acb935`; report in
  `docs/handoffs/2026-12-20-worker-simul-t4-diagnosis.md`.
- **What:** `Runtime::set_evaluation_order` (`Normal`, `Reversed`,
  `Shuffled(n)`), never saved or hashed: `simul::decide` asks people in
  that order, keeps what each said, and records the events in the order of
  the configured actors as before. `simul_diagnosis.rs`, four tests at 30
  and 100 people over 24 ticks: save and reload each tick, reversed and
  three shuffled orders, the setting absent from the save, no effect under
  the other two modes. No difference found in 528 comparisons of a tick.
- **Tests:** red only because the setting did not exist. The worker showed
  the measure biting with a temporary change (a proposal depending on the
  order of asking): the reversed run differed at tick 1. Not kept as a
  test.
- **Review by the coordinator:** the diff was read whole; nothing changed.
  The file takes about five minutes in a debug build.
- **Gap:** the worlds have no operation, justice or institution due, so
  that part of a `simul` tick is not diagnosed yet.
- **Verification:** the worker's targeted run (31 tests, fmt, clippy of
  the crate). The full verification comes with T2.

### T2: worlds of scarcity (2026-12-20)

- **Worker:** Sonnet 5.5, worktree `simul-t2-scarcity`, commit `8916312`;
  report in `docs/handoffs/2026-12-20-worker-simul-t2-scarcity.md`.
- **What:** `scarcity.rs`: `two_shops(seed, population)` and
  `two_employers(seed, population)`, custom scenarios with no regime,
  planner, prices or travel, no new `LaboratoryKind`. Supply arrives each
  tick by native production: shops 40% and 50% of the people, employers
  40% and 40%. A person has only the two actions; every proposal is
  [first, second]. `scarcity_worlds.rs`, nine tests at 30, 100 and 300.
- **Assumptions to know:** a place at an employer is a wage its account can
  reserve, refilled each tick by a production of credits: money made by a
  schedule. Rest and socializing are not offered, or nobody would lose
  every alternative.
- **What the worlds show (30 people, 24 ticks):** the number served a tick
  is the same in the three modes (shops 12 / 15 / 3 unserved, employers
  12 / 12 / 6). Who is served differs: sequential never serves persons 28
  to 30; shuffled and simul spread it (fewest served ticks 19 and 18 in the
  shops, 16 and 14 at the employers).
- **Finding, for V4:** the reason `Contended` lists every unit that took
  the thing, as the contract says. The arbitration event of a loser grows
  with the people and the events of a tick with their square; the test
  file takes about ten minutes in a debug build because of the worlds of
  300. Not changed: it is the contract's wording.
- **Tests:** two seen failing against a stub, others against real causes
  while the worlds were built (the report says which). At 300, repeat and
  resume are checked under `simul` only.
- **Review by the coordinator:** the source diff was read whole; the test
  file was read by its list of tests only. Nothing changed.
- **Verification, with T4 and T2 merged:** `cargo fmt --all --check`
  clean; `bash scripts/verify.sh`: exit 0; 3555 passed, 0 failed, 32
  ignored (3542 of T1, plus 4 of T4 and 9 of T2). Not run: viewer and
  Python tests, `scripts/check-v1-freeze.py`.

### T3: herding measured (2026-12-20)

- **Worker:** Amazon Ergo (opencode, Synthetic), worktree
  `simul-t3-herding`, commit `29b5e90`; the tables are in
  `docs/handoffs/2026-12-20-worker-simul-t3-herding.md`.
- **What:** `herding_measure.rs`: five measures (concentration of first
  choices, lost first choice, waste, swing between ticks, who is served)
  in the two worlds, three modes, 30 and 100 people over 16 seeds and 300
  over 4. Six always-run tests at 30, three ignored that print the tables.
  `scarcity.rs` gained `two_shops_with_supply` and
  `two_employers_with_supply`; the two constructors of T2 give the same
  scenarios, and a test compares them whole.
- **What the numbers say:**
  - under `simul` everybody names the first seller (concentration 1.00),
    and no supply is left unused in any mode: the one pass with a second
    choice fills the second seller exactly. The number served a tick is
    the same in the three modes at every size;
  - who is served differs: `sequential` never serves the last ids (longest
    wait 24 of 24 ticks); under `shuffled` and `simul` the longest wait is
    between 2 and 5 ticks;
  - with no second choice, supply is stranded in every mode alike (18 go
    without while 15 units sit at the second shop, at 30 people): the cost
    of naming one seller, not of `simul`;
  - with unequal supply (70/20, 60/20) fewer lose their first choice and
    nothing else moves; no load swings between ticks anywhere.
- **What could not be built:** a ranking that follows the state of a
  seller. A score reads the person's own needs, wallet, debts and beliefs,
  not a seller's stock or load. So herding that swings from tick to tick
  cannot appear in a world without prices; it has to be measured again
  when prices come under `simul` (G1).
- **Order of work, as the worker told it:** the measures and the tests
  were written together after a scratch run; the pinned values for who is
  served were read from a first run. Not seen failing.
- **Review by the coordinator:** the source diff and the worker's reading
  were read; the test file of 762 lines and the tables were not checked
  line by line.

### V4: wave 4 verified (2026-12-20)

- **Verification, with T1 to T4 merged:** `cargo fmt --all --check` clean;
  `bash scripts/verify.sh`: exit 0; 3561 passed, 0 failed, 35 ignored
  (3555 before T3, plus its 6; its 3 ignored tests print the tables). Not
  run: viewer and Python tests, `scripts/check-v1-freeze.py`.
- **No review by Astra in this wave:** the plan gives V4 to the coordinator
  and the user. The diffs of the three workers were read by the
  coordinator as each entry says.
- **The user's reading of the herding numbers** waits for the end of the
  DAG with the other pending items, as the user asked; wave 5 starts
  without it.
- **Pushed** after this entry.

### Pending for the end of the DAG

The user, 2026-12-20: "Vamos acumular essas pendências pra resolver ao
final da DAG planejada". Findings and open questions are listed here and
brought together after the last node; a validation stage does not stop for
them. Each item says what it costs to leave it.

1. **The reason `Contended` lists every taker** (T2). The events of a tick
   grow with the square of the people. Cost: slow runs and large
   recordings from some hundreds of people on; the benchmarks of M1 at
   1,000 and more will show it. A count with a short list would fix it; it
   changes the wording of the contract.
2. **The damper for herding**, with the numbers of T3: no cost of herding
   was measured in the worlds of scarcity, and the kind that swings cannot
   appear before prices. To measure again in G1 before deciding.
6. **Three test files of wave 4 are slow in a debug build**
   (`scarcity_worlds` about ten minutes, `simul_diagnosis` five,
   `herding_measure` four). Cost: a longer full verification. Item 1 is
   most of it.
3. **Plans are bound to the frame by construction only** (T1): no hash of
   the arbitration result is kept with the plan, as the second read of V3
   asked.
4. **Limits and mode of the arbitration are constants of the runtime**
   (T1), not a declaration of the host.
5. **A place at an employer is money made by a schedule** in the worlds of
   scarcity (T2); a real place needs a regime.
