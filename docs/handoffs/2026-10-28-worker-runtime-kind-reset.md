# WORKER_REPORT — runtime-kind-reset (base 0da9f52, uncommitted)

Worktree `runtime-kind-reset`, branch base `0da9f52` of `g07-integration`. Uncommitted
diff plus the new untracked test file are the deliverable. Not committed, not pushed.

## Changed files
- `crates/fde-runtime/src/lib.rs` — new `Runtime::reset_laboratory_kind(kind, seed,
  population, space: Option<LaboratorySpace>)`, built on the existing private
  `reset_scenario` path.
- `crates/fde-runtime/src/scenario.rs` — new public `Scenario::laboratory_of_kind(
  kind, seed, options, space)` delegating to the existing private `rebuild`;
  `LaboratoryKind::supports_space` is now public (needed by the host to decide
  whether to hand its space to the kind, never to decide the refusal).
- `crates/fde-runtime/tests/kind_reset.rs` — NEW, 6 tests.
- `crates/fde-server/src/runtime_backend.rs` — `rebuilt_runtime` (fresh `Runtime`)
  deleted; a kind switch now calls `reset_laboratory_kind`, so the epoch continues.
  `scenario.epoch` added to the snapshot. `space_for_map` and a new
  `scenario_error(RuntimeError)` are public. Removed the now-unused
  `limits`/`profiler_enabled` backend fields (the runtime owns both).
- `crates/fde-server/src/main.rs` — one startup path for every kind via
  `Scenario::laboratory_of_kind`; removed the host pre-check that refused any
  `--tiled-map` with a scarcity kind; a startup scenario refusal is reported with
  the runtime's typed code. `--laboratory-kind` HELP line updated.
- `crates/fde-server/tests/host_controls.rs` — 2 new tests.
- `crates/fde-server/tests/runtime_backend.rs` — 1 new test.
Nothing else touched: no core, no other crates, no Cargo files, no docs, no
AGENTS.md/IMPLEMENTATION.md. `tests/admission_batch.rs` is untouched.

## RED → GREEN evidence

### 1. RED (no API at all) — `cargo test -p fde-runtime --test kind_reset -j2`
```
error[E0599]: no method named `reset_laboratory_kind` found for struct `Runtime`
error[E0599]: no associated function or constant named `laboratory_of_kind` found for struct `Scenario`
error[E0061]: this method takes 0 arguments but 1 argument was supplied
```
(19 errors. The `E0061` ones were my own mistakes — `step(1)` instead of `step()` — fixed
in the test, not weakened.)

### 2. RED (API present, stubbed `Err(InvalidScenario)`) — same command
```
running 6 tests
test the_kind_constructor_reuses_the_runtime_validation ... FAILED
test the_epoch_is_monotonic_across_standard_fde15_fuel_shortage_and_back ... FAILED
test a_save_after_a_kind_switch_loads_and_continues_equally ... FAILED
test a_kind_switch_keeps_the_profiler_configuration_and_its_samples ... FAILED
test a_kind_switch_equals_a_fresh_fixture_except_the_epoch ... FAILED
test rejected_kind_switches_are_byte_identical ... FAILED

test result: FAILED. 0 passed; 6 failed; 0 ignored
```
Representative assertion failures:
```
kind_reset.rs:91 called `Result::unwrap()` on an `Err` value: InvalidScenario
kind_reset.rs:235 assertion `left == right` failed
  left: Some(InvalidScenario)
 right: Some(LimitExceeded)
```

### 3. RED (server, before the backend/main changes)
`cargo test -p fde-server --test host_controls --test runtime_backend`
```
a_kind_switch_over_http_continues_the_runtime_epoch ... FAILED
  host_controls.rs:600 left: Null right: 0            # scenario.epoch did not exist
a_spatial_laboratory_switches_to_the_scarcity_fixture_in_the_same_space ... FAILED
  host_controls.rs:100 422 RUNTIME_INVALID_SCENARIO for reset spatial-fuel
                        (the host pre-checked `laboratory_space.is_some()`)
a_spatial_scarcity_startup_reaches_binding_and_fde15_reports_the_runtime_refusal ... FAILED
  fde-server: INVALID_ARGUMENT: Scarcity laboratory kinds take no authored map geometry
```

### 4. GREEN
`cargo test -p fde-runtime -j2 -- --skip two_hundred_forty_ticks_preserve_world_and_finite_credit_stock`
```
kind_reset             6 passed
laboratory_kind       14 passed
admission_batch        4 passed   (12-tick golden hash d885ba8d…5647 unchanged)
fde15_scenario        10 passed
fuel_shortage          3 passed
spatial_laboratory     9 passed
population            10 passed
runtime               17 passed (1 filtered: the skipped long test)
... all other binaries ok; 0 failed
```
`cargo test -p fde-server -p fde-cli -j2`
```
fde-cli cli           10 passed
fde-server host_controls  10 passed
fde-server runtime_backend 13 passed
fde-server transport      13 passed
0 failed
```
`cargo clippy --workspace --all-targets -j2 -- -D warnings` → clean (`Finished dev profile`).
`cargo fmt --all -- --check` → exit 0. `git diff --check` → exit 0.

