# WORKER_REPORT: A1 arbitration rules

## Files changed
- `crates/fde-core/src/arbitration.rs` (new)
- `crates/fde-core/tests/arbitration_rules.rs` (new, 30 tests)
- `crates/fde-core/src/lib.rs`: one line, `pub mod arbitration;`

## Checks
fmt clean; clippy `-D warnings` clean; `arbitration_rules` 30 passed;
`fde-core --lib` 10 passed.

## Test evidence (red first)
- Tests were written before the module. First run: `error[E0432]: unresolved
  import fde_core::arbitration`; no test could run. All tests are red by this.
- With the module in, 3 tests failed on first run:
  - `unit_entity_vectors`, `drawn_order_vectors`: placeholders (0 and [9]);
    failed with `left: 5389392687825388133 right: 0` and
    `left: [1, 0, 2, 5, 3, 4] right: [9]`. I then pinned the real values.
    The four entity values were cross-checked with an independent Python
    implementation of the construction; they match. The drawn orders were
    pinned from the implementation only (no independent check).
  - `part4_host_rank_where_given_draw_elsewhere`: a bug in the test (duplicate
    keys made the new duplicate-key check fire); fixed the test input.
- Other tests passed on their first run after compiling. I did not break the
  code on purpose to see each fail separately.

## Decisions
- Entity number (`unit_entity`): splitmix64-style mix as in `draw.rs` (private
  copy). Start `mix64(GAMMA ^ ENTITY_VERSION)`; absorb rule, origin, number of
  subjects, each subject, occurrence, as `mix64(state + GAMMA ^ field)`.
  Length prefix stops boundary collisions. `ENTITY_VERSION = 1`.
- Alternative = `(phase << 16) | subphase` (`phase_alternative`).
- Part 5 order is the derived `Ord` of `UnitKey`: rule, origin, subjects,
  occurrence.
- `StableIdOrder` part 4 compares subjects then origin (no draw); part 5 then
  decides by the rest.
- Part 4 under `HostPriority`/`ByKindOfResource`: ranks compared when both have
  one; else the draw. Validation per (phase, subphase, class): all or none
  ranked, no repeated rank. A unit with a rank under the other three modes is
  `HostRankNotUsed`.
- Shares: total demand and products in `u128`; grants fit `u64` because the
  amount never exceeds total demand. Remainder draw uses alternative 0,
  round 0, `unit_entity` of the member key. Candidates for leftover lots are
  members with grant < demand, sorted by remainder desc, draw asc, key.
  `Inconsistent` error is returned if lots remain (unreachable for valid input).
- Error type `ArbitrationError`: DuplicateKey, MixedHostRank, RepeatedHostRank,
  HostRankNotUsed, Overflow, Inconsistent.

## Questions about the contract
1. Part 4 "the draw" compared with equal-rank-less units of different
   priorities: I compare part 4 only after priority, so ranks matter only among
   equal priority. Is that intended? (Literal reading.)
2. Host rank validation is per (phase, subphase, class), not per priority. Two
   units of different priority in one subphase must still all be ranked and
   have distinct ranks. Intended?
3. Part 5 for `StableIdOrder` falls to (rule, origin, subjects, occurrence) after
   subjects/origin tie. The contract says only "the key"; rule is last-but-one.
   Should `rule` come first in part 4 for StableIdOrder?
4. Mixing ranked and unranked units in `HostPriority` is an error inside one
   (phase, subphase, class). The contract says "required for every unit of the
   phases it names", which suggests a per-phase check; the caller must know
   which phases are named. Confirm per-class granularity.
5. Share-group draw uses alternative 0 (contract names none for REMAINDER).
   The share group's own subphase is not in it. OK?
6. Members with zero demand are accepted and receive 0; nothing in the contract
   says they should be refused.

## Known gaps
- Nothing calls the module. Serde on `Unit`/`Member`/`UnitKey` is derived only
  for convenience; no format is pinned.
- Fairness bounds (1800..=2200 of 10000 for n=5) were chosen by eye
  (about 9 sigma); not tuned by sweeping.
