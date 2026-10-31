# WORKER_REPORT — G07 tick-cost correction

Task: `task_b8dc88ac7d6d` (dispatch `ctx_9a54d077105f`), worktree `g07-tick-cost`, branch
`g07-tick-cost` off `e58df3e`. Scope: plan §3-A only — 240 ticks must complete with
byte-identical canonical behaviour.

## Assigned files changed

Core (`crates/fde-core/src/`):

- `lib.rs` — registers the new `cost` module.
- `cost.rs` (new) — noncanonical, thread-local cost counters (validations, whole-World
  clones, transactions, binding/template rows examined, receipt rows scanned, index rebuilds).
  Nothing here is serialized, hashed, replayed or able to influence control flow.
- `world.rs` — `validate` counts boundaries; `transaction` validates the candidate once at
  publication instead of re-scanning the already-published input; `set_tick` mutates the
  scalar clock in place and restores it on rejection instead of cloning the whole World;
  deserialization records the derived-index rebuild.
- `world/actions.rs` — new `World::progress_actions(&[PersonId])` (one transaction for the
  frozen worklist, sequential per-actor semantics, touched-account evidence) plus
  `ProgressedAction`; `progress_action` now delegates to the shared inner path; actor→binding
  lookups use the derived contiguous range of the canonical `(actor, action_id)` order;
  template lookups count rows examined; receipt scans count only at the validation boundary.

Runtime (`crates/fde-runtime/src/`):

- `cost.rs` (new) — noncanonical, thread-local runtime counters (canonical clones, World JSON
  views, event JSON views, progress transactions).
- `lib.rs` — the tick-cost work: two operational canonical buffers, committed-World view reuse,
  incremental event JSON cache, streaming state hash, batched pending-activity progress,
  touched-account effect diffs, noncanonical views dropped on atomic-batch rollback.

Tests (`crates/fde-core/tests/`, `crates/fde-runtime/tests/`):

- `fde-core/tests/world_cost.rs` (new, 9 tests).
- `fde-runtime/tests/tick_cost.rs` (new, 2 tests).

No changes outside the assigned paths. `Cargo.toml`, `Cargo.lock`, `AGENTS.md`,
`IMPLEMENTATION.md`, `docs/`, `FDE_Documentacao/`, and the other crates are untouched.

## Design decisions

