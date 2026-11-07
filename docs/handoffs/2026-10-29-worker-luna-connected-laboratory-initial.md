# Worker report — G07 acceptance F2 connected spatial three-faction laboratory

- **Task:** `task_837cd40dc72a`, dispatch `ctx_44e540a3adb1`, terminal
  `term_102481fa-1fda-4bde-8d22-818e4d19ab77` (OpenCode Go / DeepSeek V4.1 Flash).
- **Worktree:** `/home/ai-debian/orca/workspaces/fde/luna-connected-laboratory`,
  branch `Danilo/luna-connected-laboratory`, base `f54ae6e`.
- **Deliverable:** uncommitted diff. No commit, no push, no helper processes.
- **Scope:** build on inherited F1/F3 work. G07 is **not** claimed accepted and v1
  is **not** frozen.

## 1. Result

The FDE-15 fixture now has an optional **connected** form with real runtime
logical places, accounts and facilities, fixture/host-declared canonical routes,
one real journey, and one routed remote supply period whose goods and payment
move with conserved stocks. The headless FDE-15 form, the Standard laboratory,
its accounts, and the 12-tick golden are unchanged.

Verified green locally:

| Suite | Result |
| --- | --- |
| `cargo test --workspace -j1 -- --skip two_hundred_forty_ticks` | all green (see §4) |
| `crates/fde-runtime/tests/connected_laboratory.rs` | 6 / 6 |
| `crates/fde-runtime` (all, slow 240-tick skipped) | every target green |
| `crates/fde-environment` | 17 tests green |
| `crates/fde-server` (`host_controls` 14 + `runtime_backend` 16 + lib/bin) | green |
| `crates/fde-cli` | 11 tests green |
| `cargo clippy -p fde-runtime -p fde-environment -p fde-server -p fde-cli --all-targets -j1 -- -D warnings` | clean |
| `cargo fmt --all -- --check` / `git diff --check` | clean |
| 240-tick release regression | see §4 (run after the workspace suite) |

Build policy used: worktree-local `target/`, `CARGO_INCREMENTAL=0`,
`CARGO_PROFILE_DEV_DEBUG=0`, `CARGO_PROFILE_TEST_DEBUG=0`, `-j1`, local
`TMPDIR`. `/tmp` is a small tmpfs in this VM, so the first attempt there ran out
of space; nothing outside this worktree was cleaned.

## 2. Contract / API decisions

### Core and geometry

- **No core change.** Geometry stays in `fde-environment`; the runtime never
  receives a `LabWorld`, tile, cell or coordinate. `LabWorld::generate_fde15`
  produces 24×24 cells, 32×32 quadrant, stable spawn identities and three
  named facilities; its environment snapshot still mints no stock and no
  service capacity.
- **No `LaboratorySpace` field added.** The coordinator-approved contract keeps
  the existing `{source, market, locations}` shape. The connected FDE-15 form
  fixes its fixture sites: generator `1`, market `2`, court `3`.
- **Routes are canonical `RouteObservation`s.** The connected builder applies
  four fixture-declared observations at tick zero (`observed_at = 0`,
  `status = open`, `duration = 1`):
  `fde15:corridor:generator-market` (1→2),
  `fde15:corridor:market-generator` (2→1),
  `fde15:corridor:market-court` (2→3),
  `fde15:corridor:court-market` (3→2).
  Core validates them exactly like host observations; a host may later refresh,
  block, expire or replace them.
- **Authored-space validation** in the connected builder: a missing market, a
  market other than site 2, a location outside `{1,2,3}`, location 0, an
  unknown person, an empty source, or population < 5 is a typed
  `RuntimeError::InvalidScenario`. Nothing is silently relocated.

### Economy

- Organization accounts: directorate at site 1 (fuel 3000, spare parts 3000,
  power 3000), market at site 2 (finite credits/food scaled by population),
  court at site 3 (empty). Person accounts sit at their declared sites.
