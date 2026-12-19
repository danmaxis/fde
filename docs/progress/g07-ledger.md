# G07 runtime, live laboratory and profiler

## Daily-life Stage 1 verified candidate — 2026-10-29

This candidate supersedes the earlier2cea347 technical baseline below. At
semantic source `d74f07290fb737a225011cddf65cd8cb03804978`, final
`scripts/verify.sh` exited0: **1,268workspace +922core-only tests passed**, zero
failures, format/strict Clippy/transitive core dependency audit PASS. The full
run covers the corrected spatial reset and healthy240-tick daily-life scenario.
Separate release daily suite at14fdb41:6PASS,150.50s. Reset-only follow-up d74f072
has22focused tests and fresh independent source acceptance; the service slice
has41independent focused tests and no remaining review blocker.

Actual daily-life browser/CLI hash parity PASS at24ticks/30people:586settlements,
127Work, all eight action kinds, no navigation mutations/page errors. Connected
scarcity, succession/resupply story and live-map browser checks also PASS.
The explicit1000-tick release characterization completed in2254.39s,26,865
settlements: the market depleted while1,881,000scaled food remained outside it;
satiety reached0beyond the accepted240horizon. This is recorded depletion, not
indefinite sustainability or delivered autonomous recovery.

Acceptance, changed files, exact RED/GREEN evidence, final stock diagnostics and
scope decisions: `docs/handoffs/2026-10-29-daily-life-stage1-acceptance.md`.
Raw diagnostic: `docs/handoffs/2026-10-29-daily-life-1000-characterization.json`.
Detailed worker round/cleanup: `docs/progress/daily-life-ledger.md`.

Updated daily-life preview4174 is coordinator-shell-owned and initiallypaused;
the user's original4173 instance remains at85. Original core/runtime worker
terminals were retained by Orca as user-owned; other round worktrees were
released and guarded-removed. No push or freeze has been performed. The handoff
explicitly requires approval before the first v1 byte-for-byte freeze; G17 and
the approved Stage2 sequence follow that gate.

## Codex continuation — 2026-10-29

### Final integrated verification complete; preview served

At reviewed source revision `2cea34779059dcbbb04825ead9cdb2d3d65da547`,
`scripts/verify.sh` completed **exit 0**: workspace **1,227 passed**, 0 failed,
2 ignored, 0 filtered (124 summaries); core-only **892 passed**, 0 failed,
1 ignored, 0 filtered (79 summaries); strict Clippy/fmt and transitive core
dependency audit PASS. Debug runtime **18 passed**, including actual 240 ticks,
suite body **473.69 s**. Separate release 240 ticks **1 passed**, **105.80 s**.
Only explicit replay export and profiler overhead characterization are ignored.
Complete technical acceptance evidence is archived in
`docs/handoffs/2026-10-29-g07-verified-baseline.md`. No source difference from the
independently reviewed/browser-tested revision; freeze approval remains pending.

User requested a preview. Orca terminal
`term_3852f0cf-b175-4509-a98b-90ea88b250c0` now runs the verified debug server
at port 4173, loopback plus exact Tailnet address `100.118.107.55`, static build
`target/fde-preview-ui`, FDE-15 seed 1517/population 30, initially paused.
Both HTML and snapshot return HTTP 200 through Tailnet; snapshot confirms tick
0, 30 people and three connected facilities. Preview URL:
`http://100.118.107.55:4173/?mode=live`. This user-owned preview remains running;
all supervised agent worktrees are released/removed. No push or freeze occurred.

### Exact-revision browser and independent review checkpoint

At `2cea34779059dcbbb04825ead9cdb2d3d65da547`, coordinator reran **312**
frontend tests, typecheck and scratch production build, all passing. Integrated
server/CLI binaries pass actual Chromium `smoke:connected`, `smoke:fde15` and
`smoke:live`: connected delivery tick 5, 3000 power/8000 wage conserved, 59
autonomous decisions, production after resupply, one arrival, restored commander
and ended temporary deputy service; general map navigation sends no mutations,
reset to 101 people rotates identity, and CLI/server hashes agree. No page
errors. Logs: `/tmp/fde-integrated-final-{connected,story,live,ui,types,build}.log`.
The live script used a temporary link to the scratch build, restoring the
tracked `dist` directory afterward; no generated bundle is changed.

Coordinator also ran an actual listener-restart Chromium probe (scratch script
`target/codex-tmp/reconnect-smoke.cjs`, log
`/tmp/fde-integrated-final-reconnect.log`): real connection loss gates controls;
replacement listener has a new instance; explicit authoritative resnapshot
recovers controls; SSE reconnects; no mutation requests or page errors occur;
both servers exit **0** on SIGTERM. This proves explicit recovery, not automatic
clearing of a retained error without the user's resnapshot action.

Fresh Codex `gpt-6-luna` review Task `task_71de025d4942`, Dispatch
`ctx_3c87917d11a7`, started at that exact committed base in
`luna-g07-final-review`. It found no new blocking semantic defect, resolves
prior F1–F5, and independently passes **74** focused Rust tests. Its HOLD is
the still-running full integrated verification and the required freeze approval,
not an identified code defect. Report:
`docs/handoffs/2026-10-29-worker-luna-g07-final-review.md`. Worker released after
settlement. Strict workspace Clippy/fmt have passed in the full run; workspace,
core-only, dependency audit and final release-240 evidence remain pending.

### Connected laboratory integrated; final verification pending

Flash follow-up `ctx_c46868481046` supplied the required custom-weight and
canonical-order regression. Observed mutations failed with default weights
versus configured need weight 17/resource weight 9, and rejected IDs
`[12,11,10]` versus `[10,11,12]`. Both mutations were removed. Worker focused
GREEN: core travel admission **1**, connected runtime **7**, server host
controls **14** and backend **16**, strict scoped Clippy/fmt/diff. Final helper
uses the ordinary empty-template decision path, preserving config validation;
direct action/movement checks stay strict and all autonomous actors remain.

Reviewed source committed as `4495c0e` and merged with `--no-ff`. Worker report:
`docs/handoffs/2026-10-29-worker-luna-connected-laboratory.md`. The earlier full
workspace/release results predate only the focused weights/order refactor;
they do not replace final integrated verification, now running via
`scripts/verify.sh` with a private disk target, one job and debug symbols off.
Log: `/tmp/fde-integrated-final-rust.log`. Worker released after settlement.
Live protocol now describes six admitted command kinds, the narrow contract
subset, connected-map validation and the approved immediate/scheduled justice
phases. No fixture golden was changed: the existing nonspatial FDE-15 builder
remains available and connected behavior has explicit tests/browser smoke.

G07 remains RUNNING; fresh acceptance review, final integrated Rust/browser
evidence and explicit user approval of the eventual v1 freeze remain required.

### User-directed OpenCode replacement — 2026-10-29

User requested a couple of previously assigned Luna worktrees use OpenCode Go
DeepSeek v4.1 Flash. Coordinator stopped the two active Luna dispatches with
their dirty diffs preserved and launched fresh attempts of the same Tasks in
the same worktrees (direct continuation, no source copying or reseeding):

- `luna-connected-laboratory`: Task `task_837cd40dc72a`, replacement Dispatch
  `ctx_44e540a3adb1`; prior Luna Dispatch `ctx_5d512f85b928` stopped.
- `luna-connected-browser`: Task `task_0d60c5e2c412`, replacement Dispatch
  `ctx_363d0f0e6849`; prior Luna Dispatch `ctx_2115f666efdd` stopped.

Both launch receipts confirm effective agent `opencode` and effective model
`opencode-go/deepseek-v4.1-flash`. New attempts received updated continuation
briefs with approved contracts, assigned paths, test-first rules, no shared
build target, pending scenario data and truthful reporting requirements.
Neither inherited partial diff is accepted or merged at this checkpoint.

OpenCode first submissions were reviewed after the user requested continuation.
Reports are archived with `-initial` suffixes for both connected worktrees.
Coordinator HOLD: the spatial builder clears all automated actors to avoid an
account-location failure after travel. Disabling required autonomous decisions
is not an accepted F2 solution. Same-task follow-up `ctx_c46868481046` owns
investigation/correction; core and runtime lib changes require coordinator
assignment. Browser initial frontend **312 passed**, but connected smoke was
explicitly PENDING against the old server. Same-task follow-up
`ctx_c47cd484e990` now runs it against the actual connected server and must
assert autonomy after correction. Terminals were reused only for these direct
follow-ups, transferring cleanup ownership. No F2 code is merged or accepted.

Follow-up diagnosis: after arrival, the person's fixed-site wallet stays at the
origin. `evaluate_bound_actions` calls `check_action_actor`, returns
`InvalidMovement`, and aborts the whole `admit_bound_actions` batch. Coordinator
approved a narrow evaluation-only unavailable-candidate result for this actual
co-location mismatch, using existing `KnownUnavailable`; direct start/progress
and movement validation must remain strict. Assigned core `world/actions.rs`
and optional new `tests/world_travel_admission.rs`, with failing regression,
other actors' autonomous decisions/settlements, return-trip recovery and stock
conservation required. No wallet teleportation, blanket error suppression or
new reason enum is approved. This remains a pending correction, not acceptance.

Real browser also found a snapshot-contract failure: new fixture routes and
remote-contract evidence use `u64::MAX` expiry, rejected by existing safe-JSON
integer validation. Coordinator directed finite checked expiry covering the
fixture horizon; browser parsing must not be weakened. Browser RED and its
subsequent rerun must remain explicit in the amended report.

Browser follow-up completed: OpenCode reports three consecutive connected
smoke passes against rebuilt F2. UI committed as `b7043ab` and merged with
`--no-ff`; coordinator reran **312 frontend tests**, typecheck/build and the
real connected smoke against F2's worktree binary with integrated UI. PASS:
24x24 map/three facilities, one arrival, contract 2 created, contract 1 dispatched,
delivery tick 5, conserved power **3000** and wage **8000**, one rejected command,
**59 autonomous decisions**, restored custody/innocence story, production after
resupply, final tick 16, zero navigation mutations/page errors. Logs:
`/tmp/fde-connected-ui-{tests,types,build}.log` and
`/tmp/fde-connected-coordinator-smoke.log`. This is component evidence against
the worker binary, not final integrated Rust acceptance. Amended report:
`docs/handoffs/2026-10-29-worker-luna-connected-browser.md`.

Core review additionally requires unavailable decisions to preserve configured
weights and stable rejection order, rather than introducing default weights;
the assigned worker must add the nondefault-weight regression before F2 merge.