1. **Read-only admission planning is shared, not duplicated.** `evaluate_bound_actions`
   already assessed candidates without speculating a transaction, and `admit_bound_actions`
   already batched the whole worklist into one core transaction. The remaining per-actor cost
   was *pending-activity progress*: it opened one transaction (whole-World clone + full
   validation) per busy actor per tick. `World::progress_actions` now drives the frozen
   worklist through one transaction and one closing validation while preserving sequential
   per-actor settlement (each actor still observes the previous actor's writes) and emitting
   the same per-actor evidence.

2. **Derived lookups.** `World::bindings` is already validated as strictly ordered by
   `(actor, action_id)`; one actor's configured actions are therefore a contiguous range found
   with two `partition_point` calls instead of scanning every binding row per actor and
   candidate. Templates are a small, unique validated configuration set, so their lookup stays
   a bounded scan with a row counter proving the bound. The settlement-by-actor index
   (`last_action_settlement`) was already derived, rebuilt on deserialization and verified
   inside `validate`; deserialization now also records that rebuild so a regression is visible.
   No new *stateful* index was added: the ordering invariant that already exists is the index,
   which avoids a second source of truth that save/load could drift from.

3. **Full validation only at boundaries and closure.** Every `World` is published validated
   (constructors, deserialization, transactional mutation), so the input-side pass in
   `transaction` only re-ran the previous boundary's scan. It now validates the candidate once,
   immediately before publication. Rejections still discard the candidate and leave the
   committed World untouched (covered by existing rollback tests plus
   `rejected_transaction_does_not_publish_a_candidate`). `set_tick` no longer clones the entire
   World and its history to change one integer.

4. **Two operational buffers, immutably shared history.** `Runtime::step` now works in a spare
   canonical buffer (`clone_from` reuses the previous tick's allocations), swaps it in only
   after the candidate validates, and keeps the committed state intact for rollback. Event
   history is already chunk-shared (`History<Arc<Vec<_>>>`) so its clone is cheap and
   copy-on-append. Atomic-batch rollback drops the noncanonical views so a restored canonical
   state can never be diffed against a later candidate.

5. **Same hash bytes, streaming.** The state hash is still the SHA-256 of the exact same
   value-ordered JSON byte stream. It is now streamed into the hasher from (a) the already
   built World view, (b) an incrementally maintained, value-ordered event JSON cache, and
   (c) per-field value-ordered rendering of the small remaining fields. Only events appended
   since the previous tick are rendered; escaped history is never re-serialized. This removes
   the dominant quadratic term without changing a single output byte (proof below).

6. **Effect diffs use touched state.** Per-actor settlement effects were produced by
   serializing the whole economy account map twice per actor and diffing it. `progress_actions`
   now returns exactly the accounts named by that action's own ledger entries (before/after),
   so the diff produces the same leaf paths in the same order from a handful of accounts.

## Byte-equality evidence (hard invariant)

Release CLI, same seed/scenario/ticks, before (base commit `e58df3e`) vs after.

| Scenario | state_hash (before = after) | save SHA-256 (before = after) | input-log SHA-256 (before = after) |
|---|---|---|---|
| `run --ticks 24` (seed 42011, pop 30) | `700627c48b9b7a79355ef790175a5974ab3de382698c35f2c024e7102ace5bcf` | `df64ae2bf3f433b0e2449ed0123469db93bf3e6a4eec4c9e0d8a85ebead2b139` | `fde6bd6de7ed264e9d4bbe6c8092c20eda455480a49dbf85259b30ac88b0da6f` |
| `run --ticks 24 --laboratory-kind daily_life --spatial` | `fb63c48080952348b782742e21282c20149576ea89049ac70e11b64e16ef443d` | `d00bcc7dc09680298e4572ed6fc4824d6d055a41c4fdd83a28b158f5170e4648` | `217357379043dd7d1b3a2d383fcb5a463ea1761396179f921108a0672b8e27bf` |
| `run --ticks 40 --profile` (seed 42011) | `03dc524f549ecc20a75cdce73a944f32ebb6b490535cb2aca9f10ff4503fdf29` | — | — |

`fde-cli run` output (events + `changes` + `state_hash`) is byte-identical for both 24-tick
scenarios (`events equal True`, identical `state_hash`).

Replay evidence — the input logs written by the **base commit** replayed through the new
binary (replay rebuilds the state from the immutable scenario and the recorded inputs, then
re-hashes it):

```
$ fde-cli replay --input-log default.log   # base-commit log, 24 ticks
  state_hash 700627c48b9b7a79355ef790175a5974ab3de382698c35f2c024e7102ace5bcf   (matches run)
$ fde-cli replay --input-log daily.log     # base-commit log, daily_life 24 ticks
  state_hash fb63c48080952348b782742e21282c20149576ea89049ac70e11b64e16ef443d   (matches run)
```

## Profile before/after (`fde-cli run --ticks 40 --profile`, retained window = ticks 9..40)

| phase | before: total ms (mean) | after: total ms (mean) |
|---|---|---|
| `whole_tick` | 2516.7 (78.65) | 982.1 (30.69) |
| `validation_hash_diff` | 1346.6 (42.08) | 388.7 (12.15) |
| `prior_activities` | 704.9 (22.03) | 58.9 (1.84) |
| `decisions_and_admissions` | 139.4 (4.36) | 92.9 (2.90) |
| `needs` | 129.8 (4.06) | 89.1 (2.78) |
| `commands` / `scheduled_work` / `prior_journeys` | < 0.2 ms total | < 0.2 ms total |

Sub-phase split measured on the base commit with temporary profiler probes (window ticks
31..40, mean per tick): state `hash` **38.86 ms**, delta base `to_value(world)` 3.18 ms, delta
end view 2.84 ms, diff 2.62 ms, closure `validate` 1.51 ms, canonical clone 1.20 ms, `set_tick`
2.01 ms, per-actor `progress_action` transactions 17.62 ms, per-actor account-map JSON
0.07 ms. The probe code was removed before the final build; the compiled phases are unchanged.

## Test evidence

### `cargo test -p fde-core -p fde-runtime` (debug, `-j 1` for the shared 8 GiB host)

```
111 "test result: ok" lines (test binaries + doc-test targets), 0 "test result: FAILED"
1149 tests passed, 0 failed, 0 ignored
ELAPSED_SECONDS=706
```

Includes `two_hundred_forty_ticks_preserve_world_and_finite_credit_stock` in debug
(passes; the debug run is intentionally not the timing benchmark). New suites:
`world_cost` 9 passed, `tick_cost` 2 passed.

### `cargo test -p fde-runtime --release --test runtime two_hundred_forty_ticks -- --nocapture`

```
BASE COMMIT: test result: ok. 1 passed; 0 failed; finished in 125.04s   (ELAPSED_SECONDS=125)
AFTER:       test result: ok. 1 passed; 0 failed; finished in  51.00s   (ELAPSED_SECONDS=63)
```

2.45x faster on the acceptance test; the residual 51 s is the still-quadratic part described
under "Known gaps" (one full World JSON view, one whole-tree delta and one full validation per
tick), not per-actor or per-candidate work.

The scenario was not shrunk and the test was not marked ignored: 240 ticks, 30 people, opening
and closing credit stock equality, and every real action kind are still asserted.

### Public consumers still build unchanged

```
cargo build --release -p fde-cli     -> Finished
cargo build --release -p fde-server -p fde-host -> Finished
```
fde-server and fde-host were not edited and compile against the changed core/runtime as-is.

### `cargo clippy -p fde-core -p fde-runtime --all-targets -- -D warnings`

```
Finished `dev` profile [unoptimized + debuginfo] target(s)
CLIPPY_EXIT=0 ELAPSED=38
```


## Known gaps / follow-ups

- The state hash still writes the whole World JSON once per tick and hashes the whole payload;
  that residual cost is O(state), not O(escaped serialization work). Removing the former would
  require incremental hashing of a mutable tree, which cannot preserve the frozen byte stream.
- The 240-tick acceptance test keeps its per-tick `World::validate()` call and is still
  quadratic in retained history (ledger, receipts, activity history); the constant is now much
  smaller. Wall time in the shared 8 GiB / 8-core host fluctuates with other agents.
- `transaction` no longer pre-validates its input. This relies on the published-state
  invariant (private stores, validated constructors/deserialization, candidate validation
  before assignment); the invariant is exercised by the full existing suite.
- No Rayon/parallelism, no v2 pipeline work, no scenario tuning changes were made; the v1
  sequential pipeline order, event order, save format and hash contract are untouched.
