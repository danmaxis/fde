# G07 independent acceptance review

Reviewed `4e1a88b839409387efb247446fbf97704e8eae9c`, all **29 commits** in `b47bbc1..4e1a88b` (corrected by the user). Overall verdict: **HOLD**. Do not freeze the complete byte-for-byte v1 contract yet.

The integrated scarcity/justice scenario is substantive, maintenance really consumes stock, and the previous arithmetic/custody fixes are retained. However, §3.B requires implemented scheduling, a connected laboratory, and tuning controls. The current implementation still leaves governance/lifecycle and aggregate operations outside the runtime, splits the spatial and three-faction laboratories, and lacks a live tuning surface. A real HTTP probe also reproduces an unknown-field-refusal defect. Passing tests do not close these scope gaps.

This was a read-only implementation review. No tracked file was changed, committed or pushed. Temporary probe tests are removed before delivery; this report is the only new deliverable. The pre-existing untracked `REVIEW_BRIEF.md` is preserved.

## Verdict per §3.B item

| Item | Verdict | Evidence and limits |
| --- | --- | --- |
| 1. Authoritative inputs/observations | ACCEPT WITH FOLLOW-UPS | Ordered acceptance, optimistic identity/version checks, status-first application and audited rejection. Immediate non-status commands execute in the opening command phase; see phase-order decision below. |
| 2. Deliveries/availability | ACCEPT | Due contract arrivals precede maintenance/production, stable shipment order and dispatch cause cursor. Route availability and journey progress have runtime tests. |
| 3. Production/maintenance | ACCEPT | Explicit first tick/cadence/IDs, finite declared quantities, real receipted production and maintenance sink ledger entries, typed blocked outcomes. |
| 4. Contracts/consumption/payments/wages/arrears | ACCEPT WITH FOLLOW-UPS | Local periods and remote arrivals scheduled; food consumption and work wages use real accounts/reservations. Remote dispatch remains host-driven. Arrears are defensively represented but unreachable on the tested valid local-contract path, rather than an exercised runtime outcome. |
| 5. Needs/eligibility | ACCEPT | Living people advance needs once, including nonautomated actors; custody/death/busy actors are filtered before admission. |
| 6. Sequential decisions/admissions | ACCEPT | Stable PersonId order, composed admission regression against sequential calls, retained 12-tick golden. |
| 7. Activities/travel/operations | HOLD | Activities and logical journeys progress; aggregate `World::execute_operation` has neither a runtime command nor a declared runtime schedule. Existing core APIs do not satisfy scheduling. F1. |
| 8. Justice/governance/succession/institutional lifecycle | HOLD | Due host-resolved justice inputs execute once after journeys; custody and status composition supplies cover/succession. Governance and formation/split/merge/dissolution have no runtime schedule or command. F1. |
| 9. Validation/events/diff/hash | ACCEPT WITH FOLLOW-UPS | Candidate tick validated before commit, deterministic hash and replay validation; scheduled arithmetic failures abort. Finish phase placement and contract decisions before freeze. |
| Explicit cadence, identity, cause and limit for every job | HOLD | Present for implemented jobs, absent for the missing jobs. §2 budget preflight also incomplete. F1/F5. |
| Three factions, independents, facilities/resources/routes connected to runtime | HOLD | FDE-15 has factions/resources/accounts but no spatial runtime; standard/spatial laboratory has one organization. Generated market geometry does not supply the missing integrated routes/facilities. F2. |
| 24×24 world and 32×32 quadrant in addon/Vue | ACCEPT | `LabWorld::generate` declares these dimensions; geometry stays in `fde-environment`, not core. Browser verification limits recorded below. |
| People/factions/accounts/contracts/logistics/causal inspectors | ACCEPT WITH FOLLOW-UPS | Real World projections, read-only panels and causal selection; event-window truncation and scale limitations remain explicit. |
| Audited controls and validated tuning | HOLD | Host commands/reset/pacing are audited/validated, but no live tuning metadata/editor or tuning route connects to runtime configuration. F3. |
| Separate engine/transport/browser profiler | ACCEPT | Distinct collectors and diagnostic windows, engine on/off equality, justice duration extends existing sample. No fake subsystem memory attribution. |
| Integrated fuel shortage → economic consequences → arrest/cover → resupply/recovery | ACCEPT WITH FOLLOW-UPS | Runtime FDE-15 tests exercise the actual chain and both legal outcomes. Browser smoke does not assert post-resupply production, and this story lacks the required spatial integration. |
| Suspension/titular/eligible cover/guilt/innocence/history | ACCEPT | Runtime and core tests cover active co-holder or temporary holder, removal versus restoration, ended temporary service and preserved history. Custody is not guilt. |
| Real listener/reconnection/resnapshot/reset identity/clean shutdown | ACCEPT WITH FOLLOW-UPS | Real TCP probe confirms command route, kind-switch epoch/identity, cached retry and exit 0 on SIGTERM. Reconnection/gaps are covered in client/router tests; existing browser smokes do not themselves prove a forced real-stream reconnection. |