## Decisions
1. **Kind reset semantics.** `reset_laboratory_kind` refuses a non-laboratory scenario,
   validates the population through the existing `validate_laboratory_population`
   (so host limits apply), then builds the target scenario completely and only then
   goes through `reset_scenario`. Consequences, all asserted: the epoch advances
   exactly once (checked `+1`, `Overflow` on wrap), the profiler instance is swapped
   in place (configuration and retained samples kept, like a same-kind reset), and
   the execution limits are carried by `reset_scenario` (`next.limits = self.limits`).
   A rejection happens before any mutation, so `save_json` is byte-identical.
2. **Same kind keeps tuning, another kind takes the fixture's tuning.** The same-kind
   branch reuses `resize`/`resize_with_space` (identical to `reset_laboratory`/
   `reset_laboratory_with_space`); a different kind builds the new fixture with its
   own declared tuning, because the old rules describe a different world (this
   matches the previous host behaviour and the protocol doc's wording).
3. **Space is validated by the runtime.** `Scenario::laboratory_of_kind` goes through
   the existing private `rebuild`, so `InvalidScenario` for FDE-15 with a space (or
   a space naming people outside the population) is typed by the runtime, not
   pre-checked by the host. A `None` space on a same-kind reset keeps the space the
   scenario already declares, so a host cannot drop geometry by omitting it.
4. **Server: only the switch uses the new path.** The same-kind reset keeps its exact
   previous dispatch (`reset` / `reset_laboratory` / `reset_laboratory_with_space`),
   so no existing wire/hash behaviour changes; the switch calls the runtime-owned
   reset. The host still decides *whether* to hand over its space (spatial laboratory
   → `Some(space from the map)`), never *whether the kind can carry it*.
5. **Epoch exposure.** The snapshot did not expose the runtime epoch, so a server-level
   monotonicity assertion had nothing to read. I added `scenario.epoch` (host
   presentation object) — the runtime epoch is deliberately **not** canonical state
   and is excluded from the state hash, so this is a read-only diagnostic like
   `scenario.id`. `state_version` (transport revision) keeps its own monotonicity.
6. **Startup kinds unified.** `fde-server` now builds the map (authored, else
   generated) for every kind and hands the space to
   `Scenario::laboratory_of_kind`; FDE-15 only receives a space when a `--tiled-map`
   was authored, so `--laboratory-kind fde15` still starts without one and
   `--laboratory-kind fde15 --tiled-map …` fails with `RUNTIME_INVALID_SCENARIO`.
   `--laboratory-kind fuel_shortage` now runs spatial (generated or authored), and
   `--tiled-map` is accepted with it. Startup scenario refusals now use the runtime's
   typed code (`RUNTIME_INVALID_SCENARIO`) instead of the host's `SCENARIO_ERROR`;
   the fde15 population-4 argument test still just requires a nonzero exit.
7. **Public surface added, not duplicated.** `LaboratoryKind::supports_space`,
   `RuntimeBackend::space_for_map`, `RuntimeBackend::scenario_error` — the bin target
   cannot see private lib items, and the host needs them to place geometry and to
   reuse the same error classification as the control routes.
8. **`cargo fmt` was not run.** Baseline (`0da9f52`) was verified fmt-clean in a
   throwaway worktree; `rustfmt --edition 2024` was run only on the 7 files this task
   edited/created, then `cargo fmt --all -- --check` passes.

## Requested shared-contract changes (not made)
- `docs/g07-live-protocol.md` needs a short note that `scenario.epoch` exists, advances
  once per accepted reset (including a kind switch) and is excluded from the hash; and
  that `--laboratory-kind fuel_shortage` may take `--tiled-map` while FDE-15 refuses it
  as `RUNTIME_INVALID_SCENARIO` at startup. Docs are outside this task's files.
- The protocol doc's kind paragraph still says a kind switch from a spatial laboratory
  is rejected because scarcity kinds have no host space. That is now false for
  `fuel_shortage` (it switches inside the same space); only FDE-15 refuses a space.
- Optional: dedicated `RuntimeError` variants (`PopulationBelowKindMinimum`,
  `KindWithoutSpace`) for sharper host messages. Still `InvalidScenario`, as agreed.

## Known gaps
- A spatial `fde15` does not exist by design, so a spatial standard → FDE-15 switch is
  still refused; once on FDE-15 the host space is gone (switching back to a space-capable
  kind over HTTP yields a non-spatial fixture, because the server derives the space from
  the *current* scenario). Making that recoverable needs a host-side "remembered space"
  policy, which is not part of this task.
- `scenario.epoch` is host presentation only; the CLI `run --laboratory-kind` (out of my
  files) still builds its scenario with the per-kind constructors and has no epoch display.
- The server test asserts epoch continuity over HTTP but there is no persisted save over
  HTTP; save/load continuity across a switch is covered at the runtime level.
- `RuntimeBackend::scenario_for_map` remains public and standard-only; main no longer uses
  it, tests do.
- No real-listener (TCP) test was added; the in-process router plus a binary startup test
  (bind-refusal path) cover the changed code.

## Verification commands run (in this worktree)
```
cargo test -p fde-runtime -j2 -- --skip two_hundred_forty_ticks_preserve_world_and_finite_credit_stock
cargo test -p fde-server -p fde-cli -j2
cargo clippy --workspace --all-targets -j2 -- -D warnings
cargo fmt --all -- --check ; git diff --check
```
