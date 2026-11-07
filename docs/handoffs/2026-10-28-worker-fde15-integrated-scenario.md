# WORKER_REPORT — `Scenario::fde15_laboratory` (integrated FDE-15 scenario)

Worktree: `fde15-integrated-scenario`, branched from `a33e7f3` (`g07-integration`).
Not committed, not pushed. Deliverable is the uncommitted diff plus the new test.

## Changed files

| File | State | Nature |
|---|---|---|
| `crates/fde-runtime/src/scenario.rs` | modified | +486/−5: new `Scenario::fde15_laboratory(seed, LaboratoryOptions)` plus private `build_fde15_laboratory`, its stable-ID constants, and three added imports (`Eligibility`, `Office`, `AuthorityGrant`, `Competency`, `ContractCommand`, `ContractInput`, `OfficeId`). `laboratory`, `laboratory_with_options`, `laboratory_with_space`, `fuel_shortage_laboratory` and `build_laboratory` are byte-identical: the only `-` lines are the four replaced `use` lines. |
| `crates/fde-runtime/tests/fde15_scenario.rs` | new (untracked) | 10 tests driving the story through `Inject`, `Justice` and `Status` only. |
| `WORKER_REPORT.md` | new (untracked) | this report |

No other file touched. No `Cargo.toml`/`Cargo.lock`, core, server, CLI, docs, `AGENTS.md` or
`IMPLEMENTATION.md` change. No `cargo fmt --all` run: `rustfmt --edition 2024` was applied to
the new test file only, and the five formatting hunks in `scenario.rs` were fixed by hand.

## Test-first: RED

### RED 1 — the API did not exist (compile `E0599`)

```
$ cargo test -p fde-runtime --test fde15_scenario -j2
error[E0599]: no associated function or constant named `fde15_laboratory` found for struct `Scenario` in the current scope
   --> crates/fde-runtime/tests/fde15_scenario.rs:51:19
error[E0599]: no associated function or constant named `fde15_laboratory` found for struct `Scenario` in the current scope
   --> crates/fde-runtime/tests/fde15_scenario.rs:622:23
error[E0599]: no associated function or constant named `fde15_laboratory` found for struct `Scenario` in the current scope
   --> crates/fde-runtime/tests/fde15_scenario.rs:652:34
error: could not compile `fde-runtime` (test "fde15_scenario") due to 3 previous errors
```

### RED 2 — first behavioural run (6 passed, 4 failed)

Run after the fixture existed, before any expectation was corrected:

```
test result: FAILED. 6 passed; 4 failed; 0 ignored
scarcity_supplies_are_absolute_and_do_not_scale_with_population
    assert `left == right` failed: opening power funds the first contracted period
      left: Quantity(0)  right: Quantity(3000)
scarcity_reduces_operation_and_has_real_economic_consequences
    line 756: left: InsufficientResources  right: Ineligible
a_host_resupply_restores_maintenance_and_production
    line 1030: left: InsufficientResources  right: Ineligible
the_whole_story_saves_loads_and_continues_equally
    has_event(&resumed[0], "production_completed") — resumed tick was 15, not 16
```

Each of these was my own expectation about core, not a product defect, and each was replaced
with the *observed* rule (see "Findings"). No assertion was deleted, loosened or left
satisfied by construction; the properties are asserted in their true form and the pure
maintenance denial is still asserted, at the ticks where it is the only bottleneck.

## GREEN (final, in this worktree)

```
$ cargo test -p fde-runtime --test fde15_scenario --test fuel_shortage \
    --test maintenance_schedule --test justice_commands --test justice_activity \
    --test admission_batch --test population --test spatial_laboratory -j2
admission_batch       test result: ok.  4 passed; 0 failed
fde15_scenario        test result: ok. 10 passed; 0 failed
fuel_shortage         test result: ok.  3 passed; 0 failed
justice_activity      test result: ok.  3 passed; 0 failed
justice_commands      test result: ok. 11 passed; 0 failed
maintenance_schedule  test result: ok.  7 passed; 0 failed
population            test result: ok. 10 passed; 0 failed
spatial_laboratory    test result: ok.  9 passed; 0 failed

$ cargo test -p fde-runtime --test runtime -j2 -- \
    --skip two_hundred_forty_ticks_preserve_world_and_finite_credit_stock
test result: ok. 17 passed; 0 failed; 0 ignored; 1 filtered out

$ cargo clippy --workspace --all-targets -j2 -- -D warnings
Finished — no warnings, no errors
$ cargo fmt --all -- --check   → exit 0
$ git diff --check            → exit 0
```

Additional runtime targets also re-run green after the change (not in the required list):
`--lib` 4, `batch_profile` 5, `contract_commands` 8, `contract_schedule` 5,
`justice_schedule` 8, `production_schedule` 4, `remote_arrivals` 9.

The frozen golden hash is untouched:
`admission_batch_preserves_the_measured_pre_refactor_twelve_tick_hash` passes with
`d885ba8d778894a96f7250a6742cd3665413970ee1550af977d8b52a66685647` and 1080 events.

### Mutation checks (the tests bite)