## Findings, ranked

### F1 — High — PLAUSIBLE: the complete scheduled pipeline is still missing domain work

Locations: `crates/fde-runtime/src/lib.rs:250` (exhaustive command payload), `:840` (early scheduled work), `:1152` (last scheduled phase); `crates/fde-runtime/src/justice.rs:1`; `crates/fde-core/src/world/operations.rs:740`; `crates/fde-core/src/world/lifecycle.rs:596`.

Concrete gap: a host wants an authorized aggregate operation or an institutional merge/dissolution to occur at tick N through the composed runtime, persist pending work and its cause, and replay it. No payload or scheduler can represent that request. After journeys the runtime calls only `justice::run_due`, then validation. The core APIs exist but are unreachable through this runtime. The justice module explicitly limits itself to host-resolved legal inputs; that is useful implemented scheduling, but does not implement governance/lifecycle scheduling.

```rust
justice::run_due(&mut candidate, next)?;
self.profiler.extend("scheduled_work", next.get(), start, 0);
let start = self.profiler.start();
candidate.world.validate()?;
```

Evidence is exhaustive source inspection, not a fabricated failing operation fixture, so this is marked PLAUSIBLE. Missing scheduling is not evidence that the underlying core domain behavior is defective. Implement bounded, identified host-resolved jobs with explicit cadence/due tick, authority data and causal cursors; do not move world-specific authority policy into core. Test phase ordering, rejection/rollback, save/continuation/replay and actual outcomes. Resolve the nine-step contract before freezing events/hashes.

Phase-order decision: `lib.rs:807–817` executes every immediate Justice input, including findings, before arrivals/production/needs; a due Justice input executes at `:1156` after activities/journeys. Custody may also suspend offices synchronously in phase 1. This preserves the required early authoritative custody behavior, but the distinction between authoritative observations and judicial/governance execution must be explicitly reconciled with §3.B step 8. I do not claim that every immediate judicial input is an invalid phase-1 observation; the current contract leaves this distinction unresolved. Changing it after freeze changes events and potentially decisions.

### F2 — High — PLAUSIBLE: no connected three-faction spatial laboratory

Locations: `crates/fde-runtime/src/scenario.rs:1212–1233`, especially `laboratory_space: None`; `:125` (`Fde15` rejects space), `:111` (organization counts); `crates/fde-environment/src/laboratory.rs:183`; `crates/fde-server/src/runtime_backend.rs:182` (geometry-only presentation label).

Concrete gap: run FDE-15 and inspect the commander, generator, court, resupply and routes on the laboratory map. The three-faction fixture declares “no native environment or map”, has no runtime locations/routes, and refuses any supplied space. Its generated display map is labelled `geometry-only`. The spatial standard/fuel fixtures do not supply three factions. A market placement is not a generator/court/facility or a working route.

