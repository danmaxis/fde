# Faction Dynamics Engine

FDE simulates the economy and society of people who belong to factions: what
they need, where they work, what they owe, whom they trust, who governs them
and what happens when somebody breaks a rule. It is a Rust workspace with a
browser viewer written in Vue.

The simulation is deterministic. The same world, seed and inputs give the same
events and the same state hash, so a run can be saved, resumed and replayed.
The core needs no game, map, network or user interface.

**Status (2026-12-17): under active development, not a release.** There is no
stable API. Development happens on the `g07-integration` branch; `master` holds
only what was merged through pull request #1.

## What works today

- **People:** needs, daily activities, beliefs, reputation, travel, households.
- **Economy:** stocks and accounts that are conserved, production, contracts,
  shipments, regional prices, wages, debts with interest, and lenders.
- **Institutions:** offices, succession, suspension and restoration, splits,
  mergers and newly founded organizations.
- **Justice:** cases, evidence, courts, custody and life inside a jail.
- **Debt recovery:** each world's regime table declares what happens to someone
  who does not pay, from garnishing to harsher measures.
- **Loyalty:** second and secret memberships, suspicion, recruiting, breakaways,
  coups, and leaders with lieutenants, an adviser and rivals inside.
- **Hosts:** a command line, a local HTTP server, and a viewer for live runs and
  recorded ones. An optional profiler never changes the result.

