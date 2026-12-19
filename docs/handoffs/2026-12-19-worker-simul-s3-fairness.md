# S3 worker report: fairness of the `shuffled` pipeline

Commit: `94f3e1a test(fde-runtime): measure fairness of the shuffled pipeline`
(one commit, not pushed). Worktree: `<worktree>`.

## Changed files

- `crates/fde-runtime/tests/shuffled_fairness.rs` (new): the only changed file.
  No `src/` file of any crate was touched.

## The world of scarcity (assumptions, in words)

The world starts from the standard 30-person laboratory (`Scenario::laboratory_with_options`,
population 30, no households). Its `World` is rebuilt through the public core API
(`World::new` + `with_bootstrap_bindings`) so the people are equal in everything that
bears on the contest:

- same needs: Wellbeing 0 and every other need 100 for all 30 people (their needs do not
  decay: `config.needs.base_decay` is zero);
- same money (10 credits) and food (2 units), same capabilities, empty skills, default
  traits, no organization membership, no declared place (all at the anonymous same
  place), and the same five bound actions (eat, buy food, work, rest, socialize) with the
  same accounts and provisions;
- the only difference is stable identity: `PersonId` 1..=30 and its name. That is the
  input to the draw, not a behavioural advantage. The seed feeds only the drawn order;
  the world is seed-independent.

One employer is the laboratory shop, declared in the regime with `period_ticks = 1` and
a `WorkBound` of `positions = 1`, `reserve_draw_per_period = 50` credits, floor 0, and
`OverLimit::Refuse` (payroll 2 credits; no rescue/deferral measures). Every tick the
regime declares a fresh wage allowance with one payout and 50 credits, enough for Work's
1-credit payout. The first eligible actor in the tick's order who starts Work takes the
single payout; everyone after finds the allowance exhausted and cannot take Work. Work
lasts 2 ticks (every other action lasts 1), so the winner of a tick is busy and ineligible
on the next tick and free after that. Ties in action scores go to the lower action id;
Work (3) always scores at least as much as every other affordable action, so every
eligible actor always chooses Work when the position is still open.

Consequence: exactly one person wins the position each tick. On tick 1 all 30 people are
free, so the tick-1 winner is the first actor in the tick's order among 30 symmetric
people: under `shuffled` an even draw (1/30), under `sequential` always `PersonId(1)`.

One operational decision: the test scenario sets retention to seal/fold with a 1-tick
window (`seal_every_ticks = 1`, `keep_ticks = 1`, `fold_world = true`) so the 700-tick
run does not clone a growing event/world history each tick. Retained/sealed digests are
preserved; decisions and the contest are unaffected (the fairness runs only take tick 1).

## Numbers

### Fixed-order control (`sequential`)

256 seeds (1..=256), first-tick winners:
`[256, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]`.
`PersonId(1)` wins every seed; every other id wins none.

Under the same fairness bound used for the shuffled run, n = 256 gives mean 8.5333,
variance 8.2489, standard deviation 2.8721, and five standard deviations 14.3604.
The exact integer test `(30c - n)^2 <= 725n` with n = 256 is `(30c - 256)^2 <= 185_600`,
so accepted counts are 0..=22. `PersonId(1)`'s count 256 lies far outside it (about
86.2 standard deviations), so the control fails the fairness bound: the measure bites.

### Fairness under `shuffled`

Always-run test, 256 seeds (1..=256), counts per person id 1..=30:
`[10, 11, 10, 9, 6, 10, 9, 10, 7, 9, 5, 10, 12, 8, 8, 13, 12, 7, 6, 9, 5, 9, 6, 9, 6, 7, 11, 9, 7, 6]`.
Sum 256. Expected 8.5333; exact integer bound `(30c - 256)^2 <= 185_600`, accepted
0..=22. Worst deviation: 1.555 standard deviations (person 16, count 13). Passes.

Full run, 4,096 seeds (1..=4096), counts per person id 1..=30:
`[133, 121, 128, 120, 138, 133, 134, 145, 143, 135, 134, 147, 136, 117, 144, 146, 145, 142, 136, 134, 158, 143, 132, 125, 125, 130, 131, 168, 146, 127]`.
Sum 4,096; minimum 117, maximum 168. Under a binomial draw with n = 4,096 and p = 1/30:
expected 136.5333, variance 131.9822, standard deviation 11.4884, five standard
deviations 57.4418. Exact integer form `(30c - 4096)^2 <= 725 * 4096 = 2_969_600`
accepts counts 80..=193. Worst deviation: 2.739 standard deviations (person 28,
count 168, 31.467 above the mean). Every person is within the five-standard-deviation
bound. Passes; no fairness failure found, so the runtime was not changed.