This is statically established and already partly acknowledged in the ledger; no new failure probe was needed. Connect the declared faction facilities and routes to canonical runtime locations and flows, with addon geometry remaining external to core. Add an integrated server/browser scenario demonstrating that connection. Initial World, scenario-kind rules and fixture hashes will change, so finish before v1 freeze.

### F3 — Medium — PLAUSIBLE: validated tuning exists only below the live laboratory surface

Locations: `lab/replay/src/components/LiveSimulation.vue:164` (controls); `crates/fde-server/src/lib.rs:710–758` (complete control dispatch); `crates/fde-runtime/src/lib.rs:274` (`SetNeeds`); `crates/fde-host/src/lib.rs:454` (`ConfigRegistry`).

Concrete gap: change a documented need-decay parameter through the live laboratory, inspect its valid range/current revision and replay the accepted change. The UI exposes seed/population/kind, pacing/profiler and host inputs; the server only admits inject/status/justice domain inputs. It deliberately rejects `set_needs`. The reusable host registry is not connected to the live runtime/UI. Selecting a fixture and changing speed do not provide scenario tuning.

Evidence: no tuning metadata/editor/control path in the inspected live components or server routes; the HTTP guard is `if !["inject", "status", "justice"].contains(&kind) { return None; }`. The runtime's `SetNeeds` audit/replay test proves only the lower-level capability. Add a validated, versioned tuning consumer and audited route, preserving the command subset through a separate explicit contract if appropriate. Finish its revision/input/event contract before freeze. Mid-epoch production-schedule editing alone need not be mandatory if clearly declared outside the accepted tuning surface.

### F4 — Medium — CONFIRMED: null-valued unknown payload fields bypass strict refusal

Location: `crates/fde-server/src/lib.rs:675–708`.

`without_nulls` removes **all** null-valued keys before comparing the original payload to its typed serialization. Consequently a valid inject plus `"unrecognized_authority": null` is accepted, even though the protocol promises refusal of unknown fields anywhere. Nested permissive payload objects have the same structural weakness. This is a strictness/forward-contract defect; it does not grant the field authority.

Real local-listener probe output:

```text
unknown-null status= 200 state_version= 1 accepted= True
kind-switch epoch= 1 identity_rotated= True old command retry byte_equal= True status= 200
server_exit= 0
```

Expected result for the first request: HTTP 400 with unchanged revision/hash/input log. Retain null/omission equivalence only for *known optional members*, and reject unknown keys before normalization (strict wire mirrors or recursive key validation). Test non-null and null unknown fields at every nesting level, while keeping valid optional nulls accepted. Fix before freezing the route's v1 input language.

### F5 — Medium — CONFIRMED: §2 budget compatibility is checked during execution, not planned up front

Locations: `crates/fde-runtime/src/scenario.rs:470–477`, `crates/fde-runtime/src/lib.rs:170–217`, `:1567`.

The default event budget is an unversioned `population × 240 × 8 + 100000` heuristic, not the required estimator accounting for jobs/phases/horizon. Config validation accepts any positive `max_events`, including values insufficient for one declared tick. Event exhaustion fails atomically, which is good, but §2 also requires incompatible explicit retention to fail before execution. A throwaway probe against the compiled release library reproduced:

```text
running 1 test
max_events=1 construction accepted=true
first tick result=Some(LimitExceeded)
an incompatible explicit retention budget should be refused before execution
test review_incompatible_retention_is_refused_before_execution ... FAILED
test result: FAILED. 0 passed; 1 failed
```

Implement versioned admission/preflight estimation, keeping per-tick work, retained history and transport limits separate; do not silently enlarge an explicitly requested retention. Whether estimator metadata belongs in canonical state is a contract decision to settle before freeze.

## Previous findings and domain checks