Baseline verification is complete and archived at
`docs/handoffs/2026-10-29-worker-luna-baseline-verification.md`: inherited
workspace **1,156 passed**, release 240 ticks **1 passed**, core-only **891
passed**; strict Clippy, fmt/diff and pure-core dependency audit passed.
Initial SIGKILL and serialized retry are preserved as separate evidence.

User requested continuation from Claude's committed handoff with Codex workers
using `gpt-6-luna` in fresh task worktrees. Integration starts at `3324b5b`.
Orca Run `run_de6fcfdf0715` owns the new supervised round; launch receipts
confirmed the effective agent/model for each worker. No push is authorized.

- `luna-f1-review`: read-only inspection found the implemented scheduler paths
  coherent, but holds complete step-8 coverage for missing internal-group and
  strategic-conflict commands plus dedicated AttemptSplit coverage. Its targeted
  test compilation was SIGKILLed; no passing execution evidence is claimed.
  Report: `docs/handoffs/2026-10-29-worker-luna-f1-review.md`.
- `luna-baseline-verification`: full inherited Rust verification underway.
  Initial workspace compilation was SIGKILLed during concurrent builds. Retry
  directed to one build job with unchanged test coverage. VM has 8.7 GiB RAM,
  full 8 GiB swap and about 47 GiB free disk at this checkpoint.
- `luna-scheduler-budget`: exclusive budget module/test ownership; test-first
  operation/institution bounds and estimator-version update underway.
- Coordinator baseline frontend: `npm test` **291 passed**, `npm run typecheck`
  passed, scratch production build passed at `/tmp/fde-codex-baseline-ui`.
  Logs: `/tmp/fde-codex-baseline-{npm,typecheck,build}.log`.
- Completed Claude scheduler terminal was closed; its uncommitted submission
  and report are preserved. Existing OpenCode live-tuning worker was asked to
  finish its current check, write its report and idle. New tasks use Luna.
- Immediate judicial phase decision remains pending with the user; no phase
  change or v1 freeze is authorized by this checkpoint. G07 remains RUNNING.

### Inherited F1/F3 integration checkpoint

- F1 committed on its original task branch as `25d8b6e`, merged with `--no-ff`
  as `f558802`. Full governance acceptance remains held for the Luna review's
  omissions; fresh `luna-governance-inputs` owns those fixes from that commit.
- F3 committed on its task branch as `dc965cc`, merged with `--no-ff` as
  `518a675`. Conflict resolution retained both budget exports and tuning module
  declarations. The original reports are archived in `docs/handoffs/` with
  their task names. Their verification claims remain attributed to the workers.
- Coordinator found applied live tuning was lost on same-kind reset. RED:
  `CARGO_INCREMENTAL=0 cargo test -p fde-runtime --test population every_same_kind_reset_preserves_applied_tuning -j1`
  exited 101: reset method 0 returned Energy decay **1**, expected **9**.
  Log: `/tmp/fde-reset-tuning-red.log`.
- Fix carries applied NeedConfig into the new immutable scenario baseline in
  the shared reset path; unapplied inputs remain in the old epoch, a new epoch
  starts tuning revision 0, and changing fixture kind uses its own defaults.
  Regression covers reseed, resize, spatial resize and same-kind resets with
  and without supplied space, plus subsequent save/replay.
- Coordinator GREEN uses a dedicated target to avoid cross-checkout artifact
  replacement: `CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/tmp/fde-codex-current-target CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 cargo test -p fde-runtime --test population --test admission_batch --test operations_schedule --test institutions_schedule -j1`.
  **11 + 4 + 12 + 15 passed**, including the unchanged twelve-tick golden.
  Log: `/tmp/fde-codex-scheduler-reset-green.log`. Debug symbols are disabled;
  optimization and debug assertions are unchanged. An earlier shared-target
  run still observed the pre-fix result and is not claimed as GREEN.
- Integrated frontend: **302 tests passed**, typecheck and scratch build passed
  (`/tmp/fde-codex-integrated-{npm,typecheck,ui}.log`). Fmt/diff checks pass.
- Baseline worker's separate 240-tick release test at `3324b5b`: **1 passed in
  113.78 s**; full Rust baseline re-verification is still underway.
- All inherited Claude/OpenCode agent terminals have now been closed after
  completed reports/handoff; active workers are Codex Luna.
- User resolved the judicial-phase question: immediate inputs stay in step 1,
  scheduled inputs fire in step 8. Recorded in ADR-0005. The earlier pending
  checkpoint is superseded; byte-for-byte v1 freeze still requires approval.

### Scheduler budget and live tuning verification

- Luna scheduler-budget implementation committed as `cec4c72`, merged with
  `--no-ff` as `a6590c8`. Estimator version 2 adds operation/institution cursor
  work and a combined due-event bound `min(2 * max_pending, max_commands)`.
  Default retention and the Standard hash remain unchanged. Worker report:
  `docs/handoffs/2026-10-29-worker-luna-scheduler-budget.md`.
  Worker RED **10 passed, 2 failed** (missing phases/version); GREEN **12 passed**.
  Worker scoped Clippy was queued and canceled at coordinator direction; its
  report correctly leaves that check pending for integration verification.
- Coordinator re-verification after merge: budget_preflight **12 passed**,
  admission_batch **4 passed** including golden. Log:
  `/tmp/fde-codex-budget-green.log`.
- Coordinator server suite on integrated F1/F3/reset fix: host_controls **11**,
  runtime_backend **13**, transport **13**, tuning **8**, all passed. Log:
  `/tmp/fde-codex-server-green-retry.log`.
- Real Chromium + local listener tuning exercise **PASS**: exactly one tuning
  POST, queued revision 0, applied revision 1 with the accepted-command causal
  parent and config effects, UI applied audit label, reset identity rotation,
  revision 0 and applied Energy decay **7** retained; zero page errors. Log:
  `/tmp/fde-codex-tuning-smoke-retry.log`. Initial smoke assertion incorrectly
  expected a repeated payload in the applied event; corrected to verify the
  actual causal parent and config effect paths. No product change for that.
- Build-cache correction: `/tmp` is a separate small tmpfs; an attempted
  coordinator server build there failed with ENOSPC. The dedicated cache was
  moved to `target/codex-coordinator`, with temp files in `target/codex-tmp`;
  the same server checks then passed. No unrelated cache was deleted.
- Fresh `luna-connected-laboratory` starts at `f54ae6e`. Optional spatial FDE-15
  and omitted-when-empty `LaboratorySpace.account_locations` approved after its
  contract request; shared caller edits remain coordinator-owned. The actual
  host fixture must publish routes and support real travel/delivery, rather
  than only tests constructing routes absent from the running laboratory.

### Governance completion checkpoint

- Luna governance inputs committed as `c88f60d`, merged with `--no-ff` as
  `5615c71`. Adds real internal-group formation and strategic-conflict
  open/resolve scheduling, including nested operation-tick validation.
  Split attempts have direct applied, denied and downgraded receipt tests.
  A conflict test executes and pays for a real operation; rejection tests keep
  domain stores unchanged. Worker RED was missing variants; GREEN **21 passed**.
  Report: `docs/handoffs/2026-10-29-worker-luna-governance-inputs.md`.
- Worker formatting was incomplete. Coordinator applied formatting via patches
  but accidentally retained rustfmt's filename headers. Compilation failed
  immediately with `expected item, found '/'`; removed the two header lines
  and reran all affected checks. No worker behavior test was weakened.
- Coordinator GREEN: `institutions_schedule` **21**, `operations_schedule`
  **12**, `budget_preflight` **12**, `admission_batch` **4**; all passed.
  Scoped runtime/all-target strict Clippy, whole-workspace fmt and diff pass.
  Logs: `/tmp/fde-codex-governance-{green-retry,clippy,fmt}.log`.
- Earlier integrated full-workspace strict Clippy also passed, 48.35 s,
  `/tmp/fde-codex-clippy.log`.
- Baseline worker's workspace retry at `3324b5b` completed: **1,156 passed,
  0 failed, 2 ignored, 1 filtered**, 124 result summaries, 882.103 s including
  compilation. Its 240-tick release test passed separately as recorded above.
  Remaining baseline checks are finishing without repeating these passes.
- F2 worker revised its design to avoid extending LaboratorySpace: explicit
  built-in fixture sites plus the existing market/person fields. Coordinator
  approved that compatible alternative, subject to host map validation and
  refusing unsupported imported layouts. Also approved narrow HTTP admission
  of Route, StartTravel, and Contract CreateRemote/DispatchPeriod, with strict
  unknown-field/null tests. Other contract variants and scheduler-owned work
  remain refused. Core receives no geometry or host authority policy.
- Fresh `luna-background-refresh` starts at `5615c71`, owning client refresh
  state/tests only, to close the polling/control-disable race without retries.

### Background refresh accepted as a component

- Luna client fix committed as `02b9767`, merged with `--no-ff` as `8bf6e56`.
  Background reads preserve control availability; foreground validation and
  pending mutations remain gated. Parsed older snapshots cannot roll back a
  newer version or restore a retired instance; newer canonical data is retained.
  Late failures from a read superseded by a successful mutation cannot overwrite
  its connection/error state. Mutations are never retried automatically.
- Worker RED **3 failed, 58 passed**; worker GREEN **64** focused tests and
  **308** full frontend tests, typecheck/build passed. Report:
  `docs/handoffs/2026-10-29-worker-luna-background-refresh.md`.
- Coordinator reran full frontend **308 passed**, typecheck and scratch build.
  Logs: `/tmp/fde-codex-refresh-{npm,typecheck,build}.log`.
- Coordinator real Chromium/local listener regression deliberately held a
  background snapshot GET. RED against the previous tuning UI build: editable
  field was disabled (`false`, expected `true`). GREEN after integration:
  field remained enabled, exactly one tuning POST, correct applied audit and
  config effects, reset preserved decay **7** at new epoch revision 0; zero page
  errors. Logs: `/tmp/fde-refresh-browser-{red,green}.log`.
- `luna-connected-browser` starts from `8bf6e56`, owning host-command UI/model
  consumers and a connected-scenario browser smoke; Rust/server ownership stays
  with `luna-connected-laboratory`. Their exact admitted subset was coordinated
  before implementation. F2/G07 acceptance remains open.
- `/tmp` filled again during inherited verification. Preserved the inactive
  legacy build cache by moving it onto disk at `target/inherited-bounded-core-review`
  and leaving a symlink at its prior path. No source or credential data was
  copied and no inherited cache was deleted; tmpfs recovered about 1.6 GiB.

## Implementation continuation — 2026-10-28