### Starvation

One long run: seed 1, 700 ticks under `shuffled`. Wins per person id 1..=30:
`[27, 28, 20, 23, 21, 20, 30, 30, 33, 26, 23, 17, 21, 24, 28, 26, 26, 27, 9, 23, 21, 20, 23, 20, 27, 25, 17, 17, 21, 27]`.
Sum 700 (exactly one winner each tick); all 30 people won at least once.

Bound derivation: during a drought a person is eligible every tick. On tick 1 they are one
of 30 (avoid 29/30); on every later tick the previous tick's winner is busy, so they are
one of 29 eligible (avoid 28/29). The tail of a geometric wait is the sum
`P(W > K) = sum_{j=K+1..inf} (1/29)(28/29)^(j-1) = (28/29)^K`, and a stretch
including tick 1 is bounded by `(29/30)(28/29)^(K-1)`. Union bound over 30 people and at
most T = 700 starting ticks of length K:

`30 * 700 * (29/30) * (28/29)^(K-1) = 700 * 29 * (28/29)^(K-1)`.

At K = 678 this is `700 * 29 * (28/29)^677 = 9.773e-7 < 1e-6`
(integer form: `700 * 29 * 28^677 < 29^677 * 1_000_000`). So the bound stated in the
test is 678 consecutive ticks without the contested thing; probability of a false alarm
is below one in a million. Longest wait actually seen: 234 consecutive missed ticks
(person 19, who won 9 times; this includes the initial and trailing stretches). Passes
with large margin.

## What each test would catch

- `sequential_control_breaks_the_fairness_bound`: asserts the fixed order serves
  `PersonId(1)` first and that its count fails the exact five-sigma integer bound. It
  fails if the fixture stops having one funded position per tick, or if the sequential
  order stops being ascending (for example if `sequential` accidentally used the draw or
  admitted in another order).
- `shuffled_is_fair_over_256_seeds` (always run) and
  `shuffled_is_fair_over_4096_seeds` (ignored in debug, run in release): fail if
  `shuffled` falls back to ascending ids, draws one fixed permutation for all ticks/seeds,
  ignores the permutation in `admit_part`/`in_tick_order`, keys the draw with the wrong
  domain/entity/tick/round, or otherwise biases the order so some id wins too often. The
  integer five-standard-deviation check `(30c - n)^2 <= 725n` is computed without
  floating point; no rounding is involved.
- `nobody_starves_in_a_long_shuffled_run`: fails if the drawn order stops changing
  between ticks or repeatedly favours a subset (a person then misses more than 678
  consecutive ticks); it also fails if any tick produces zero or more than one worker
  (the fixture's one-vacancy assumption and the test's measure of the winner).

## Decisions, gaps, and what was not run

- World equality was obtained by rebuilding the standard laboratory `World` through the
  public core API, not by mutating private state. Stable `PersonId`s and names still
  differ from person to person; the seed no longer feeds needs or any other person state.
  This was intentional so the fairness measure sees an exactly even contest.
- Both long tests are marked `#[ignore]` in the debug build because they are slow there:
  4,096 fresh runtimes, and 700 ticks (debug ~110 s under shared load). Release command
  used for both: `cargo test --release -p fde-runtime --test shuffled_fairness -- --ignored`.
  The always-run suite keeps the control and the 256-seed fairness check.
- Verification actually run in `<worktree>` (all after the final file content):
  - `cargo fmt --all --check` — passed.
  - `cargo clippy -p fde-runtime --all-targets -- -D warnings` — passed.
  - `cargo test -p fde-runtime --test shuffled_fairness` — passed (2 passed, 2 ignored;
    256-seed shuffled and sequential control; the two ignored tests above).
  - `cargo test --release -p fde-runtime --test shuffled_fairness -- --ignored --nocapture`
    — passed (4,096-seed shuffled and 700-tick starvation; numbers above).
- Not run: full workspace `bash scripts/verify.sh`, other package test suites, viewer
  tests/build, Python tests. No source changed, so those were outside this brief.
- The control test was run at 256 seeds, not at 4,096 seeds. Its outcome is deterministic
  (all first-tick vacancies go to `PersonId(1)`); the 4,096-seed control count was not
  separately executed.
