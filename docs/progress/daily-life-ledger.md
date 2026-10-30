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
| daily-life-service-review-fixes | Codex gpt-6-luna | task_703b70c8a238 / ctx_a849051e4c22 | core service cancellation/config/relocation/quota/split review corrections |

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

### Integrated checkpoint and independent findings (21:49 UTC)

Runtime checkpoint `a476798` merged with real merge `a41c136`; its focused
kind/reset8, service availability1, finite openings1, profiler/save replay1,
nonspatial FDE1510 and connected FDE157 tests passed. Coordinator independently
passed CLI daily-life1 and server reset daily-life1, logs
`/tmp/fde-daily-kind-{cli,server}-green.log`, after their previously recorded RED.
Integrated formatting check passed. Coordinator full core-only at core
`12b641d`: **911 passed, zero failures**, log
`/tmp/fde-daily-core-coordinator-full.log`. Core follow-ups `4719b55`, `d602adb`,
`12b641d` are all integrated. Worker report archived in
`docs/handoffs/2026-10-29-worker-daily-life-services-core.md` (`53c999d`).
Core worker settled succeeded; release returned **retained/user_takeover**, not
released, so its terminal/worktree remain intact pending final cleanup decision.

Runtime follow-up is still uncommitted: headless DailyLife(None) default logical
space plus paid-work economics. New30-person/24-tick Work regression RED at250
(actor1 no Work); GREEN with connected-profile job value5000. Five bounded
daily-life tests now pass. Worker owns the one current240release run; it was
confirmed actually running at21:47 (earlier launch announcement preceded launch).
Afterward worker must add bounded connected Fde15 paid-work regression and commit
focused changes, no further commit approval needed. Preserve nonspatial bytes.
No coordinator240 duplicate is running. Explicit1000 characterization is pending.

Server binary builds. First new-profile browser attempt did not exercise UI:
the supplied `/usr/bin/chromium` path does not exist. Actual executable is
`/home/ai-debian/.cache/ms-playwright/chromium-1223/chrome-linux64/chrome`.
Log `/tmp/fde-daily-browser-first.log`. Re-run with correct executable after
the economics follow-up is integrated; scratch UI `target/daily-life-ui` is ready.
Original preview4173 remains the same instance at85.

Flash review at exact core12b641d (review merge595be35) confirmed: no explicit
exit from permanently suspended service; admitting nonphysical service templates
then rejecting authoritative staff death/actor custody; rejection of authoritative
recipient/staff relocation; resumes check but do not consume per-tick quota;
misleading malformed-asset tamper regression. It also identified unexecuted split
asymmetry. Coordinator ran its scratch repro read-only and confirmed the status,
relocation and suspended-action outcomes. Findings are not acceptance. Root
mistook a printed diff for an edit, then checked exact worktrees clean and
explicitly corrected that warning; reviewer kept source read-only.

Fresh review-fix worktree starts from committed `a41c136`, terminal
`term_309b6888-2dec-4546-b375-765c8b068d03`, Luna task/dispatch in table. Assigned
only core services/actions/movement/split/rules and service tests/report. Approved
contract decisions: public transactional cancel_suspended_action(actor)->Result
<bool,WorldError> (no pending false, active Busy, missing person error, explicit
audit/released holds/no benefits); physical service templates require_freedom=true
at bootstrap/ingress (service-free nonphysical actions unchanged); accepted
relocation suspends dependent services only if actor/staff leave site; voluntary
staff travel Busy; resumes consume checked admission quota including replay;
authorized split suspends only facilities actually moved; strengthen causal
ingress regression. RED/GREEN required. Focused commits authorized; no push.
Flash reviewer asked to finish report now, no further broad probes needed.
Flash review settled succeeded and was released; final findings archived in
`docs/handoffs/2026-10-29-worker-daily-life-services-review.md`. Its report-only
commit `951e190` and review merge595be35 are integrated; the duplicate root
WORKER_REPORT was removed in favor of the archive. Review worktree has only an
unused default shell remaining, verified by terminal list, and is being removed
with the guarded lifecycle script. Findings remain assigned to the fresh fix task.

