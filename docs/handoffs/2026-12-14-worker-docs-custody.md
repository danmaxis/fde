# Worker report — custody addendum (docs-custody-2026-12-14)

Base: `7144950 docs(arrears): record the breakaway and takeover addendum A11 as
answered on 2026-12-14`, worktree `.claude/worktrees/docs-custody`, branch
`docs-custody-2026-12-14`.

## Files changed

- `docs/adendo-custodia-e-vida-na-prisao.md` (new)
- `WORKER_REPORT.md` (new)

Nothing else was edited. No cargo build or test was run. Nothing was pushed.

## Sources read

- `docs/adendo-financiamento-instituicoes-regimes.md` (style, lines 1-110)
- `docs/plans/2026-12-02-arrears-and-debt-recovery.md`, lines 467-796 (all
  "Decisions of 2026-12-12/13/14" sections, "Fourth round — built 2026-12-13",
  A11 breakaways)
- `docs/progress/stage2-ledger.md`: A17 to A17e (lines 3641-3672, 3702-3718,
  3818-3833, 3924-3942, 3980-4000) and lines 4106-4441 (fourth, fifth and
  sixth rounds)
- `crates/fde-runtime/src/prison.rs` (whole file)
- `crates/fde-runtime/src/regime.rs`: `Conduct`, `Reckoning`, `Violence`,
  `GrudgeHarm`, `GoodConduct`, `Resistance`, `Misconduct`, `Escape`
  (215-375), `crowd`, `jail_turn`, `punish`, `opening_for`, `follow_through`
  (500-660), `class_of` (727-752), `has_grudge`, `breakout_harm` (790-897),
  `CustodyRecord` (915-990), `Pursuit`, `Flight` (1085-1130), `LeaderGate`
  (2128-2175), `hostage_free`, `aftermath`, parole and assault trials
  (5953-6480), `pursue` (6905-8052, read in parts: 6905-7010, 7060-7530,
  7560-7980, 8030-8052)
- `crates/fde-core/src/world/assault.rs` (1-110)
- `crates/fde-core/src/world/obligations.rs` (`Expire`, 480-500 and 1414-1432)

## Contradictions and inconsistencies found

All of these come from reading; none was confirmed by running code.

1. **Security class of somebody who fights.** `prison.rs:256` documents
   `SecurityClass::Normal` as "An incident, a find, a fight, solitary or work
   refused". In `regime.rs:727-735` (`class_of`) anybody with an assault on
   record as attacker is `High`, and a gang fight is recorded as an assault by
   the fighter (`regime.rs:7711-7726`), who is also the only one whose
   `fights` counter rises. So the fighter reads as `High`, and the `fights`
   branch at `regime.rs:739` appears unreachable for them. The plan
   (line 662-663) says "high for ... an attack". The addendum repeats the
   documented table and does not resolve this.
2. **Sources of a grudge.** The doc comment of `Violence` (`regime.rs:280-286`)
   names two sources (hostile organizations, the guard attacked them).
   `has_grudge` (`regime.rs:791-822`) has a third: hostility toward the guard
   at `Grudges.at`. The plan (lines 638-642) agrees with the function. The
   addendum follows the function.
3. **What disqualifies good conduct.** The ledger (A17b, lines 3706-3709) says
   a convict "who did not resist, misbehave or escape" is released earlier.
   The filter in `regime.rs:7116-7127` does not look at resistance
   (`evasions`) or at failed escape attempts (`failed`); it checks incidents,
   escapes, solitary, finds, fights and refused work. The parole hearing
   (`regime.rs:7841-7848`) does check `failed`. The addendum states what the
   code checks.
4. **A plan sentence the ledger cites that the plan does not contain.** The
   ledger (lines 4436-4438) says "the plan's 'leaving is possible after
   release, by character' is not built". The plan (lines 691-693) says only
   "membership real and lasting after release"; the cited words are not in the
   file.
5. **Who is asked for the ransom (wording).** Plan line 653 and ledger lines
   4272-4273 say the guard's organization; `prison.rs:225-226` and
   `regime.rs:6204-6221` say the jailer (the payment leaves an account of
   `Captive.jailer`). These are the same organization as long as a guard's
   main organization is the executor.
6. **Stale known gaps.** The fifth-round entry (ledger lines 4278-4280) lists
   "nobody joins one inside; the hostage's own character plays no part" as
   gaps; the sixth-round entries (4381-4441) build both. The ledger does not
   mark the earlier lines as superseded.

Not a contradiction, noted: `Hurt.severity` is `u8` (`prison.rs:26`) and
`AssaultHarm::Injure.severity` is `u16` (`assault.rs:17`); the runtime widens
it.

## Behaviour found in code that the plan and ledger do not state

- Nobody is taken hostage where the crowd injures or kills the guards, which
  includes every riot (`regime.rs:873`).
- An injury from a failed resistance is an assault by the officer on the
  prisoner (`regime.rs:8030-8042`), so it later counts as a grudge against
  that officer and as "attacked" for joining a gang.
- A gang fight puts the attacker in solitary where `for_misconduct` is
  declared (`regime.rs:7729`).

## Not verified

- No test or build was run, so every statement about tests passing or having
  been observed failing is the ledger's.
- Which event kind carries each act row (`regime_recovery` or
  `regime_offences`) was not traced; the addendum says "the regime's events
  the debts view reads".
- That the six items of section 18 are absent from the code rests on searches
  (no block, routine, workshop or smuggling types in `fde-runtime`; only
  `lab/replay/public/replay-lab.json` exists) and on the ledger having no
  entry for them.
- `pursue` was read in parts; lines 7010-7060 and 7530-7560 were not read.
- The servitude world's declared numbers were not read; the addendum quotes
  none.
- `FDE_Documentacao_v0.2/docs/06_justica_policia_conflitos.md` was not read;
  the addendum only refers to it.

## Decisions taken in writing

- User answers are quoted in English, verbatim from the plan, inside
  Portuguese text.
- Coordinator choices the ledger marks "not confirmed" are labelled "escolha
  da coordenação, não confirmada".
- The allegiance rules (several organizations) and A11 are referred to, not
  documented, as outside the brief.
