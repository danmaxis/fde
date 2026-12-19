# Documentation index

Updated 2026-12-17. Where documents disagree, trust the code first, then the
newest ledger entry. A document being listed here does not mean that what it
describes was accepted.

## Current

| Document | What it is |
|---|---|
| [simul-tick plan](plans/2026-12-19-simul-tick.md) | The plan in force, with the user's decisions word for word and the order of work as a graph |
| [simul-tick ledger](progress/simul-tick-ledger.md) | What of that plan is built and verified |
| [simul-tick contracts](simul-tick-contract.md) | Draft, not approved: the frame of the tick, claims, arbitration and the drawn order, with the decisions asked of the user |
| [Research](research/README.md) | Background reports the plan uses |
| [Debt recovery and loyalty plan](plans/2026-12-02-arrears-and-debt-recovery.md) | Built and verified (section A14). The user's decisions word for word |
| [Stage 2 ledger](progress/stage2-ledger.md) | What was built, tested and left open. Very long: read from the end |
| [World execution contract](world-execution-contract.md) | What the core World guarantees and its operations |
| [Live protocol](g07-live-protocol.md) | The HTTP API. Dated notes add to or replace earlier text |
| [Recorded replay file](replay-recorded-file.md) | The recordings the viewer loads. The latest dated section wins |
| [Laboratory tiles](laboratory-tiles.md) | Generated maps and the supported Tiled subset |
| [Character naming](character-naming.md) | Name generation and its limits |
| [Domain acceptance](domain-acceptance.md) | Requirements checklist, not a claim of what is built |

## Addenda to the specification (Portuguese)

Each one states which parts are implemented and which are proposals, as of the
date it was written.

- [Custody and life in prison](adendo-custodia-e-vida-na-prisao.md)
- [Several factions, loyalty and takeovers](adendo-multiplas-faccoes-lealdade-e-tomadas.md).
  Its Part B says nothing of it is built; much of it has been since, see the
  Stage 2 ledger from 2026-12-15.
- [Funding, institutions and regimes](adendo-financiamento-instituicoes-regimes.md)

## Decisions

| ADR | Status in the file |
|---|---|
| [0001 Core, host and environment](decisions/0001-core-host-environment.md) | Accepted for implementation |
| [0002 Integer compatibility](decisions/0002-integer-compatibility.md) | Accepted |
| [0003 Simultaneous ticks](decisions/0003-simul-tick.md) | Being built under the simul-tick plan, which overrides it where they disagree |
| [0004 Unsealed mode](decisions/0004-unsealed-mode.md) | Proposed |
| [0005 Judicial phase](decisions/0005-v1-judicial-phase.md) | Accepted |
| [0006 v1 freeze](decisions/0006-v1-freeze-policy.md) | Proposed, not in force: the user decided on 2026-12-18 not to freeze. The gate 07 ledger's entry that says a freeze was carried out is superseded by its last entry |
| [0007 Core history checkpoints](decisions/0007-core-history-checkpoints.md) | Approved |

## Plans not started or only partly built

- [Creating factions](plans/2026-12-03-faction-creation.md). It says "no code
  yet"; founding and breakaways have since been built with the loyalty rules.
- [Construction](plans/2026-10-30-stage2-construction-packet.md), a design only.

## History

Evidence of their own time. Do not read them as the current state.

- Gate ledgers: [G08](progress/g08-ledger.md), [G07](progress/g07-ledger.md),
  [G17](progress/g17-ledger.md). Newer entries may sit above or below older ones.
- [Early progress](progress/plan.md), [daily life](progress/daily-life-ledger.md)
  and [Stage 2 preparation](progress/2026-10-30-stage2-preparation.md).
- The other dated files in `plans/`, the work packets in `tasks/`, and the worker
  and review reports in `handoffs/`.
- [IMPLEMENTATION.md](../IMPLEMENTATION.md): the gate table and early evidence.
