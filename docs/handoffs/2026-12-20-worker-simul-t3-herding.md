# WORKER_REPORT: T3, herding measured in the three modes

Commit `29b5e90` on the branch of `<worktree>`. Not pushed.

## Changed files

- `crates/fde-runtime/src/scarcity.rs`: added
  `two_shops_with_supply(seed, population, percent)` and
  `two_employers_with_supply(...)`, used by variant B. `two_shops` and
  `two_employers` call the same builder with `None`, so they give exactly the
  worlds they gave before; a test compares the whole scenarios.
- `crates/fde-runtime/src/lib.rs`: exports the two new constructors.
- `crates/fde-runtime/tests/herding_measure.rs` (new): the five measures as
  functions, variants A1/A2/B, always-run tests at 30 people, and the ignored
  tests that print the tables.
- `WORKER_REPORT.md` (this file, uncommitted).

Nothing in `fde-core`, `simul.rs`, the root manifests or the original
documentation was changed.

## What was measured

Two worlds, 24 ticks, three modes (`sequential`, `shuffled`, `simul`), at 30,
100 and 300 people. Seeds are 1..=16 at 30 and 100, and 1..=4 at 300 (the
brief allows fewer there; 300 is the expensive size). Every cell in the tables
is the mean over seeds with the lowest and highest in brackets.

Supply a tick, as a percent of the people:

| world | base | A1 and A2 | B "the second is far" |
|---|---|---|---|
| shops | 40 / 50 | 40 / 50 | 70 / 20 |
| employers | 40 / 40 | 40 / 40 | 60 / 20 |

B keeps the base total and changes only the split. The recipes' capacity is
private, so B uses the new `*_with_supply` constructors; the other variants
are made by rebuilding the world through the public core API with only the
wanted bindings.

### How to read the five measures

1. **Concentration** is the share of the people who wanted something in a
   tick whose first-ranked alternative was the most wanted seller. Under
   `simul` it comes from the `proposal` events. `sequential` and `shuffled`
   record no ranking, so it is `n/a` there: the first choice is known by
   construction (everybody seller 1 in base, A1 and B; half and half in A2),
   but that is a property of the scenario, not something the run records.
2. **Lost first -> later** is people a tick who got a later-ranked
   alternative; **got nothing** is people a tick who wanted something and got
   nothing.
3. **Unused supply** is units of the tick's supply left at a seller while at
   least one person went without. **Waste (named)** is the strict reading:
   only supply left at a seller that an unserved person could name. In A1
   the second seller's supply is unused but nobody can name it, so unused
   supply is 15/50/150 (shops) or 12/40/120 (employers) while waste (named)
   is 0.
4. **Loads** are people served at each seller, lowest and highest over the 24
   ticks; **moves** counts how often the pair changes from one tick to the
   next. Every series here is constant, so lowest = highest and moves = 0;
   there is no separate tick-by-tick table because every tick is the same.
5. **Served min/max/spread** are served ticks a person over the run;
   **longest without** is the longest run of ticks a person went without.

## Tables

### 30 people

#### shops / base / 30 people / seeds 1..=16

