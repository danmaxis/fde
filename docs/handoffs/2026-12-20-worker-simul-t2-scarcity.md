# WORKER_REPORT: T2, worlds of scarcity

Commit `8916312` on the branch of `<worktree>`. Not pushed.

## Changed files
- `crates/fde-runtime/src/scarcity.rs` (new): `two_shops(seed, population)`,
  `two_employers(seed, population)`, `shop_stock_per_tick`,
  `employer_places_per_tick`, `SCARCITY_POPULATION` (30).
- `crates/fde-runtime/src/lib.rs`: `mod scarcity` and the `pub use` (2 lines).
- `crates/fde-runtime/tests/scarcity_worlds.rs` (new): 9 tests.
No `LaboratoryKind` variant, nothing in `fde-core`, `simul.rs`, root manifests.

## The worlds (assumptions are in words above each constructor)
Both are custom scenarios (`laboratory: false`, kind `Standard`), no regime,
planner, prices or travel. Two organizations (accounts 0 and 1) are the
sellers or employers; people are accounts 2... Each person has 200 credits
and the same needs, capabilities and bindings; only id and name differ (the id
decides the order: ascending in `sequential`, drawn in `shuffled`/`simul`).
A person has only the two actions (action 1 = first, action 2 = second);
there is no rest, socializing or eating, so losing both leaves nothing to fall
back on. The two templates score the same, so every proposal is [1, 2].

| | shops | employers |
|---|---|---|
| need that drives it | Satiety 50, decays 25/tick (a purchase gives 25) | Wellbeing 0, decays 8/tick (work gives 8) |
| other needs | 100, no decay | 100, no decay |
| good / price | food, 1 credit | work of 1 tick, wage 1 credit |
| supply a tick (30 people) | 12 (40%) and 15 (50%) = 27 | 12 (40%) and 12 (40%) = 24 |
| claim in the bundle | `Balance{shop, food}` | `Balance{employer, credits}` |
| how supply arrives | native production at the start of each tick (a recipe per seller, no inputs), what is unused stays | same, of credits |

Numbers scale with the population (percent of people, at least 1); built and
run at 30, 100, 300.

## Tests, seen failing
First written against a stub that returned the plain laboratory
(`cargo test -p fde-runtime --test scarcity_worlds`: 2 failed, 2 passed):
- `nobody_takes_more_than_there_is...` failed: "shops Sequential tick 1: shop 0 served 18 of 0".
- `under_simul_the_first_choice_is_lost...` failed: "shops: nobody fell back to the second".
- the build/repeat/resume test and the sequential-vs-simul test passed
  against the stub (vacuous there: the plain laboratory also runs).
While building the real worlds, the same tests were seen failing for real
reasons, each fixed: production blocked for the second seller (a recipe's
capacity is a per-tick total for the recipe, so one recipe per seller);
labor of a production must be at least its quantity; "nobody lost every
alternative" until rest and socializing were removed from the world (they were
a free third and fourth alternative in every proposal).
Final: `scarcity_worlds` 9 passed; `simul_pipeline` 7, `shuffled_pipeline` 4,
`pipeline_field` 4 passed. `cargo fmt --all --check` clean; clippy
`-p fde-runtime --all-targets -D warnings` clean.

## People served, 30 people, 24 ticks (first choice / second / nothing)
Per tick the counts are the same in every tick and every mode, because they
are set by supply (the first seller is full, the second is full, the rest lose):

| world | tick 1, 2, 3 and 24 in all three modes |
|---|---|
| shops | 12 / 15 / 3 |
| employers | 12 / 12 / 6 |

Whole run (sum of 24 ticks): shops 288/360/72, employers 288/288/144, in
sequential, shuffled and simul alike. (In `sequential` and `shuffled`, "first"
is who bought or worked at seller 1; those later in the order never "tried"
it, they met it empty.) What differs is WHO, over 24 ticks (served ticks):

| mode | shops: person 1, person 30, min, max | employers: person 1, person 30, min, max |
|---|---|---|
| sequential | 24, 0, 0, 24 | 24, 0, 0, 24 |
| shuffled | 23, 20, 19, 24 | 20, 19, 16, 23 |
| simul | 21, 21, 18, 24 | 19, 18, 14, 22 |

## Findings
1. The engine expresses both worlds as it stands: a proposal holds one
   alternative per template, with the seller's stock or the employer's funds
   as a `Balance` claim; arbitration admits the second where the first is
   contended (`skipped: [[0, {"contended": ...}]]`) and loses both with two
   named reasons.
2. A "place" at an employer is only funds: without a regime there is no
   allowance (`WageAmount`/`WagePayouts` need one). So places are wages the
   account can reserve, refilled by a native production of credits each tick.
   That is money created by a schedule; it is declared as an assumption.
3. A recipe's output and labor capacity are a total per tick for that recipe
   across all schedules using it; also labor must be >= quantity.
4. Anything else a person could do (rest, socialize) is a free alternative in
   every proposal and hides the "lost everything" case; the worlds offer none.
5. Cost: the `contended` reason lists every unit that took the thing, so an
   arbitration event of a loser grows with the people and the events of a
   tick with their square. 300 people under `simul` in a debug build is about
   10 minutes for the whole test file (22 minutes before I removed some
   repeats at 300). T3 and any recording at 300 should expect this; a
   shorter reason (a count, or the first and last of `by`) would fix it but
   is a change in core.
6. The three modes serve the same number of people per tick in these worlds;
   the contest shows in who is served (sequential starves persons 28 to 30 for
   good; shuffled and simul spread it). No difference in herding by count
   appears in the totals: that is what T3 should look at with the first-choice
   counts at larger sizes and with a supply short enough that a second seller
   is not enough.

## Known gaps
- At 300 people, only `simul` is repeated by resume-from-save and compared by
  state hash; `sequential` and `shuffled` run once there (repeat/resume are
  tested in all modes at 30 and 100, with whole saves compared).
- The worlds are not a `LaboratoryKind`: no reset by kind, server, recording
  or viewer. `laboratory: false`, so a reseed by the server keeps the template.
- Seeds other than 42 were not swept; the tests use 42 only.
- "No employer holds more people than places" is checked as starts in a tick
  <= places a tick, and the balance identity after - before = supply - used
  (work lasts one tick).

## Not run
`scripts/verify.sh`, the viewer and Python tests, `check-v1-freeze.py`, the
rest of `cargo test -p fde-runtime`.