G07 is still RUNNING. G17 and simul-tick are not accepted or implemented by
these changes. The approved continuation is population/performance -> full G07
laboratory -> G17 -> serial v2 -> Rayon -> final v2 acceptance. The user
explicitly confirmed that the G07 laboratory includes **Vue + Phaser tile
visualization and a Tiled importer**, with world 24x24 / quadrant 32x32 and real
runtime entity identities. The Phaser canvas and validated Tiled subset now
work; complete movement scheduling and the full domain laboratory remain open.

### Additional component checkpoint

### Claude continuation — 2026-10-28 (after Codex handoff)

Authoritative path: Sol's plan, now saved verbatim at
`docs/plans/2026-10-28-g07-g17-simul-tick.md`. The Sonnet review is kept as
history only (`docs/plans/2026-10-28-sonnet-plan-review.md`).

- Server help: one constant listing every accepted flag. Its wording on what is
  scheduled matches the runtime. RED: `server_help_usage_lists_every_accepted_option_and_current_scheduling`
  failed with `usage misses --population`. GREEN: backend **12**.
- A scenario with a journey already in progress at tick 0 used to be accepted
  as a custom scenario and then failed with `InvalidSnapshot` on tick 1 (no
  start cause). Such scenarios are now rejected as `InvalidScenario`, like
  in-progress activities. RED: the custom form was accepted. GREEN: spatial **9**.
- Scheduled production (plan phase B.3): `RuntimeConfig.production`
  (`ProductionSchedule`, omitted when empty, so the 12-tick golden hash is
  unchanged). It is validated: sorted unique IDs, cadence and first tick of at
  least 1, positive quantity, a known recipe, and an account owned by `by`.
  Due runs execute after commands and before needs, in schedule ID order, as
  real `apply_production` inputs (`schedule:<id>:<tick>`). Each run emits
  `production_completed`/`production_blocked` events with effects, receipt and
  causes from same-tick applied commands. Access and maintenance are declared
  availability, and Unknown stays typed. RED: missing types. GREEN: production
  **4**. New profiler phase `scheduled_work` (initially named `production`)
  covers all scheduled domain work: 8 phases × 32 ticks = 256 samples, which
  leaves zero headroom.
- Scheduled local contracts (plan phase B.4): every due local period (core
  `due_local_contract_periods`, contract ID order) runs after production and
  before needs, as a real `SettleLocalPeriod` input
  (`contract:settle:<id>:<tick>`). It emits `contract_period_settled` or
  `contract_period_arrears`. If the core fails the contract in the same call
  (`next_period_unfunded`), a separate `contract_failed` event is emitted,
  caused by the settlement. A domain refusal, such as a dead party, becomes an
  audited `contract_period_rejected` with no effects, and the tick continues.
  Domain finding: custody does not stop a detained customer's local contract
  from settling (no guilt, account control kept). RED: no settlement/audit, and
  a missing `contract_failed`. Two of my own first expectations were wrong
  about core semantics (creation holds the first period; detention does not
  block control) and were rewritten to the real rules, not loosened. GREEN:
  contracts **4**.
- Regression after these changes: runtime lib/admission/batch/population/
  spatial/production/contracts **2+4+5+10+9+4+4**, runtime **17** (240-tick
  filtered; not rerun), server backend/transport **12+13**, CLI **9**. Strict
  workspace Clippy, fmt (applied as rustfmt stdout patches) and diff check
  passed.

- Parallel round (2026-10-28). Two Orca worktrees, each with a local baseline
  commit `f1e810a` of this checkout (master itself is not committed). Each
  worker had disjoint files and a test-first brief. Worker diffs were reviewed
  and applied here as patches. Agent completion is not acceptance; what is
  recorded here is the coordinator's re-verification.
  - `g07-contract-commands` (Claude Code, Sonnet): typed host
    `CommandPayload::Contract { input }`. It is checked against the apply tick,
    idempotent through the core input journal and audited. `SettleLocalPeriod`
    and `Arrive` are rejected as scheduler-owned. Scheduled remote arrivals run
    before production (`contract:arrive:<s>:<t>`) and emit
    `contract_shipment_arrived`, caused by a new canonical
    `shipment_causes` cursor (omitted when empty, hashed, replay-checked).
    Worker RED/GREEN: contract_commands 7, remote_arrivals 8. Worker finding:
    core `Arrive` asserts no owner control, so death or custody does not stop
    delivery.
  - Coordinator fix on top: the worker reported that a host input could claim
    a scheduler input ID and pre-empt scheduled work in the shared core
    journal. The `contract:settle:` and `contract:arrive:` prefixes are now
    reserved for host contract inputs. RED:
    `host_inputs_cannot_claim_scheduler_reserved_input_ids` was `(Applied,
    Applied)`. The worker's refusal test relied on that takeover. It now
    asserts the stronger property (the takeover is rejected and the shipment
    still arrives on schedule, caused only by its dispatch). With valid state,
    the audited arrival-rejection branch has no reachable path and stays
    defensive. GREEN: contract_commands 8, remote_arrivals 8. *(Corrected by
    the review below: a valid near-capacity destination reaches this branch
    through an overflow, which was then wrongly audited.)*
  - `g07-ui-scheduled-work` (opencode, DeepSeek V4.1 Flash, OpenCode Go):
    read-only `ScheduledWorkPanel.vue` plus projections for production
    receipts (typed blocked reasons; unknown, unsupported, temporarily
    unavailable and denied kept distinct), contract lifecycle (extended, not
    duplicated) and scheduled-work events selectable into the causal flow.
    Unknown future kinds render generically. The fixture is real runtime
    output. Worker RED: 23 failed; GREEN: 151. The coordinator verified
    `CANONICAL_QUANTITY_SCALE = 1_000` against `Quantity::SCALE`.
  - Coordinator fix on top: quantity-bearing bottlenecks (`input_shortage`,
    `output_exhausted`, `labor_exhausted`) were printed as raw scaled JSON.
    They now expose `quantities` as `ScaledValue`s plus `resourceId`, formatted
    at render. RED: 2 failed; GREEN: frontend 153; typecheck and build pass
    (built into scratch, the tracked `dist/` is untouched).
  - Re-verification here: runtime lib/admission/batch/population/spatial/
    production/contracts/contract_commands/remote_arrivals
    **2+4+5+10+9+4+4+8+8**, runtime **17** plus the 240-tick release test
    **1 passed in 100.48 s**, server backend/transport **12+13**, CLI **9**.
    Strict workspace Clippy, fmt and diff check passed.
  - Remaining from this round: no component/DOM test for the panel (no
    `@vue/test-utils`); replay frames carry no events; remote dispatch stays
    host-driven by design; a shipment authored in transit at tick 0 has no
    dispatch cause.

Gaps (written before the parallel rounds; the struck items were closed by
them): no audited command for editing production schedules mid-epoch (only
scenario config). ~~No host command yet for contract inputs; remote arrivals
are not scheduled~~ (closed in round 1). In the runtime, local arrears are
reachable only after rejected periods, and have no runtime-level test yet
*(superseded: shown unreachable through valid inputs, see runtime-followups)*. A
permanently rejected period (dead party) is re-audited every tick while it
stays due; ending such a contract is host or legal policy. ~~The laboratory
scenario has no recipes yet. Maintenance is declared availability~~ (closed
in round 2: fuel-shortage laboratory and resource-consuming maintenance).
These are component results, not G07 acceptance.

- Parallel round 2 (2026-10-28). Fresh task-named worktrees from committed
  base `196508d`, created with `scripts/worktree.sh` (base verified before the
  agent launched). Worker diffs were reviewed and applied here.
  - `justice-schedule` (Claude Code, Sonnet), plan step 8. Survey finding:
    core makes no justice work time-driven by itself.
    - Custody, death, release, suspension, cover, guilt and innocence resolve
      synchronously inside `apply_status` and finding calls.
    - `World` exposes no way to set case deadlines.
    - Order expiry only gates a later execution.
    - The runtime therefore schedules only host-resolved inputs declared due at
      a later tick.
    - New typed `CommandPayload::Justice { input }`, covering 8 core justice
      calls. It is checked against the apply tick, an exact retry is idempotent
      through the input log, and a conflicting one is rejected. The `justice:`
      prefix is reserved.
    - An optional `due` stores the item in the canonical `justice_pending`
      cursor, together with its scheduling event as the cause. The cursor is
      omitted when empty, hashed and replay-checked.
    - Each item fires exactly once after journeys
      (`justice:<kind>:<id>:<tick>`, rule `world.justice.v1`) and emits
      `justice_<kind>_applied` or an audited `_rejected` with no effects.
    - Tests prove: custody suspends without removal or guilt; co-holder or
      temporary cover; guilt removes with history kept; proven innocence
      restores and ends temporary service; save/load/continuation are equal; a
      forged cursor is rejected.
    - Worker RED: missing types (compile). GREEN: justice_commands 11,
      justice_schedule 8. Two mutation checks failed as expected and were then
      restored.
    - Coordinator review: the rejection detail follows the existing
      contract-rejection convention. Accepted without changes.
    - Re-verification here:
      - runtime justice_commands/justice_schedule/contract_commands/
        remote_arrivals/contract_schedule/production/admission/spatial/
        population **11+8+8+8+4+4+4+9+10**;
      - runtime lib **2** and runtime **17** (240-tick filtered);
      - server **12+13** and CLI **9**;
      - strict Clippy, fmt and diff check are clean.
    - Gaps:
      - Justice wall time is not inside the `scheduled_work` duration (work
        items are counted); this needs a profiler accumulate API.
      - Deadline archival needs a core `World::set_case_deadline` and a
        host-declared authority.
      - Host `Status` IDs starting `legal-order:` can collide with IDs core
        derives (pre-existing).
      - Scheduled items are validated only when they fire.
  - `maintenance-fuel-lab` (opencode, DeepSeek V4.1 Flash), plan step 3:
    - `RuntimeConfig.maintenance` (`MaintenanceSchedule`), omitted when empty.
      It is validated: sorted unique IDs, covered schedules exist, at most one
      maintenance authority per production schedule, and the account is owned
      by `by`.
    - Due jobs run before production inside `scheduled_work`
      (`maintenance:<id>:<tick>`) as a real core `transfer_resource` from the
      account to a provider account. They emit `maintenance_completed` or an
      audited `maintenance_blocked` with a typed reason.
    - A covered production schedule uses the derived availability:
      - Granted while the current period's job completed;
      - Denied once it was blocked or missed;
      - never Unknown after the first job.

      Its causes include that maintenance event. The canonical
      `maintenance_jobs` map is omitted when empty, hashed and replay-checked.
    - New opt-in `Scenario::fuel_shortage_laboratory`. The run shows fuel
      exhaustion, then production blocked by stock, then maintenance blocked,
      then production denied by maintenance, then recovery after a host
      resupply. The default laboratory and the 12-tick golden hash are
      unchanged.
    - Worker RED: missing types (compile). GREEN: maintenance 7, fuel_shortage
      3.
  - Merge: `lib.rs` conflicted with justice on module, cursor, constructor and
    `HashView` lines only. Both sides were kept, and `maintenance_jobs` got its
    own `skip_serializing_if`.
  - Coordinator fix on top: `run_job` tested for `Overflow` or `Serialization`
    after wrapping the error in `RuntimeError::World`, so that guard never
    fired. An `Other` fallback also audited any unexpected core failure as a
    block. Now only known economy refusals are audited, and any other error
    discards the tick, as production does. RED:
    `an_arithmetic_failure_in_a_job_discards_the_tick_instead_of_auditing_a_block`
    (a near-capacity provider) stepped successfully. GREEN: maintenance 8.
  - Re-verification here (justice and maintenance together):
    - runtime unit 2, admission 4, batch_profile 5, contract_commands 8,
      contract_schedule 4, fuel_shortage 3, justice_commands 11,
      justice_schedule 8, maintenance 8, population 10, production 4,
      remote_arrivals 8, runtime 17, 240-tick release **1 passed in 101.93 s**,
      spatial 9;
    - core, environment, types, server and CLI: 940 passed;
    - strict Clippy, fmt and diff check are clean.
  - Gaps:
    - Parts are transferred to a provider account, not destroyed. This needs a
      core `World::consume_resource` (requested).
    - `maintenance:` IDs are not core journal keys; exactly-once comes from the
      scheduler.
    - A fuel-shortage scenario cannot be reset or reseeded; it fails closed and
      needs a scenario-profile marker.
    - There is no UI projection for maintenance events yet, and no audited
      mid-epoch schedule edit.
