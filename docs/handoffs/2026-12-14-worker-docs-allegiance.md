# WORKER_REPORT — docs-allegiance

Worktree `/home/ai-debian/projects/fde/.claude/worktrees/docs-allegiance`,
branch `docs-allegiance-2026-12-14`, based on `7144950`.

A first attempt stopped without writing anything: the worktree originally
assigned was on `ea569c2` (master), where the sources did not exist. The
coordinator redirected the task here.

## Files changed

- `docs/adendo-multiplas-faccoes-lealdade-e-tomadas.md` (new)
- `WORKER_REPORT.md` (new)

Nothing else was edited. No cargo build or test was run. Nothing was pushed.

## Sources read

- `docs/adendo-financiamento-instituicoes-regimes.md` (style; first 90 lines,
  outline and closing sections)
- `docs/plans/2026-12-02-arrears-and-debt-recovery.md` lines 675-797
- `docs/progress/stage2-ledger.md` lines 4322-4441
- `FDE_Documentacao_v0.2/docs/04_faccoes_governanca_ciclo_de_vida.md` (whole)
- `FDE_Documentacao_v0.2/docs/03_npcs_necessidades_autonomia.md` (most; a
  middle part of §§ 5-8 was truncated in my reading)
- `crates/fde-core/src/people.rs` lines 108-182
- `crates/fde-core/src/world/allegiance.rs` (whole)
- `crates/fde-core/src/world/founding.rs` (whole)
- `crates/fde-runtime/src/regime/allegiance.rs` (whole)
- `crates/fde-runtime/src/prison.rs`: `HostageOwn`, `Turned`, `Insiders`,
  `Expulsion`, `GangJoin`, `GangForm`
- `crates/fde-runtime/src/regime.rs`: call sites only (2850-2853, 6060-6100,
  6271-6309, 6980-6988, 7359-7368, 7630-7700), `LeaderGate`, `roll`
- `crates/fde-core/src/institutions.rs`: `InternalGroup`,
  `InternalGroupRequest`, `create_internal_group`, `LifecycleMode`,
  `Organization` fields; only the signatures of `split`, `merge`, `form`,
  `dissolve`

## Contradictions between plan, ledger and code

1. **Controller: "secretly" is not checked.** Plan line 749 says office
   holders "secretly belong to another organization". Code
   `crates/fde-core/src/world/allegiance.rs:259-260` counts any membership
   under way with higher loyalty, open or secret. The ledger (4352-4354) does
   not mention secrecy either, so ledger and code agree against the plan.
2. **"Character says who acts on it" is not applied to defection.** Plan
   lines 730-731. In `crates/fde-runtime/src/regime/allegiance.rs:365-370`
   the change of main organization depends only on `defect_margin`; there is
   no character gate. Only `Silence.who` (269-274) reads character. The jail
   insider (`insider`, 157-169) also has no character gate.
3. **"Hostile organizations never may" share an open member, but nothing
   prevents it.** Doc comment at `regime/allegiance.rs:12-14`. Core
   `affiliate` (`world/allegiance.rs:65-97`) does not check pairs, and the
   runtime only expels afterwards and only when `expels` is true (line 333).
   With `expels: false`, forbidden pairs and hostility have no effect. The
   user's "Hostile organizations expel" (plan 717-718) is therefore
   conditional on a flag.
4. **Only the main organization expels.** `regime/allegiance.rs:332-336`
   checks `forbids(main, other)` and makes the person leave `main`. The other
   organization never reacts. Plan and ledger read as if either side would.
5. **"Offices need main membership" is not a rule.** The user chose it (plan
   717); the ledger (4355-4357) admits it is only a consequence of offices
   going with member rows. No check or test names it.
6. **Two items are called A11 in the plan.** Line 301 ("lawful servitude") and
   line 754 ("breakaways and takeovers"). The top commit message uses "A11"
   for the second.
