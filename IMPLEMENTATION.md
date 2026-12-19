# FDE delegated implementation ledger

Source: all 17 v0.2 documents and the user's clarifications in this session.
Model: `openai/gpt-6-luna`. Coordinator: GPT-6.1 Sol.

> **Status note, 2026-12-17.** This file holds the gate table and the evidence of
> October 2026. Text below the table describes its own time. Later work is in
> [the Stage 2 ledger](docs/progress/stage2-ledger.md), and the current plan is
> [the debt and loyalty plan](docs/plans/2026-12-02-arrears-and-debt-recovery.md).
> Since this was written: the repository has commits, the profiler
> (`crates/fde-profiler`) and the browser viewer (`lab/replay`) exist, and pipeline
> version 2 was used for Stage 2, so simul-tick needs another number.

## Acceptance contract

Full documented domain: individual needs/activities/beliefs/reputation, economy/production/contracts/logistics, governance/offices/succession, organizational transformations, and justice/custody. Implement behavior and persistence, not interface stubs. Domain rules are configurable, capability-aware and explainable. Complex future research listed outside the source specification is not silently promised.

Core and environment addon remain separate. External authority and world-specific tie-breaking live in the host. Native requests require confirmation; authoritative deaths are never hidden by safety overrides. Suspension -> co-holder/temporary appointment -> guilt/removal or innocence/restoration.

## Ordered gates

| Gate | State | Required evidence |
|---|---|---|
| 11 | ACCEPTED | Coordinator verification: 7 tests, fmt, clippy and core-only transitive boundary audit passed |
| 12 | ACCEPTED | Coordinator verification: 33 workspace tests, fmt, clippy, core-only tests and boundary audit passed |
| 13 | ACCEPTED | Coordinator: 48 workspace tests, fmt/clippy/core-only/boundary audit passed; 12 semantic addon tests |
| 08 | ACCEPTED | Coordinator: final workspace/core-only debug checks, strict Clippy/formatting and dependency audit; 877 release core tests; bounded departure/social reviews and requirement/evidence reconciliation. See `docs/progress/g08-ledger.md`. |
| 07 | ACCEPTED (user, 2026-12-18) | Ordered tick pipeline; causal trace; idempotent commands/observations; snapshots/replay; CLI/config controls; optional profiler. See `docs/progress/g07-ledger.md`. On 2026-10-31 that ledger called the acceptance evidence complete; the user accepted the gate on 2026-12-18. No byte-for-byte v1 freeze is in force (user, the same day). |
| 17 | ACCEPTED (2026-11-03) | Fake adapter recovery; portability; adversarial tests; independent review; coordinator test run. Accepted by the user; the known gap PT-10 was closed the same day. See `docs/progress/g17-ledger.md`. |
| simul-tick | PLANNED (after 17) | Versioned pipeline-v2, simultaneous moves with deterministic arbitration; v1 replay unchanged; thread-count and evaluation-order invariance. See `docs/decisions/0003-simul-tick.md`. |
| unsealed-mode | PLANNED (after roadmap end, FDE-17 §4 M8) | Non-canonical exploratory runner outside core; provenance-labeled, refused by canonical loaders/replay/adapters. See `docs/decisions/0004-unsealed-mode.md`. |

## G07 simulation profiler scope (user requested)

The simulation/viewer adaptation includes an optional profiler, disabled by
default and switchable on/off through runtime configuration and the simulation
UI. This was the scope when planned; the profiler has since been built.

- Measure whole-tick and per-phase/subsystem elapsed time, call counts and
  processed work (NPC decisions, commands, events, production, logistics,
  governance and legal processing). Report totals, averages, percentiles and
  peaks with explicit units and sampling windows.
- Monitor process CPU and memory where supported; distinguish wall duration
  from CPU time. Attribute allocations or memory to subsystems only where
  instrumentation can actually measure them. Show unavailable metrics as
  unavailable, never as zero or invented per-phase attribution.
- Separate engine/simulation, snapshot/serialization/transport and viewer
  rendering measurements so UI overhead is not mistaken for domain cost.
- Provide a profiler panel with subsystem breakdown and tick history, bounded
  retention, reset and optional diagnostic export. Collection overhead must be
  bounded and measured; disabled mode bypasses timers and sample allocation.
- Keep wall clocks, OS counters, profiling buffers and exports outside
  canonical state, domain events, saves and simulation hashes. No required
  profiling dependency, filesystem or OS API enters the pure core.