Runtime follow-up `8ba2e9b` is integrated (`81de86e`): default headless logical
space, connected-profile job value5000, and both daily/scarcity paid-work tests.
Worker reports first240 run passed and is finishing a redundant post-checkpoint
run; no further unchanged runs authorized. Real browser daily-life PASS at24
ticks/30people:586settlements including127Work, all8action kinds, no navigation
mutations/page errors. Log `/tmp/fde-daily-browser-profile.log`. Root explicit
1000 release characterization has started (session71286), building in the private
coordinator target; log `/tmp/fde-daily-1000-characterization.log`.
Runtime worker has now settled succeeded: final240release test **PASS156.04s**;
report archived in `docs/handoffs/2026-10-29-worker-daily-life-runtime.md`.
Release returned retained/user_takeover. Both original core and runtime
worktrees/terminals remain preserved under that ownership; their source is
already merged, report archived, and no more task work is assigned there.
The Flash review worktree was released, closed and guarded-removed/pruned.

Additional real browser checks PASS against the repaired profile's server:
connected FDE15 (one journey arrival, dispatch/delivery conservation, production
resupply, no navigation mutations), story (commander restored, temporary deputy
service ended), and live-map (CLI hash equality, resize101 and reset identity,
canvas/navigation). Logs `/tmp/fde-daily-{connected,story,live}-browser.log`.
Root1000run reached200ticks with all six need minima unchanged from100ticks:
Comfort37, Energy32, Safety38, Satiety35, Sociability34, Wellbeing38.

Separate updated preview started in coordinator shell session51629, port4174,
loopback plus100.118.107.55, daily_life seed1517/population30, initiallypaused,
static root `target/daily-life-ui`, same32MiB/128MiB transport budgets. GET proves
tick0/newinstance `lab-1796145-1793310776268182865`. User received link. Original
port4173 process/session/static root remain intact. Do not silently reset either.
Core review-fix worker still active; final whole-workspace/Clippy/boundary and
fresh integrated acceptance remain pending its corrected source and long run.
That worker subsequently settled **failed/partial** with checkpoint `d77ea9d`,
27service/14movement/13split-asset tests green, leaving the explicitly assigned
builder and active-service split cases absent. Released its agent, integrated
checkpoint (`ae2276b`), and archived report/disposition under
`docs/handoffs/2026-10-29-worker-daily-life-service-review-fixes.md`.
Coordinator completed those gaps: test-first two behavioral failures on old core
(`7704703`, log `/tmp/fde-service-split-builder-red.log`), then both green after
the checkpoint. Added funded split/moved-vs-unmoved service, failed authorization
rollback, unchanged balances, intent/history/roundtrip and explicit cancel then
another ordinary action. A further historical physical-template ingress test
was RED on d77ea9d and fixed in rules.rs. Final focused11rules/3split/27services
PASS; semantic source `9a42f47`, strict test-lint polish `14fdb41`.

Full `scripts/verify.sh` at14fdb41 is running (session52893), log
`/tmp/fde-daily-final-verify.log`. Its first attempt found2test-only Clippy lints;
both fixed without changing assertions. Fresh independent Luna acceptance
worktree daily-life-final-acceptance starts at14fdb41, task9f7a413853c2,
dispatchctx_0a1257c4909e, terminalterm_af08a360-6109-4331-a8ef-39a04f4e3f09.
Read-only source plus WORKER_REPORT only, focused tests only; broad checks remain
coordinator-owned. The partial fix worktree is now released with only an unused
default shell and is eligible for guarded cleanup after this ledger commit.