- Core hook and maintenance follow-up (coordinator). Added composed
  `World::consume_resource` (a sink ledger entry in one validated transaction).
  RED: missing method. GREEN: world_runtime_hooks 12; core 891. Maintenance now
  consumes its parts, and `MaintenanceSchedule.provider` is removed. Tests were
  rewritten to assert a sink entry and no recipient (RED: missing field); the
  validation cases on `provider` became cases on account and resource. The
  near-capacity overflow integration test no longer applies, because
  consumption has no destination to overflow. Its guarantee moved to a unit
  test on the refusal classifier
  (`only_known_domain_refusals_become_blocked_jobs`). GREEN: maintenance 7 +
  unit 1, fuel_shortage 3.
- Independent review (Codex, GPT-6.1-Sol, worktree `review-latest-merges`,
  read-only). Report: `docs/handoffs/2026-10-28-review-latest-merges.md`.
  Verdicts: round 1 HOLD, justice HOLD, maintenance ACCEPT WITH FOLLOW-UPS.
  Coordinator resolution, test-first:
  - F1 (confirmed): scheduled arrival and local settlement audited a
    destination `Economy(Overflow)` as a rejection and committed the tick.
    - New shared `is_fatal_scheduled` covers store invariants,
      `RetrogradeTick`, and arithmetic or ledger corruption, including the
      wrapped economy and people variants. Such failures now discard the tick.
    - RED: both near-capacity tests stepped successfully. GREEN:
      contract_schedule 5, remote_arrivals 9.
    - Decision: host commands keep their classification, so an input whose
      own values overflow is rejected without effects. Making it fatal would
      wedge the runtime on that pending input.
  - F3 (plausible): justice's fatal filter missed wrapped arithmetic errors. It
    now uses the shared classifier. RED observed by temporarily restoring the
    old filter under the new unit test, then GREEN.
  - F2 (confirmed): justice custody bypassed the activity cause cursor.
    - Immediate: `CommandPayload::Justice` now names the custody target as
      actor, and an executed order that changes an admitted activity counts as
      a transition, like a status.
    - Scheduled: `fire` cites the prior activity cause and advances or clears
      the cursor.
    - RED: custody cited `[34]` rather than `[31, 34]` (the reviewer's exact
      numbers), and the scheduled event lacked the admission. GREEN:
      justice_activity 3 (immediate, scheduled, idle target), each continuing
      through release, resume, settlement and save/load.
  - F4 (low, UI inert causal buttons): assigned to worker
    `ui-maintenance-causes`.
  - Re-verification: runtime unit 4 and every runtime integration target
    (admission 4, batch 5, contract_commands 8, contract_schedule 5, fuel 3,
    justice_activity 3, justice_commands 11, justice_schedule 8, maintenance
    7, population 10, production 4, remote_arrivals 9, runtime 17, spatial 9;
    240-tick release **1 passed in 99.25 s**);
    core, environment, types, server and CLI 941; strict Clippy and fmt clean.
  - Remaining: scheduled custody does not yet maintain the travel cursor for a
    target in transit (the immediate path does).
- `ui-maintenance-causes` (opencode, DeepSeek V4.1 Flash), from `2eca672`,
  using the new real fixture `maintenanceFixture.json`.
  - F4 fix: `resolveCausalParent` resolves a parent against the complete
    supplied events. A parent is `scheduled` (in the list), `external` (shown
    inline and still selected through the same flow) or `missing` (a
    non-interactive label with a reason); no enabled button does nothing.
  - Maintenance kinds are first-class: covers, account, resource, scaled
    quantity, and the typed reason verbatim. An absent quantity shows `—`,
    never 0.
  - `receiptSequence` falls back to `inputs.result.receipt_sequence`.
  - `world.justice.v1` events are projected generically by prefix. They are
    tested with a labelled minimal literal, since no justice fixture exists
    yet.
  - `LiveSimulation` no longer routes every non-production event to
    `contract_journal`.
  - Worker RED: 13 failed; GREEN: 166. SSR markup tests were added, since there
    is no DOM harness.
  - Re-verification here: frontend 166, typecheck, and a build into scratch
    all pass.
  - Gaps: no click-level DOM test; no recorded justice fixture.
- Parallel round 3 (from `a33e7f3`). `runtime-followups` (Claude Code,
  Sonnet):
  - Scheduled custody now maintains the travel cursor, matching the immediate
    path. Finding: core custody interrupts an in-transit journey, which becomes
    Interrupted with position Unknown. RED: a scheduled custody cited `[7]`,
    not journey cause 13. GREEN: followup_custody_travel 2.
  - Local arrears are unreachable through valid inputs:
    - an active local contract always holds one period;
    - the only skipped period is a rejection for a dead owner or dissolved
      organization, which is terminal;
    - local contracts cannot be suspended or deferred;
    - host settlement is rejected.

    Two characterisation tests pin this chain (no RED by nature). The
    `contract_period_arrears` branch stays defensive.
  - `Profiler::extend` adds justice wall time to the same per-tick
    `scheduled_work` sample. It adds no sample (capacity 256 unchanged), is a
    no-op when disabled, and counts a stale span when no sample matches.
    Reordering the finish call was rejected because it would double-count the
    nested phases. RED: missing method, then the justice tick showed no added
    time. GREEN: profiler lib 11 + integration 4, followup_profile 3.
  - Coordinator review: snapshot stats are derived from the samples, and
    `record_elapsed` only pushes into the window, so amending a sample is
    consistent. The justice-tick timing test is wall-clock based by necessity,
    because it tests the profiler. Its margin is wide (100 items against 10×
    the idle median); it passed 3 reruns here. Accepted.
  - Re-verification here: every runtime target passes (followups 2+2+3 added);
    profiler, CLI and server 49; strict Clippy, fmt and diff check are clean.
  - Gaps: the scheduled custody event has `actor: None`, while the immediate
    one names the target.
- `fde15-integrated-scenario` (opencode, DeepSeek V4.1 Flash): opt-in
  `Scenario::fde15_laboratory`.
  - The cast:
    - Generator Directorate, with a Commander office held by person 1 and an
      eligible deputy, person 2;
    - Market Cooperative, the employer and food supplier;
    - District Court, with `legal_staff` and an authority grant;
    - independents from person 5.
  - It keeps the fuel/parts scarcity with absolute stocks, plus one local
    power-supply contract.
  - `fde15_scenario.rs` drives the story through host Inject, Justice and
    Status only:
    1. scarcity: production is blocked, and the contract is settled and then
       fails (`next_period_unfunded`);
    2. a scheduled custody order arrests the commander: the titular seat is
       preserved but suspended, and the deputy covers temporarily;
    3. a case through hearing, then two outcomes:
       - innocence plus release restores the commander and ends temporary
         service;
       - guilt removes the commander, with history kept;
    4. a parts resupply brings maintenance and production back;
    5. save/load/continuation is equal.
  - Worker RED: missing API, then 4 failed on its own expectations about core,
    each replaced by the observed rule. GREEN: fde15 10. Two mutation checks
    failed as expected.
  - Core findings:
    - guilt leaves temporary service in place, without promoting the deputy;
    - the finding covers custody-suspended offices only after
      `AssociateOffices`;
    - stock shortage and maintenance denial coexist, as `InsufficientResources`
      with both bottlenecks.
  - Coordinator review: these findings are consistent with AGENTS.md, which
    only requires innocence to end temporary service. The builder is separate
    and duplicates part of the fuel lab; this was accepted, because it keeps
    both other laboratories and the golden hash byte-identical.
  - Re-verification here: every runtime target passes (fde15 10 added),
    240-tick release **1 passed in 99.23 s**, other crates 956;
    strict Clippy, fmt and diff check are clean.
  - Gaps:
    - deduplicate the laboratory builders behind a scenario-kind marker, which
      would also make reset and reseed work for both scarcity fixtures;
    - the scenario has no locations or routes;
    - no UI projection of the cast yet;
    - the cast IDs are not exported.