- Acceptance includes identical ordered-input events/state hashes with
  profiling off and on, safe runtime toggling, bounded buffers, honest
  unsupported-metric reporting and disabled/enabled overhead characterization.

## Task protocol

READY -> RUNNING -> SUBMITTED -> VERIFYING -> ACCEPTED, or return to FIX.
Maximum three independent coding workers. No shared-file concurrent edits. Initially use disjoint paths, because this repository has no Git commits and cannot yet provide a worktree base. Coordinator owns root manifests, integration and gate acceptance. No automatic commits.

Every submission supplies test-first failure output, passing output, changed files and limitations. Coordinator reruns tests and checks boundaries. Read-only independent review does not replace execution.

## Evidence

- Initial repository: documentation and archives only; no commits or Rust code.
- Toolchain: rustc 1.99.1, cargo 1.99.1.
- Gate acceptance is recorded in the table and coordinator-run evidence below; unverified submissions are not accepted.

### G11 submission review

- Luna session `ses_e99f506a1ffea3r090xBpMRwA5` submitted foundation/types.
- Coordinator ran `bash scripts/verify.sh`: formatting, warning-free clippy, three tests, core-only tests and transitive dependency audit passed.
- Gate held for fixes: negative `Quantity` JSON bypasses constructor; deterministic smoke must include actual repeated transfers; overflow rejection needs explicit atomicity coverage; accidental MIT metadata removed pending a real license decision.
- Fixes received and rerun by coordinator: all seven tests pass, including negative-deserialization rejection, arithmetic bounds, 100 real repeated transfers and atomic overflow rejection. G11 accepted.
- Requirements analyst session `ses_e99f4e796ffex1hX1WqkZzmwDF` completed read-only catalogue; coordinator recorded `docs/domain-acceptance.md`.

### G12 ownership and review

| Task | Luna session | Owned paths | Status |
|---|---|---|---|
| Environment contracts | `ses_e99f2a3ceffeBp4FIg5c8tw9hp` | `crates/fde-environment-api/` | VERIFIED: coordinator reran six tests and warning-free clippy, including normalized ingress |
| Resource ontology | `ses_e99f284b5ffeiXPENM75NO4F2N` | `core/src/resources.rs`, resource tests | VERIFIED: coordinator reran 9 resource tests + 8 foundation tests and warning-free clippy |
| Host policies/config | `ses_e99f267ccffeHnbB0hkBQ3eFqt` | `crates/fde-host/` | VERIFIED after coordinator serialization and extreme-range regression fixes |

- Coordinator ran environment (3) and host (5) tests successfully; passing narrow tests are not sufficient for gate acceptance.
- Coordinator added foundation JSON roundtrip regression: observed failure `key must be a string`, changed tuple-key balances to nested maps, reran all eight foundation tests successfully.
- Temporary missing-target errors during parallel crate creation were build-in-progress blockers, not accepted evidence.
- Coordinator added two failing host ingress tests: nonempty authority policies could not serialize as JSON, and extreme integer slider ranges panicked. Fixed unambiguous string-encoded observation keys and widened integer step arithmetic. Both regressions pass.
- Full coordinator `bash scripts/verify.sh` passed: 33 workspace tests, core-only tests, fmt, clippy and dependency audit. G12 accepted; G13 unblocked.

### Active G13 and independent checks

- `ses_e99ef13b1ffe24kMBee81Xsdxb`: semantic environment addon and manifests; exclusive `crates/fde-environment/` and `scenarios/semantic_graph/` ownership.
- `ses_e99eefe55ffel2oJ0H08CRkOGT`: read-only review of accepted G11/G12 contract implementation; no addon edits.
- `ses_e99ee6e96ffeV1pKEIcA8m1Njq`: read-only preparation of domain integration hooks; domain coding remains blocked until G13 verification.

### Independent-review corrections

