# Daily-life Stage 1 acceptance candidate

Status: final workspace verification and the explicit 1,000-tick characterization
are still running. This is a candidate, not a v1 freeze or Stage 2 completion.

Semantic source: `14fdb41420e9ae32525dab14a01887e3b4865d63`
(core correction `9a42f47`, runtime `8ba2e9b`, UI `69b9233`). Later changes
add verification/report artifacts; the daily-life browser hash check is `7ba6841`.
Approved scope: [daily-life recovery plan](../plans/2026-10-29-daily-life-recovery.md).

## Resulting behavior

All populated connected sites have physically local food and paid work. The
canonical market account remains 2; person, escrow and travel-wallet identities
are stable. Appended local accounts receive redistributed finite opening stocks.
The connected scarcity fixture retains its fuel/parts shortage and host dispatch.

The opt-in `daily_life` profile has explicit three-site shelter, comfort and
recreation services. Services validate facility ownership/location/role, finite
per-service and shared facility capacity, staff availability and ordered quota
use. The profile declares self-service with zero required staff. All six needs
decay normally. Connected job value is declared as 5,000 so paid work competes
with free relief; it is persisted in the scenario and rule history.

Headless DailyLife creates deterministic logical sites when no host space is
provided. CLI, server reset and UI accept the exact `daily_life` spelling. Fuel
60,000 and parts 120,000 cover scheduled production/maintenance through 240 ticks;
these are finite stocks, with no refill or autonomous delivery.

Service interruption preserves the agreed intent and releases physical claims.
Authoritative staff status and participant relocation interrupt dependent work;
voluntary travel refuses occupied staff. Explicit cancellation clears suspended
work without benefits and permits another feasible action. Resume consumes quota,
and save ingress replays quota, original intent and physical-service invariants.
Authorized merges/splits interrupt only the affected service facilities; failed
authorization rolls back. Earlier rule revisions obey the same physical contract.

The live activity panel counts full canonical settlement receipts, displays all
six needs and current/pending/suspended/journey evidence, distinguishes missing
evidence from zero, ages decisions, and labels historical shortages and actual
host-dispatched deliveries. Map navigation and pagination remain read-only.

## Changed implementation files

- Core: `crates/fde-core/src/people.rs`, `world.rs`, and
  `world/{actions,legal,lifecycle,movement,operations,rules,services,split}.rs`;
  `tests/world_services.rs` and `tests/world_service_split.rs`.
- Runtime: `crates/fde-runtime/src/scenario.rs`;
  `tests/{connected_laboratory,daily_life,daily_life_characterization,kind_reset}.rs`.
- Host: `crates/fde-cli/src/main.rs`, CLI tests;
  `crates/fde-server/src/{main,runtime_backend}.rs`, host-control tests.
- Viewer: `lab/replay/src/model/{activity,hostCommands,liveClient}.ts`, activity
  and command tests, `components/ActivityPanel.vue` and its tests,
  `components/LiveSimulation.vue`, `scripts/daily-life-smoke.cjs`, package script.
- Protocol and evidence: `docs/g07-live-protocol.md`, approved plan, progress
  ledger, and the worker/coordinator reports linked below. Original source
  documentation, root manifests and AGENTS.md were not changed by this work.

## Test-first evidence

| Trigger | Observed RED | GREEN / correction |
|---|---|---|
| Daily-life CLI and server reset | Unsupported CLI kind; HTTP400 INVALID_JSON instead of200 | Both focused host tests pass |
| Missing daily-life restorative services | Safety reached0; restorative action6 absent | Services declared and 240-tick all-needs acceptance passes |
| Headless DailyLife(None) | No deterministic logical space/services | Default three-site declarations; focused test passes |
| Paid work crowded out by relief | Actor1 had no Work settlement in24ticks at value250 | All30 settle paid work at value5000, daily and connected scarcity |
| Service interruption/cancellation | Missing cancellation API; relocation rejected; resumes bypassed quota | Audited cancel, dependency interruption and quota replay tests pass |
| Nonphysical service declaration and funded active-service split | 0passed/2failed on pre-fix core; split returned InvalidReservation | Both composed regressions pass after d77ea9d |
| Earlier nonphysical service rule revision | Forged historical configuration was accepted, 0passed/1failed | Historical rules apply the invariant; regression passes |
| Same-tick cancellation | A second admission reused original intent identity | Same-tick guard and duplicate-admission ingress validation pass |

Exact commands/logs and failed worker checkpoint disposition are in
[runtime report](2026-10-29-worker-daily-life-runtime.md),
[service implementation](2026-10-29-worker-daily-life-services-core.md),
[independent findings](2026-10-29-worker-daily-life-services-review.md), and
[service corrections](2026-10-29-worker-daily-life-service-review-fixes.md).
No assertions were removed to obtain a pass. Two test-only strict Clippy warnings
were corrected with equivalent assertions/borrowing.

## Verification

- Corrected-revision release daily-life suite: **6passed**, including all30
  actors' food and paid work and all six needs positive at every tick through240;
  test harness150.50s. `/tmp/fde-daily-final-release-240.log`.
- Independent final review at14fdb41: **41passed** (27services,3composed split,
  11rules-history); no reproducible blocker. See
  [acceptance review](2026-10-29-worker-daily-life-final-acceptance.md).
- Earlier broad core baseline at12b641d: **911passed**, zero failures; superseded
  by the still-running final broad verification for acceptance purposes.
- Viewer source at69b9233: **340passed**, typecheck and scratch build pass.
- Daily-life real browser at24ticks/30people: **586settlements**, including
  **127Work**, all eight action kinds; CLI/server canonical hash equality;
  pagination and map navigation submit no mutations; no page errors.
- Connected scarcity browser: confirmed one arrival, conservative remote
  dispatch/delivery and resupply production. Succession story browser: commander
  restored and temporary deputy service ended. Live-map browser: CLI hash
  equality, canvas, resize101 and reset identity; no page errors.
- Final format/strict Clippy/workspace/core-only/dependency-boundary verification:
  **PENDING**, `/tmp/fde-daily-final-verify.log`.
- Explicit release 1,000-tick characterization: **PENDING**,
  `/tmp/fde-daily-1000-characterization.log`.

The long-run executable uses core12b641d and the same final runtime8ba2e9b.
Later generic fixes concern cancellation, resume, staff, movement, split and
invalid declarations; this profile uses immediate physical self-service and no
such inputs. The characterization is attributed to that executable, rather than
misrepresented as a rerun of every later generic correction. Corrected-revision
240-tick and broad verification are separate gates.

## Preview and remaining scope

Updated preview: <http://100.118.107.55:4174/?mode=live>, initially paused at0,
daily_life seed1517/population30, coordinator shell session51629. The original
port4173 session at85 and its static root remain intact. Both retain their own
state; neither is silently reset by verification.

The 1,000-tick run has reached900. Its satiety minimum fell to26by500 and0by600;
the other five minima remain Comfort37, Energy32, Safety38, Sociability34,
Wellbeing38. This is finite-horizon characterization, not indefinite sustainable
operation. Final stock/funding and blocked outcomes will be recorded when it ends.

Stage 2 remains after G17 and before simultaneous ticks: autonomous outward and
return travel, conserved travel purse, organizational replenishment and funded
functional construction. No automatic recovery, dispatch or construction is
claimed in this acceptance.

Nothing is pushed or frozen. The
[handoff](2026-10-28-coordinator-handoff-to-codex.md) explicitly requires:
**"Ask the user before any v1 byte-for-byte freeze."** Complete the remaining
verification and characterization, then request that approval against this
reviewable candidate before proceeding through G17 into Stage 2.