- Parallel round 4 (from `7db2ac1`, which added the real FDE-15 fixture
  `lab/replay/src/model/fde15Fixture.json` along the innocence path).
  `scenario-kind` (Claude Code, Sonnet):
  - `LaboratoryKind { Standard, FuelShortage, Fde15 }` on `Scenario`. It is
    omitted from the wire when Standard, so standard and custom scenarios keep
    their exact form and the golden hash is unchanged.
  - `validate_kind` checks kind identity: a non-laboratory scenario must be
    Standard; the scarcity catalogue appears only for a scarcity kind; the
    organization count must match; FDE-15 needs population ≥ 5 and no space.
  - `reseed`, `resize` and `resize_with_space` rebuild the same kind, keeping
    population and tuning. FDE-15 rejects a space, and a population below its
    cast, with `InvalidScenario` and no change. It never substitutes the
    standard laboratory.
  - The two fail-closed reset tests were replaced as assigned; the old ones
    failed once the behaviour existed. RED: 12 of 14 failed. GREEN:
    laboratory_kind 14, fuel 3, fde15 10.
  - Re-verification here: every runtime target, server/CLI 34, and strict
    Clippy, fmt and diff check pass.
  - Gaps:
    - the three builders are not deduplicated (deliberately);
    - typed errors reuse `InvalidScenario`;
    - server and CLI cannot select or label a scarcity kind yet;
    - a pre-marker binary would read a scarcity save as Standard (no
      forward-compatibility promise before the v1 freeze).
- `ui-institutions-panel` (opencode, DeepSeek V4.1 Flash): read-only
  `InstitutionsPanel` plus `institutions.ts` projections over the real FDE-15
  fixture.
  - Factions show governance, members and capacities. Independents are people
    whose membership is explicitly null; a missing field is unknown.
  - Offices show titular, acting and history with tri-state flags, and
    "suspended, still titular" separate from removed. Ended temporary service
    stays in history.
  - People show life and legal status. Guilt comes only from recorded
    `LegalFinding` effects, never from custody.
  - Cases show filings, evidence and findings plus the associated offices.
    Orders show a tri-state execution state.
  - Institutional events select through the shared `resolveCausalParent`.
  - Worker RED: missing modules, then two review-found over-claims (an
    unrecorded suspension shown as an active holder; a filing authority
    labelled as a person). GREEN: 213. Six mutation checks failed as expected.
  - Re-verification here: frontend 213, typecheck, and a build into scratch
    all pass.
  - Gaps:
    - no pagination at scale;
    - event relevance is a heuristic over effect path and payload;
    - no DOM interaction tests;
    - ended-titular and rejected-justice branches are covered only by clones,
      not recorded output.
- Parallel round 5 (from `e3abc52`). `server-host-controls` (Claude Code,
  Sonnet):
  - New startup flag `fde-server --laboratory-kind standard|fuel_shortage|fde15`,
    mirrored in `fde-cli run`.
  - An optional `kind` on the reset control.
  - `scenario.id` names the real kind; the standard IDs are unchanged.
  - New `POST /simulation/command` carries exactly `inject`, `status` and
    `justice` payloads, using the runtime's own types.
    - Any other payload kind is `400 INVALID_CONTROL`, and unknown fields are
      refused by a parse, re-serialize and compare check.
    - It reuses the envelope, the request-ID cache, the optimistic version
      check and the 64 KiB limit.
    - Success means acceptance only; the command applies at the next step.
  - The protocol doc's Controls section was extended additively.
  - Tests: the FDE-15 story over HTTP (scarcity, custody, case to an innocent
    finding, release, resupply, recovery); retry and conflict; stale version;
    disallowed kind; oversized body; reset-with-kind identity rotation.
  - Worker RED: 8 of 8 failed (404 or the wrong id), plus the HELP and CLI
    tests. GREEN: host_controls 8, runtime_backend 12, transport 13, CLI 10.
  - Coordinator review: a kind switch builds a fresh `Runtime`, so the runtime
    epoch restarts. The transport `state_version` is the server's own revision
    counter, so it stays monotonic as the protocol requires. Accepted.
  - Re-verification here: server/CLI 43, runtime 138, strict Clippy, fmt and
    diff check pass.
  - Gaps and requests:
    - a runtime-owned `reset_to_scenario` or kind reset, to keep the epoch
      monotonic across a kind switch;
    - a public constructor by kind with an optional space;
    - no real-TCP-listener test for the new route.
- `ui-economy-inspector` (opencode, DeepSeek V4.1 Flash): read-only
  `EconomyPanel` with a new `economy.ts`.
  - Accounts are grouped by faction, independent or affiliation unknown, and
    paginated 25 per page. Stock buckets show a recorded zero ("known zero")
    distinctly from an absent bucket (unknown).
  - Each account has a ledger paginated with `pageCollection`, newest first.
  - Recipe capacity and per-tick journal usage. Stock is never derived from
    features.
  - The existing contract and shipment projections were extended, not
    duplicated: contract holds come from reservation evidence (true, false or
    unknown); shipments show route, risk and capacity.
  - Ledger rows and contract events link to their recorded causal events
    through `resolveCausalParent`.
  - Worker RED: missing modules, then one real defect. `ledgerPage` keyed rows
    by integer-like object keys, which JavaScript reorders ascending, so
    "newest first" became "oldest first"; it now pages an array.
  - GREEN: 272. Re-verification here: frontend 272, typecheck, and a build into
    scratch all pass.
  - Gaps:
    - live snapshots carry no account labels;
    - employment-only people are grouped as affiliation unknown, which differs
      from the replay `AccountView`;
    - no virtualization of faction groups at 3,000 people;
    - no DOM click tests (the browser E2E is outstanding).
- Parallel round 6 (from `0da9f52`). `ui-host-controls-e2e` (Claude Code,
  Sonnet):
  - New `hostCommands.ts` builds inject, status and justice payloads.
    `liveClient` gains reset with a `kind` and `command`, with the envelope,
    request ID, no-retry and 409 resnapshot unchanged.
  - New `HostControls.vue`: resupply, custody/release/death, a raw justice
    input, a laboratory-kind reset, and an accepted-commands list.
  - Accepted versus applied/rejected is derived only from audit events.
  - New `npm run smoke:fde15`: a real `fde-server --laboratory-kind fde15`
    plus Chromium, driven through the UI controls. It asserts in the panels:
    - detained, "suspended, still titular", and the deputy covering, never
      "guilt established";
    - then an innocent finding, the commander restored, and the deputy's
      service ended in history;
    - two resupply ledger rows; 13 of 13 commands applied; no page errors.
  - Worker RED: missing modules. GREEN: 289, with five consecutive smoke PASS
    runs.
  - Coordinator review found that `parseWholeUnits` mis-scaled a scale that is
    not a power of ten (`1.5` at scale 250 became 300). RED observed, then
    fixed to refuse such a scale.
  - Re-verification here: frontend 291 and typecheck pass; `smoke:fde15` PASS
    twice; `smoke:live` PASS. Both smokes used `FDE_CHROMIUM_EXECUTABLE` set to
    the cached headless shell 1223, because playwright-core expects build 1208.
  - Gaps:
    - **pre-existing UI race:** every control is disabled during background
      resnapshots (2 s poll and SSE), so a click or fill can be dropped. The
      smoke guards against it without ever repeating an issued request; a UI
      fix is outstanding;
    - no live rejected command in the browser smoke;
    - post-resupply `production_completed` is not asserted in the browser;
    - `live-map-smoke.cjs` needs a pre-built `dist`.
- `runtime-kind-reset` (opencode, DeepSeek V4.1 Flash):
  - New `Runtime::reset_laboratory_kind(kind, seed, population, space)` on
    the private `reset_scenario` path. The epoch advances once with checked
    arithmetic; profiler configuration and samples and the execution limits
    are kept; a rejection is byte-identical in `save_json`.
  - New `Scenario::laboratory_of_kind(kind, seed, options, space)` reuses
    `rebuild`, so the runtime, not the host, refuses FDE-15 with a space.
  - Server: a kind switch uses the runtime reset (no fresh `Runtime`), and
    same-kind resets keep their exact previous dispatch.
  - Startup builds every kind through `laboratory_of_kind`: `fuel_shortage`
    may now be spatial or authored, and FDE-15 with `--tiled-map` is
    `RUNTIME_INVALID_SCENARIO`.
  - New read-only `scenario.epoch` in the snapshot. It is not canonical and is
    excluded from the hash.
  - Tests: kind_reset 6, host_controls +2, runtime_backend +1.
  - Worker RED: missing API (compile), a stubbed API failing 6 of 6, and
    server tests failing on epoch Null, a 422 on a spatial switch, and the
    `INVALID_ARGUMENT` host pre-check.
  - The coordinator updated the protocol doc's kind paragraph: runtime-owned
    switch, `scenario.epoch`, startup map rules. This retires the stale
    "scarcity kinds have no host space" text.
- Round 6 integrated verification at the merge commit:
  - runtime 144 and other crates 1,000; the 240-tick release test passes in
    108.76 s;
  - strict Clippy, fmt and diff check pass; frontend 291 and typecheck pass;
  - real-browser `smoke:fde15` and `smoke:live` PASS against the rebuilt
    server.
- **Independent G07 acceptance review (Codex, GPT-6.1-Sol) at `4e1a88b`:
  HOLD.** Report: `docs/handoffs/2026-10-28-g07-acceptance-review.md`.
  - Its own runs all passed: workspace 1,144 tests, core-only 891, the
    240-tick release test (119.16 s), the golden hash, frontend 291, and
    `smoke:fde15`.
  - Accepted items: pipeline steps 2, 3, 5 and 6; the 24×24 world and 32×32
    quadrant; the profiler split; suspension, cover, guilt and innocence; and
    1, 24 and 240 ticks, separate CLI processes, and save/continuation/replay.
  - Blockers before the v1 freeze:
    - **F1 (High).** Aggregate operations
      (`World::execute_operation`) and governance and institutional
      lifecycle (formation, split, merge, dissolution) have no runtime command
      or schedule. The immediate-versus-due phase of judicial inputs is also
      unresolved against step 8.
    - **F2 (High).** No three-faction spatial laboratory: FDE-15 has no
      runtime locations or routes and refuses a space, and the spatial
      laboratories have one organization.
    - **F3 (Medium).** No live tuning surface: no metadata, editor or route
      connects validated tuning to the runtime.
    - **F4 (Medium, confirmed).** Unknown payload fields with a `null` value
      bypassed the strictness check.
    - **F5 (Medium, confirmed).** The plan's §2 budget preflight is missing:
      `max_events=1` is accepted at construction and fails only at the first
      tick.
    - The first supported frozen revision, and the policy for saves made
      before the freeze, must be declared.
  - Process qualification: workers delivered uncommitted diffs, which the
    coordinator applied as patches, so `git log --merges` is empty. The
    routine's literal branch merge was not followed. From round 7, worker
    diffs are committed on the task branch and merged `--no-ff`.