- Read-only reviewer identified unchecked resolver snapshot state (high), unchecked direct environment deserialization (medium), and unbounded foundation tick allocation (medium). Previously passing tests did not cover these paths.
- Host and environment workers are correcting validated ingress. Coordinator added an oversized-tick regression, observed `capacity overflow`, and bounded foundation batches to 10,000 ticks before allocation. Gate 13/domain release remains blocked until all corrections are rerun.
- Ingress corrections received: resolver restores only through policy/save-aware validated replay; every environment snapshot deserialization checks intrinsic provenance. Coordinator reran 7 environment tests, 11 host tests and warning-free clippy successfully. The nine foundation tests (including the batch bound) also passed. A widened-arithmetic regression was additionally applied to config snapshot validation.
- Domain API planning completed: people output costed intents; economy owns all accounts/reservations; institutions consume explicit eligibility summaries; cross-store atomicity belongs to the composed World/orchestrator. No domain implementation is claimed by that design.

### G13 first submission

- Coordinator ran `bash scripts/verify.sh`: all 43 workspace tests, core-only tests, fmt, clippy and dependency audit passed.
- Gate held: graph routing returns multihop plans but snapshots expose only direct edges; parallel-edge snapshots can select the wrong cost; future/stale per-edge queries and graph snapshot invariants need regressions.
- Addon worker is correcting those issues. Full-domain worker packets are prepared under `docs/tasks/g08-*.md`, but domain coding remains blocked until G13 is accepted.
- Corrected addon received and inspected. Coordinator reran all 48 tests and full verification successfully, including multihop/parallel/time-aware routes, zero-cost cycles, validated persisted graphs and 1,000-tick supply smoke. Added an aggregate quantity-range regression (already correctly rejected). G13 accepted; full-domain workers unblocked.

### G08 active ownership

| Task | Session | Exclusive paths | State |
|---|---|---|---|
| Economy/contracts/logistics | `ses_e99e69f67ffej8OUWQJ5Bn7dGh` | core `economy.rs`, `tests/economy.rs` | FIX: complete tariffs/route limits/contracts/trust; full conservation and snapshot invariants |
| People/needs/beliefs/decisions | `ses_e99e68d63ffekEPM7VJm4MmKRX` | core `people.rs`, `tests/people.rs` | MODULE VERIFIED: 36 real-source isolated tests + strict clippy; real World settlement remains pending |
| Institutions/justice/lifecycle | `ses_e99e678c0ffedOeLp7NwO6402K` | core `institutions.rs`, `justice.rs`, respective tests | FIX: actual lifecycle/governance/justice policies and adverse validation |

Module comment scaffolds are only compilation wiring, explicitly not accepted behavior. Coordinator owns composed World integration, root manifests and lib exports. G07 remains blocked until domain functionality and cross-store invariants pass.

### G08 first-submission review

- People: coordinator ran all 13 submitted tests successfully, then held acceptance for unchecked need deserialization, extreme-value validation panics, ignored schedules/commitments/traits, native need double updates, incomplete feasible-action generation and detention/desertion conflation.
- Economy: worker honestly reported incomplete tariffs, route limits, future commitments and influence. Coordinator additionally found wrong reciprocal supply direction, unvalidated ID counters/reserved/cargo sums, silent zero fallback, unchecked IDs/capacity casts and misleading trade source/sink entries.
- Institutions/justice: worker honestly reported incomplete formation/transforms, election timing, decision/duration/evidence policy and conflicts. Coordinator additionally identified duplicate vote inflation, ignored acting authority, temporary assignments cleared in unrelated offices, and caller-modified order data bypassing physical custody capability checks. Queue capacity must limit processing, not discard observed cases.
- All three workers are correcting their complete packets. Passing narrow tests are not full-domain acceptance, and no composed World/runtime is claimed yet.

### G08 revised people submission

- Coordinator reran the expanded 27 people tests successfully and inspected candidate generation, typed costs, payment matching, native observations, activity progress and legal state isolation.
- Independent read-only reviewer `ses_e99d14c74ffewIkbJj3GfXujcP` found aggregate need authority treated as synthetic, timestamped mutations that can leave invalid history, discarded interrupted activity continuation, and inconsistent nested intent identity accepted by effect application.
- People worker is correcting all four with regression tests; people acceptance remains held. Complete World integration packet is prepared in `docs/tasks/g08-world.md`, including real receipt/ledger proof and cross-store transactions. It is not started while subsystem contracts remain under correction.

### G08 revised economy submission

