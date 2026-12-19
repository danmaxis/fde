# Plan: simul-tick (2026-12-19)

Two new ways to run a tick, beside the one that exists:

- `shuffled`: the present loop, in an order drawn each tick.
- `simul`: everybody decides on the state the tick began with, core arbitrates
  what is contested, and one writer applies the result.

This plan replaces the order of work in
[ADR-0003](../decisions/0003-simul-tick.md) and in section 4 of
[the plan of 2026-10-28](2026-10-28-g07-g17-simul-tick.md). Where they
disagree with the answers below, the answers win. Branch `simul-tick`, from
`master` at `d454cbd`. Ledger: [`simul-tick-ledger.md`](../progress/simul-tick-ledger.md).

## What it rests on

- Research of 2026-12-19, in [`docs/research/`](../research/): Paradox games,
  colony simulations, and the academic literature. Background, not authority;
  each report marks what is inference.
- An independent review of the first plan by Codex (GPT-6.2-Astra):
  [`2026-12-19-review-simul-tick-plan-codex-astra.md`](../handoffs/2026-12-19-review-simul-tick-plan-codex-astra.md).
  Its verdict was to rework before building. This plan is the rework.

What the review changed:

- **The tick's boundary.** Before the decisions the tick has already advanced
  the clock, applied commands, landed shipments and run maintenance,
  production, contracts, the planner, prices and the regime. The frozen state
  must hold for the whole tick, not for the decision loop.
- **Drawing the order changes no winner today.** Core requires ascending IDs
  and evaluates each actor on the writes of the one before. `shuffled` needs a
  change in core.
- **An action claims several things at once.** Winning one and losing another
  is not an admission. Fallback decides whole bundles.
- **The regime's families are units of delivery, not of timing.** They are
  designed together and delivered one at a time.
- **Writing `sequential` into old worlds would change their bytes.** The
  sequential mode is never written.
- **Acceptance needs numbers.**

## The user's answers (2026-12-19), verbatim

Asked as questions with options; the option chosen is quoted.

| Question | Answer |
|---|---|
| Two stages or straight to simultaneous | "Vamos fazer as duas e testando em populações de proporções diferentes em escala logarítmica (Acho que até 10000 está bom)" |
| How the pipeline is named | "Campo novo `pipeline`" |
| What is guaranteed for the sequential mode | "Nada muda um byte" |
| Which parts of the tick change | "Tudo, inclusive o regime" |
| Default arbitration | "Por tipo de recurso" |
| Fallback | "Admissões provisórias", then, when the review showed it cannot hold within bounded rounds: "Exato com teto de segurança"; replaced on 2026-12-19 by "Passada única" ([contracts](../simul-tick-contract.md), Decision 6) |
| Population sizes | "30, 100, 300, 1.000, 3.000, 10.000" |
| Herding | "Medir primeiro, decidir depois" |
| Order of the regime | "Depois das decisões, por família" |
| Story worlds | "Ficam sequenciais; um mundo novo" |
| Parallelism | "No fim, de qualquer forma" |
| Default once accepted | "Simultâneo vira padrão" |
| Where the draw applies in `shuffled` | "Dentro de cada faixa" |
| How the contracts are delivered | "Juntos, revisados pelo Codex" |
| What starts first | "Queria que montasse um DAG geral da implementação identificando as oportunidades de desenvolvimento em paralelo com subagentes e etapas de validação por você e o Astra" |
| Workers, reviewer, limit, pushes | "Coloca alguns workers com deepseek, sonnet 5.5 e amazon ergo. Isso troca as validações pro astra 6.3 também. Sobre o limite, pode ser como comentou. Pode fazer commits e pushes após etapas de validação" |

What these mean, in words:

- **Pipeline field.** `pipeline` is `sequential`, `shuffled` or `simul`, apart
  from the existing `pipeline_version` numbers. Absent means `sequential`.
- **Bytes.** In sequential mode every test, recording and the pinned-output
  check pass unchanged.
- **Arbitration by kind of resource.** Precedence of the world, given by the
  host, where there is one; shares for divisible goods; a draw for a single
  place with no precedence. The four rules of the ADR stay configurable.
- **Fallback.** An exact resolver: nobody of higher priority loses to somebody
  of lower. A high, declared ceiling of rounds guards it; a tick that reaches
  the ceiling records a visible event and applies the narrower guarantee
  (only the alternatives examined) for that tick.
- **Shuffled.** The precedence that exists stays (those bound to an employer
  first; hiring queues as they are). The draw replaces the ID only within a
  tier.
- **Measurement limit.** 30 minutes of wall time and 24 ticks per size. A size
  that does not fit is recorded as not fitting.
- **Default.** New worlds use `simul` once the gate is accepted. Existing
  worlds, constructors and reset stay as they are.
- **Pushes.** Commit and push after each validation stage.

## The work, as a graph

Who does a node: **C** the coordinator, in series on the branch; **W** a
worker in its own worktree, with a brief and a report; **R** a read-only
reader; **Astra** the independent review by Codex (GPT-6.3-Astra); **User**.
A node starts when all it depends on is accepted. Nodes that change core's
contract stay with the coordinator.

### Wave 0: preparation (in parallel)

| Node | Who | What |
|---|---|---|
| M0 | W | Baseline: the present pipeline at the six sizes, release, with limits set before |
| D0 | C | Research, review, this plan and the ledger into the repository |
| I0 | R ×4 | Inventory of the regime, one reader a family: what each rule reads and writes, what must hold together, what may pass to the next tick |
| C0 | C | The `pipeline` field, compatible: absent is sequential, sequential is never written |
| R0 | W | The indexed draw: a pure function in core, with its test vectors |

