# Daily-life side plan implementation

Authoritative approved plan: `docs/plans/2026-10-29-daily-life-recovery.md`.
Stage 1 runs before G07 freeze; Stage 2 autonomy/travel purse/recovery/building
construction is explicitly after G17 and before simultaneous ticks. Nothing
is frozen or pushed. Preserve existing running preview/session/static root.

## Active round

Orca executable `/home/ai-debian/.config/orca/cli/bin/orca`;
Run `run_3de5a8e19710`, coordinator
`term_3e6e76cc-3fd7-4336-9359-fe8cdfe8c1c1`.

| Worktree | Agent/model | Task / Dispatch | Ownership |
|---|---|---|---|
| daily-life-runtime | Codex gpt-6-luna | task_ad7c43737586 / ctx_0f705829288c | runtime scenario/lib, new helper, scenario tests |
| daily-life-activity-ui | OpenCode Go DeepSeek v4.1 Flash | task_0696fdfffa7e / ctx_62df93eff95a | replay model/components/tests, optional new smoke/script entry |
| daily-life-services-core | Codex gpt-6-luna | task_20034fd61115 / ctx_08af3ea11b67 | core world.rs/actions.rs/new services.rs/new tests, narrow operations occupancy hook |
| daily-life-services-review | OpenCode Go DeepSeek v4.1 Flash | task_a36cff097f2a / ctx_ee74ef86f007 | read-only core review; WORKER_REPORT.md only |

Core scope was explicitly extended to `world/rules.rs` for immutable service
definitions/bindings in rule history and ingress validation. Dynamic legitimate
asset ownership changes should make a stale declaration unavailable, not make
unrelated otherwise-valid lifecycle transactions permanently invalid. Bootstrap
still requires matching current ownership/site/Facility role. Historical claims
must retain actual intent/revision provenance. No unassigned subsystem edits.

Coordinator also owns new `runtime/tests/daily_life_characterization.rs`, an
explicit ignored-by-default 1000-tick release characterization, which must be
run explicitly and report need minima, completed actions, blocked outcomes and
ledger work. Daily life must have a declared finite production/maintenance
operating horizon, rather than remove scheduled production to hide shortages.
This target currently awaits DailyLife enum/core prerequisite; no GREEN yet.

Runtime/UI branch from committed plan `10d884e`; core branch from committed
test-first host requirements `d5d9ae2`. Main has committed host entrypoint
wiring (`2c142a3`); it references DailyLife which is not merged yet, so main is
temporarily not compile-ready. No source copying into worktrees.
All workers use separate disk targets/TMPDIR, one build job, incremental off,
debug symbols off. `.task-target` caches in worker trees are not source and must
not be committed. Root target remains `target/codex-coordinator`.

Runtime original dispatch `ctx_c224f5caa197` stopped without worker_done: its
transcript proves a mistyped terminal ID (`...12d16966` instead of
`...12b16966`) caused stable_pane_required, then coordinator-only check --run
caused consumer_fenced. Correct check had succeeded but its 1500-token output
truncated the unacknowledged FIFO message batch. This was an orchestration
mistake, not source/test failure. Coordinator inspected exact errors and the
final stopped turn, used worker-stop, and retried the SAME Task/worktree with a
fresh Codex Luna session. New dispatch `ctx_0f705829288c`, terminal
`term_afd8ecce-94b3-4bf3-9116-930d7ac79614`; old work and evidence preserved.
Self-contained continuation includes exact service API and all corrections.
Core worker remains active; UI is settled/released/merged and worktree removed.

Core scope additionally includes narrow `world/legal.rs` staff-status
reconciliation and minimal `people.rs` ServiceUnavailable interruption reason
and checked physical-activity suspension; do not falsify custody/resource-loss
history. Staff death/detention must be accepted and interrupt dependent service
without benefits from unavailable staff. Focused RED/GREEN required.

## Coordinator test-first evidence

UI worker completed successfully and was released. Reviewed source committed
`33e0f5e`, merged with `--no-ff`; coordinator independently reran **338**
frontend tests and typecheck, PASS. Worker scratch build PASS. Report archived
`docs/handoffs/2026-10-29-worker-daily-life-activity-ui.md`. Full Rust/browser
acceptance remains pending; current preview is untouched. New panel uses full
receipts, tick-aged decisions and block/recovery evidence, location labels and
partial-evidence warnings; no domain mutation logic. Coordinator review may
polish technical UI copy before acceptance.

Coordinator review added failed/suspended remote-contract regressions: RED
**2 failed / 13 passed** (`host` dispatch shown instead of `blocked`), log
`/tmp/fde-daily-contract-status-red.log`. Fixed those states to require operator
review, and simplified the panel's implementation-heavy copy to describe actual
completed actions and operator dispatch. Integrated frontend now **340 passed**,
typecheck PASS; logs `/tmp/fde-daily-ui-integrated-{tests,types}.log`.
This is component acceptance, not a Rust/daily-life/browser completion claim.

Coordinator added `npm run smoke:daily-life` with a real listener/Chromium
24-tick, 30-person scenario, full receipt count, pagination, map hash/no-mutation
checks and graceful shutdown. Component run against the existing FDE15 binary
PASS: 537 actual settlements, including174work, no navigation mutations/page
errors. Log `/tmp/fde-daily-ui-current-runtime-smoke.log`; scratch UI build
`target/daily-life-ui`. This does NOT establish daily_life runtime acceptance;
the default smoke must still pass against the final new binary/profile.