- Coordinator ran all 20 expanded economy tests successfully and inspected quantity/ledger/counter validation, recipes, tariffs, reservations, catch-up arrears, shipping, delivery trust and risk assessments.
- Independent read-only reviewer `ses_e99cdd70effekUgfBJccHkXpT2` is checking financial/stock invariants. No acceptance is implied by the passing tests.
- Reported limitation: recurring contracts currently settle only at one stock location. The composed World must implement and test recurring remote supply using explicit route/escrow/shipment bindings, or this remains a blocker for full G08. One-off remote trades already require an explicit route and origin payment account; there is no invented transport or money teleportation.
- Independent economy review identified backdated arrival/loss committing invalid history, duplicate delivery-trust pairs on ingress, and unrepresented shared-corridor capacity. Economy worker is correcting those and implementing explicit recurring remote-contract bindings rather than leaving the gap for later.
- Reviewer also alleged negative typed quantities could be passed to mutations. Coordinator checked the actual private Quantity representation and validated constructor/deserializer: that claim is a false positive, not a reason to weaken or redesign the checked type. The existing negative JSON quantity regression already passed earlier. A targeted rerun was blocked by a transient compile-in-progress state in the active people worker; no passing rerun is claimed.

### G08 revised institutions/justice submission

- Coordinator ran all 17 institution and 10 justice tests successfully and inspected governance, restoration, lifecycle storage, processing queues, timing, evidence burdens and canonical order verification.
- Independent read-only reviewer `ses_e99c8d9b1ffee6KA6YMzMcfhYd` is checking those APIs. In particular, court staffing cannot be bypassed by direct transitions; store ingress and post-appeal office restoration must obey the same invariants as normal operations.
- No full workspace verification or G08 acceptance is claimed while other workers edit their modules. Composed World must make institutional financial summaries derive from real economy balances, rather than creating a second resource truth.
- Independent review held acceptance for tied/minority vote approval, direct investigation transitions bypassing staff slots, unchecked store deserialization, inconsistent legal snapshot stages, post-appeal restoration, missing exculpatory evidence semantics and hierarchical split policy. Worker is correcting those with regressions.

### Isolated people verification and completion-time contract

- Coordinator linked the real people source and real test file into a temporary harness under `/tmp/opencode/fde-people-validation` (no copied implementation) to verify independently of concurrent economy edits.
- Initial isolated run: 31 passed/1 failed plus one Clippy style error. Two tests expected different error priorities for the same stale native observation. Coordinator kept the existing stale-observation assertion and changed the new regression's fixture to an observation newer than its need's last reading but older than the actor's status history; no assertion was removed or weakened. Collapsible conditional fixed.
- Isolated rerun: all 32 tests and strict all-target Clippy passed. Full workspace acceptance is still pending.
- Integration review found delayed actions could never commit: original intent tick predates the activity completion tick, so `apply_effect` rejects it as retrograde. People worker is adding explicit completion-time settlement while preserving original intent/receipt identity and enforcing duration before benefits.
- Completion-time API received and inspected. Coordinator reran the real people source/tests in the isolated harness: all 36 tests and strict all-target Clippy pass. This is module-level verification, not composed World or full-workspace acceptance. Pending activities must be bound to exact IntentIds and backed by real ledger receipts in World.

## Workflow graph

```mermaid
flowchart TD
  G11[11 shared types and runnable foundation] --> V11{coordinator gate}
  V11 --> E12[environment contracts]
  V11 --> R12[resource ontology]
  V11 --> H12[host policies and configuration]
  E12 & R12 & H12 --> V12{coordinator gate 12}
  V12 --> G13[semantic graph addon and manifests]
  G13 --> V13{coordinator gate 13}
  V13 --> E08[economy and contracts]
  V13 --> P08[people needs beliefs and decisions]
  V13 --> I08[institutions governance justice and lifecycle]
  E08 & P08 & I08 --> V08{coordinator integration gate 08}
  V08 --> T07[ticks runtime causal events persistence replay controls]
  T07 --> V07{coordinator gate 07}
  V07 --> F17[fake adapter recovery]
  V07 --> P17[portability and adversarial tests]
  F17 & P17 --> R17[independent read-only review]
  R17 --> V17{coordinator final gate 17}
```

## UI boundary

Configuration metadata, validated ranges, presets and control commands are part of this implementation. Actual browser sliders/buttons, map rendering and browser reconnection require the separate Lab frontend and must not be reported as tested before that surface exists. (2026-12-17: that frontend now exists in `lab/replay`.)

## Recovery — 2026-10-23