- One **remote** power contract in the connected form (the headless form keeps
  its local contract untouched): customer = market account, provider =
  directorate account, power 3000 per 4-tick period, wage 8000 credits,
  route summary `[1, 2]`, duration 1, capacity 3000, risk 0.
- A **separate market-owned escrow account** is opened at the provider site
  (route origin) with a finite 16000 credits (`2 × 8000`). No account, stock or
  money is created by dispatch or delivery.
- The connected form is **host-driven**: `config.actors` is empty because core
  action admission requires the actor's person account to be located at the
  person's *current* position, and a person account is a single-place economic
  store. Scheduled work (production, maintenance, remote arrivals) still runs;
  journeys, contract periods and legal inputs arrive as audited host commands.
  The headless form keeps the full automated cast and the entire scarcity /
  custody / cover / innocence / restoration story.
- The headless builder path is unchanged apart from the `Option<space>`
  plumbing: no escrow account, no routes, no location, the original local
  contract, the original actor list and the original assumption strings. Only
  the connected form adds spatial/host-driven assumptions.
- All existing FDE-15 story tests (`fde15_scenario.rs`, 10 tests) and
  `spatial_laboratory.rs` (9 tests) remain green and unweakened.

### HTTP admitted subset (`fde-server/src/lib.rs`)

Approved by the coordinator message of 2026-10-29. The strict host payload gate
now admits, in addition to `inject`/`status`/`justice`:

- `route` with a full typed `RouteObservation`;
- `start_travel` with `actor` + `route_id`;
- `contract` **only** when the inner command is `create_remote` or
  `dispatch_period`.

Scheduler-owned `arrive` and `settle_local_period`, and every unrelated
contract/logistics variant, remain refused before the runtime. The existing
typed echo comparison and the null-key probe still reject unknown members at
every nesting level, including inside the new route observation, contract input,
command and evidence route summary. The old “start_travel is always refused”
expectation was removed from that test as an intentional contract change;
scheduler-owned refusals and unknown-nested-field refusals were added.

## 3. Implemented behavior

### `crates/fde-runtime/src/scenario.rs`

- `LaboratoryKind::supports_space` is true for FDE-15; the existing
  `laboratory_of_kind` / `fde15_laboratory_with_space` constructors carry an
  optional space.
- Connected FDE-15: account locations, initial positions, fixture routes,
  remote contract + escrow, conditional assumptions, and a cleared automated
  actor set (explained above).
- Headless FDE-15: unchanged local contract, account layout, automated actors
  and events.
- `Scenario::validate` keeps verifying that every declared position matches
  the space and that the market account is at `space.market`; the FDE-15 form
  additionally requires the market site and fixture place set.

### `crates/fde-environment/src/laboratory.rs`

- `LabWorld::generate_fde15(seed, population)`: deterministic 24×24/32×32
  geometry, spawn regions by stable person id (1,2→1; 4→3; others→2), and
  facilities `generator-directorate` (1, 8,8), `market-cooperative` (2, 16,16),
  `district-court` (3, 24,24). `source = generated.v1`, `seed` preserved.

### `crates/fde-server`

- `runtime_backend::scenario_for_kind` builds the scenario from the selected
  kind and map, validating a connected FDE-15 map (`LAB_MAP_MISMATCH` for a
  foreign map); `with_lab_world` enforces the same identity match; a reset or
  kind switch to FDE-15 validates the map **before** mutating the backend.
- Generated geometry for FDE-15 comes from `generate_fde15`; reset/reseed/resize
  regenerate the same connected map and re-derive the space. Switching any
  laboratory to the FDE-15 kind derives its space from the same map that will
  be displayed, so a logical-only backend cannot end up showing a connected map
  with unknown runtime places; a spatial laboratory keeps its host space across
  later kind switches (Standard/FuelShortage).