Core focused source now reports12tests GREEN, including staff death/detention
and explicit resume. Coordinator authorized one focused local source checkpoint
commit to unblock runtime compilation; this does not accept known lifecycle or
scaling gaps. Core task continues with review and full verification. No dirty
source may be copied between worktrees. Core checkpoint `434210a` now has
14 focused tests, independently rerun by coordinator PASS (log
`/tmp/fde-daily-core-coordinator-focused.log`). Real merges into runtime
`79eb969` and main `20db67c` unblock scenario compilation; final acceptance is
still held. Fresh Flash review starts at exact main `20db67c`.

Core scope explicitly includes a narrow `world/lifecycle.rs` service-only hook:
an authorized facility ownership novation suspends affected active services,
preserving their pending intent and releasing reservations/staff/slots. No
automatic reauthorization under the new owner, and completed historical service
claims remain valid. Real lifecycle RED/GREEN and rollback/roundtrip required.

Coordinator review found runtime facility declarations lacked the core-required
`metadata.facility_kind` and declared total service slots above role capacity.
Runtime worker corrected both while retaining host `metadata.kind`; finite
facility capacity is checked three times population for three service areas.
Core checkpoint remains requested while the full core rebuild runs. Additional
review requests cover service availability after facility ownership changes,
ingress occupancy/staffing, history validation and updated final reporting.
Root long-run report now includes opening/closing available stock by account
and resource (`ad4e206`), rather than only action and ledger counts.

Further runtime review found missing-site actors were offered service actions
without bindings; worker now omits those actions and tests evaluation refusal.
DailyLife(None) also needs an explicit default logical three-site space so the
headless library profile remains functional; this new-profile change must not
alter Standard or nonspatial Fde15. Focused RED/GREEN requested before runtime
checkpoint and 240-tick run. Existing preview GET confirms same instance at85.

- Server reset `kind: daily_life` RED: HTTP400 INVALID_JSON, expected200;
  command `cargo test -p fde-server --test host_controls daily_life_reset -j1`,
  log `/tmp/fde-daily-kind-server-red.log`.
- CLI daily_life RED: unsupported kind and nonzero process;
  `cargo test -p fde-cli --test cli daily_life_kind -j1`,
  log `/tmp/fde-daily-kind-cli-red.log`.
- Prepared parser/help/map/snapshot/reset wiring in CLI/server. Wire/CLI kind
  `daily_life`, enum `DailyLife`, snapshot id `laboratory-daily-life`; generated
  map shares the existing three FDE15 logical sites. CLI daily life always
  supplies a connected space, even without `--spatial`. GREEN awaits runtime.

## Approved service contract

Public reexports through `fde_core::world`: ServiceId(u64), ServiceDefinition,
ServiceBinding, ServiceCapacity, ServiceStaffing, ServiceAssessment,
ServiceAvailability and ServiceUnavailableReason. Definition: version/id,
facility AssetId, owner OrganizationId, site LocationId, allowed action IDs and
kinds, capacity concurrent/per_tick, staffing minimum/eligible staff. Separate
versioned actor/action→service binding preserves existing ActionBinding callers.
World::with_bootstrap_services(definitions,bindings), assess_service(actor,action).

Facility must exist with matching owner/site and OperationalConfig Facility
role. Actual occupancy/staff and finite admission quotas are enforced at shared
evaluation/start boundaries, with action interruption/resume/rollback/history.
Self-service minimum0 must select no staff. Staff cannot also act/travel/operate
or serve overlapping claims; operations and services exclude each other's
occupied facility/personnel. Shared-facility total use is bounded. Suspension
releases physical slot/staff but preserves pending assignment; resume reacquires.
Immediate completion still spends the tick quota. Service claims/history need
original IntentId provenance and tamper validation; empty state omitted for old
goldens. Core stays pure deterministic synchronous. No core scoring change.

Runtime must repair BOTH connected Fde15 and DailyLife; Standard/nonspatial
FDE15 remain byte-compatible. Scarcity fuel/parts/host dispatch remain deliberate.
Keep stable IDs (accounts1/2/3, people4.., escrow n+4, old travel wallets), append
local site accounts. Redistribute aggregate opening food/credits, do not mint.
Use canonical map asset IDs generator-directorate(site1), market-cooperative(2),
district-court(3), explicit service capacity/facility metadata. Test paid work
and food per site/actor rather than counting arbitrary rest as success. Ensure
new free Wellbeing relief does not permanently dominate work valued at zero.

## Early UI review comments delivered

RouteSummary locations must say Location N, never Account N or account labels.
Malformed receipts must not become complete known-zero/partial counts.
Last blocked event is tick-labelled historical evidence; later recovery must
not be shown as a current shortage. Keep absent event-window evidence unknown.
Cumulative action totals derive from full world.receipts, never recent events.
All these require focused regressions, not assertion removal.

## Next

Process/ack inbox, review core prerequisite and merge after real tests, then
allow runtime worker to consume that commit. Review/merge UI independently.
Finish host integration, actual daily/scarcity tests and 240/1000 characterization,
frontend/browser plus full integration checks, fresh independent acceptance.
Archive reports, release settled workers and guarded-remove worktrees/branches.
Do not stop at component completion or start Stage 2 before G17. The preview
remains the user's existing paused/running instance until explicitly replaced.