- Both economy and institution/justice workers were interrupted by a provider usage limit without final submissions. Resumed the same Luna sessions with their original disjoint ownership; no prior passing count is treated as current-tree evidence.
- Coordinator baseline: `cargo test -p fde-core --no-run` compiled. Economy suite: 26 passed, 1 failed (`remote_contract_block_cancel_and_catchup_preserve_arrears_and_escrow`, `InvalidState` at test line 1524). Strict workspace Clippy failed on a collapsible conditional in economy validation. Formatting check passed.
- Coordinator separately reran foundation (9), resources (9), people (36), semantic environment (12), environment API (7) and host (11): all passed against the current real workspace source, without the former isolated harness.
- Read-only integration audit `ses_e9932e0a0ffer9SLrMe52gtMaj` is identifying exact public hooks needed by the composed World. World coding remains blocked until corrected subsystem contracts are verified. G08 remains RUNNING; G07/G17 remain blocked.
- Economy recovery received and inspected: failed-shipment validation now requires the historical arrears event, not permanently outstanding arrears after catch-up settlement. Coordinator reran all 27 economy tests successfully, including cancellation/catch-up/escrow, shared capacity claims, backdating and malformed ingress. This clears the reviewed economy correction packet, not composed G08 acceptance.
- Read-only World audit completed. No subsystem visibility rewrite is needed: private World ownership can contain existing mutable fields. The required integration sidecars are real ledger-backed receipts, exact activity/intent identity, account ownership history with same-tick operation boundaries, personal movement, rules revisions and exactly-once canonical legal-effect linkage. These were incorporated into the World packet; no implementation or acceptance is implied by the audit.
- Institutional recovery received and inspected: strict vote majorities, staffing checks on direct transitions, validated store/case snapshots, scoped defense evidence, typed effective appeal-reversal receipts and explicit hierarchical office remaps are present. Coordinator reran `bash scripts/verify.sh`: all 145 workspace tests passed (115 core), formatting, strict all-target Clippy, core-only tests and dependency audit passed. The correction packets are verified; G08 remains RUNNING pending composed World behavior.
- Coordinator registered a comment-only World module for compilation wiring. This is not domain functionality or a completion claim. The World worker owns only `src/world.rs` and `tests/world.rs`; subsystem contracts are frozen unless a concrete integration defect requires a coordinator-approved change.
- World implementation is assigned to Luna session `ses_e9928d049ffea4fOsUDdjbVBFo`, using the complete integration packet. Coordinator acceptance requires real ledger/intent linkage and transaction tests, not subsystem test counts alone.
- The World worker returned only a validated container and two tests, explicitly reporting the complete integration packet unfinished. That submission was not accepted as G08. Coordinator reclaimed World integration and implemented a bounded paid-action slice directly in `world.rs`, new `world/actions.rs` and new `tests/world_actions.rs`; the worker is no longer editing them.
- Test-first evidence: new paid-action tests failed to compile with E0432/E0599 for missing binding/settlement APIs. After implementation, seven tests passed and the impossible-completion-tick regression failed because a duration-three action at `u64::MAX` was accepted. Checked completion arithmetic fixed it; all eight paid-action tests now pass without weakening assertions.
- Actual integrated behavior: eating consumes actor inventory; purchases transfer payment to a real seller, transfer and consume real goods; work transfers employer funds. Duration actions reserve all goods/payment/wages, keep the original exact IntentId and settle once. World internally creates receipts linked to real ledger entries; restored receipts must match both ledger movements and people's committed intents. A late inventory overflow after staged payment rolls back every store. Institutional stock summaries are derived from canonical economy balances.
- Coordinator ran `bash scripts/verify.sh` after this slice: 155 workspace tests (125 core) passed; formatting, strict all-target Clippy, core-only tests and dependency audit passed. Detailed output: `/tmp/opencode/fde-world-actions-verification.log`.
- Paid-action bootstrap bindings lock after actions begin; runtime tuning/history belongs to the still-blocked G07 gate. World integration is NOT complete: custody/death/legal effects, interruption/resumption, movement, lifecycle remaps/ownership history and the remaining cross-reference invariants still require composed operations/tests. Independent read-only paid-action review is running as `ses_e99220828ffex1mMi7SX8bN1LP`; G08 remains open.
- Paid-action review completed without a concrete forgery or settlement bypass. Paying in one resource for a different provision is intentional scenario barter/currency semantics (credits for food), not a required equality of resource IDs.
- Coordinator added `world/legal.rs` and eight `tests/world_status.rs` tests for confirmed detention/release/death, duplicate/conflicting/stale inputs, co-holder/temporary cover, acting-only death, succession/vacancy and retained assets. Host input source/proof are audit provenance; source authority/authentication remain outside core. A release does not by itself prove innocence or restore an office.
- Luna implemented interruption/resumption in the separately owned action child: physical custody releases all account-bound reservations, resume reacquires them atomically while retaining original intent/duration, and death cancels pending service without granting benefits. Coordinator inspected and reran the tests, added a partial-reacquisition rollback regression, and observed a failing orphan-activity snapshot regression before adding the missing reverse activity-to-pending validation.
- Coordinator verification after both slices: `bash scripts/verify.sh` passed 168 workspace tests (138 core), strict Clippy, formatting, core-only tests and dependency audit. Evidence: `/tmp/opencode/fde-world-status-verification.log`. G08 is still incomplete; real case-cost/finding/order effect coordination, lifecycle ownership remaps and movement remain.
- Bounded legal case integration is assigned to Luna `ses_e99e678c0ffedOeLp7NwO6402K`: explicit ownership of `world.rs`, necessary hooks in `world/legal.rs`, new `world/cases.rs` and new `tests/world_cases.rs` only. The action child and existing tests are frozen. Required evidence includes real legal-cost debits, case-specific office removals/appeal restoration, confirmed release before native-custody restoration, canonical order confirmation linkage and rollback. No other worker may edit those shared World files concurrently.
- Legal case slice submitted in the four assigned files. Coordinator inspected the API and reran seven composed-case tests, then `bash scripts/verify.sh`: 175 workspace tests (145 core), formatting, strict Clippy, core-only tests and dependency audit passed. Evidence: `/tmp/opencode/fde-world-cases-verification.log`. Acceptance remains held for independent review of historical assignment links, staffing isolation, legal effect receipts and restoration semantics (`ses_e990f4e67ffeCpGF6xAnxMEvw5`).
- Independent case review found four gaps: restored links tied to permanent current availability can block later canonical death/detention; deleting all case/office links or pending restoration can bypass ingress checks; staffing occupancy is global instead of authority-scoped; innocence can restore other offices in the same organization. The legal worker is correcting these in its assigned World files with regressions; acceptance remains held.
- Coordinator separately owns the shared institutional scope hook: added `Organization::resolve_suspension_for_offices` and `tests/institutions_scope.rs`. New tests first failed with E0599 for the missing method, then all three passed after implementation; all 22 existing institutional tests also passed. The method validates a nonempty unique exact scope and leaves unrelated assignments, temporary service and history unchanged. Original all-affected `resolve_suspension` behavior is retained through the same checked implementation.
- Corrected case slice received and inspected: historical restoration provenance survives later availability changes, associations are explicit through `associate_case_offices`, pending/association records are checked bidirectionally against audit history, staff occupancy follows the responsible authority, and resolutions use exact office scope.
- Coordinator added a further repeat-cycle regression: a first acquittal/restoration incorrectly prevented associating the same continuing office assignment with a new custody case (`InvalidCase`). Restricting association conflicts to the same case or still-unresolved links fixed it; the test now completes both independent custody/acquittal/restoration episodes and a JSON roundtrip.
- Final coordinator case verification: `bash scripts/verify.sh` passed 181 workspace tests (151 core), strict Clippy, formatting, core-only tests and dependency audit. Evidence: `/tmp/opencode/fde-world-cases-final-verification.log`. The reviewed legal-case slice is verified; full G08 remains open.
- Next bounded ownership: Luna `ses_e9928d049ffea4fOsUDdjbVBFo` owns personal movement plus necessary World action/location/receipt hooks and new movement tests. It must preserve selected historical settlement accounts, never move stock/residence with the person, and reconcile canonical relocation without inventing native walking.
- Independently, Luna `ses_e99e69f67ffej8OUWQJ5Bn7dGh` is explicitly assigned only `economy.rs` and new `tests/economy_ownership.rs` for checked batch account remaps and owner history at tick/ledger-operation boundaries. This is a prerequisite for real lifecycle remaps, not a claim those World transforms exist. No parallel shared World edits are permitted.
- Ownership API submitted: `OwnershipEvent`, `OwnershipRemap`, `create_account_at`, `initialize_at`, `ownership_history`, `owner_at_ledger` and atomic `remap_ownership_batch`. Coordinator initially reran all 27 economy and six ownership tests successfully. A full-suite result from that submission reported a `SameAccount` failure in the concurrently changing World action code, so no new full-workspace pass was accepted.
- Coordinator review added two ownership regressions: future event timestamps could contradict a subsequent ledger entry and an empty public history could panic in historical lookup. Isolated real-source execution observed both fail (future timestamp accepted; index-out-of-bounds panic). Added exact boundary/time/global-sequence validation and checked empty-history lookup. The eight ownership tests, all 27 economy tests, the ownership overflow unit test and strict all-target Clippy pass in `/tmp/opencode/fde-economy-ownership-validation`, which links actual source/tests rather than copies.
- Workspace verification is still pending movement completion: a coordinator ownership test run encountered an in-progress World `native_requests` privacy compile error and was not counted as a passing run. World ingress must also check all ownership-event ticks against the canonical World clock and retain historical owner entity references when lifecycle integration lands; no concurrent edits were made to the movement worker's World files.
- Movement submission received; coordinator reran the ten movement, thirteen action and eight ownership tests successfully, then added four movement regressions. All four failed: old arrived/interrupted journeys block later authoritative positions, refreshed routes credit unobserved blocked/expired gaps without an intermediate progress call, and receipts can lose their original route-input/cost linkage. Movement worker is correcting only `world/movement.rs` and its test file; coordinator owns `world.rs` and new `tests/world_invariants.rs` independently.
- The new World invariant tests cover future ownership events, missing historical owner entities and in-transit legal staffing. Their first run was blocked by an in-progress movement compile error (`interruptions` not yet in scope). They are not reported as behavior-tested or passing; the coordinator will finish clock/entity validation and rerun after the movement implementation compiles.
- Corrected movement received and inspected: arrival/interruption validity is historical, route-observation transitions preserve blocked/unknown gaps even without intermediate progress calls, and receipts match the exact original observed route and costs. The 14 movement regressions passed.
- Coordinator reran the three World invariant tests against the compiled implementation: future ownership timestamps and missing historical owner entities both failed, while transit-staff exclusion passed. Added canonical World-clock checks for ownership events and existence checks for every previous/new owner identity. All three then passed.
- Final coordinator verification after movement and ownership recovery: `bash scripts/verify.sh` passed 207 workspace tests (177 core), formatting, strict workspace/all-target Clippy, core-only tests and dependency audit. Evidence: `/tmp/opencode/fde-world-movement-final-verification.log`. Movement and ownership prerequisite slices are verified, not full G08 acceptance. Real World lifecycle remaps and operational/conflict-cost integration remain open.
- Lifecycle phase A is assigned to fresh Luna session `ses_e98e96965ffecY2HaCRWcw0ymV`: real World merger/dissolution-to-successor, with actual account novation, liabilities, canonical asset/contract references, historical rule/office views and legal succession. Ownership is limited to the World root/action/case/legal files, new `world/lifecycle.rs` and new `tests/world_lifecycle_merge.rs`; subsystems and existing tests remain frozen. Formation/split/internal groups and operational/conflict composition remain separate open work, not silently accepted.
- Lifecycle worker returned a partial three-file implementation and four tests. It remaps simple real accounts but rejects asset/contract references and lacks historical payroll, pending terms and legal-office compatibility. Phase A was not accepted. Coordinator added a governance-clock regression, observed an approval from tick zero accepted by a tick-one merge, and required both approvals to match World time.
- Coordinator baseline after that small correction: `bash scripts/verify.sh` passed 212 workspace tests (182 core), all quality/core-only/boundary checks; evidence `/tmp/opencode/fde-world-lifecycle-partial-verification.log`. These tests do not establish complete lifecycle acceptance.
- Work was narrowed: `ses_e98e96965ffecY2HaCRWcw0ymV` now owns only the World root/action/lifecycle files, new `world/rules.rs` and new `tests/world_rules_history.rs` to make actual pre-merger receipts/pending payroll survive approved novation and to publish new successor terms.
- Independent prerequisite `ses_e98df6af6ffedMhlFBd6k2aTIq` owns only new `src/assets.rs`, new `tests/assets.rs` and the core lib's single module export for a canonical institutional asset and real Economy.ContractId binding registry. World integration of those bindings remains a separate required step; adding a registry alone is not G08 acceptance.