- Earlier F1: local settlement and shipment-arrival destination overflow now use the scheduled fatal classifier. Both regression tests assert failed tick and unchanged save. Earlier F3: wrapped World/Economy/People arithmetic and integrity failures are covered by the shared classifier and justice unit test.
- Earlier F2: immediate and scheduled custody now retain activity ancestry; scheduled travel custody also cites the previous travel cause and clears its cursor when transit ends. The dedicated continuation tests cover these combinations.
- Earlier F4: causal parents resolve against the whole supplied event window; external parents are selectable inline, and missing parents have explanatory noninteractive labels. This repairs the inert-button behavior without pretending that the 256-event window contains complete history.
- `World::consume_resource` uses one validated transaction and `stage_consumption`; maintenance tests assert real sink rows and stock reduction. The removed provider-overflow test no longer matches consumption semantics. Replacing that case with fatal-classifier coverage is justified, not a weakened destination-overflow assertion.
- Local arrears characterization supports the ledger's corrected claim: active periods hold their goods/payment; runtime settles on the first due tick; death can leave repeated rejections but cannot later be reversed into an arrears settlement. Two characterizations are not a universal proof against all future contract APIs. Keep the defensive branch and revisit it when suspension/restoration semantics change.
- Unknown/unsupported/temporarily-unavailable/denied access and maintenance remain typed; stale observations are validated separately; recorded stock zero is not a missing bucket. Addon features do not mint inventory, and native-authoritative recipes cannot also produce FDE stock. No new violation found in this scope.

## Determinism and v1 freeze readiness

The new travel/shipment/justice/maintenance maps are omitted when empty, included in the hash when populated, and reconstructed by replay; load compares the entire canonical state and its hash. The older `action_causes` map remains serialized even when empty; do not change that casually under a blanket “all cursors omitted” cleanup. Epoch is absent from the direct HashView; server `scenario.epoch` is presentation metadata. Commands still carry epoch identity as input provenance, which is distinct from hashing the snapshot metadata.

`LaboratoryKind` is skipped for Standard, while scarcity kinds emit their snake-case marker. The parent runtime/scenario schema is 2 and pipeline is 1. A pre-marker serde reader can ignore the extra field and interpret the *Scenario* as Standard; however, that is not proof an old `Runtime::load_json` silently accepts a newly written full save. Its replay/hash comparison also hashes the scenario, and dropping a nonstandard marker changes that hash. Inspection of `7db2ac1` confirms this check. Do not conflate deserializing a scenario with validated save loading.

Pre-freeze binaries have no promised forward compatibility, so retaining schema 2 for this pre-freeze change is acceptable **only if the first accepted v1 baseline explicitly starts at the final accepted revision**. Document support/migration for old scarcity files; they may be refused. No need to break the Standard golden merely to add an always-present kind field. Future kind/semantic changes need an explicit version/unsupported-version policy.

Wire inventory: HTTP envelope schema 1, World schema 12, runtime/scenario schema 2, pipeline/seed strategy 1, RuntimeConfig/NeedConfig versions, rule-ID `.v1` suffixes and map schema/source versions provide parent versioning. Events/diffs/schedule structs and kind enums have no independent version member, but are contained by those contracts. This is not itself a demand to add a version field everywhere. What is missing is an accepted complete phase/job contract and a versioned budget estimator; source/proof strings are provenance, not authentication. Freeze event names, payload shapes, IDs/order, canonical messages/rejection representations, JSON ordering/hash view and seed/builder rules together.

### Must fix or decide before v1 freeze

1. Finish F1's missing scheduled domain jobs and resolve immediate-versus-due legal phase semantics.
2. Finish F2's connected laboratory and regenerate its final fixtures/hashes.
3. Finish F3's tuning contract and UI consumer.
4. Fix F4's null-valued unknown-field bypass and add adversarial coverage.
5. Close §2 budget preflight/estimator work (F5), or obtain an explicit plan change; this review cannot silently defer an approved requirement.
6. Declare the first supported frozen revision and pre-freeze-save policy; rerun acceptance against that exact integrated revision after the changes above.