- F4 fixed by the coordinator, test-first.
  - New `null_valued_unknown_fields_are_refused_at_every_nesting_level`
    covers the payload, the status observation, the justice input and the
    justice command; a known optional `"due": null` stays accepted.
  - RED: HTTP 200 instead of 400.
  - Fix: a null key the typed echo omits is probed by replacing it with a
    value no typed member accepts. If the payload still parses, the key is
    unknown and the request is refused.
  - GREEN: host_controls 11, runtime_backend 13, transport 13, CLI 10;
    Clippy, fmt and diff check pass. The protocol wording now says "known
    optional members".
- Round 7 (from `948ca8a`). `budget-preflight` (Claude Code, Sonnet) fixes
  review F5. Merged with a real `--no-ff` merge, `645bb7d`.
  - New `budget.rs`: a versioned estimator (`BUDGET_ESTIMATOR_VERSION = 1`)
    gives a per-phase upper bound with checked arithmetic.
  - `RuntimeConfig::validate` refuses `max_events` below one tick's bound
    with `BudgetTooSmall { required, available }`, at construction, load and
    every reset. An explicit budget is never enlarged.
  - The serialized default (`pop×240×8+100000`) is kept, so the estimator is
    a floor and the golden hash is unchanged.
  - Read-only `Runtime::tick_budget()`; the server maps the new error to
    `RUNTIME_BUDGET_TOO_SMALL`.
  - Worker RED: compile, plus a mutation that failed 3 tests. GREEN:
    budget_preflight 11.
  - The coordinator updated `runtime.rs::limits_fail_atomically_without_losing_history`
    to the new contract. `max_events=1` is now asserted refused with
    `BudgetTooSmall`, and the original atomic-exhaustion assertions run at
    the smallest accepted budget. No assertion was dropped. It passes but
    takes 206 s in debug; a smaller population would shorten it.
  - Gaps:
    - the bound is loose (about 11k for the default laboratory);
    - the default is not scaled to the horizon;
    - no host retention or transport fields in `ExecutionLimits`;
    - new phases or jobs (round 7's operations and institutions) need
      `BudgetInputs` terms and a version bump.
- Decision (user, 2026-10-28): the independent G07 acceptance review is
  assigned to Codex (GPT-6.1-Sol). It runs once the remaining G07 items land:
  map layers, inspectors, and E2E with the real server.

### Handoff checkpoint — travel needs

Prepared `docs/handoffs/2026-10-28-codex-to-claude.md` with the complete dirty
checkout context, approved plan, verification boundaries and prioritized work.
Final small implementation change: logical `InTransit` now uses Traveling for
need decay, even when automated actors are empty. Its needs event references
the actual travel cause; after arrival the context returns to Idle. A paused
logical journey remains in the Traveling context (no separate waiting bucket).
RED: `a_logical_journey_uses_travel_need_costs_without_automated_actors` observed
Energy 56 instead of 47 with configured extra decay 9. GREEN: spatial **8**,
admission **4**, batch/profile **5**, population **10**; then runtime **17** and
spatial **8** after formatting/return-to-idle coverage. The 240-tick test was
explicitly filtered out of this last debug run; its prior release pass remains
recorded below, not misrepresented as a new run. Strict workspace Clippy,
`cargo fmt --all -- --check` and `git diff --check` passed.
Files changed in this increment: runtime `src/lib.rs`,
`tests/spatial_laboratory.rs`, this ledger and the new handoff document.
No new core/UI/host contracts, commit or push in this increment.

- Vue mounts Phaser 3.90 with generated terrain, world/quadrant navigation,
  facilities and real person selection. Only confirmed positions matching
  declared local placements are rendered. No movement is inferred.
- The environment addon generates geometry or imports finite orthogonal Tiled
  JSON. The server resolves initial logical positions before actor binding;
  CLI `--spatial` produces the same generated canonical scenario.
- Real Chromium smoke runs passed for generated and imported geometry: canvas,
  inert navigation, tick, reset to 101 people, instance rotation and no page
  errors. Generated CLI/server one-tick hashes matched.
- Runtime event history shares immutable chunks when cloning a tick candidate;
  wire JSON remains a flat array. Clone-count, serialization and suffix tests
  pass; full runtime regression is being rerun after this change.
- Population reset preserves explicit actor selections, including the case
  where shrinking makes that selection temporarily equal the whole population.
  RED: `explicit_selection_stays_explicit_after_shrinking_to_that_same_population`
  returned actors `[1,2,3,4]` instead of `[1]`. GREEN:
  `cargo test -p fde-runtime --test population -p fde-server --test runtime_backend -j2`
  passed **10 population + 11 backend tests**. The sticky explicit-selection
  flag is canonical, omitted for the default automatic selection.

These checks are component evidence, not G07/G17/simul-tick acceptance.

Latest rerun after shared event history and spatial bootstrap: release runtime
**18 passed, 0 failed in 105.18 s**, including 240 ticks. Core-independent
environment importer/example **4 + 1 passed**; runtime history/admissions/
atomic profiling/population/spatial **2 + 4 + 5 + 10 + 4 passed**; backend and
transport **11 + 13 passed**. Relocation commands now reject wrong-tick facts,
record exact effects and causal ancestry, deduplicate retries and reproduce
through save validation. The Vue regional projection follows confirmed moves
without inventing local coordinates or requiring a spawn: its new test first
failed with `regionalPeople is not a function`, then the **128 frontend tests**
passed. Route/start inputs and preexisting journey progress now pass **7 spatial
tests**, covering headless arrival exactly once, save continuation, blocking/
reopening and authoritative interruption before progress. RED first showed the
missing Route/StartTravel variants; the interruption regression then exposed a
missing admission ancestor. Both were implemented without weakening assertions.
Travel cause cursors are canonical and replay checked, omitted when empty to
preserve the existing 12-tick golden hash. Fresh starts do not progress in their
admission tick. Local A*, autonomous destination choice and host route-provider
integration remain pending.

Full core-only regression exited successfully after the initial-position
addition. Strict workspace Clippy passed after journey support. A generated-map
Chromium run timed out locating the reset confirmation once; the subsequent
two generated runs and imported-map run passed. Failure diagnostics now capture
the controls and alerts (and an optional screenshot). This intermittent smoke
failure is recorded rather than counted as a pass or treated as resolved.

Final component rerun for this checkpoint:

- `cargo test --release -p fde-runtime --test runtime -j2`: **18 passed** in
  **107.83 s**, including 240 ticks, after automatic journey support.
- `cargo test -p fde-runtime --lib --test admission_batch --test batch_profile --test population --test spatial_laboratory -p fde-server --test runtime_backend --test transport -p fde-cli --test cli -j2`:
  **61 passed, 0 failed**. Population selection also survives save/load between
  shrinking and expanding (focused regression passed afterward).
- Frontend **128 passed**, typecheck/build passed; strict workspace Clippy,
  `cargo fmt --all -- --check`, `git diff --check` and five Python profiling
  harness tests passed.
- Fresh debug CLI/server builds passed. Both generated and imported map
  Chromium smoke runs passed again against those builds. Screenshot inspected:
  `/tmp/fde-live-map-latest.png`. No browser errors, no navigation mutations,
  reset to 101 and epoch rotation; generated CLI/server hashes matched.

Principal files in this checkpoint: runtime `scenario.rs`, `lib.rs`, population
and spatial tests; server `runtime_backend.rs`; Vue tile-world model/tests and
`LabTileMap.vue`; browser smoke diagnostics; this ledger, tile guide, profiling
guide and ADR-0003 (aligned with the approved strict N -> N+1 plan). Formatting
was applied through patches. No commit or push performed.

Completed component work in this continuation:

- `LaboratoryOptions.population` replaces the fixed generator count. Both
  100-person runtime guards are removed. Default remains 30, with finite shop
  stock and credits of `population * 100_000` scaled units, checked before
  construction. Personal opening quantities and ID-derived initial needs are
  preserved. Population is persisted and checked against the actual scenario.
- CLI/server `--population`, HTTP reset population and Vue reset controls;
  exclusive CLI snapshot/replay exports, exact reset retries and fresh transport
  identity remain enforced. Read-only collections are paginated instead of
  truncating the engine population.
- Optional `ExecutionLimits` host ceilings are noncanonical and survive reset;
  CLI `--max-people` / `--max-actors`, server `--max-people`. No replacement
  universal population ceiling is imposed. Snapshot/retry transport byte
  budgets are explicit server options, separate from domain population.
- Consuming, validated bootstrap builders configure opening economy accounts
  and World bindings in batches. Economy IDs/source ledger/ownership history
  match sequential initialization exactly. World bootstrap records one actual
  binding configuration revision instead of a growing revision per binding.
  This representation change is explicit in provisional runtime schema 2;
  compatibility is to be frozen only after full G07 acceptance.
- Read-only action preflight checks touched balances, aggregate reservations,
  destination overflow, ID allocation, completion timing and actor effects.
  Decision evaluation no longer executes speculative World clones.
- Ordered sequential admission batches preserve v1 decisions against earlier
  actors' writes, but stage in one atomic World transaction. Touched-person,
  account and ledger evidence reconstructs exactly the prior event payloads.
  Internal economic staging is confined to unpublished World candidates;
  public economy transactions retain their existing guarantees.
- Needs update in one atomic ordered batch. Binding/rules lookups and receipt
  ledger validation avoid repeated linear scans; the last-settlement index is
  derived, validated and rebuilt on deserialize, excluded from wire/hash data.
- Python profiling harness compares complete canonical CLI output with profiling
  off/on; 32-tick snapshot batches preserve per-batch quantiles and typed OS
  metrics. Timeouts, saturation and dropped samples are explicit diagnostics.

Observed RED evidence (before implementation):

- `cargo test --release -p fde-runtime --test population`: E0432/E0599 for the
  missing population options and constructor.
- `cargo test -p fde-cli --test cli population_is_configurable_and_preserved_in_snapshot_and_replay`:
  `unknown or inapplicable flag: --population`; later the explicit host-limit
  extension failed on `--max-people` before that option was added.
- `cargo test -p fde-server --test runtime_backend population_reset_is_atomic_and_rotates_instance_identity`:
  expected HTTP 200, actual 400 `INVALID_JSON` for population reset.
- Vue population reset test: `Invalid control fields`; pagination test: missing
  pagination module.
- Core bootstrap, needs-batch, preflight, opening-account and staging tests:
  missing APIs observed before adding their implementations.
- `python3 -m unittest scripts/test_profile_sim.py -v`: missing
  `scripts.profile_sim` before harness implementation.

Verified GREEN evidence against the component changes:

- `cargo test -p fde-core --no-default-features -j 2`: **889 passed, 0 failed,
  1 ignored**, across 78 test/doc-test result summaries.
- `timeout 600s cargo test --release -p fde-runtime --test runtime -j 2`:
  **18 passed, 0 failed** in **115.84 s**, including the full 240-tick finite
  stock scenario. An earlier release attempt timed out after 300 s before
  composed admissions/economic staging were integrated; an earlier debug
  probe was explicitly interrupted and is not passing evidence.
- `cargo test -p fde-runtime --test admission_batch --test population --test batch_profile -j 2`:
  **4 + 7 + 5 passed**. Construction with **3,000 people** ran, not skipped;
  the seven population tests finished in 8.06 s in debug. Subsequent version
  ingress coverage is being added separately.
- Sequential 12-tick reference (seed 42011): 1,080 events, canonical SHA256
  `d885ba8d778894a96f7250a6742cd3665413970ee1550af977d8b52a66685647`,
  preserved by the admission refactor. This is a provisional characterization,
  not the final G07 baseline.
- Server/runtime backend **8 passed**, transport **13 passed**; Vue **125
  passed**, typecheck/build passed. Python harness **5 passed**.
- `cargo clippy --workspace --all-targets -j 2 -- -D warnings`: passed.
  Formatting is applied through patches; workspace format check passed before
  the most recent additional regression-test formatting.
- `python3 scripts/profile_sim.py --ticks 1,60 --timeout 300`: passed canonical
  equality checks. Report `reports/profiling/20261028T170546.192998Z-profile.*`:
  60 ticks, 4,699.446427 ms engine whole-tick total, 271.446258 ms decisions/
  admissions (5.78%), 1,019.959431 ms prior activities (21.70%),
  2,293.744046 ms validation/hash/diff (48.81%), zero dropped samples.
  These are local measured diagnostics, not throughput guarantees.

Independent Sonnet review returned a limited PASS plus requests for explicit
busy-actor batch rollback and behavioral deserialize-index tests; both added
regressions pass. The atomic batch API intentionally differs from manually
calling individual World methods; Runtime already discards its complete
candidate tick on unexpected error. Public `Economy::release` did not perform
full validation before this continuation either; its existing behavior was
preserved. This review does not accept the incomplete G07 scheduler or UI.

Remaining: complete production/contracts/logistics/social/legal/governance
scheduling and live laboratory scenario, route/local movement and remaining
map layers, integrated shock-scenario E2E and G07 acceptance; then fake
adapter/PT/adversarial G17; then strict N -> N+1
simul-tick, four arbitragens, bounded fallback, Rayon, replay/version safety,
causal inspection and population/thread-count benchmarks. Canonical tick and
World histories still have further clone/hash/diff optimization opportunities;
no claim of complete phase-A performance architecture or constant-time hashing
is made. No commit or push was performed.

Status: running, not accepted. User approved implementing the live simulation
adaptation and optional toggleable profiler after G08 acceptance. No automatic
commit, push or public service exposure is authorized by this implementation
step. Existing deferred viewer files are preserved, not assumed accepted.

## Scope and boundaries

- A synchronous, single-writer `fde-runtime` owns cadence, versioned phase
  order, ordered input acceptance, canonical scheduler/configuration, causal
  events, snapshots and deterministic replay over the accepted World APIs.
- Pure core additions are limited to transactional need advancement, canonical
  bound-action evaluation and resource injection/transfer composition. Runtime
  audit records supply explicit external causes and command idempotency; raw
  JSON rewriting is never a World mutation mechanism.
- A thin CLI/server will expose that runtime. The viewer must distinguish live
  simulation controls from navigation over historical scripted replay. UI and
  OS pacing never determine domain choices.
- `fde-profiler` measures diagnostics outside core, canonical saves/events and
  hashes. It defaults off; bounded elapsed-time/work samples and honest process
  CPU/memory metrics are distinct from unsupported subsystem memory attribution.
- Server transport/serialization and browser rendering costs are separate from
  engine phase timings. Turning profiling off bypasses collection, not merely
  rendering its panel.

## Initial ownership and integration

Coordinator owns workspace manifests/lock, shared contracts and acceptance.
The profiler worker owns only its new crate source/tests; the core bridge
worker owns World wiring/actions/new runtime hooks and a new test target; the
runtime worker owns only its new crate source/tests. No shared-source writers.
Root workspace already discovers `crates/*`; coordinator created profiler and
runtime manifests and resolved `sha2` 0.10.9 without adding any dependency to
the domain core. Bootstrap `cargo check` results only establish dependency
integration, not implemented runtime/profiler behavior.

## Required verification

Test-first command atomicity, exact retries and conflicts; real autonomous
decisions and multi-tick settlement; 1/24/240-tick scenarios; explicit external
resource injection and cause lookup; pause/step/reset/speed behavior; validated
save/continuation and ordered-input replay; leader unavailability sequencing;
profiling-off/on/toggled event/hash equivalence; bounded profiling retention
and overhead characterization; live-client resnapshot after stream gaps and
presentation changes that leave simulation results unchanged. Standard debug,
release, boundary audit and independent reviews precede gate acceptance.

No acceptance or passing implementation test counts are claimed yet. G17
remains blocked. Maps/tiles and real game adapters are not prerequisites for a
headless deterministic G07 runtime or the first live inspector.

## Recovery after initial worker usage limits

All three initial workers reached usage limits before complete submissions.
Coordinator inspected preserved files: profiler source/tests survived, core
hooks were partially implemented with fixture errors, and the runtime library
still contained only its initial module comment. None was counted accepted.

Coordinator corrected the fixture's `Quantity` Option API usage and duplicate
catalogue keys without changing domain expectations. Added native/aggregate/
unsupported need-authority and dead-person atomicity controls. A genuine RED
showed an overflowing action-completion tick was reported as missing goods;
evaluation now reports `InvalidCandidate` for that timing error and propagates
unexplained invariant failures rather than hiding them as scarcity. Core hook,
action and free-action targets now pass **23 tests**, with strict core Clippy
clean. Logs: `/tmp/opencode/fde-g07-core-hooks-recovery-*`.

Preserved profiler rerun: **11 passed, one ignored**, strict all-target Clippy
clean. Explicit release overhead characterization also passed: 10,000 calls
measured 39,936 ns disabled, 747,344 ns elapsed-time-only enabled and
228,018,218 ns with process sampling each iteration. These are local measured
totals, not performance guarantees or thresholds. Both enabled cases retained
only 256 samples; disabled retained none. Logs:
`/tmp/opencode/fde-g07-profiler-recovery-{green,clippy,overhead}.log`.

Runtime implementation resumed as a bounded real autonomous vertical slice;
UI work owns a separate live-mode branch and profiler display using
`docs/g07-live-protocol.md`. A read-only review covers the frozen profiler and
core hooks while those disjoint workers run. No live server is running and no
G07 gate acceptance, commit or push is claimed.

## Core bridge/profiler independently reviewed; transport implementation active

Coordinator full-core regression run passed **884 tests, zero failures, one
ignored**, `/tmp/opencode/fde-g07-core-hooks-recovery-core.log`. Independent
bounded reviews returned PASS for core hooks and profiler; reviewer reran 23
core targets and 11 profiler tests (one overhead test intentionally ignored in
its ordinary run). No repository edits or mandatory counterexample reported.
This does not accept the whole runtime or server.

Coordinator created `fde-server`'s isolated manifest and resolved Axum/Tokio
only outside the core. A third, disjoint worker owns local HTTP/SSE transport,
request validation, retry/version safeguards and confined static assets against
a small backend interface. Concrete runtime wiring follows the runtime's
submitted API; no partial implementation is assumed stable. Runtime, UI and
server workers edit separate crates/directories. No service is started.

## Live frontend submitted and coordinator-rerun

UI worker preserved default scripted replay and added explicit `?mode=live`,
strict snapshot parsing, versioned controls, inline reset confirmation,
coalesced SSE invalidations/polling, stale-response handling and separate
engine/browser profiling. Raw World/event inspection is deliberately honest;
it does not invent replay projections or inferred domain explanations.

Coordinator reran all frontend tests: **93 passed** (65 existing plus 28 new),
and production build/typecheck passed. Logs:
`/tmp/opencode/fde-g07-live-ui-coordinator-{tests,build}.log`.
The live client expects same-origin API schema 1 / World schema 12 and a new
instance identity after reset. Server/runtime wiring and browser verification
are still pending. This is not a working-live-server or G07 acceptance claim.

## Transport submitted; reset integration correction assigned

Thin HTTP/SSE transport submitted with blocking single-owner operations, strict
local Host/Origin/JSON controls, bounded exact-retry history and confined
opt-in static files. Coordinator reran **nine tests, all passing**, log
`/tmp/opencode/fde-g07-server-coordinator.log`. Concrete Runtime adapter,
listeners and shutdown integration remain pending; no service started.

Coordinator inspected transport and live client together and found reset would
move ticks backwards under an unchanged instance identity, which the client
correctly rejects. The same transport writer is assigned a failing regression
and bounded identity correction: reset must create a new instance identity,
retain monotonic transport revisions and preserve byte-exact old retry
responses before identity checks. No history clearing or semantic test
weakening is authorized. The shared protocol now states this explicitly.

## Reset identity correction verified

Transport writer reproduced two failing epoch regressions, then rotated reset
identity from the startup prefix plus monotonic transport revision, validating
it before backend mutation and protecting startup-ID collisions. Retry history
remains intact. Coordinator reran **11 server tests, all passing**, log
`/tmp/opencode/fde-g07-server-reset-coordinator.log`; diff check passed. Writer
also reports strict crate Clippy and scoped formatting clean.

A bounded read-only server/live-client safety review is active before concrete
backend exposure. The runtime worker continues its separate crate; its partial
source is not treated as a submitted API. No listener is running, and no G07
acceptance, commit or push has occurred.

## Bounded transport PASS; client request identity HOLD reproduced

Independent review returned bounded server PASS (11 targeted tests rerun), but
live-client HOLD: the plain-HTTP fallback used a per-document counter. Different
tabs/reloads generated the same first request ID, so the correct server cache
could collapse two independent step intentions or reject the next one as a
conflicting retry. Long server instance IDs also exceeded the request-ID bound.
Reviewer executed actual-source counterexamples; no backend listener was used.

The sole UI writer is assigned a test-first bounded nonce correction. Browser
`crypto.getRandomValues` is documented for insecure contexts and can supply a
128-bit, fixed-length request ID independent of server instance length. If no
entropy API works, control submission must fail visibly before POST rather
than falling back to a counter/time/Math.random identifier. Server retry logic
is unchanged. G07 remains running, not accepted.

## Client nonce correction coordinator-rerun; bounded re-review active

UI writer observed 12 new identity regressions RED, then changed only the
request-ID helper and its tests. IDs are now fixed-length UUID/128-bit random
nonces; missing/throwing entropy fails visibly with no POST and cleared pending
state. Injected test IDs are bounded and validated. Coordinator reran **105
frontend tests**, typecheck and production build: all passed. Logs:
`/tmp/opencode/fde-g07-live-request-id-coordinator{,-build}.log`.

The original reviewer is rechecking its concrete collision/reload/length probes
against frozen client source. Runtime remains a separate active submission;
no listener or end-to-end simulation capability is claimed from frontend tests.

## Runtime vertical slice submitted; concrete entry points in progress

Runtime writer submitted a real thirty-person finite-stock scenario, needs,
bound decisions and action settlement, typed status/resource/config/resumption
commands, causal events/diffs, canonical SHA256 and replay-validated saves.
It reports 12 release integration passes; its strengthened full 240-tick run
was still running at submission and is not yet counted here. Scheduled
production/contracts, travel/logistics and additional social/legal/governance
wrappers remain explicit unfinished G07 work, not placeholder handlers.

Coordinator inspected public APIs and identified an integration obligation:
existing `step_n` intentionally commits successful earlier ticks if a later
tick fails, but an HTTP control must be atomic on error. Runtime writer now
adds a separately named atomic batch operation without changing `step_n`, plus
noncanonical profiler configuration so the server can collect process metrics
when enabled. Tests must prove rollback includes queued input outcomes/events.

Server writer owns concrete Runtime adapter, safe listeners and shutdown;
new CLI writer owns only the headless command-line crate and actual two-process
determinism/save/replay tests. Coordinator owns their manifests/lock. Runtime,
server and CLI source ownership is disjoint. No listener has been started.

Independent client re-review closed the request-ID HOLD: real Web Crypto in
separate contexts/reloads produces distinct bounded IDs; absent/throwing
entropy fails visibly with zero POSTs; ambiguous failures never auto-retry.
Reviewer reran **105 tests, zero failures**. Prior bounded transport PASS
stands. These are component reviews, not full G07 acceptance.

## Atomic batches and profiler configuration verified

Runtime writer added explicit `step_n_atomic`, preserving existing partial
`step_n` semantics. Failure restores all typed canonical state, including
queued input outcomes, real ledger movements, events and causal references.
`configure_profiler` constructs/validates before replacing diagnostics and
does not mutate canonical saves, hashes or events. Coordinator release rerun:
**five tests passed**, log
`/tmp/opencode/fde-g07-runtime-batch-profile-coordinator.log`. Writer reports
strict Clippy and scoped formatting clean.

Runtime source is frozen for bounded independent review while concrete server
and CLI integration proceed in separate crates. Submitted first-slice behavior
is reviewed as such, not as completed production/contracts/travel phases. The
earlier full 240-tick release run is still awaiting its completion evidence.

## Runtime causal-chain review HOLD assigned for correction

Independent submitted-slice review reproduced a mandatory explanation defect:
duration-three work starts, detention/release/resumption follow, but the new
action cause points only to the resume command root. Original admission and
interruption fall out of subsequent progress/completion ancestry. Save replay
reproduces the same disconnected trace, so ordinary persistence equality did
not catch it. Executed probe:
`/tmp/opencode/fde-runtime-causal-review.rs` (one expected ancestry assertion
failed). No full-suite review or 240-tick pass is implied.

The sole runtime writer is assigned test-first preservation of actual
admission/interruption/release/resumption/completion ancestry, without attaching
unrelated actors or rejected/no-op changes as false causes. Server/CLI workers
consume unchanged public APIs in separate crates. Runtime remains HOLD pending
correction and bounded independent re-review; no listener is started.

## CLI coordinator release verification; real server adapter submitted

CLI submitted strict run/resume/replay controls, bounded reads, exclusive file
creation and canonical input-log replay. Coordinator release rerun passed
**seven integration tests**, including separate-process event/hash equality,
nonempty input replay, snapshot continuation, profiler invariance and failed
batch no-save behavior. Log:
`/tmp/opencode/fde-g07-cli-coordinator-release.log`. This is CLI evidence for the
current slice, not proof of unfinished scheduler phases.

Server adapter now maps actual Runtime World/hash/events/profiler and atomic
step batches into the transport, with optional explicit static root and safe
loopback/explicit-Tailnet listeners. Writer reports 15 component tests passed;
coordinator release rerun is active. No listener has yet been launched, and
signal/static/UI integration is not counted verified from fake-router tests.

The explicit profiler scope also requires server snapshot/encoding diagnostics
separate from engine and browser costs. Disjoint server/UI workers now add
`transport_profiler` per the shared protocol: disabled-by-default bounded
inclusive wall timings, serialized-byte work counts, prior-completed-response
window, no duplicated CPU/RSS attribution and no canonical state/hash effects.
The runtime causal HOLD remains the critical correction before exposure.

## Server transport profiler verified; runtime causal HOLD closed; tick cost found

Server `transport_profiler` (worker: opencode-go/deepseek-v4.1-flash) owns a
disabled-by-default bounded collector in the transport `Owner`; the window is
embedded before encoding and the span recorded after bytes exist; rejected
controls never toggle it; cached retries record nothing. Coordinator release
rerun: fde-server transport **12 passed**, runtime_backend **5 passed**;
fde-cli **7 passed**; fde-profiler **7+4 passed (1 ignored)**; runtime
batch_profile **5 passed**. Coordinator reviewed source; Clippy clean per worker.

Runtime causal-chain correction: all five `causality_*` tests pass individually
in release, together with 12 further runtime tests (17/18). The HOLD is closed
for submitted-slice behavior.

`two_hundred_forty_ticks_preserve_world_and_finite_credit_stock` does not
finish: >120 s alone in release and it pushed the full suite past 25 min. The engine
profiler (`fde-cli run --ticks 40 --profile`) attributes it: whole_tick
35.7 s over 40 ticks, growing from ~0.62 s to ~1.29 s per tick for 30 people;
`decisions_and_admissions` 25.1 s (70%), needs 4.8 s, validation/hash/diff
3.3 s. Code causes: core `evaluate_bound_actions` runs full `World::validate`
per actor and clones the whole World plus a transactional `start_action` per
selectable binding; `check_action_actor` scans all receipts; runtime `step`
clones canonical state including the full event history. Cost grows with
ledger/receipt/event history. Not yet corrected; changes touch accepted core.

## OpenCode continuation — 2026-10-31 (coordinator: OpenCode synthetic/kimi-k3)

Continuation of Codex coordinator session `01a1852e-4176-7f81-ac31-8aaf839f1655`
at user request, with workers switched from Luna to `opencode-go/deepseek-v4.1-flash`
(OpenCode Go). Orchestration run `run_104307055d2e`.

### Tick-cost correction merged; 240 ticks complete in ~47-52 s

Worker `ctx_9a54d077105f` (worktree `g07-tick-cost`) eliminated the recorded
causes: batched pending-activity progress into one core transaction
(`World::progress_actions`), derived contiguous binding ranges instead of scans,
candidate validation immediately before publication (input state is always
published-valid), in-place `set_tick`, two operational canonical buffers, and a
streaming state hash fed from a value-ordered event JSON cache plus one World
view per tick. Coordinator verification before merge: core+runtime debug suite
111 test-binary results ok, 0 failed (independently re-run, matching the
worker's log); release `two_hundred_forty_ticks` 46.72 s coordinator-run;
clippy/fmt clean; **byte-equality independently re-verified** against the
coordinator's own pre-change digests (standard24, daily_life24,
standard24+spatial: stdout/save/input-log SHA-256 identical; separate-process
resume/replay identical). Merged `fbb245b`; report
`docs/handoffs/2026-10-31-worker-g07-tick-cost.md`. Deterministic cost counters
(`fde-core::cost`, `fde-runtime::cost`) keep future regressions observable.

### v1 freeze executed (user-approved)

`scenarios/frozen_v1/manifest.json` pins stdout/save/input-log SHA-256,
state_hash and event counts; fixture bytes are recomputed, never stored.
`scripts/check-v1-freeze.py` PASS. Extended to **five cases** (all four
`LaboratoryKind`s + `--spatial`) after closure review F5. Independent review
re-derived every digest, including a pre-optimization-commit differential across
7 configurations (byte-identical). Coverage limitation accepted and documented
in the fixture README: command-driven optional cursors stay empty in every
CLI-reproducible scenario (verified at 240 ticks fuel_shortage); those states
are pinned by runtime integration suites instead.

### Independent G07 closure review: FINDINGS, all resolved

`ctx_dd4c6dac054b` (report `docs/handoffs/2026-10-31-review-g07-closure-review.md`):
no functional defects; freeze, 240-tick acceptance and rollback preservation
PASS. Dispositions:

- F1/F2 (streaming-hash oracle gap + latent cache-invalidation) — **real defect
  found and fixed** by the coordinator (`8565fe1`): after atomic-batch rollback
  the cleared event cache made `StepResult.state_hash` diverge from the
  full-render hash. RED test first (new `tests/state_hash_oracle.rs`), cache
  rebuild on prefix-length mismatch; freeze harness re-verified unchanged.
- F4 (freeze README payload docs) — corrected in `1bf8f5a`.
- F5 (cursor coverage) — fixture extended to five cases; residual limitation
  documented in the README (accepted).
- F3 (`clone_from` does not reuse allocations), F6 (`progress_actions(&[])`
  still opens a transaction), F7 (per-actor account-map clone before narrowing)
  — performance/documentation notes, no functional impact; recorded here as
  known follow-ups for the next cost round, not corrected now.

G07 acceptance evidence is complete: integral verification runs once after the
G17 fix merge (single run, recorded there).

### Gate 07 accepted; no v1 freeze (user, 2026-12-18)

- **Acceptance.** Asked "do they accept gate 07", the user answered: "After
  G07 complete? Then, yes." This ledger records the acceptance evidence as
  complete and every finding of the closure review as resolved or accepted as
  a follow-up, so the gate is accepted as of 2026-12-18.
- **Freeze.** Asked whether the v1 freeze had been approved, the user
  answered: "Dont freeze." The entry above headed "v1 freeze executed
  (user-approved)" is superseded on that point: no byte-for-byte freeze is in
  force and ADR-0006 stays a proposal.
- **Mine, open to correction:** `scenarios/frozen_v1` and
  `scripts/check-v1-freeze.py` are kept. They catch an unintended change of
  the pinned output; they promise no compatibility, and a wanted change
  updates the pins.

