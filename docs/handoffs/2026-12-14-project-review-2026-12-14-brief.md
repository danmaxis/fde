# General project review — brief

You are an independent reviewer. This worktree is the project at commit
`50f86f4` of branch `g07-integration`. Review it as it stands at that commit.

## Rules

- **Read-only.** Change no tracked file. Your only output is
  `REVIEW_REPORT.md` at the root of this worktree. Do not commit, push, or
  touch other worktrees.
- You may build and run tests. Before any build run `df -h
  /home/ai-debian/orca/workspaces` and `df -h /tmp`; the disks here fill up.
  Set `CARGO_TARGET_DIR` to a directory inside this worktree, and run
  `cargo clean` in it when you are done. Many runtime tests take minutes
  each (`crates/fde-runtime/tests/regime_lending.rs`,
  `regime_scenarios.rs`); pick what you run.
- Do not run any self-updater that the CLI offers.
- Send nothing about this project to outside services.

## What to read first

- `AGENTS.md` — binding rules of the project.
- `IMPLEMENTATION.md` and `FDE_Documentacao_v0.2/docs/` — the design.
- `docs/plans/2026-12-02-arrears-and-debt-recovery.md` — the governing plan
  of the current phase, with the user's decisions quoted verbatim.
- `docs/progress/stage2-ledger.md` — what was built round by round, with
  what was and was not seen failing first, unconfirmed choices and known
  gaps. The last entries (2026-12-14) are the most recent work.
- `docs/adendo-custodia-e-vida-na-prisao.md`,
  `docs/adendo-multiplas-faccoes-lealdade-e-tomadas.md`,
  `docs/world-execution-contract.md`, `docs/g07-live-protocol.md`,
  `docs/replay-recorded-file.md`.

## Planned work — do NOT report these as defects

These are decided, recorded in the plan, and scheduled. They are not built
at this commit on purpose. Mention one only if what exists would make it
hard or unsafe to build, or if the documents describe it as built.

1. **A13** (plan section "A13 — closing the gaps of A12 and of the jail"),
   in this order:
   - retaliation raises recorded hostility; a reported recruiter is
     punished; reporting raises the loyalty others see; hostility cools down;
   - the price a betrayed organization demands becomes a real debt on the
     ledger, collected by the organization's own members, never by a court;
   - terms for an organization without declared terms: the kind of
     organization sets what is allowed, the leader's character picks;
   - a weapon as a kind of smuggled contraband (worse harm, helps break
     out, harder term when found, can be taken or passed on);
   - rioters keep part of what they take;
   - the servitude world declares the allegiance rules, tuned so a 240-tick
     run shows each; a tunnel in the recorded run; several seeds showing
     every rule (today only seed 42 does, and through the server it shows no
     tunnel);
   - allegiance events saved in the recorded files and shown in the viewer,
     with a per-observer "who knows what" view.
2. **A11** (plan section "A11 — breakaways and takeovers"): splits, merging
   back, takeover paths, and what a secretly controlled organization does.
   Nothing reads `controller_of` yet.
3. Gaps the ledger already lists under "Known gaps" and "Findings of the
   workers still open". Do not repeat them; do say so if one is worse than
   the ledger states.

## What the review is for

A general review of the project as built. Rank findings by how much they
matter. Things worth your attention:

1. **Correctness of what is built**, most of all the recent work in
   `crates/fde-runtime/src/regime.rs`, `regime/allegiance.rs`, `prison.rs`,
   `scenario.rs`, and `crates/fde-core/src/world/` (founding, allegiance).
   Real bugs: wrong conservation of goods or money, state that can become
   invalid, a rule that cannot fire, a draw that is not deterministic,
   saved state that does not reload to the same hash.
2. **The binding rules of `AGENTS.md`**: core synchronous and deterministic
   with no environment; world policy in the host, invariants in core;
   scenario tuning validated and auditable, invariants never configurable;
   unknown / unsupported / unavailable / stale / known zero kept distinct;
   checked integer quantities and integer ticks; no wall time in canonical
   state; dependency boundaries.
3. **Tests**: assertions that prove less than their names claim; tests that
   would pass with the rule removed; tests weakened to pass. The ledger
   names tests that were not seen failing first and one existing assertion
   changed on 2026-12-14
   (`the_servitude_kind_has_a_court_that_orders_and_a_police_that_executes`
   now admits `parole:flight:` and `parole:escape:` cases) — judge whether
   that change keeps the test's claim.
4. **Documents against code**: where a document says something is built
   and it is not, or the reverse; where the plan's quoted decisions were
   implemented differently from what the user said.
5. **Structure and risk**: `regime.rs` and the lending test file are very
   large; say where this already causes errors or will, and what split
   would be safe. Performance: single tests take minutes.
6. **The server and viewer** (`crates/fde-server`, `lab/replay`): command
   admission and validation, the recorded-file export tests, the viewer's
   parsing and wording.

## The report

Write `REVIEW_REPORT.md` with:

- a short verdict;
- findings, most severe first, each with: file and line, what is wrong, a
  concrete case that shows it (inputs or state → wrong result), how you
  checked it (read only, or a command and its output), and how sure you are;
- a separate short list of things you looked at and found sound;
- a separate list of anything in "Planned work" you think will be hard or
  unsafe given the code as it is;
- the commands you ran and their results.

Separate what you verified by running from what you concluded by reading.
Do not pad: a finding you cannot show a case for goes in a short "suspicions"
list at the end.