Two deliberate source mutations, each reverted immediately:

1. contract `quantity_per_period` 3.0 → 2.0 power: 3 failed
   (`scarcity_reduces_operation_and_has_real_economic_consequences`,
   `scarcity_supplies_are_absolute…`, `the_whole_story_saves…`).
2. maintenance `first_tick` 4 → 3: 3 failed (`scarcity_reduces…`,
   `a_host_resupply_restores…`, `the_whole_story_saves…`).

## The story as observed (seed 1517, population 8)

Test scenario ticks; entry IDs are causal-parent references printed from the run.

```
tick  1  fuel 2000 parts 3000 | production_completed #0
tick  2  fuel 1000 parts 3000 | production_completed #25
tick  3  fuel    0 parts 3000 | production_completed #50
tick  4  fuel    0 parts 1000 | maintenance_completed #75
                               | production_blocked [InsufficientResources] #76 <[75]>
                               | contract_period_settled #77
tick  5  fuel    0 parts 1000 | production_blocked [InsufficientResources] #102 <[75]>
tick  6  fuel    0 parts 1000 | production_blocked [InsufficientResources] #127 <[75]>
tick  7  fuel    0 parts 1000 | production_blocked [InsufficientResources] #152 <[75]>
tick  8  fuel    0 parts 1000 | maintenance_blocked [InsufficientResources] #177   (parts 1.0 < 2.0)
                               | production_blocked [InsufficientResources] #178 <[177]>
                               | contract_period_settled #179
                               | contract_failed [InsufficientResources] #180 <[179]>
tick  9  host Inject fuel 5.0 (command applied); court IssueOrder applied
tick 10  ExecuteOrder accepted with `due` = 11 (scheduled, not executed)
tick 11  fuel 5000 parts 1000 | production_blocked [Ineligible] #261 <[177]>
                               | justice_execute_order_applied #286 <[235]>  (235 = input that scheduled it)
         commander detained=true, titular preserved but suspended, acting=P2 temporary since tick 11
tick 12  case: enqueue, associate F1/Commander office, Reported, Investigating, evidence,
         Accused, Hearing — all applied in one tick; maintenance_blocked, production_blocked
tick 13  RecordFinding(Innocent): still detained, still suspended, cover still active
tick 14  Status(Released) + host Inject spare parts 10.0
         titular restored (suspended=false, end none); acting ended at 14 with TemporaryServiceEnded
tick 15  fuel 5000 parts 11000 | production_blocked [Ineligible] #381 <[301]>
tick 16  fuel 4000 parts  9000 | maintenance_completed #406
                               | production_completed #407 <[406]>
tick 17  fuel 3000 parts  9000 | production_completed #432 <[406]>
```

Guilt path (same run, `Finding::Guilty` at tick 13): the titular assignment ends at 13 with
`AssignmentEndReason::GuiltyFinding`, the ended assignment is appended to `office.history`,
`organization.history` keeps `suspended:1` and `finding:PersonId(1):Guilty`, the commander
stays detained (guilt is not a release), and the temporary cover is **not** ended or promoted:
`active_holder` is the deputy, and the deputy has no titular seat.

Save/load at the end of the story: `load_json` reproduces the state hash, the titular/acting
assignments compare equal, and three continuation steps are equal `StepResult`s tick by tick,
including the tick-16 recovery.

## What the scenario declares

* Three factions (globally unique office IDs — core requires it):
  * `OrganizationId(1) "Generator Directorate"`, hierarchical over `OfficeId(1) "Commander"`
    (cardinality 1), members `PersonId(1)` (commander) and `PersonId(2)` (deputy, eligible and
    without a seat);
  * `OrganizationId(2) "Market Cooperative"`, decentralized, steward `PersonId(3)`, capacity
    `food_supply 1`; it is the employer (work payouts) and the food supplier;
  * `OrganizationId(3) "District Court"`, hierarchical over `OfficeId(2) "Judge"`, member
    `PersonId(4)`, capacity `legal_staff 1`, and the single `AuthorityGrant` for
    Investigate, Prosecute, Judge, Appeal, IssueOrder, ExecuteOrder in jurisdiction `district`.
  * `PersonId(5..)` are independents (`relations.membership == None`).
* Accounts: `[0]` directorate (fuel, spare parts, opening power), `[1]` market (population×100 000
  credits and food), `[2]` court (empty), `[3..]` persons. The test resolves them by owner, not
  by index, and asserts one account per faction.
* Scarcity domain identical to `fuel_shortage_laboratory`: recipe `lab_generator` (5.0 fuel in,
  5.0 power out per capacity), production `generator` every tick from 1, maintenance `overhaul`
  every 4 ticks from 4 consuming 2.0 spare parts. Fuel 3.0, parts 3.0, opening power 3.0 are
  **absolute** (the test builds populations 5/8/12 and asserts the same stocks); only market
  wages/food scale with population.
* One recurring local contract at tick 0: directorate sells the market 3.0 power per 4 ticks for
  8.0 credits. Its first period is held at construction, so settlement is a real core input, and
  when the directorate can no longer hold the next period core fails it
  (`next_period_unfunded`) *inside* the settlement that could not renew it.