### Wave 1: contracts (documents)

| Node | Who | Needs | What |
|---|---|---|---|
| K1 | C | I0 | The tick's frame: N, frozen inputs, earlier claims, invalidations, one publication of N+1 |
| K2 | C | I0 | The table of claims: each resource reserved today, its identity, whether it divides, where priority comes from |
| K3 | C | K2 | Arbitration of bundles: the exact resolver, the ceiling and its event |
| K4 | C | I0 | The tiers of precedence that exist, for `shuffled` |
| V1 | Astra, User | K1–K4 | Astra reviews, the coordinator corrects, the user approves. Nothing below starts before |

### Wave 2: the drawn order (beside wave 3)

| Node | Who | Needs | What |
|---|---|---|---|
| S1 | C | V1, C0, R0 | A path in core for a batch in a given order |
| S2 | C | S1 | `shuffled` in the runtime |
| S3 | W | S2 | Fairness: 30 equal people, one place, 4,096 seeds, five standard deviations a person, a fixed-order control, starvation over many ticks |
| V2 | C, Astra | S1–S3 | Full verification; review of the change |

### Wave 3: core of the simultaneous tick (in series)

| Node | Who | Needs | What |
|---|---|---|---|
| P1 | C | V1 | Complete ranked alternatives (only the winner is kept today) |
| P2 | C | P1 | The claims of each alternative |
| P3 | C | P2 | An executor bound to the frame: validates the plan without scoring again |
| A1 | W | V1, R0 | The four arbitration rules, pure functions (beside P1–P3) |
| A2 | C | A1, P2 | The resolver of bundles, with its ceiling |
| V3 | C, Astra | P1–A2 | Full verification; review of all of core against the contracts |

### Wave 4: simultaneous decisions

| Node | Who | Needs | What |
|---|---|---|---|
| T1 | C | V3, C0 | `simul` for decisions, in test worlds only; events of proposal and arbitration; a hash a phase |
| T2 | W | T1 | Worlds of scarcity: two shops and two employers that replace each other |
| T3 | W | T2 | Herding measured in the three modes |
| T4 | W | T1 | Diagnosis: save and reload each tick; reversed and shuffled evaluation |
| V4 | C, User | T1–T4 | Full verification; the user reads the numbers and decides on a damper |

### Wave 5: the regime, a family at a time

G1 prices, planner and travel; G2 employers, lenders and collection; G3 court
and prison; G4 loyalty. Each needs the one before and V4. For each: a worker
writes the cross-family tests the inventory asked for while the family before
is being done; the coordinator changes the rules; full verification; Astra
reviews the change. Families are enabled together only when their
cross-family tests pass. V5: Astra reviews the whole regime under `simul`.

### Wave 6: delivery (three branches in parallel)

| Node | Who | Needs | What |
|---|---|---|---|
| Y1 | C | V5 | Rayon outside core, proposals only; bytes equal to the serial reference at 1, 2 and 8 threads. Edits the root manifest and lockfile, on the user's word at that time |
| U1 | W | V5 | CLI and server: the pipeline chosen at creation and reset; `simul` the default of new worlds only |
| U2 | W | V5 | Viewer: proposal and arbitration; a recording of the world of scarcity |
| M1 | W | Y1 | Final measurement: six sizes, three modes, 1, 2 and 8 threads |
| V6 | Astra, C, User | all | Acceptance review; full verification; ledger and gate table; the user accepts |

The path that cannot be done in parallel: I0, K1–K3, V1, P1, P2, P3, A2, V3,
T1, V4, G1, G2, G3, G4, V5, Y1, V6.

### Beside the waves: time and memory (asked on 2026-12-19)

The user asked for an investigation of time and memory "sem perder
features"; it is
`docs/handoffs/2026-12-19-investigation-time-and-memory.md`. Asked whether to
do its first three changes now beside `shuffled` and leave the fourth and
fifth for after a memory profile, the user answered: "Sim, a 4 e 5 poderiam
ganhar um estágio exclusivo feito por um subagente Opus 5.5".

Every change keeps saved bytes, hashes, events and recordings as they are.
The one that would not (a rolling digest of history) is not in this work.

| Node | Who | Needs | What |
|---|---|---|---|
| O1 | W | C0 | A historical binding found by binary search |
| O2 | W | C0 | Ledger totals reconciled by the range of each account |
| O3 | W | C0 | The state hashed without a second JSON tree |
| VO1 | C | O1–O3 | Review, merge, full verification, the sizes measured again |
| O4 | Opus 5.5 | VO1 | A stage of its own: a memory profile first; then a batch that keeps only what was asked |
| O5 | Opus 5.5 | O4 | Only the accounts touched are copied when actions progress |
| VO2 | C, Astra | O4, O5 | Review, full verification, the sizes measured again, 10,000 tried |

## Rules of work

- A failing test first, seen failing. A commit a node, after full
  verification. No test weakened.
- Workers: a mix of DeepSeek V4.1 Flash, Claude Sonnet 5.5 and Amazon Ergo,
  one worktree and one session a task, a report saved to `docs/handoffs/`.
- A large test that was not run is recorded as a gap, never as a pass.

## Raised at their time

- The value of the fallback ceiling, with contract K3.
- What each family of the regime leaves to the next tick, with V1.
- Whether the host's precedence may evict a claim confirmed in an earlier
  tick: a new rule, asked before it is built.
- The damper for herding, with the numbers of V4.