7. **Founding ignores the lifecycle policy.** FDE-04 § 10 requires a `fixed`
   configuration to reject autonomous creation of a faction.
   `crates/fde-core/src/world/founding.rs:52-125` checks no world or
   organization policy; `create_internal_group`
   (`crates/fde-core/src/institutions.rs:1524`) does check
   `LifecycleMode::Fixed`. Not a plan/ledger contradiction, but a mismatch
   with the original documentation that A11 will hit at once.
8. **Stale observer views after a change of main.** `Relations.seen` is
   documented as the view of loyalty to the main organization
   (`people.rs:132-135`), but the defection path
   (`regime/allegiance.rs:374-401`) does not clear it. Not recorded as a gap
   in the ledger.
9. **Knowers outside the main organization do nothing.**
   `regime/allegiance.rs:264-267` skips them for both reporting and
   silencing. The plan's reading (735-737) says "a living member who knows",
   which is consistent, but the ledger's gap list does not mention that the
   secret organization's own members are never in `known_to`.

Smaller points documented in the addendum: `controller_of` gives one vote per
office with no weight; a holder with two stronger memberships counts for both
and the lower id wins (`world/allegiance.rs:256-268`); the only caller of
`suspect` is the blind search in jail (`regime.rs:7367`); the suspicion never
recovers.

## Design risks in Part B

Determinism

- Several causes can name overlapping groups in one tick, and two inner groups
  can target one organization. Without a declared order and tie-break, results
  depend on iteration order. Listed as open question P8.
- The existing draws use small fixed salts (20 + knower id, 21 + subject id).
  Adding recruitment, capture and coup draws needs a salt scheme that cannot
  collide; today's is ad hoc.
- A drift rule that lowers loyalty every period is order-sensitive against the
  defection and breakaway checks of the same tick.

Core/host boundary

- Distance from leadership tempts a geometry computation in core. Core must
  stay without maps; the addendum proposes canonical location facts or host
  observations only.
- `controller_of` is a core query whose criterion (majority of office holders)
  is policy. If rules start reading it, that policy is hard-coded in core.
  Either the criterion moves to the host or it becomes validated
  configuration.
- An inner group as an ordinary organization contradicts an `internal_only`
  world; `InternalGroup` has no loyalty, secrecy or knowers, and
  `controller_of` cannot see it (P3).
- Who leads, who follows and protected characters are host policy by
  AGENTS.md; A11 must not let core choose them.

Invariants

- Leaked money and goods must be real, conserved transfers; a "leak rate"
  applied to a balance would create or destroy stock.
- "Destroyed" records must not delete canonical history, or replay and audit
  break. It has to be a state on the record.
- Office capture must not bypass eligibility, the single-titular rule or the
  suspension rule that preserves the titular assignment.
- Shared-low-loyalty reads a private fact. If it has visible effects without
  recorded conduct, characters get knowledge they could not have (FDE-04 § 6).
- A coup tried by the court it tried to overthrow, or by captured judges, is a
  loop with no decided answer (P2).
- Half of the breakaway causes depend on something moving true loyalty, which
  does not exist yet; building A11 first would produce rules that never fire.

## What I could not verify

- Nothing was compiled or run; every statement about behaviour comes from
  reading the code at `7144950`.
- The preconditions of `split`, `merge`, `form` and `dissolve` were not read
  line by line.
- Whether riot damage to court records and A10 (lost credit records) are
  built; the addendum says so.
- The full text of `regime.rs` around the hostage and gang rules beyond the
  call sites listed; the scenario files that declare an `Allegiance` table;
  the tests named in the ledger.
- The middle of FDE-03 (§§ 5-8) was truncated in my reading.
- The rest of the plan and ledger outside the cited ranges, so a later or
  earlier entry could qualify something here.
- The user's verbatim item 4 of the second round names factions of a
  commercial game. Following the brief, the addendum quotes only the parts of
  it without those names; the full sentence is in the plan at lines 718-725.
