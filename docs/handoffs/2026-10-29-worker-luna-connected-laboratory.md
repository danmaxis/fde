# Worker report — G07 acceptance F2 connected spatial three-faction laboratory

- **Task:** original `task_837cd40dc72a` / `ctx_44e540a3adb1`; review follow-up
  `task_667b35579be9` / `ctx_c46868481046`; terminal
  `term_102481fa-1fda-4bde-8d22-818e4d19ab77` (OpenCode Go / DeepSeek V4.1 Flash).
- **Worktree:** `/home/ai-debian/orca/workspaces/fde/luna-connected-laboratory`,
  branch `Danilo/luna-connected-laboratory`, base `f54ae6e`.
- **Deliverable:** uncommitted diff. No commit, no push, no helper processes.
- **Scope:** build on inherited F1/F3 work. G07 is **not** claimed accepted and v1
  is **not** frozen.

## Amendment — coordinator HOLD resolved (follow-up dispatch)

The first submission disabled the connected FDE-15 autonomous cast with
`config.actors.clear()`. That was a HOLD and is **removed**: the connected
default now keeps all actors. The previous report is retained below; the
statements it makes about a "host-driven" connected form are superseded by this
amendment.

**Observed root cause (not inferred).** With the default cast, the steward
(`PersonId(3)`) travels market site 2 → generator site 1 and arrives. Core keeps
the travel wallet at its origin and movement validation requires that
(`crates/fde-core/src/world/movement.rs:1105-1110`). On the next tick the
runtime's decision phase calls `World::admit_bound_actions` for every eligible
actor (`crates/fde-runtime/src/lib.rs:1012-1015`); for each actor it calls
`evaluate_bound_actions`, which calls `check_action_actor`
(`crates/fde-core/src/world/actions.rs:908`), and that returned
`WorldError::InvalidMovement` when the bound wallet was at site 2 while the
position was `KnownAt(1)` (`actions.rs:751-770`). The admission batch is atomic,
so one traveler aborted the whole tick with `World(InvalidMovement)` and **no**
actor decided. Reproduced by a probe: `evaluate_bound_actions(PersonId(3))`
returned `Err(InvalidMovement)` after arrival while every other actor was fine;
the regression panicked at the first post-arrival `step()`.

**Coordinator-approved fix (narrow).** In
`crates/fde-core/src/world/actions.rs`, `evaluate_bound_actions` now converts
only the exact, legitimate "actor has a known position and the bound wallet has
a known *different* site" case into an ordinary `Decision` with
`selected: None` and one `RejectedCandidate { reason: KnownUnavailable }` per
bound action, with default decision weights. The runtime therefore emits an
audited no-candidate decision for the away traveler and continues for everyone
else. `start_action`, `progress_action`, `check_action_actor` and movement
validation are untouched and remain strict; in-transit, unknown, unlocated or
broken-binding cases still propagate their errors. No new serialized enum value
was added.

**Review correction (configured weights/order).** The unavailable decision is
now produced through the ordinary empty-candidate
`Individual::decide_from_templates` path (so configured
`DecisionConfig::weights` and people/config errors keep their normal
semantics), then its selected/scores are cleared and its rejections are built
from the already sorted bindings. A dedicated core regression
(`crates/fde-core/tests/world_travel_admission.rs`) uses valid nondefault
weights and out-of-order binding insertion; it failed against an intentional
`DecisionWeights::default()` mutation and again against a reversed rejection
list, then passed after restoring the implementation. Exact output is in §4.