| mode | concentration | lost first -> later | got nothing | unused supply | waste (named) | load 1 min | load 1 max | load 2 min | load 2 max | moves | served min | served max | spread | longest without |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Sequential | n/a | 15.00 [15.00, 15.00] | 3.00 [3.00, 3.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 12.00 [12.00, 12.00] | 12.00 [12.00, 12.00] | 15.00 [15.00, 15.00] | 15.00 [15.00, 15.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] |
| Shuffled | n/a | 15.00 [15.00, 15.00] | 3.00 [3.00, 3.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 12.00 [12.00, 12.00] | 12.00 [12.00, 12.00] | 15.00 [15.00, 15.00] | 15.00 [15.00, 15.00] | 0.00 [0.00, 0.00] | 18.31 [17.00, 19.00] | 23.94 [23.00, 24.00] | 5.62 [5.00, 7.00] | 2.38 [2.00, 3.00] |
| Simul | 1.00 [1.00, 1.00] | 15.00 [15.00, 15.00] | 3.00 [3.00, 3.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 12.00 [12.00, 12.00] | 12.00 [12.00, 12.00] | 15.00 [15.00, 15.00] | 15.00 [15.00, 15.00] | 0.00 [0.00, 0.00] | 18.25 [16.00, 20.00] | 23.94 [23.00, 24.00] | 5.69 [4.00, 8.00] | 2.69 [2.00, 4.00] |

#### shops / A1 one seller / 30 people / seeds 1..=16

| mode | concentration | lost first -> later | got nothing | unused supply | waste (named) | load 1 min | load 1 max | load 2 min | load 2 max | moves | served min | served max | spread | longest without |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Sequential | n/a | 0.00 [0.00, 0.00] | 18.00 [18.00, 18.00] | 15.00 [15.00, 15.00] | 0.00 [0.00, 0.00] | 12.00 [12.00, 12.00] | 12.00 [12.00, 12.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] |
| Shuffled | n/a | 0.00 [0.00, 0.00] | 18.00 [18.00, 18.00] | 15.00 [15.00, 15.00] | 0.00 [0.00, 0.00] | 12.00 [12.00, 12.00] | 12.00 [12.00, 12.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 5.25 [3.00, 7.00] | 14.38 [12.00, 18.00] | 9.12 [6.00, 13.00] | 10.38 [7.00, 17.00] |
| Simul | 1.00 [1.00, 1.00] | 0.00 [0.00, 0.00] | 18.00 [18.00, 18.00] | 15.00 [15.00, 15.00] | 0.00 [0.00, 0.00] | 12.00 [12.00, 12.00] | 12.00 [12.00, 12.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 4.81 [3.00, 7.00] | 14.94 [13.00, 17.00] | 10.12 [8.00, 13.00] | 11.12 [8.00, 15.00] |

#### shops / A2 half and half / 30 people / seeds 1..=16

| mode | concentration | lost first -> later | got nothing | unused supply | waste (named) | load 1 min | load 1 max | load 2 min | load 2 max | moves | served min | served max | spread | longest without |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Sequential | n/a | 0.00 [0.00, 0.00] | 3.00 [3.00, 3.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 12.00 [12.00, 12.00] | 12.00 [12.00, 12.00] | 15.00 [15.00, 15.00] | 15.00 [15.00, 15.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] |
| Shuffled | n/a | 0.00 [0.00, 0.00] | 3.00 [3.00, 3.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 12.00 [12.00, 12.00] | 12.00 [12.00, 12.00] | 15.00 [15.00, 15.00] | 15.00 [15.00, 15.00] | 0.00 [0.00, 0.00] | 15.44 [14.00, 17.00] | 24.00 [24.00, 24.00] | 8.56 [7.00, 10.00] | 3.31 [2.00, 5.00] |
| Simul | 0.50 [0.50, 0.50] | 0.00 [0.00, 0.00] | 3.00 [3.00, 3.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 12.00 [12.00, 12.00] | 12.00 [12.00, 12.00] | 15.00 [15.00, 15.00] | 15.00 [15.00, 15.00] | 0.00 [0.00, 0.00] | 15.69 [13.00, 18.00] | 24.00 [24.00, 24.00] | 8.31 [6.00, 11.00] | 3.31 [2.00, 4.00] |

#### shops / B second far / 30 people / seeds 1..=16

| mode | concentration | lost first -> later | got nothing | unused supply | waste (named) | load 1 min | load 1 max | load 2 min | load 2 max | moves | served min | served max | spread | longest without |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Sequential | n/a | 6.00 [6.00, 6.00] | 3.00 [3.00, 3.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 21.00 [21.00, 21.00] | 21.00 [21.00, 21.00] | 6.00 [6.00, 6.00] | 6.00 [6.00, 6.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] |
| Shuffled | n/a | 6.00 [6.00, 6.00] | 3.00 [3.00, 3.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 21.00 [21.00, 21.00] | 21.00 [21.00, 21.00] | 6.00 [6.00, 6.00] | 6.00 [6.00, 6.00] | 0.00 [0.00, 0.00] | 18.31 [17.00, 19.00] | 23.94 [23.00, 24.00] | 5.62 [5.00, 7.00] | 2.38 [2.00, 3.00] |
| Simul | 1.00 [1.00, 1.00] | 6.00 [6.00, 6.00] | 3.00 [3.00, 3.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 21.00 [21.00, 21.00] | 21.00 [21.00, 21.00] | 6.00 [6.00, 6.00] | 6.00 [6.00, 6.00] | 0.00 [0.00, 0.00] | 18.25 [16.00, 20.00] | 23.94 [23.00, 24.00] | 5.69 [4.00, 8.00] | 2.69 [2.00, 4.00] |

#### employers / base / 30 people / seeds 1..=16

| mode | concentration | lost first -> later | got nothing | unused supply | waste (named) | load 1 min | load 1 max | load 2 min | load 2 max | moves | served min | served max | spread | longest without |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Sequential | n/a | 12.00 [12.00, 12.00] | 6.00 [6.00, 6.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 12.00 [12.00, 12.00] | 12.00 [12.00, 12.00] | 12.00 [12.00, 12.00] | 12.00 [12.00, 12.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] |
| Shuffled | n/a | 12.00 [12.00, 12.00] | 6.00 [6.00, 6.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 12.00 [12.00, 12.00] | 12.00 [12.00, 12.00] | 12.00 [12.00, 12.00] | 12.00 [12.00, 12.00] | 0.00 [0.00, 0.00] | 14.81 [12.00, 17.00] | 22.81 [22.00, 24.00] | 8.00 [6.00, 12.00] | 3.94 [3.00, 7.00] |
| Simul | 1.00 [1.00, 1.00] | 12.00 [12.00, 12.00] | 6.00 [6.00, 6.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 12.00 [12.00, 12.00] | 12.00 [12.00, 12.00] | 12.00 [12.00, 12.00] | 12.00 [12.00, 12.00] | 0.00 [0.00, 0.00] | 14.56 [13.00, 16.00] | 22.69 [22.00, 24.00] | 8.12 [6.00, 11.00] | 3.94 [3.00, 6.00] |

#### employers / A1 one seller / 30 people / seeds 1..=16

| mode | concentration | lost first -> later | got nothing | unused supply | waste (named) | load 1 min | load 1 max | load 2 min | load 2 max | moves | served min | served max | spread | longest without |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Sequential | n/a | 0.00 [0.00, 0.00] | 18.00 [18.00, 18.00] | 12.00 [12.00, 12.00] | 0.00 [0.00, 0.00] | 12.00 [12.00, 12.00] | 12.00 [12.00, 12.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] |
| Shuffled | n/a | 0.00 [0.00, 0.00] | 18.00 [18.00, 18.00] | 12.00 [12.00, 12.00] | 0.00 [0.00, 0.00] | 12.00 [12.00, 12.00] | 12.00 [12.00, 12.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 5.25 [3.00, 7.00] | 14.38 [12.00, 18.00] | 9.12 [6.00, 13.00] | 10.38 [7.00, 17.00] |
| Simul | 1.00 [1.00, 1.00] | 0.00 [0.00, 0.00] | 18.00 [18.00, 18.00] | 12.00 [12.00, 12.00] | 0.00 [0.00, 0.00] | 12.00 [12.00, 12.00] | 12.00 [12.00, 12.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 4.81 [3.00, 7.00] | 14.94 [13.00, 17.00] | 10.12 [8.00, 13.00] | 11.12 [8.00, 15.00] |

#### employers / A2 half and half / 30 people / seeds 1..=16

| mode | concentration | lost first -> later | got nothing | unused supply | waste (named) | load 1 min | load 1 max | load 2 min | load 2 max | moves | served min | served max | spread | longest without |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Sequential | n/a | 0.00 [0.00, 0.00] | 6.00 [6.00, 6.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 12.00 [12.00, 12.00] | 12.00 [12.00, 12.00] | 12.00 [12.00, 12.00] | 12.00 [12.00, 12.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] |
| Shuffled | n/a | 0.00 [0.00, 0.00] | 6.00 [6.00, 6.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 12.00 [12.00, 12.00] | 12.00 [12.00, 12.00] | 12.00 [12.00, 12.00] | 12.00 [12.00, 12.00] | 0.00 [0.00, 0.00] | 14.94 [14.00, 16.00] | 22.81 [21.00, 24.00] | 7.88 [5.00, 10.00] | 3.88 [3.00, 5.00] |
| Simul | 0.50 [0.50, 0.50] | 0.00 [0.00, 0.00] | 6.00 [6.00, 6.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 12.00 [12.00, 12.00] | 12.00 [12.00, 12.00] | 12.00 [12.00, 12.00] | 12.00 [12.00, 12.00] | 0.00 [0.00, 0.00] | 15.00 [13.00, 16.00] | 22.81 [21.00, 24.00] | 7.81 [6.00, 10.00] | 3.94 [3.00, 6.00] |

#### employers / B second far / 30 people / seeds 1..=16

| mode | concentration | lost first -> later | got nothing | unused supply | waste (named) | load 1 min | load 1 max | load 2 min | load 2 max | moves | served min | served max | spread | longest without |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Sequential | n/a | 6.00 [6.00, 6.00] | 6.00 [6.00, 6.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 18.00 [18.00, 18.00] | 18.00 [18.00, 18.00] | 6.00 [6.00, 6.00] | 6.00 [6.00, 6.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] |
| Shuffled | n/a | 6.00 [6.00, 6.00] | 6.00 [6.00, 6.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 18.00 [18.00, 18.00] | 18.00 [18.00, 18.00] | 6.00 [6.00, 6.00] | 6.00 [6.00, 6.00] | 0.00 [0.00, 0.00] | 14.81 [12.00, 17.00] | 22.81 [22.00, 24.00] | 8.00 [6.00, 12.00] | 3.94 [3.00, 7.00] |
| Simul | 1.00 [1.00, 1.00] | 6.00 [6.00, 6.00] | 6.00 [6.00, 6.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 18.00 [18.00, 18.00] | 18.00 [18.00, 18.00] | 6.00 [6.00, 6.00] | 6.00 [6.00, 6.00] | 0.00 [0.00, 0.00] | 14.56 [13.00, 16.00] | 22.69 [22.00, 24.00] | 8.12 [6.00, 11.00] | 3.94 [3.00, 6.00] |

### 100 people

#### shops / base / 100 people / seeds 1..=16

| mode | concentration | lost first -> later | got nothing | unused supply | waste (named) | load 1 min | load 1 max | load 2 min | load 2 max | moves | served min | served max | spread | longest without |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Sequential | n/a | 50.00 [50.00, 50.00] | 10.00 [10.00, 10.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 40.00 [40.00, 40.00] | 40.00 [40.00, 40.00] | 50.00 [50.00, 50.00] | 50.00 [50.00, 50.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] |
| Shuffled | n/a | 50.00 [50.00, 50.00] | 10.00 [10.00, 10.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 40.00 [40.00, 40.00] | 40.00 [40.00, 40.00] | 50.00 [50.00, 50.00] | 50.00 [50.00, 50.00] | 0.00 [0.00, 0.00] | 17.44 [15.00, 18.00] | 24.00 [24.00, 24.00] | 6.56 [6.00, 9.00] | 3.12 [2.00, 5.00] |
| Simul | 1.00 [1.00, 1.00] | 50.00 [50.00, 50.00] | 10.00 [10.00, 10.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 40.00 [40.00, 40.00] | 40.00 [40.00, 40.00] | 50.00 [50.00, 50.00] | 50.00 [50.00, 50.00] | 0.00 [0.00, 0.00] | 17.25 [15.00, 19.00] | 24.00 [24.00, 24.00] | 6.75 [5.00, 9.00] | 3.12 [2.00, 4.00] |

#### shops / A1 one seller / 100 people / seeds 1..=16

| mode | concentration | lost first -> later | got nothing | unused supply | waste (named) | load 1 min | load 1 max | load 2 min | load 2 max | moves | served min | served max | spread | longest without |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Sequential | n/a | 0.00 [0.00, 0.00] | 60.00 [60.00, 60.00] | 50.00 [50.00, 50.00] | 0.00 [0.00, 0.00] | 40.00 [40.00, 40.00] | 40.00 [40.00, 40.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] |
| Shuffled | n/a | 0.00 [0.00, 0.00] | 60.00 [60.00, 60.00] | 50.00 [50.00, 50.00] | 0.00 [0.00, 0.00] | 40.00 [40.00, 40.00] | 40.00 [40.00, 40.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 4.12 [3.00, 6.00] | 15.94 [14.00, 19.00] | 11.81 [8.00, 15.00] | 13.06 [10.00, 17.00] |
| Simul | 1.00 [1.00, 1.00] | 0.00 [0.00, 0.00] | 60.00 [60.00, 60.00] | 50.00 [50.00, 50.00] | 0.00 [0.00, 0.00] | 40.00 [40.00, 40.00] | 40.00 [40.00, 40.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 4.00 [2.00, 5.00] | 16.00 [14.00, 18.00] | 12.00 [10.00, 14.00] | 13.25 [10.00, 17.00] |

#### shops / A2 half and half / 100 people / seeds 1..=16

| mode | concentration | lost first -> later | got nothing | unused supply | waste (named) | load 1 min | load 1 max | load 2 min | load 2 max | moves | served min | served max | spread | longest without |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Sequential | n/a | 0.00 [0.00, 0.00] | 10.00 [10.00, 10.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 40.00 [40.00, 40.00] | 40.00 [40.00, 40.00] | 50.00 [50.00, 50.00] | 50.00 [50.00, 50.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] |
| Shuffled | n/a | 0.00 [0.00, 0.00] | 10.00 [10.00, 10.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 40.00 [40.00, 40.00] | 40.00 [40.00, 40.00] | 50.00 [50.00, 50.00] | 50.00 [50.00, 50.00] | 0.00 [0.00, 0.00] | 14.75 [13.00, 16.00] | 24.00 [24.00, 24.00] | 9.25 [8.00, 11.00] | 4.19 [3.00, 5.00] |
| Simul | 0.50 [0.50, 0.50] | 0.00 [0.00, 0.00] | 10.00 [10.00, 10.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 40.00 [40.00, 40.00] | 40.00 [40.00, 40.00] | 50.00 [50.00, 50.00] | 50.00 [50.00, 50.00] | 0.00 [0.00, 0.00] | 14.12 [13.00, 16.00] | 24.00 [24.00, 24.00] | 9.88 [8.00, 11.00] | 4.19 [3.00, 5.00] |

#### shops / B second far / 100 people / seeds 1..=16

| mode | concentration | lost first -> later | got nothing | unused supply | waste (named) | load 1 min | load 1 max | load 2 min | load 2 max | moves | served min | served max | spread | longest without |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Sequential | n/a | 20.00 [20.00, 20.00] | 10.00 [10.00, 10.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 70.00 [70.00, 70.00] | 70.00 [70.00, 70.00] | 20.00 [20.00, 20.00] | 20.00 [20.00, 20.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] |
| Shuffled | n/a | 20.00 [20.00, 20.00] | 10.00 [10.00, 10.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 70.00 [70.00, 70.00] | 70.00 [70.00, 70.00] | 20.00 [20.00, 20.00] | 20.00 [20.00, 20.00] | 0.00 [0.00, 0.00] | 17.44 [15.00, 18.00] | 24.00 [24.00, 24.00] | 6.56 [6.00, 9.00] | 3.12 [2.00, 5.00] |
| Simul | 1.00 [1.00, 1.00] | 20.00 [20.00, 20.00] | 10.00 [10.00, 10.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 70.00 [70.00, 70.00] | 70.00 [70.00, 70.00] | 20.00 [20.00, 20.00] | 20.00 [20.00, 20.00] | 0.00 [0.00, 0.00] | 17.25 [15.00, 19.00] | 24.00 [24.00, 24.00] | 6.75 [5.00, 9.00] | 3.12 [2.00, 4.00] |

#### employers / base / 100 people / seeds 1..=16

| mode | concentration | lost first -> later | got nothing | unused supply | waste (named) | load 1 min | load 1 max | load 2 min | load 2 max | moves | served min | served max | spread | longest without |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Sequential | n/a | 40.00 [40.00, 40.00] | 20.00 [20.00, 20.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 40.00 [40.00, 40.00] | 40.00 [40.00, 40.00] | 40.00 [40.00, 40.00] | 40.00 [40.00, 40.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] |
| Shuffled | n/a | 40.00 [40.00, 40.00] | 20.00 [20.00, 20.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 40.00 [40.00, 40.00] | 40.00 [40.00, 40.00] | 40.00 [40.00, 40.00] | 40.00 [40.00, 40.00] | 0.00 [0.00, 0.00] | 13.88 [12.00, 15.00] | 23.38 [23.00, 24.00] | 9.50 [8.00, 11.00] | 4.62 [3.00, 6.00] |
| Simul | 1.00 [1.00, 1.00] | 40.00 [40.00, 40.00] | 20.00 [20.00, 20.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 40.00 [40.00, 40.00] | 40.00 [40.00, 40.00] | 40.00 [40.00, 40.00] | 40.00 [40.00, 40.00] | 0.00 [0.00, 0.00] | 13.94 [13.00, 16.00] | 23.25 [23.00, 24.00] | 9.31 [7.00, 11.00] | 4.25 [3.00, 5.00] |

#### employers / A1 one seller / 100 people / seeds 1..=16

| mode | concentration | lost first -> later | got nothing | unused supply | waste (named) | load 1 min | load 1 max | load 2 min | load 2 max | moves | served min | served max | spread | longest without |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Sequential | n/a | 0.00 [0.00, 0.00] | 60.00 [60.00, 60.00] | 40.00 [40.00, 40.00] | 0.00 [0.00, 0.00] | 40.00 [40.00, 40.00] | 40.00 [40.00, 40.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] |
| Shuffled | n/a | 0.00 [0.00, 0.00] | 60.00 [60.00, 60.00] | 40.00 [40.00, 40.00] | 0.00 [0.00, 0.00] | 40.00 [40.00, 40.00] | 40.00 [40.00, 40.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 4.12 [3.00, 6.00] | 15.94 [14.00, 19.00] | 11.81 [8.00, 15.00] | 13.06 [10.00, 17.00] |
| Simul | 1.00 [1.00, 1.00] | 0.00 [0.00, 0.00] | 60.00 [60.00, 60.00] | 40.00 [40.00, 40.00] | 0.00 [0.00, 0.00] | 40.00 [40.00, 40.00] | 40.00 [40.00, 40.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 4.00 [2.00, 5.00] | 16.00 [14.00, 18.00] | 12.00 [10.00, 14.00] | 13.25 [10.00, 17.00] |

#### employers / A2 half and half / 100 people / seeds 1..=16

| mode | concentration | lost first -> later | got nothing | unused supply | waste (named) | load 1 min | load 1 max | load 2 min | load 2 max | moves | served min | served max | spread | longest without |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Sequential | n/a | 0.00 [0.00, 0.00] | 20.00 [20.00, 20.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 40.00 [40.00, 40.00] | 40.00 [40.00, 40.00] | 40.00 [40.00, 40.00] | 40.00 [40.00, 40.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] |
| Shuffled | n/a | 0.00 [0.00, 0.00] | 20.00 [20.00, 20.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 40.00 [40.00, 40.00] | 40.00 [40.00, 40.00] | 40.00 [40.00, 40.00] | 40.00 [40.00, 40.00] | 0.00 [0.00, 0.00] | 13.75 [12.00, 15.00] | 23.25 [23.00, 24.00] | 9.50 [8.00, 11.00] | 4.56 [4.00, 5.00] |
| Simul | 0.50 [0.50, 0.50] | 0.00 [0.00, 0.00] | 20.00 [20.00, 20.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 40.00 [40.00, 40.00] | 40.00 [40.00, 40.00] | 40.00 [40.00, 40.00] | 40.00 [40.00, 40.00] | 0.00 [0.00, 0.00] | 13.81 [13.00, 15.00] | 23.19 [22.00, 24.00] | 9.38 [8.00, 11.00] | 4.38 [4.00, 5.00] |

#### employers / B second far / 100 people / seeds 1..=16

| mode | concentration | lost first -> later | got nothing | unused supply | waste (named) | load 1 min | load 1 max | load 2 min | load 2 max | moves | served min | served max | spread | longest without |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Sequential | n/a | 20.00 [20.00, 20.00] | 20.00 [20.00, 20.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 60.00 [60.00, 60.00] | 60.00 [60.00, 60.00] | 20.00 [20.00, 20.00] | 20.00 [20.00, 20.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] |
| Shuffled | n/a | 20.00 [20.00, 20.00] | 20.00 [20.00, 20.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 60.00 [60.00, 60.00] | 60.00 [60.00, 60.00] | 20.00 [20.00, 20.00] | 20.00 [20.00, 20.00] | 0.00 [0.00, 0.00] | 13.88 [12.00, 15.00] | 23.38 [23.00, 24.00] | 9.50 [8.00, 11.00] | 4.62 [3.00, 6.00] |
| Simul | 1.00 [1.00, 1.00] | 20.00 [20.00, 20.00] | 20.00 [20.00, 20.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 60.00 [60.00, 60.00] | 60.00 [60.00, 60.00] | 20.00 [20.00, 20.00] | 20.00 [20.00, 20.00] | 0.00 [0.00, 0.00] | 13.94 [13.00, 16.00] | 23.25 [23.00, 24.00] | 9.31 [7.00, 11.00] | 4.25 [3.00, 5.00] |

### 300 people

#### shops / base / 300 people / seeds 1..=4

| mode | concentration | lost first -> later | got nothing | unused supply | waste (named) | load 1 min | load 1 max | load 2 min | load 2 max | moves | served min | served max | spread | longest without |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Sequential | n/a | 150.00 [150.00, 150.00] | 30.00 [30.00, 30.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 120.00 [120.00, 120.00] | 120.00 [120.00, 120.00] | 150.00 [150.00, 150.00] | 150.00 [150.00, 150.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] |
| Shuffled | n/a | 150.00 [150.00, 150.00] | 30.00 [30.00, 30.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 120.00 [120.00, 120.00] | 120.00 [120.00, 120.00] | 150.00 [150.00, 150.00] | 150.00 [150.00, 150.00] | 0.00 [0.00, 0.00] | 16.50 [15.00, 18.00] | 24.00 [24.00, 24.00] | 7.50 [6.00, 9.00] | 3.25 [3.00, 4.00] |
| Simul | 1.00 [1.00, 1.00] | 150.00 [150.00, 150.00] | 30.00 [30.00, 30.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 120.00 [120.00, 120.00] | 120.00 [120.00, 120.00] | 150.00 [150.00, 150.00] | 150.00 [150.00, 150.00] | 0.00 [0.00, 0.00] | 16.00 [15.00, 17.00] | 24.00 [24.00, 24.00] | 8.00 [7.00, 9.00] | 3.75 [3.00, 5.00] |

#### shops / A1 one seller / 300 people / seeds 1..=4

| mode | concentration | lost first -> later | got nothing | unused supply | waste (named) | load 1 min | load 1 max | load 2 min | load 2 max | moves | served min | served max | spread | longest without |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Sequential | n/a | 0.00 [0.00, 0.00] | 180.00 [180.00, 180.00] | 150.00 [150.00, 150.00] | 0.00 [0.00, 0.00] | 120.00 [120.00, 120.00] | 120.00 [120.00, 120.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] |
| Shuffled | n/a | 0.00 [0.00, 0.00] | 180.00 [180.00, 180.00] | 150.00 [150.00, 150.00] | 0.00 [0.00, 0.00] | 120.00 [120.00, 120.00] | 120.00 [120.00, 120.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 3.75 [3.00, 4.00] | 17.00 [16.00, 19.00] | 13.25 [12.00, 15.00] | 13.75 [12.00, 15.00] |
| Simul | 1.00 [1.00, 1.00] | 0.00 [0.00, 0.00] | 180.00 [180.00, 180.00] | 150.00 [150.00, 150.00] | 0.00 [0.00, 0.00] | 120.00 [120.00, 120.00] | 120.00 [120.00, 120.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 3.25 [2.00, 4.00] | 16.50 [16.00, 18.00] | 13.25 [12.00, 15.00] | 14.50 [14.00, 16.00] |

#### shops / A2 half and half / 300 people / seeds 1..=4

| mode | concentration | lost first -> later | got nothing | unused supply | waste (named) | load 1 min | load 1 max | load 2 min | load 2 max | moves | served min | served max | spread | longest without |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Sequential | n/a | 0.00 [0.00, 0.00] | 30.00 [30.00, 30.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 120.00 [120.00, 120.00] | 120.00 [120.00, 120.00] | 150.00 [150.00, 150.00] | 150.00 [150.00, 150.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] |
| Shuffled | n/a | 0.00 [0.00, 0.00] | 30.00 [30.00, 30.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 120.00 [120.00, 120.00] | 120.00 [120.00, 120.00] | 150.00 [150.00, 150.00] | 150.00 [150.00, 150.00] | 0.00 [0.00, 0.00] | 14.00 [13.00, 15.00] | 24.00 [24.00, 24.00] | 10.00 [9.00, 11.00] | 4.50 [4.00, 5.00] |
| Simul | 0.50 [0.50, 0.50] | 0.00 [0.00, 0.00] | 30.00 [30.00, 30.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 120.00 [120.00, 120.00] | 120.00 [120.00, 120.00] | 150.00 [150.00, 150.00] | 150.00 [150.00, 150.00] | 0.00 [0.00, 0.00] | 13.50 [13.00, 14.00] | 24.00 [24.00, 24.00] | 10.50 [10.00, 11.00] | 4.50 [4.00, 5.00] |

#### shops / B second far / 300 people / seeds 1..=4

| mode | concentration | lost first -> later | got nothing | unused supply | waste (named) | load 1 min | load 1 max | load 2 min | load 2 max | moves | served min | served max | spread | longest without |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Sequential | n/a | 60.00 [60.00, 60.00] | 30.00 [30.00, 30.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 210.00 [210.00, 210.00] | 210.00 [210.00, 210.00] | 60.00 [60.00, 60.00] | 60.00 [60.00, 60.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] |
| Shuffled | n/a | 60.00 [60.00, 60.00] | 30.00 [30.00, 30.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 210.00 [210.00, 210.00] | 210.00 [210.00, 210.00] | 60.00 [60.00, 60.00] | 60.00 [60.00, 60.00] | 0.00 [0.00, 0.00] | 16.50 [15.00, 18.00] | 24.00 [24.00, 24.00] | 7.50 [6.00, 9.00] | 3.25 [3.00, 4.00] |
| Simul | 1.00 [1.00, 1.00] | 60.00 [60.00, 60.00] | 30.00 [30.00, 30.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 210.00 [210.00, 210.00] | 210.00 [210.00, 210.00] | 60.00 [60.00, 60.00] | 60.00 [60.00, 60.00] | 0.00 [0.00, 0.00] | 16.00 [15.00, 17.00] | 24.00 [24.00, 24.00] | 8.00 [7.00, 9.00] | 3.75 [3.00, 5.00] |

#### employers / base / 300 people / seeds 1..=4

| mode | concentration | lost first -> later | got nothing | unused supply | waste (named) | load 1 min | load 1 max | load 2 min | load 2 max | moves | served min | served max | spread | longest without |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Sequential | n/a | 120.00 [120.00, 120.00] | 60.00 [60.00, 60.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 120.00 [120.00, 120.00] | 120.00 [120.00, 120.00] | 120.00 [120.00, 120.00] | 120.00 [120.00, 120.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] |
| Shuffled | n/a | 120.00 [120.00, 120.00] | 60.00 [60.00, 60.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 120.00 [120.00, 120.00] | 120.00 [120.00, 120.00] | 120.00 [120.00, 120.00] | 120.00 [120.00, 120.00] | 0.00 [0.00, 0.00] | 13.25 [12.00, 14.00] | 23.50 [23.00, 24.00] | 10.25 [9.00, 12.00] | 4.75 [4.00, 5.00] |
| Simul | 1.00 [1.00, 1.00] | 120.00 [120.00, 120.00] | 60.00 [60.00, 60.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 120.00 [120.00, 120.00] | 120.00 [120.00, 120.00] | 120.00 [120.00, 120.00] | 120.00 [120.00, 120.00] | 0.00 [0.00, 0.00] | 13.50 [13.00, 14.00] | 23.75 [23.00, 24.00] | 10.25 [9.00, 11.00] | 5.00 [5.00, 5.00] |

#### employers / A1 one seller / 300 people / seeds 1..=4

| mode | concentration | lost first -> later | got nothing | unused supply | waste (named) | load 1 min | load 1 max | load 2 min | load 2 max | moves | served min | served max | spread | longest without |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Sequential | n/a | 0.00 [0.00, 0.00] | 180.00 [180.00, 180.00] | 120.00 [120.00, 120.00] | 0.00 [0.00, 0.00] | 120.00 [120.00, 120.00] | 120.00 [120.00, 120.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] |
| Shuffled | n/a | 0.00 [0.00, 0.00] | 180.00 [180.00, 180.00] | 120.00 [120.00, 120.00] | 0.00 [0.00, 0.00] | 120.00 [120.00, 120.00] | 120.00 [120.00, 120.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 3.75 [3.00, 4.00] | 17.00 [16.00, 19.00] | 13.25 [12.00, 15.00] | 13.75 [12.00, 15.00] |
| Simul | 1.00 [1.00, 1.00] | 0.00 [0.00, 0.00] | 180.00 [180.00, 180.00] | 120.00 [120.00, 120.00] | 0.00 [0.00, 0.00] | 120.00 [120.00, 120.00] | 120.00 [120.00, 120.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 3.25 [2.00, 4.00] | 16.50 [16.00, 18.00] | 13.25 [12.00, 15.00] | 14.50 [14.00, 16.00] |

#### employers / A2 half and half / 300 people / seeds 1..=4

| mode | concentration | lost first -> later | got nothing | unused supply | waste (named) | load 1 min | load 1 max | load 2 min | load 2 max | moves | served min | served max | spread | longest without |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Sequential | n/a | 0.00 [0.00, 0.00] | 60.00 [60.00, 60.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 120.00 [120.00, 120.00] | 120.00 [120.00, 120.00] | 120.00 [120.00, 120.00] | 120.00 [120.00, 120.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] |
| Shuffled | n/a | 0.00 [0.00, 0.00] | 60.00 [60.00, 60.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 120.00 [120.00, 120.00] | 120.00 [120.00, 120.00] | 120.00 [120.00, 120.00] | 120.00 [120.00, 120.00] | 0.00 [0.00, 0.00] | 13.25 [12.00, 14.00] | 24.00 [24.00, 24.00] | 10.75 [10.00, 12.00] | 5.00 [5.00, 5.00] |
| Simul | 0.50 [0.50, 0.50] | 0.00 [0.00, 0.00] | 60.00 [60.00, 60.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 120.00 [120.00, 120.00] | 120.00 [120.00, 120.00] | 120.00 [120.00, 120.00] | 120.00 [120.00, 120.00] | 0.00 [0.00, 0.00] | 13.00 [12.00, 14.00] | 23.50 [23.00, 24.00] | 10.50 [9.00, 11.00] | 4.75 [4.00, 5.00] |

#### employers / B second far / 300 people / seeds 1..=4

| mode | concentration | lost first -> later | got nothing | unused supply | waste (named) | load 1 min | load 1 max | load 2 min | load 2 max | moves | served min | served max | spread | longest without |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Sequential | n/a | 60.00 [60.00, 60.00] | 60.00 [60.00, 60.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 180.00 [180.00, 180.00] | 180.00 [180.00, 180.00] | 60.00 [60.00, 60.00] | 60.00 [60.00, 60.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] | 24.00 [24.00, 24.00] |
| Shuffled | n/a | 60.00 [60.00, 60.00] | 60.00 [60.00, 60.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 180.00 [180.00, 180.00] | 180.00 [180.00, 180.00] | 60.00 [60.00, 60.00] | 60.00 [60.00, 60.00] | 0.00 [0.00, 0.00] | 13.25 [12.00, 14.00] | 23.50 [23.00, 24.00] | 10.25 [9.00, 12.00] | 4.75 [4.00, 5.00] |
| Simul | 1.00 [1.00, 1.00] | 60.00 [60.00, 60.00] | 60.00 [60.00, 60.00] | 0.00 [0.00, 0.00] | 0.00 [0.00, 0.00] | 180.00 [180.00, 180.00] | 180.00 [180.00, 180.00] | 60.00 [60.00, 60.00] | 60.00 [60.00, 60.00] | 0.00 [0.00, 0.00] | 13.50 [13.00, 14.00] | 23.75 [23.00, 24.00] | 10.25 [9.00, 11.00] | 5.00 [5.00, 5.00] |

## What the numbers say

- **Everybody runs to the same seller, and it costs nothing here.** In the
  base worlds every first choice is seller 1 (concentration 1.00 under
  `simul`). Yet no supply is left unused in any mode: the one pass with a
  second choice fills seller 2 exactly. The counts a tick are the same in all
  three modes: shops 12/15/3 at 30, 40/50/10 at 100, 120/150/30 at 300;
  employers 12/12/6, 40/40/20, 120/120/60. So the herding that `simul` makes
  possible does not, in these worlds, leave people worse off in number.
- **What changes is who is served.** `sequential` serves the low ids every
  tick and never serves the last ones: fewest 0 and longest wait 24 at every
  size. `shuffled` and `simul` spread the service. At 30 shops the fewest
  served is 18.31 (`shuffled`) and 18.25 (`simul`), and the longest wait is
  2.38 and 2.69 against 24. At 300 shops the fewest is 16.50 and 16.00, and
  the longest wait 3.25 and 3.75. At 300 employers it is 13.25/13.50 served
  at the fewest and 4.75/5.00 for the longest wait.
- **A1, no second choice: supply is stranded in every mode alike.** At 30
  shops, 18 people go without while 15 units sit at seller 2, in
  `sequential`, `shuffled` and `simul`. At 100 it is 60 and 50; at 300, 180
  and 150. Employers are the same shape (18/12, 60/40, 180/120). This is not
  a cost of `simul`: it is the cost of a person being able to name only one
  seller. Strictly, nobody in A1 can name seller 2, so waste (named) is 0.
- **A2, half and half: concentration falls, nothing else changes.**
  Concentration is 0.50, no supply is unused, and the served/nothing counts
  are those of the base world. First choices being concentrated is not by
  itself a cost.
- **B, the second is far: who is served does not change at all.** Moving
  supply to the first seller (shops 70/20, employers 60/20) leaves the total
  served, the number who got nothing and the `who` columns exactly as in the
  base world, because the same number of people is served each tick. Fewer
  people lose their first choice (shops 15 -> 6 at 30, 50 -> 20 at 100,
  150 -> 60 at 300; employers 12 -> 6, 40 -> 20, 120 -> 60), and no supply is
  wasted. What changes is which seller serves them.
- **No swing between ticks.** Every load is constant (lowest = highest) and
  moves = 0 in every table. Supply and demand are constant; the only thing
  that could make loads move is a ranking that follows last tick's seller
  state, and that cannot be built (next section).

## Variant C: it cannot be built, and that is a result

A score is computed from the person's own needs, the person's own wallet and
debts, the action template's fixed fields (relief, cost, economic value,
affinity, risk, principle, schedule priority), and the person's beliefs. The
world fills the decision context (`World::decision_context` in
`crates/fde-core/src/world/actions.rs`) with the actor's own balance for
costs, the payer's balance for whether a wage can be paid, and
capabilities, skills, location and debt. A seller's stock or load is not a
score input. The payer's balance only decides whether a work candidate is
feasible; it does not rank one employer above another. Beliefs change only
through host social inputs (`SocialCommand::ObserveFact`), of which this
world has none.

So in a world without regime, planner, prices or travel, no ranking can
depend on "a shop that was full, a stock that was low" last tick. This kind
of herding cannot appear until prices come under `simul` (node G1). It is a
result about the engine, not a measurement left undone.

## What the numbers do not show

- These worlds have one good or one job, two identical sellers, constant
  supply, and no travel, prices, regime or planner. They say nothing about a
  world where the second seller is far in distance or price, or where a
  person's choice can follow a market.
- They do not price a lost first choice. "The second is far" is modelled as
  less supply at the second seller, not as a cost to the person.
- They do not argue for or against a damper in a richer world. They say that
  in these worlds `simul` with one fallback pass wastes nothing, and that the
  only clear unfairness measured is the fixed ID order of `sequential`.

## What could not be measured, and known gaps

- Concentration under `sequential` and `shuffled`: those modes record no
  proposal or ranking. The constructed first choice is stated above, but it
  is not a run measurement.
- Variant C: not buildable for the reasons above.
- 300 people: 4 seeds (1..=4), so lowest and highest there are over 4 runs.
  The `contended` reason lists every unit that took the thing, which makes
  the events of a 300-person `simul` tick grow quickly (the T2 finding); it
  was not changed.
- `waste_named` uses the sellers a person can name. Under `simul` that is
  checked against the proposal events at 30 for every variant; under the
  other modes it is the bindings, because no ranking is recorded.
- The always-run tests pin the base worlds at seeds 1..=4 and the variant
  invariants at seed 1. The 30-person tables use all 16 seeds; the per-seed
  `who` values for seeds 1..=4 are in `pinned_who` in the test file.
- The new `*_with_supply` constructors take the percentages as given; no
  new validation was added beyond the scenario validation that already runs.
- No per-tick load trace is printed: every load series is constant, so the
  lowest/highest and moves columns already say everything.

## What was not run

`scripts/verify.sh` (the brief forbids it), the viewer, the Python script
tests, `check-v1-freeze.py`, the rest of the workspace tests, and the rest of
`fde-runtime`'s tests. `scarcity_worlds` was run in release, not in debug.

## Verification in `<worktree>`

- `cargo fmt --all --check`: clean.
- `cargo clippy -p fde-runtime --all-targets -- -D warnings`: clean.
- `cargo test -p fde-runtime --test herding_measure`: 6 passed, 0 failed, 3
  ignored, 250.98 s.
- `cargo test --release -p fde-runtime --test herding_measure -- --ignored
  --nocapture`: 3 passed, 0 failed, 1280.64 s. These are the tables above.
- `cargo test --release -p fde-runtime --test scarcity_worlds`: 9 passed, 0
  failed, 82.71 s.

Order of work, honestly: a scratch test first printed the event shapes; the
measure functions and the test file were then written together. The per-seed
`who` pins were read from a first run and fixed in the test, and the
seed-invariant values were asserted from the construction. No test was
weakened, and no expected value was changed after a failure.