"Works" means the code exists and has tests. Acceptance of each gate is
recorded separately; see [Plans](#plans).

## Build and test

You need stable Rust (edition 2024) with rustfmt and Clippy, and Python 3. The
viewer also needs Node.js 22.12 or a later 22.x, 24.x, or 26 and up.

```sh
cargo build --release
cargo test --workspace
```

The full check runs formatting, Clippy with warnings denied, all workspace
tests, a core-only test build and an audit of the core's dependencies. It writes
a temporary file to `$TMPDIR`, which must exist (default `/tmp/opencode`):

```sh
TMPDIR=/tmp bash scripts/verify.sh
```

It takes long and does not cover the viewer or the Python scripts:

```sh
(cd lab/replay && npm ci && npm test && npm run build)
python3 -m unittest scripts.test_serve_replay scripts.test_profile_sim
```

## Run it

### Command line

```sh
cargo run --release -p fde-cli -- run \
  --laboratory-kind daily_life --ticks 48 --save /tmp/fde-save.json
cargo run --release -p fde-cli -- resume --snapshot /tmp/fde-save.json --ticks 24
```

The result is JSON on standard output. One batch is at most 240 ticks; use
`resume` to go further. Output files are never overwritten. `replay` re-runs an
exported input log, `verify-archive` checks archived events, and `--help` lists
every option.

### Live server with the viewer

Build the viewer first (see above). Then:

```sh
cargo run --release -p fde-server -- \
  --static-root lab/replay/dist --laboratory-kind daily_life
```

Open <http://127.0.0.1:4173/?mode=live>. The simulation starts paused. Without
`--static-root` the server offers only the API. Serving the viewer this way
works on Linux only.

The server has **no authentication** and listens on the local machine only by
default. Do not expose it to the Internet.

### Recorded worlds

Recorded runs need no simulation server:

```sh
python3 scripts/serve_replay.py
```

This serves `lab/replay/dist` on port 4173, the same default port as
`fde-server`; pass `--port` to change it. While working on the viewer, use
`npm run dev` in `lab/replay` instead.

| Address | Recorded world |
|---|---|
| `/` | The original scripted replay |
| `/?replay=lab` | A laboratory run |
| `/?replay=servitude` | Servitude for a debt is lawful |
| `/?replay=two-voices` | A leader hears two lieutenants of opposite character |
| `/?replay=one-at-the-table` | A leader looks for the one who betrays him |
| `/?replay=for-gain` | A leader runs his crew for money, and the court answers |
| `/?replay=factions` | A ring takes three organizations from inside, and a crew groups within a fourth |

The file format is described in
[docs/replay-recorded-file.md](docs/replay-recorded-file.md).

### World kinds

Both programs take `--laboratory-kind`. The viewer can also reset a live run to
another kind.

| Kind | What it adds |
|---|---|
| `standard` | The default laboratory |
| `fuel_shortage` | The same laboratory, short of fuel |
| `fde15` | Three connected factions with deliberate shortages |
| `daily_life` | Local food, work and services for those factions |
| `daily_life_planner` | Organizations that plan and order supplies |
| `daily_life_regional` | Prices and wages that differ by place |
| `daily_life_regional_flexible`, `daily_life_regional_resolute` | Two answers to an employer that cannot pay: defer wages, or rescue it first |
| `daily_life_circulation_flexible`, `daily_life_circulation_resolute` | The same two, where paid work pulls less as a wallet fills |
| `daily_life_lending_bank` | A bank that recovers debts through the court |
| `daily_life_lending_shark` | A loan shark that collects outside the law |
| `daily_life_lending_servitude` | Lawful servitude for debt; also declares the jail and loyalty rules |
| `daily_life_two_voices` | The "two voices" story world |
| `daily_life_one_at_the_table` | The "one at the table" story world |
| `daily_life_for_gain` | The "for gain" story world |
| `daily_life_factions` | Every way an organization is lost and won back: a rival with somebody inside an employer, the court and a small firm |

The first two story worlds need at least 16 people, `daily_life_for_gain` 17 and `daily_life_factions` 27; `fde15` and the other `daily_life` kinds
need at least 5. The default is 30.

## Layout

| Path | Contents |
|---|---|
| `crates/fde-types` | Shared IDs, checked quantities and value types |
| `crates/fde-core` | The deterministic domain: people, economy, institutions, justice |
| `crates/fde-runtime` | Tick pipeline, regime rules, scenarios, saves and replay |
| `crates/fde-environment-api` | Contracts for observing an outside environment |
| `crates/fde-environment` | Map and semantic addon, with a fake adapter for tests |
| `crates/fde-host` | Outside authority, adapter protocol, configuration controls, naming |
| `crates/fde-profiler` | Optional diagnostics, outside canonical state |
| `crates/fde-cli`, `crates/fde-server` | The command line and the local HTTP server |
| `lab/replay` | The viewer; recordings are in `lab/replay/public` |
| `scenarios` | Map fixtures and the pinned v1 output |
| `scripts` | Verification, profiling, seed search, replay serving, worktrees |
| `reports`, `research_notes` | A profiling run and background research |

## Documents

[docs/README.md](docs/README.md) is the full index. The main ones:

| Document | Use it for |
|---|---|
| [AGENTS.md](AGENTS.md) | Rules for anyone, person or agent, changing the code |
| [Debt and loyalty plan](docs/plans/2026-12-02-arrears-and-debt-recovery.md) | The plan in force; section A14 is the current work |
| [Stage 2 ledger](docs/progress/stage2-ledger.md) | What was built and tested; newest entries at the end |
| [World contract](docs/world-execution-contract.md), [live protocol](docs/g07-live-protocol.md) | Reference for the core World and the HTTP API |
| [Original specification](FDE_Documentacao_v0.2/README.md) | The v0.2 source documents, in Portuguese, kept unchanged |
| [IMPLEMENTATION.md](IMPLEMENTATION.md) | Gate table and early history (October 2026) |

## Known limits

- It is a laboratory, not a calibrated model. Most numbers are choices written
  into each world's assumptions, not measurements.
- No adapter for a real game exists. The adapter protocol is exercised with a
  fake one.
- In the servitude world, loyalty rules such as breakaways, coups and mergers
  are declared but were not seen to start in the seeds searched. The planned
  chain world is meant to show them.
- The current servitude recording and its test seeds each miss two lines of
  their coverage list. The complete seed search is the last step of the plan.
- Organizations do not construct new buildings.
- Some older documents record plans that were later changed. The index says
  which ones are history.

## Plans

### Done

- **Gates 11, 12, 13, 08 and 17 are accepted.** Gate 17 was accepted on
  2026-11-03 ([ledger](docs/progress/g17-ledger.md)).
- **Stage 2 so far:** travel, the organization planner, regional prices, regimes
  for insolvency, and bounded history. The circulation exit gate passed on
  2026-12-02 ([ledger](docs/progress/stage2-ledger.md)).
- **Debt recovery, custody and the first loyalty rules** are built and tested
  ([plan](docs/plans/2026-12-02-arrears-and-debt-recovery.md)).
- **A14, steps 0 to 4**, with the additions 3b to 3h and both story worlds, are
  built and verified. Step 4 settles who is beside whom, who goes first, and
  which secret members know each other.

### Under way

From section A14 of the
[plan](docs/plans/2026-12-02-arrears-and-debt-recovery.md):

- A world about a leader who runs his crew for gain is built and verified.
- **Step 5** (suspicion that recovers, protected people, thresholds by
  organization) is built and verified.
- **Step 6** (a court limited by its staff able to investigate) is built and
  verified.
- **Step 7, first part** (a meeting and a delivery count as word from one's
  organization) is built and verified.
- **Step 8, first version** (a world that shows how organizations are lost and
  won back) is built and verified.
- **Step 7, second part** (a controlled organization hires and buys from its
  controller first) is built and verified.
- **Step 7, third part** (a controlled police keeps its controller's faults
  from the court and does not take those found guilty) is built and verified.
- **Step 7, fourth part** (an inner group tied to a hidden organization, where
  an organization may only group within) is built and verified.
- **Step 8, final world** (the factions world declares the rest of step 7 and
  has its recording) is built and verified.

- **Step 8, the seed search:** 3,200 seeds of the servitude world were
  searched and none shows every rule in one run. Its tests use five seeds
  instead: each shows nearly all, and any two rules show together in one of
  them.
- The server's map places everybody where the world says they live, so a
  run through the server is the run the runtime's tests read.

### Planned

The A14 plan is built. Nothing of it remains.

Further out:

- [Creating factions](docs/plans/2026-12-03-faction-creation.md): part of it now
  exists through the loyalty rules; the rest waits.
- [Construction](docs/plans/2026-10-30-stage2-construction-packet.md): a design
  only.
- [Simultaneous ticks](docs/decisions/0003-simul-tick.md) and an
  [unsealed exploratory mode](docs/decisions/0004-unsealed-mode.md): proposed.

### Open questions

- **Gate 07** was accepted by the user on 2026-12-18
  ([ledger](docs/progress/g07-ledger.md)).
- **The v1 freeze:** there is none (user, 2026-12-18).
  [ADR-0006](docs/decisions/0006-v1-freeze-policy.md) stays a proposal. The
  pinned-output check still runs as a guard against unintended change; it
  promises no compatibility.
- **Faction creation** has [open design points](docs/plans/2026-12-03-faction-creation.md#open-points-for-the-design).

## Licence

No licence has been chosen for this repository, so none is granted. The
licensing text in the original specification is a proposal only.