**Return trip and wallets.** Each person now has one zero-stock travel wallet at
every other logical site (appended after the escrow, so the bound home wallet
and the fixture's original account indices stay stable). A traveler can start a
return trip from the visited site with that wallet; the bound wallet never
moves, and once back at its site the actor is eligible for autonomous action
again. No stock is minted by these empty accounts.

**Browser blocker.** Fixture routes, route inputs and the remote contract
evidence now use a finite checked expiry of tick **100000** (covers the 10000
tick horizon, JavaScript-safe) instead of `u64::MAX`. A recursive server test
asserts every number in the connected snapshot and its reset snapshot is within
`Number.MAX_SAFE_INTEGER`.

## 1. Result

The FDE-15 fixture now has an optional **connected** form with real runtime
logical places, accounts and facilities, fixture/host-declared canonical routes,
real outbound and return journeys under the default autonomous cast, and one
routed remote supply period whose goods and payment move with conserved stocks. The headless FDE-15 form, the Standard laboratory,
its accounts, and the 12-tick golden are unchanged.

Verified green locally:

| Suite | Result |
| --- | --- |
| `cargo test --workspace -j1 -- --skip two_hundred_forty_ticks` | all green before the focused weights/order refactor; affected suites rerun after (see §4) |
| `crates/fde-runtime/tests/connected_laboratory.rs` | 7 / 7 |
| `crates/fde-runtime` (all, slow 240-tick skipped) | every target green |
| `crates/fde-environment` | 17 tests green |
| `crates/fde-server` (`host_controls` 14 + `runtime_backend` 16 + lib/bin) | green |
| `crates/fde-cli` | 11 tests green |
| `cargo clippy -p fde-core -p fde-runtime -p fde-environment -p fde-server -p fde-cli --all-targets -j1 -- -D warnings` | clean |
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
- The connected form keeps the **full autonomous cast** (amendment above).
  `evaluate_bound_actions` treats a bound wallet at another known site as
  `KnownUnavailable` candidates instead of a fatal `InvalidMovement`, so the
  away traveler is audited as no-candidate while every other actor keeps
  deciding and settling. The wallet never moves; the actor becomes eligible
  again when it returns to the wallet's site. The headless form keeps the same
  automated cast and the entire scarcity / custody / cover / innocence /
  restoration story. (The previous "host-driven" decision is superseded.)
- Every person also owns zero-stock **travel wallets** at the other two logical
  sites, so a return trip can start from the visited site without moving the
  bound wallet or minting stock.
- The headless builder path is unchanged apart from the `Option<space>`
  plumbing: no escrow account, no routes, no location, the original local
  contract, the original actor list and the original assumption strings. Only
  the connected form adds its spatial/autonomy assumptions.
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
  remote contract + escrow, finite JS-safe expiry, the full automated actor
  set, zero-stock travel wallets at the other sites, and conditional
  assumptions.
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

### Follow-up RED (autonomy HOLD)

The first submission removed the connected actors. After removing that clear and
adding the default-autonomy regression, the first post-arrival step failed:

```
thread 'default_autonomous_actors_keep_deciding_around_journey_return_and_routed_supply'
panicked at crates/fde-runtime/tests/connected_laboratory.rs:491:
called `Result::unwrap()` on an `Err` value: World(InvalidMovement)
```

The exact source was confirmed with a throw-away probe (deleted before the
diff): `evaluate_bound_actions(PersonId(3))` returned `Err(InvalidMovement)`
after the journey arrived, while every nontraveler was evaluable; the traveler
was the only failing actor. The probe also showed the wallet still at the
market site and the position at the generator, matching the reviewed cause.

### Review RED/GREEN (configured weights and rejected order)

New `crates/fde-core/tests/world_travel_admission.rs` builds a valid world with
nondefault weights:

```
DecisionWeights { need: 17, economic: 2, commitment: 3, affinity: 4,
                  cost: 5, risk: 6, principles: 7,
                  resource_cost: { ResourceId(1): 9 } }
```

and actions 10/11/12 bound in reverse insertion order. After the traveler
arrives at the other site (wallet left at the origin) it asserts the returned
decision keeps those weights, has no selection/scores, rejects exactly
`[10, 11, 12]` as `KnownUnavailable`, and that `start_action` still returns
`InvalidMovement`.

Intentional mutation RED 1 (temporary `decision.weights = Default::default()`):

```
assertion `left == right` failed: unavailable evaluation must keep the
configured weights, not defaults
  left: DecisionWeights { need: 10, economic: 1, ... resource_cost: {} }
 right: DecisionWeights { need: 17, economic: 2, ... resource_cost: {ResourceId(1): 9} }
```

Intentional mutation RED 2 (temporary `.rev()` on the rejected list):

```
assertion `left == right` failed: rejected action IDs keep canonical order
  left: [12, 11, 10]
 right: [10, 11, 12]
```

Both mutations were reverted. Final focused GREEN after the review fix:

```
cargo test -p fde-core --test world_travel_admission -j1   1 passed
cargo test -p fde-runtime --test connected_laboratory -j1  7 passed
cargo test -p fde-server --test host_controls --test runtime_backend -j1
                                                          14 + 16 passed
cargo clippy -p fde-core -p fde-runtime -p fde-server --all-targets -j1 -D warnings
                                                          clean
cargo fmt --all -- --check ; git diff --check             clean
```

Per the coordinator instruction, no further full workspace/release run was
started after this focused correction; the earlier full workspace run and the
240-tick release run predate only the weights/order refactor (which does not
touch Standard paths). The repeated workspace run the coordinator interrupted
is preserved as **coordinator-canceled**, not a product failure.

### Follow-up GREEN

```
cargo test -p fde-runtime --test connected_laboratory -j1
  7 passed; 0 failed  (includes default-autonomy + return + conserved supply)
cargo test -p fde-core -j1
  all targets green (no core test asserts the removed fatal path)
cargo test -p fde-server -j1
  14 host_controls + 16 runtime_backend + lib/bin green
cargo test --workspace -j1 -- --skip two_hundred_forty_ticks
  all green
cargo clippy -p fde-core -p fde-runtime -p fde-environment -p fde-server -p fde-cli --all-targets -j1 -- -D warnings
  clean
cargo fmt --all -- --check ; git diff --check
  clean
```

The regression proves, with the default cast and no test-local actor clearing:
nontraveler decisions with selected actions and real `action_settled` events;
the away traveler audited as no-candidate (`KnownUnavailable`) rather than a
fatal tick; exactly one outbound and one return `journey_arrived`; the bound
wallet stays at the market site while a generator travel wallet is used for the
return; strict direct `start_action` from the wrong site still returns
`InvalidMovement`; and the delayed remote supply still delivers with conserved
power and credits. The second run of the old (test-local `actors.clear()`)
unit tests remains green, but they are no longer the only path: the connected
fixture itself is autonomous.

### GREEN (final)

```
cargo test --workspace -j1 -- --skip two_hundred_forty_ticks
  ... all test targets ok (runtime 17 + 7 connected + 14 kind + 10 fde15 + 9 spatial,
      environment 17, server 14 host_controls + 16 runtime_backend,
      cli 11, all other crates green)
cargo clippy -p fde-core -p fde-runtime -p fde-environment -p fde-server -p fde-cli --all-targets -j1 -- -D warnings
  Finished (no warnings)
cargo fmt --all -- --check
  clean
git diff --check
  clean
```

240-tick release regression: `cargo test --release -p fde-runtime --test runtime
two_hundred_forty_ticks -j1` passes after the core autonomy fix (`1 passed; 0
failed; 17 filtered out; finished in 110.66s`). It predates only the subsequent
configured-weights/order refactor, which is confined to the unavailable-decision
path and does not touch Standard execution. Standard inputs are untouched.

The 12-tick golden (`d885ba8d…`, 1,080 events) is exercised by
`tests/admission_batch.rs` in the green workspace suite.

## 5. Files changed (uncommitted)

- `crates/fde-core/src/world/actions.rs` — narrow evaluation eligibility: a
  known bound-wallet/site mismatch becomes `KnownUnavailable` candidates through
  the configured decision path; strict admission/progress/movement guards
  untouched (coordinator-assigned).
- `crates/fde-core/tests/world_travel_admission.rs` — new focused regression for
  nondefault weights and canonical rejected order after travel.
- `crates/fde-runtime/src/scenario.rs` — connected FDE-15 builder, routes,
  remote contract/escrow, finite JS-safe expiry, travel wallets, autonomous
  actors and validation.
- `crates/fde-runtime/tests/connected_laboratory.rs` — new behavioral suite
  (places/accounts/routes, real journey, replay, routed supply conservation,
  budget estimate, reset/reseed/resize, invalid authored inputs, default
  autonomy + return + supply).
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
- `crates/fde-server/tests/host_controls.rs` — served trip, route refresh,
  served dispatch and conserved delayed supply, scheduler-owned refusals,
  nested unknown-null refusals.
- `crates/fde-cli/src/main.rs` — `--spatial` for FDE-15 place mapping.
- `crates/fde-cli/tests/cli.rs` — intentional spatial expectation change,
  persisted places/accounts/routes/contract, resume/replay.
- `WORKER_REPORT.md` — this report.

No `Cargo.toml`/`Cargo.lock`, AGENTS.md, IMPLEMENTATION.md, original docs,
frontend file or fixture JSON was modified. The only core change is the
coordinator-assigned `crates/fde-core/src/world/actions.rs` evaluation fix
described in the amendment.

## 6. Fixture implications and browser handoff data

A first status message was sent as `msg_6eff538277b1`; the amendment data below
supersedes its host-driven note and its `u64::MAX` evidence expiry. For
`fde-server --laboratory-kind fde15` (no `--tiled-map`):

- logical sites 1 generator / 2 market / 3 court; map 24×24, quadrant 32;
- facility ids `generator-directorate` (1, 8,8), `market-cooperative`
  (2, 16,16), `district-court` (3, 24,24);
- population `n`: accounts 1 (generator), 2 (market), 3 (court), 4..3+n bound
  home wallets, escrow `n+4` (market-owned, site 1, 16000 credits), followed by
  zero-stock travel wallets at the other two sites for each person;
- contract 1: power 3000 / period 4, wage 8000 credits, route `[1,2]`
  duration 1, capacity 3000, evidence expiry **100000**;
- routes as listed in §2 with expiry **100000** (both are JavaScript-safe);
- the default cast is autonomous. Real trip: `start_travel` actor 3 on
  `fde15:corridor:market-generator`; two steps, one `journey_arrived`; while
  away the steward is audited as no-candidate but the other actors keep
  deciding; the return trip uses the steward's zero-stock generator wallet and
  restores action eligibility at the market without moving the bound wallet;
- routed supply: `dispatch_period` at tick 4 (`observed_at` = application
  tick) with evidence expiry 100000, arrival at tick 5, market +3000 power,
  generator +8000 credits, conservations intact.

The connected FDE-15 scenario JSON/hash and any `lab/replay` fixture
regeneration are left to the coordinator as instructed. The Vue map was not
edited; it already renders `person.id` (quadrant) and `facility.kind`, reading
runtime positions and the served map, which now match by construction.

## 7. Known gaps / not done

- **Browser/listener proof is not from this worker.** The coordinator reports an
  independent PASS (`smoke:connected`, tick 16, 59 autonomous decisions,
  arrival once, delivery 3000/8000, rejection, custody/restoration,
  post-resupply production, no page errors) against the rebuilt server. This
  worker only proves the router, backend, core and runtime paths headlessly.
- **No 240-tick FDE-15 or browser smoke.** The release 240-tick Standard
  regression was rerun after the core change (result in the completion
  message); browser smoke, fixture regeneration and the full acceptance run
  belong to the coordinator.
- **Away-from-wallet autonomy is deliberately unavailable, not fatal.** The
  bound wallet never moves, so a traveler is audited as no-candidate until it
  returns to the wallet's site (using a zero-stock travel wallet for the return
  trip). If autonomous actions at the destination are required, that needs a
  separate decision about active-wallet selection or account relocation; this
  task does not teleport inventory or weaken location validation.
- **No new serialized `RejectionReason`.** The unavailable state reuses
  `KnownUnavailable`; location evidence is visible through the canonical
  position and account locations plus the decision's rejected candidates.
- **G07 acceptance / v1 freeze not claimed.** F2’s implementation is delivered
  for review; coordinator review, fixture regeneration, protocol updates and
  full independent acceptance remain.