## Findings (core rules observed, recorded as asked)

1. **Local contract arrears are not reachable in this story.** `settle_contract_period` serves
   the already-held period, so the uncovered period fails the contract
   (`contract_failed`/`next_period_unfunded`) instead of producing
   `contract_period_arrears`; the arrears branch needs elapsed, hold-less periods (only
   reachable after rejected periods, as the ledger already records). The scenario therefore
   demonstrates the economic consequence through a real `contract_period_settled` →
   `contract_failed` pair caused by the shortage, and the test asserts exactly that.
2. **Stock scarcity and a maintenance denial coexist.** Once fuel is empty, a blocked overhaul
   yields `Blocked([Maintenance(Denied), InputShortage{fuel, 1.0, 0}])` with reason
   `InsufficientResources`, not `Ineligible`. `Ineligible` (denial only) appears at ticks 9–11,
   after the host resupplies fuel for the period whose overhaul was blocked; the same event still
   cites the blocked overhaul. Both forms are asserted.
3. **Guilt does not end temporary service.** `resolve_suspension_inner` ends the titular
   assignment for `Finding::Guilty` but leaves `acting` untouched, so the deputy remains the
   active holder (and is not promoted). Asserted as the real rule, with history preserved.
4. **Associating the office is mandatory on this shape.** Because custody already suspended the
   commander before the case existed, the guilty finding only covers offices linked by
   `AssociateOffices`; without it core would find no link. The test performs the association
   exactly as the existing justice fixture does.
5. **Scheduled work cites all same-tick applied commands.** At tick 12 the `maintenance_blocked`
   and `production_blocked` events cite the seven case commands applied in that tick
   (`same_tick_command_causes`). That is existing runtime convention, not a behaviour change
   here; the test does not depend on it.
6. **Reset fails closed.** `Runtime::reset` on this fixture returns `InvalidConfig` and leaves
   the save byte-identical, because `reseed` rebuilds the standard laboratory and the carried
   configuration references the scarcity recipe. Asserted, like the fuel-shortage fixture.

## Decisions

* **Separate builder, no shared-path edit.** `World` exposes no way to add an organization or an
  account after construction (`World::new` consumes them, `with_bootstrap_bindings` refuses a
  non-zero tick or existing receipts), so the integrated scenario is built by its own private
  function instead of reusing `build_laboratory`. Duplication with the fuel-shortage builder is
  deliberate: it keeps the default laboratory and its golden hash provably untouched, which the
  brief ranks above DRY. A future `Fixture` enum inside `build_laboratory` could dedupe it once
  the coordinator is willing to touch the shared path.
* **Only `Scenario::fde15_laboratory` is added to the public API.** The builder constants are
  private because `mod scenario;` in `lib.rs` is not public, and editing `lib.rs` is out of
  scope. The test therefore resolves the cast by stable *names* and *IDs* in canonical state,
  which doubles as an assertion that the fixture really declares three factions, the commander's
  office, the deputy, the court's authority and the contract.
* Contract creation is a fixture input at tick 0 (`fde15:power-supply`), not a test command, so
  the scenario is self-contained; the test still drives every *stage* through `Inject`, `Justice`
  and `Status`.
* Minimum population 5 (commander, deputy, steward, judge, one independent); smaller requests
  return `InvalidScenario` instead of building a world without the cast.
* Population stays automated (like both existing laboratories) so the run also exercises
  decisions, custody-ineligible actors and market wages. All assertions are by event kind,
  reason code and state, never by event counts, so actor noise cannot make them brittle.

## Requested shared-contract changes

None required for this task. If the coordinator wants the cast reusable outside `crates/fde-runtime`
(server/UI), the minimal change is in a file I am not allowed to touch:

```rust
// crates/fde-runtime/src/lib.rs
pub use scenario::{LaboratoryOptions, LaboratorySpace, Scenario};
+ pub use scenario::{FDE15_CAST, FdeCast}; // e.g. a public struct with org/person/office ids
```

Two further pre-existing gaps worth a shared decision, not fixed here:
* `Scenario` has no fixture-kind marker, so `reseed`/`resize` cannot rebuild this fixture; both
  integrated and fuel-shortage fixtures fail closed. A `ScenarioKind` field would fix both.
* Local-contract arrears stay unreachable without a reachable hold-less settlement path (finding 1).

## Known gaps

* The scenario has no locations (`laboratory_space = None`), no routes and no UI projection; the
  plan's tile/faction inspectors are separate work.
* Only one contract; no remote shipments, so `contract_period_rejected`/arrears remain untested
  here (they belong to the contract targets).
* The commander's *activity* is not asserted after release: custody suspends an admitted activity
  and the runtime never auto-resumes it (`ResumeAction` is a separate host input, covered by
  `justice_activity`).
* `judge`/`steward` are declared but only the judge's authority is exercised; the steward has no
  legal role by design.
* Profiler accounting for justice items is unchanged (still outside the `scheduled_work`
  duration), as recorded in the ledger.