### Acceptable G17/later follow-ups

Concrete native adapter authority/reconciliation and partial/deferred effects belong to G17. Builder deduplication, account display labels, broader browser rejection tests, full-history causal pagination and scalable institution-group rendering can follow without silently changing canonical v1 semantics. The known control-disable race during polling needs a UI fix; do not solve it with automatic mutation retries. Scheduled custody `actor: None` is diagnostic inconsistency rather than lost causal ancestry; decide its final event form before freeze if it is to change. Forced browser reconnection and explicit post-resupply production assertions would strengthen acceptance evidence.

## Test quality and process

The archived reports contain RED/GREEN and selected mutation failures. Compile-error REDs establish API absence; the mutation and behavior failures provide stronger semantic evidence. FDE-15 fixture corrections (reserved opening power, combined bottleneck reason, maintenance cadence) agree with actual core rules and retain concrete stock/effect assertions. I found no evidence of deliberate test weakening. The server report correctly admits that invalid startup vectors could have passed for the wrong reason before the feature. Existing unknown-field tests cover non-null extras and missed F4.

Round reports name committed baselines, disjoint assignments, fresh task worktrees and coordinator verification. However, reports repeatedly deliver uncommitted diffs; the ledger says the coordinator applied patches, and `git log --merges b47bbc1..4e1a88b` is empty. Thus the literal branch-merge portion of the AGENTS routine was not followed. Archived reports and integrated tests supply review evidence, but the graph cannot establish every worker's branch ancestry, fresh agent session or cleanup. No historical RED or worktree deletion is independently re-executed here. This is a process qualification, not proof the implementation is wrong.

The ledger is appropriately still “running, not accepted”. Its round-6 test claims are component verification, not acceptance of the absent governance/operation scheduling, connected laboratory and tuning UI. Those remaining acceptance gaps need to be elevated alongside the already recorded individual limitations. The null-field issue and §2 preflight mismatch are additional gaps.

## Acceptance criteria and execution evidence

| “Aceitação” criterion | Verdict | Result |
| --- | --- | --- |
| 1 tick | ACCEPT | Runtime and CLI tests; actual browser story advances one tick through real controls. |
| 24 ticks | ACCEPT | `real_ticks_are_deterministic_and_profiling_is_not_canonical` compares all StepResults through tick 24, including profiler toggle. |
| 240 ticks | ACCEPT | Release test: **1 passed**, 17 filtered, **119.16 s** execution (fresh release build 1m50s). |
| Separate CLI processes | ACCEPT | CLI suite explicitly launches separate processes for the two-tick reference and compares complete events/hash/input log; not a separate 240-tick CLI pair. |
| Save/continuation/replay | ACCEPT | Standard, scheduled work, custody activity/travel and kind-switch tests; tamper checks and CLI exports. |
| Frontend | ACCEPT | **291 tests**, typecheck and scratch production build pass; existing chunk-size warning. |
| E2E with real server | ACCEPT WITH FOLLOW-UPS | FDE-15 browser **PASS**: 13 applied commands, final tick 14, restored commander, ended deputy service, two resupply rows, no page errors. Map smoke cannot use a scratch static root; see below. Forced stream reconnection and post-resupply production are not asserted by this smoke. |
| Independent review | HOLD | This completed review identifies blockers; review occurrence is not approval. |
| Acceptance run / complete G07 freeze | HOLD | Verification exercises the current implementation, but cannot certify missing §3.B behavior. Resolve findings and rerun the accepted integrated revision. |

`smoke:live` was **not run**: `lab/replay/scripts/live-map-smoke.cjs:35` hardcodes `../dist`, has no static-root/outDir override, and `test -d lab/replay/dist` exits 1. Per the brief, I built only to a throwaway directory and did not create `dist` in the worktree. This is an explicit verification gap, not a passing map E2E result. FDE-15's script supports `FDE_STATIC_ROOT` and used that scratch build.