- Snapshot keeps `scenario.id = laboratory-fde15`,
  `map_authority = synthetic-logical-locations`, the served map and the runtime
  positions, so the existing Vue map renders person ids and facility kinds at
  the same logical regions.
- `main.rs` no longer pre-decides space support; it generates the connected map
  for FDE-15 and refuses an authored map that does not declare the three
  faction facilities.

### `crates/fde-cli`

- `--laboratory-kind fde15 --spatial` builds the connected fixture with the
  same place mapping; `--population 4` is still a typed runtime refusal.
- No map/tile dependency is added to the CLI; resume/replay stay equal.

## 4. RED → GREEN evidence

### RED (test-first, before the connected implementation)

`cargo test -p fde-runtime --test connected_laboratory -j1` on the inherited
state:

```
test invalid_authored_spaces_are_rejected_without_mutation ... FAILED
test the_spatial_fixture_places_three_factions_accounts_and_facilities_at_logical_locations ... FAILED
test a_fixture_declared_route_completes_exactly_one_real_journey_and_replays ... FAILED
test a_routed_supply_period_delivers_power_and_settles_payment_with_conserved_stocks ... FAILED
test the_spatial_scenario_declares_a_budget_that_covers_its_scheduled_work ... ok
test snapshot_continuation_reseed_and_resize_preserve_the_spatial_fixture ... ok
test result: FAILED. 2 passed; 4 failed
```

Failures were substantive: no fixture route (`Null` vs `1`), a journey stayed
at its origin (`KnownAt(2)` vs `InTransit`), the foreign market/location space
was accepted, and the dispatch was not audited as expected. The inherited
`laboratory_kind.rs` expectations also failed (`an_integrated_scenario_cannot_carry_a_space`,
`a_kind_without_spatial_support_rejects_a_spatial_resize`), as did the CLI
expectation that `fde15 --spatial` must be refused — all are intentional
contract changes, updated rather than deleted.

Two intermediate REDs were also observed and fixed honestly:

1. the journey test asserted a `journey_progressed` ancestor, but core emits
   only `journey_arrived` for a duration-1 corridor; the assertion was replaced
   by the real ancestry check, not by removing causality coverage;
2. the supply test initially treated a *reserved* period hold as available
   stock. Recovery shows the correct conservation model: dispatch turns the
   reservation into `in_transit`; arrival moves it to the customer and pays the
   provider. Conservation is now asserted over `available + reserved +
   in_transit + inaccessible`.

### Connected-form behavior found while making the served fixture real

With automated actors enabled, core’s `check_action_actor` /
`progress_action` require the actor’s person account to be at the actor’s
current position. A journey therefore breaks autonomous settlement
(`WorldError::InvalidMovement`) on the tick after arrival. This is existing
core/runtime behavior, not changed here; the connected fixture therefore
declares itself host-driven and keeps the automated story in the headless form.
This is recorded as an explicit behavior change for the browser worker, not a
silent removal.

### GREEN (final)

```
cargo test --workspace -j1 -- --skip two_hundred_forty_ticks
  ... all test targets ok (runtime 17 + 6 connected + 14 kind + 10 fde15 + 9 spatial,
      environment 17, server 14 host_controls + 16 runtime_backend,
      cli 11, all other crates green)
cargo clippy -p fde-runtime -p fde-environment -p fde-server -p fde-cli --all-targets -j1 -- -D warnings
  Finished (no warnings)
cargo fmt --all -- --check
  clean
git diff --check
  clean
```

240-tick release regression: `cargo test --release -p fde-runtime --test runtime
two_hundred_forty_ticks -j1` passes (`1 passed; 0 failed; 17 filtered out;
finished in 102.90s`, fresh release build 2m26s). Standard inputs are untouched.

The 12-tick golden (`d885ba8d…`, 1,080 events) is exercised by
`tests/admission_batch.rs` in the green workspace suite.

## 5. Files changed (uncommitted)