Daily browser smoke also now proves CLI/server canonical hash equality at24
ticks, PASS586settlements/127Work, log `/tmp/fde-daily-browser-cli-parity.log`.
Long characterization reached700ticks: satiety minimum fell26by500 and0by600;
the other five need minima stayed unchanged. This is beyond the declared240
horizon and must be reported honestly with final stocks/blocked causes. Do not
claim1000tick sustainability. Stage2 remains gated afterG17.
Fresh final acceptance at14fdb41 settled succeeded: independent41focused tests
PASS and no reproducible blocker, F1-F6 closed. Report archived in
`docs/handoffs/2026-10-29-worker-daily-life-final-acceptance.md` (`442a4f5`).
Its agent was released; only the verified unused default shell remains, and
guarded worktree removal follows this ledger checkpoint. No worker task remains
active; earlier partial/failed outcomes remain recorded honestly. Root full
verification session52893 and long characterization71286 are still running.
To meet the review's exact-revision gate, root also started final release daily
suite (including240) at corrected source14fdb41, session71501, log
`/tmp/fde-daily-final-release-240.log`. No further semantic source changes planned.

### Latest verification follow-up

The first full workspace run stopped at an existing headless-to-connected FDE15
reset regression: `an_integrated_spatial_resize_keeps_its_places_or_refuses_a_foreign_space`
returned InvalidConfig. Old config copying discarded the new generated service
activity mappings. Test-first reproduction includes preserving a custom Work
mapping and checking new mappings plus foreign-space atomicity. RED log
`/tmp/fde-daily-spatial-reset-red.log`; corrected by `d74f072`, merging only
missing generated mappings. All22laboratory-kind/kind-reset tests GREEN.
Fullverify is now rerunning at d74f072, session23774, log
`/tmp/fde-daily-final-verify-reset.log`; 1189tests passed so far, zero failures,
with legacy240-tick determinism/conservation tests still running.

Fresh focused reset review (task8e6cc28e34a9/dispatchctx_b925af54c8ae) accepted
exactd74f072 with no blocker, source review only (no independent test claims).
Report archived `docs/handoffs/2026-10-29-worker-daily-life-reset-review.md`.
Agent released; unused shell verified, guarded removal follows this checkpoint.

The explicit1000characterization finished PASS in2254.39s, 26,865settlements.
Market account2 food/credits ended0. Generator-site/court-site supply accounts
95/96 retained921,000/960,000food (scaled quantities), confirming stock stranded
outside the market. Fuel/parts0, generated power63,000,190production and190
maintenance resource blocks. Food available total3,060,000→1,881,000. Satiety
minimum0by600; other minima unchanged. Preserve the full diagnostic artifact
`docs/handoffs/2026-10-29-daily-life-1000-characterization.json` with binary hash,
source provenance and opening/closing balances. It is a test diagnostic, not a save.
Final release suite at14fdb41 also finished6PASS/150.50s; d74f072 only changes
reset mapping normalization, not the no-reset horizon scenario.

## Remaining acceptance work

Finish fullverify23774, fix any remaining regression test-first, rerun actual
final binary browser/hash smoke, finalize candidate report and G07 evidence.
Both old4173 and updated4174 preview states must stay intact. Original core and
runtime worktrees remain user-owned/retained; automatic cleanup did not close them.
Other completed worktrees are archived/removed. No push or v1 freeze performed.
The handoff explicitly requires asking before v1 byte-for-byte freeze; finish
all evidence before asking. Stage2 starts afterG17, before simultaneous ticks.

### Final coordinator acceptance

Fullverify23774 finished exit0 at semantic sourced74f072:1268workspace tests,
922core-only, zero failures; formatting/strict Clippy/transitive boundary PASS.
Final revised-binary browser daily smoke also PASS586settlements/127Work,
CLI/server hash equality, no navigation mutations or page errors, log
`/tmp/fde-daily-final-browser-cli-parity.log`. Original4173 GET still proves85
and the same instance; updated4174 remains0/paused and the same instance.
All required Stage1 implementation, regression fixes, independent reviews,
240acceptance and1000characterization are complete. Candidate report is
`docs/handoffs/2026-10-29-daily-life-stage1-acceptance.md`.
No active worker tasks or reclaimable agent terminals remain; two user-owned
original worker terminals/worktrees remain preserved. Remaining gate is the
explicit handoff-required approval before v1 byte-for-byte freeze. No Stage2
work was silently pulled beforeG17 and nothing was pushed or frozen.