### Exact verification commands and results

Commands run from the worktree root unless noted. Logs are local scratch evidence under `/tmp`; essential failing output is copied above so the report is self-contained.

```sh
cargo test --workspace -j2 -- --skip two_hundred_forty_ticks_preserve_world_and_finite_credit_stock > /tmp/g07-review-workspace.log 2>&1
cargo test --release -p fde-runtime --test runtime two_hundred_forty_ticks -j2 > /tmp/g07-review-240.log 2>&1
cargo clippy --workspace --all-targets -j2 -- -D warnings > /tmp/g07-review-clippy.log 2>&1 && cargo fmt --all -- --check > /tmp/g07-review-fmt.log 2>&1
cargo build -p fde-server -p fde-cli -j2 > /tmp/g07-review-build.log 2>&1
cargo test -p fde-core --no-default-features -j2 > /tmp/g07-review-core-only.log 2>&1
cargo tree -p fde-core --edges normal --offline > /tmp/g07-review-boundary.log
git rev-list --count b47bbc1..4e1a88b
git diff --check
git ls-files lab/replay/dist
test -d lab/replay/dist
```

Release test, strict Clippy and binary build passed. The initial chained fmt check found formatting only in the review's temporary probe, not tracked source; it is rerun after probe deletion. Dependency tree contains only fde-types/serde/serde_json and their supporting crates; no runtime/environment/HTTP/async dependency enters core. Commit count is 29. Diff check passes; dist listing empty and directory check exits 1.

From `lab/replay`:

```sh
npm test > /tmp/g07-review-npm.log 2>&1 && npm run typecheck > /tmp/g07-review-typecheck.log 2>&1
npm run build -- --outDir /tmp/g07-review-ui > /tmp/g07-review-ui-build.log 2>&1
FDE_STATIC_ROOT=/tmp/g07-review-ui FDE_CHROMIUM_EXECUTABLE=$HOME/.cache/ms-playwright/chromium_headless_shell-1223/chrome-headless-shell-linux64/chrome-headless-shell npm run smoke:fde15 > /tmp/g07-review-smoke-fde15.log 2>&1
```

All three passed. The browser output was:

```json
{"status":"PASS","scenario":"laboratory-fde15","commands_applied":13,"final_tick":14,"commander_restored":true,"deputy_service_ended":true,"resupply_ledger_rows_visible":2,"page_errors":[]}
```

Probe commands:

```sh
cargo test -p fde-server --test review_probe review_unknown_null -- --nocapture > /tmp/g07-review-probe.log 2>&1
cargo test -p fde-runtime --test review_probe review_incompatible -j2 -- --nocapture > /tmp/g07-review-budget-probe.log 2>&1
rustc --edition=2024 --test crates/fde-runtime/tests/review_probe.rs --extern fde_runtime=target/release/deps/libfde_runtime-cb65c951c076ad70.rlib -L dependency=target/release/deps -o /tmp/g07-budget-probe && /tmp/g07-budget-probe --nocapture > /tmp/g07-review-budget-direct.log 2>&1
```

Server probe: expected exit **101**, one failed assertion (`left: 200`, `right: 400`), `unknown-null HTTP status=200 OK; state_version=1`. Both the Cargo budget probe and the direct release-library budget probe exited **101** with the same single failed assertion and construction/first-tick output copied in F5 (0.01 s and 0.00 s respectively). The direct compilation used the exact library produced by the release test; it bypassed Cargo's queued build lock, not validation. Probe files are deleted with the patch tool; no implementation was modified to induce failure.

The real TCP check was run as the following exact Python command. It uses only a loopback listener and also verifies the command cache across a kind switch and graceful shutdown:

```sh
python3 - <<'PY'
import json, socket, subprocess, time, urllib.request
s=socket.socket(); s.bind(('127.0.0.1',0)); port=s.getsockname()[1]; s.close()
p=subprocess.Popen(['target/debug/fde-server','--port',str(port),'--population','5','--laboratory-kind','fde15'],stdout=subprocess.DEVNULL,stderr=subprocess.PIPE)
base=f'http://127.0.0.1:{port}/api/v1/simulation/'
def get():
    return json.load(urllib.request.urlopen(base+'state'))
def post(route, body):
    req=urllib.request.Request(base+route,data=json.dumps(body).encode(),headers={'Content-Type':'application/json','X-FDE-Lab':'1'})
    with urllib.request.urlopen(req) as r: return r.status,r.read()
try:
    for _ in range(100):
        try: state=get(); break
        except OSError: time.sleep(.05)
    def envelope(identity,state):
        return dict(schema_version=1,request_id=identity,expected_instance_id=state['instance_id'],expected_state_version=state['state_version'])
    body=envelope('review-null-tcp',state); body['payload']=dict(kind='inject',account=1,resource=3,amount=1000,cause='review',unrecognized_authority=None)
    status, old=post('command',body); state=json.loads(old)
    print('unknown-null status=',status,'state_version=',state['state_version'],'accepted=',any(e['kind']=='command_accepted' for e in state['events']))
    reset=envelope('review-kind-tcp',state); reset.update(seed=42,kind='standard')
    _,reset_bytes=post('reset',reset); new=json.loads(reset_bytes)
    retry_status,retry=post('command',body)
    print('kind-switch epoch=',new['scenario']['epoch'],'identity_rotated=',new['instance_id']!=state['instance_id'],'old command retry byte_equal=',retry==old,'status=',retry_status)
finally:
    p.terminate()
    try: p.wait(timeout=7)
    except subprocess.TimeoutExpired: p.kill(); p.wait()
    print('server_exit=',p.returncode)
PY
```

Read-only inspection used `cat`, `sed`, `rg`, `nl`, `git diff --stat b47bbc1..4e1a88b`, `git log --oneline b47bbc1..4e1a88b`, `git log --format='%h %s' --merges b47bbc1..4e1a88b`, `git show 7db2ac1:crates/fde-runtime/src/lib.rs`, and `git show 7db2ac1:crates/fde-runtime/src/scenario.rs`. These established the scope, exhaustive scheduler/payload paths and pre-marker load/hash behavior. Build/test progress was checked with `tail`, `ps` and session polling; no packages were installed/downloaded and no external network was used. Orca checkpoints used the brief's exact executable with `skills get orca-cli --json` and `worktree set --worktree active --comment "…" --json`.

Final verification:

- Workspace command: **exit 0**, **1,144 passed, 0 failed, 2 ignored, 1 filtered** across 123 result summaries. The filtered test is the separately executed release 240-tick case. Ignored cases are the explicitly writing replay exporter and the explicit profiler overhead characterization. The temporary probe targets were not included in this original run (confirmed from its log).
- Core-only command: **exit 0**, **891 passed, 0 failed, 1 ignored** across 78 result summaries. Its ignored case is the replay exporter.
- Golden test `admission_batch_preserves_the_measured_pre_refactor_twelve_tick_hash`: **PASS**, retaining exactly `d885ba8d778894a96f7250a6742cd3665413970ee1550af977d8b52a66685647` and 1,080 events.
- After removing both probes, `cargo fmt --all -- --check > /tmp/g07-review-fmt-final.log 2>&1`: **PASS**, empty output. `git diff --check`: **PASS**. `git diff --name-only`: empty. Final `git status --short`: only `?? REVIEW_BRIEF.md` (pre-existing) and `?? REVIEW_REPORT.md`.
- No product fix or GREEN implementation is claimed for F4/F5: their tests intentionally fail against the unchanged implementation. The passing suite is the existing integrated suite; the report asks the coordinator to fix and verify those defects before acceptance.