- `crates/fde-runtime/src/scenario.rs` — connected FDE-15 builder, routes,
  remote contract/escrow, host-driven actors, validation.
- `crates/fde-runtime/tests/connected_laboratory.rs` — new behavioral suite
  (places/accounts/routes, real journey, replay, routed supply conservation,
  budget estimate, reset/reseed/resize, invalid authored inputs).
- `crates/fde-runtime/tests/laboratory_kind.rs` — intentional expectation
  updates for the connected space and spatial FDE-15 resize.
- `crates/fde-environment/src/laboratory.rs` — `generate_fde15`.
- `crates/fde-environment/tests/laboratory.rs` — geometry/identity/facility/
  snapshot-proof test.
- `crates/fde-server/src/lib.rs` — approved HTTP subset; strict nesting intact.
- `crates/fde-server/src/runtime_backend.rs` — kind-aware scenario build,
  connected-map validation, reset guard, generated FDE-15 map.
- `crates/fde-server/src/main.rs` — connected FDE-15 startup map.
- `crates/fde-server/tests/runtime_backend.rs` — backend connected fixture,
  reset/reseed behavior, foreign map refusal, startup refusal.
- `crates/fde-server/tests/host_controls.rs` — served trip, served dispatch and
  conserved delayed supply, scheduler-owned refusals, nested unknown-null
  refusals.
- `crates/fde-cli/src/main.rs` — `--spatial` for FDE-15 place mapping.
- `crates/fde-cli/tests/cli.rs` — intentional spatial expectation change,
  persisted places/accounts/routes/contract, resume/replay.
- `WORKER_REPORT.md` — this report.

No `Cargo.toml`/`Cargo.lock`, AGENTS.md, IMPLEMENTATION.md, original docs, core
crate, frontend file or fixture JSON was modified.

## 6. Fixture implications and browser handoff data

Sent to the coordinator as a status message (message `msg_6eff538277b1`). In
short, for `fde-server --laboratory-kind fde15` (no `--tiled-map`):

- logical sites 1 generator / 2 market / 3 court; map 24×24, quadrant 32;
- facility ids `generator-directorate` (1, 8,8), `market-cooperative`
  (2, 16,16), `district-court` (3, 24,24);
- population `n`: accounts 1 (generator), 2 (market), 3 (court), 4..3+n people,
  escrow `n+4` (market-owned, site 1, 16000 credits);
- contract 1: power 3000 / period 4, wage 8000 credits, route `[1,2]`
  duration 1, capacity 3000;
- routes as listed in §2;
- real trip: `start_travel` actor 3 on `fde15:corridor:market-generator`, two
  steps, one `journey_arrived`;
- routed supply: `dispatch_period` at tick 4 (`observed_at` = application
  tick), arrival at tick 5, market +3000 power, generator +8000 credits,
  conservations intact.

The connected FDE-15 scenario JSON/hash and any `lab/replay` fixture
regeneration are left to the coordinator as instructed. The Vue map was not
edited; it already renders `person.id` (quadrant) and `facility.kind`, reading
runtime positions and the served map, which now match by construction.

## 7. Known gaps / not done

- **No browser/listener proof in this task.** The coordinator’s
  `luna-connected-browser` worker is expected to prove the connected scenario
  through the real HTTP listener. This worker only proves the router, backend
  and runtime paths headlessly.
- **No 240-tick FDE-15 or browser smoke.** The release 240-tick Standard
  regression result is attached to the completion message; browser smoke,
  fixture regeneration and the full acceptance run belong to the coordinator.
- **Connected FDE-15 is host-driven** (no automated decisions) for the core
  account-location reason above. If autonomous actors must also travel, that
  needs a core/runtime decision about person-account location semantics and is
  outside this task’s ownership.
- **G07 acceptance / v1 freeze not claimed.** F2’s implementation is delivered
  for review; coordinator review, fixture regeneration, protocol updates and
  full independent acceptance remain.
