# G08 completion ledger

**Status**: in progress — G08 is not accepted.

Baseline: `616a18b`, published to `origin/master`. Historical verification:
697 workspace tests, 667 core-only tests and 122 selected release tests. These
counts do not establish acceptance of future changes.

The user requested continued implementation through G08 and a complete ledger.
This ledger tracks remaining work; `docs/domain-acceptance.md` remains the
requirements catalogue. G07 and G17 remain gated. The original documentation
and `IMPLEMENTATION.md` are unchanged.

| Work | State | Required acceptance evidence |
|---|---|---|
| Full P/E/I/J requirements audit | REVIEWED | Sonnet read-only matrix received; coordinator confirms missing World production/local-trade APIs |
| Runtime capacity registration | VERIFIED SLICE | Append-only pools, audited World operation, chronological shared replay, legacy persistence and adversarial tests |
| Local offers/contracts composition | CONTRACTS ACCEPTED / OFFER TEST PACKET IN PREPARATION | Real offer lifecycle remains pending; local recurring supply/wages accepted in `c3c8375` |
| World production | ACCEPTED BOUNDED SLICE | Declared recipe/source/labor/input/access/capacity; accepted in `7a1f160`, no native-authoritative synthetic stock |
| World membership departure | REQUIRED | End membership/office consistently without erasing employment, residence, supply, protection or custody |
| World people-state updates | REQUIRED | Sourced beliefs/social observations, historical source validation and bounded free-action coverage |
| Institutional finance composition | VERIFIED MINIMAL INTEGRATION | Minimal grant-to-service integration under hierarchy/council; broader proposed extensions remain optional |
| E08/I07 behavioral integration | FOCUSED CHARACTERIZATION VERIFIED | Directed dependence/influence/relations, alternatives/trust/risk, no implied membership or hostility |
| Integrated domain demonstration | FOCUSED GREEN / EXTENSION PENDING | Real operations and obligations across stores; persistence, rollback and conservation |
| Independent acceptance review | PENDING | Concrete blockers resolved with observed failing then passing regressions |
| Coordinator full verification | PENDING | Workspace/core-only tests, strict Clippy, format and dependency boundary audit |
| Gate decision | BLOCKED | All mandatory G08 criteria evidenced; no claim based on worker submission alone |

## Complete domain coverage index

Each row is a requirement from `docs/domain-acceptance.md`, not a new feature
promise. Evidence review is pending; baseline passing tests alone do not close
these rows. The audit will supply named tests and identify actual gaps.

| ID | Requirement | Evidence review |
|---|---|---|
| P01 | Independent identity, membership and economic/residential relationships | BASELINE: `people.rs::independent_person_can_eat_and_work_without_membership`; `world_actions.rs` |
| P02 | Six needs, separate health, native/synthetic authority without duplicate consumption | MODULE EVIDENCE: `people.rs::all_needs_decay_once_and_native_mapping_does_not_double_update`; tick driver is G07 |
| P03 | Feasible actions before deterministic, explainable scoring | MODULE EVIDENCE: `people.rs::decisions_filter_infeasible_then_score_deterministically`; driver is G07 |
| P04 | Interruptible routines and commitments with reservation release | BASELINE: `world_actions.rs` detention/death/resume rollback; resource-loss characterization pending |
| P05 | Facts versus sourced, time-bounded beliefs and coherent misinformation | PARTIAL: `world_belief_integration.rs`; runtime observation/message commands pending |
| P06 | Audience-specific reputation, legal/social outcome separation | PARTIAL: `people.rs`, `world_social_references.rs`; source guard verified, World mutation pending |
| P07 | Real costed food, work and bounded need-restoring actions | FOCUSED GREEN: `world_actions.rs` and `world_free_actions.rs`; actual ledger-free receipt defect fixed |
| P08 | Distinct death, detention, release and departure | PARTIAL: `world_status.rs`; World departure command missing |
| E01 | Scenario ontology, quantities, assets and labor distinct from inventory | BASELINE: `resources.rs`, `assets.rs`, typed economy query tests |
| E02 | Atomic conserved transfers, consumption, reservations and ledger | BASELINE: `economy.rs`, `world_actions.rs` late-overflow rollback |
| E03 | Available, reserved, transit and inaccessible balances | BASELINE: `world_logistics.rs::dispatch_delay_arrival_conserve_balances_summaries_and_link_receipts` |
| E04 | Conditional production, native authority and no feature-only stock | MODULE ONLY: `economy.rs` production tests, `resources.rs` native guard; World API required |
| E05 | All operational bottlenecks; potential capacity differs from execution | BASELINE: `world_operations_assessment.rs` plus execution/interruption/capability suites |
| E06 | Offers, contracts, wages, arrears, settlement and scarcity pricing | PARTIAL: remote contract suites verified; local offers/contracts are module-only and need World composition |
| E07 | Geographic shipments, routes, limits, tariffs and explicit disruptions | BASELINE: `world_logistics.rs`, `world_contracts.rs`; runtime pools are additional preparatory scope |
| E08 | Directed dependence/influence, trust, alternatives and shared risks | FOCUSED GREEN: `world_relations.rs` actual deliveries/loss/diversion, explicit caller assumptions and independent route exposure |
| I01 | Persistent institutional identity, assets, resources and dimensions | BASELINE: `institutions.rs`, `world_actions.rs` derived resources; independent-dimension characterization pending |
| I02 | Office, assignment and acting delegation separation and eligibility | BASELINE: institution cardinality/eligibility tests and `world_status.rs` acting-holder death |
| I03 | Finite executable configured governance policies | BASELINE: `institutions.rs::all_governance_policies_authorize_or_deny_with_explicit_inputs` and vote/board tests |
| I04 | Eligible succession or vacancy preserving organization and assets | BASELINE: `world_status.rs` no-successor/co-holder/successor tests |
| I05 | Suspension, co-holder/temporary service, guilt and innocence history | BASELINE: `world_status.rs`, `world_cases.rs` scoped guilt/innocence/appeal restoration |
| I06 | All lifecycle policies, real holdings remaps and native confirmation | BASELINE: `world_l4_closure.rs`, formation/split/lifecycle/native-confirmation suites; conflict interaction under review |
| I07 | Separate directed trust, hostility, cooperation and dependence | FOCUSED GREEN: `world_relations.rs` coexisting directed axes with shipping and JSON; lifecycle remaps covered in existing suites |
| J01 | Institutional competencies and jurisdiction distinct from capacity | BASELINE: `justice_authority_scopes.rs`, `world_legal_lifecycle.rs` |
| J02 | Validated case stages, actor/preconditions and retained history | BASELINE: `justice.rs` stage/history validation and `world_cases.rs` |
| J03 | Sourced admissible evidence and configured decision policy | BASELINE: `justice.rs` configurable burdens/defense/clock/staff tests |
| J04 | Issued versus executed order, physical confirmation versus virtual restriction | BASELINE: `world_cases.rs::issued_orders_do_not_custody_until_matching_confirmed_input_and_duplicates_are_idempotent` |
| J05 | Processing queues under limited means; legal/reputation separation | BASELINE: `world_cases.rs` authority-scoped staffing/queues; new finance integration characterization passed |
| J06 | Typed strategic conflicts with real aggregate costs, not tactical combat | BASELINE: `world_strategic_conflicts.rs`; unresolved-conflict transformation policy still under review |

H01–H03 boundaries/configuration already constrain G08. H04–H05 full scheduling,
runtime input replay and controls belong to G07; H06–H07 adapter recovery and
portability acceptance belong to G17. Domain serialization and local audited
command replay still require G08 evidence; this boundary is not a waiver.

## Current activity

Read-only Claude Code Sonnet workers are auditing the full domain catalogue,
constructing capacity regressions and constructing minimal institutional finance
integration tests. They cannot edit repository files. The
coordinator applies test patches, observes RED before implementation, reviews
production patches, and executes verification. Worker output is not acceptance.

New commands must not reuse fake shipment IDs for non-shipment operations.
Replay must reject capacity claims made before a pool exists, not consult only
the final pool map. Legacy bootstrap pools need an explicit migration strategy.
Core remains synchronous, deterministic, and independent from the environment.

## Capacity contract decision

The coordinator reviewed the Sonnet design and approved append-only runtime
registration through a separate `CapacityPoolInput`/`CapacityReceipt` journal.
Registration has no stock, shipment, reservation or ledger effect. Host-declared
source/proof are consistency provenance, not core authentication or ownership.

Schema 8 will require an explicit non-null `capacity_journal`. Genuine legacy
schema 1–7 saves without it bootstrap their existing pool map; explicit null is
always rejected. A journal supplied in an older schema still receives full
validation, matching the existing persistence precedent. Earlier logistics,
contract, finance and budget presence requirements remain intact.

Shared replay must interleave capacity, logistics and contract phases, including
contract creation's pool references, and close exactly over the final pool map.
Bootstrap pools cannot absorb receipted runtime pools. Append-only registration
does not promise pool amendment/reduction or infer shared geometry/unit conversion.
No new production code or schema edit has been applied yet. Test construction
is active; actual RED and GREEN remain pending.

## Full-domain audit disposition

Read-only Sonnet audit returned no G08 acceptance. It identified missing composed
World APIs for local offers/contracts (`Economy::make_offer`, `create_contract`,
`settle_contract_period`), production (`register_recipe`, `produce`) and departure
(`Institutions::leave_member`/people departure). Existing subsystem tests do not
make these reachable through immutable World stores. These are mandatory gaps.

E08/I07 need actual World-level directed dependence/trust/risk evidence, not
inferred membership or hostility. People-state update paths and source-person
validation need completion; free action families and resource-loss interruption
need composed characterization. Open strategic conflicts across organizational
transformation require a concrete lifecycle review before selecting a remedy.

Audit evidence: `/tmp/opencode/fde-g08-audit.json` (`claude-sonnet-5-5`), a
source-only report that did not execute tests or read every test body. Its
"Done" labels are provisional evidence pointers, not coordinator acceptance.
Named coverage anchors include `world_actions.rs`, `world_status.rs`,
`world_cases.rs`, `world_logistics.rs`, `world_contracts.rs`, `world_budget.rs`,
`world_finance.rs`, `world_strategic_conflicts.rs`, and the lifecycle suites.

Scope correction: amendments, terminal-debt forgiveness/collection, runtime pool
changes and advanced financing sources are not mandatory original G08 criteria.
The already-designed capacity registration is preparatory follow-through, not a
gate blocker. The financing addendum explicitly describes broader criteria as
proposals; this audit cannot turn fines/reparations or native confiscation into
new user-authorized requirements. Existing terminal arrears remain preserved.
The minimal grant-to-real-service integration will be verified without promising
budget-linked automatic legal debits or new monetary penalties.

`IMPLEMENTATION.md` is historical and remains frozen under repository instructions.
This current ledger and `plan.md` will record the eventual decision; no stale
historical schema note should be read as a current schema declaration.

## Source-person validation — focused verification

Coordinator added three tests to `tests/world_social_references.rs` and observed
actual behavioral RED: **8 passed, 2 failed**, with nonexistent social sources
and historical reputation-only sources accepted. Evidence:
`/tmp/opencode/fde-g08-social-source-red.log`. `World::validate` now checks
source-person identity across current social/reputation records and reputation
history. It requires existence, not liveness: dead sources remain valid history.
Standalone `Individual` validation is unchanged.

Focused GREEN: **10 social-reference and 4 belief-integration tests passed**,
`/tmp/opencode/fde-g08-social-source-green.log`. Workspace library Clippy with
`-D warnings`, formatting and `git diff --check` also passed. This closes only
the source-person ingress subtask; it does not add World social mutation commands.

## Institutional finance integration — characterization

Coordinator adapted a bounded subset of Sonnet's proposed integration packet in
new `tests/world_finance_integration.rs`. **Two tests passed on first execution**,
both exercising hierarchy and council: grant -> institutional account -> typed
supplier payment plus a separately declared legal-stage consumption, and funding
shortage preserving the queued case, authority and oldest unpaid period.
Evidence: `/tmp/opencode/fde-g08-finance-integration-first.log`. No production
change or failing-before-implementation claim is made for characterization.
Assertions cover conservation, no judge/leader credit, immutable retry, no
financial facts becoming beliefs, no purchased competence/verdict, JSON roundtrip
and borrowed ledger-proof rejection. Refund/replenishment and exhaustive bad
ballots remain covered separately, not newly proved by this subset.

## Capacity test-first construction

Coordinator applied eight adapted tests in `tests/world_capacity.rs`: shared
claims/release, atomic shapes/retries, pre-registration forged dispatch claims,
coherent phase reordering with unclaimed positive controls, remote contract
creation/cargo, journal tampering/orphan markers, schema-7 migration, and journal
namespaces/bootstrap partition. Actual API RED: **21 E0432/E0599 compiler errors**,
`/tmp/opencode/fde-g08-capacity-red.log`. Sonnet production construction is now
running on the capacity module, shared shipping replay and coordinator root hooks.
No capacity GREEN, migration acceptance or schema edit is claimed yet.

Coordinator received/applied the Sonnet capacity production patch and schema-8
root hooks. Replay uses a phase-local pool map, interleaves registrations with
plain/contract receipts, checks contract creation references, and closes over
the exact final pool map. Every capacity marker must have a receipt, including
when all capacity receipts are absent. Registration changes no stocks or ledger.
Existing schema-7 budget-presence tests now explicitly load schema 7 and test
missing/null budgets under both schema 7 and the current schema; their invariant
was strengthened rather than removing the old presence checks.

First execution reached a fixture defect: all eight new tests used duplicate
resource names and failed with `DuplicateResource`. Coordinator made names
distinct; no assertion was weakened. A pre-run helper correction also preserved
the existing contract phase-marker format (it is a selected-field witness, not
a full receipt; its phase index is not serialized in that marker).

Focused GREEN: **8 capacity + 21 budget + 16 contract + 2 finance integration +
34 logistics tests passed**, zero failures, evidence
`/tmp/opencode/fde-g08-capacity-second.log`. Independent Sonnet source review and
full workspace/core/release verification are running. Production and test inputs
are frozen until those results complete. Local-contract test construction and
production-domain planning continue read-only outside the repository.

Two focused commits were created after their relevant verification:
`4733c77` source-person validation and `5752130` finance-to-service integration
tests. Neither was pushed; the earlier publication authorization covered the
four previously published commits. These commits do not imply G08 acceptance.

Independent Sonnet source review subsequently returned **ACCEPT**, no blockers,
for capacity registration, the source-person guard and the bounded finance tests:
`/tmp/opencode/fde-g08-capacity-review.json`. It executed nothing. It confirmed
historical pool checks, exact closure, complete capacity-marker coverage, schema
presence compatibility and distinct supplier/legal costs. Coherent replacement
of both bootstrap and history is still outside consistency validation.

The first full-verification launch stopped at formatting (the corrected resource
name line needed wrapping); no full test pass was claimed for that launch.
Coordinator fixed only formatting and restarted the full/core/release pipeline.

Read-only next-slice packets are prepared outside the repository for local
contracts, production, E08/I07 characterization and departure design. Local
contracts reuse the existing journal; existing remote controls remain remote
only. A separate local cancellation lets either current live party end future
service while preserving earned arrears, including when the other party died.
Historical settlement funding will reuse the existing ledger-availability fold
through a minimal visibility hook, rather than trusting a receipt's branch.

Production design was narrowed to the original abstract-producer contract, not
mandatory physical installations. Canonical aggregate labor is capacity, not
stock or a guarantee of shared named-worker exclusivity. Planned explicit
availability evidence preserves unknown/unsupported/temporary/denied distinctions
without changing the Economy plan type. A design-review allegation about normal
legal cost aliasing was withdrawn after coordinator checked that the cited code
was only legacy migration; no unrelated `cases.rs` change is authorized by it.

## Worker quota interruption

The departure-design CLI exited 1 with `is_error: true` and the exact message
`You've hit your session limit · resets 1:30pm (America/Sao_Paulo)`.
Evidence: `/tmp/opencode/fde-g08-departure-design.json`. This is a provider quota
blocker, not a completed departure design or a domain test failure. No model
substitution or repeated retry was performed. Prepared local-contract and
relations test packets remain outside the repository until the frozen
verification finishes; production test construction may also be affected.

The capacity slice was committed as `cccdbe0` after its 81 focused passing tests
and independent source ACCEPT. Full workspace/core/release results remain
pending, explicitly recorded in that commit body. No new commits were pushed.

## Final capacity verification and model change

Coordinator full verification completed successfully: **710 workspace tests,
680 core-only tests and 91 selected release tests passed**, zero failures.
Formatting, strict all-target Clippy, core-only dependency-boundary audit and
`git diff --check` passed. All nine source/test checksums matched. Evidence:
`/tmp/opencode/fde-g08-capacity-verify.log`,
`/tmp/opencode/fde-g08-capacity-release.log`,
`/tmp/opencode/fde-g08-capacity.sha256`.
Coordinator accepts the bounded capacity, source-person ingress and minimal
finance characterization slices after independent review and executable checks.
G08 as a whole remains open.

The user explicitly replaced the quota-blocked Sonnet workers with **DeepSeek
V4.1 Flash via Synthetic/OpenCode**, clarifying that the numbered model is a
revision. The catalogue resolved the exact requested revision as
`synthetic/hf:deepseek-ai/DeepSeek-V4.1-Flash-1017`; the non-numbered alias
`synthetic/syn:large:text` is not used. No provider configuration was changed.

Three disjoint DeepSeek tasks are active: read-only departure design; local
recurring-contract implementation (owned `world/contracts.rs`,
`world/logistics/contract_replay.rs`, new `tests/world_local_contracts.rs`, and
only visibility of the existing `world/split.rs` ledger-availability helper);
and characterization in new `tests/world_relations.rs` only. Workers must use
patch edits, observe actual API RED before production, preserve existing tests,
and report exact evidence. Coordinator owns root integration and acceptance.
No local-contract implementation or passing result is claimed at dispatch.

The Sonnet production-test packet completed before quota exhaustion and remains
available outside the repository at `/tmp/opencode/fde-g08-production-tests.json`.
It has not yet been applied or compiled; its existence is not production evidence.

## Additional coordinator review findings

The existing `world_strategic_conflicts.rs` test deliberately specifies that an
open conflict whose party dissolves stays historical and unresolved, rather
than inventing a successor victory, charge or hostility. This is not erased
history and does not contradict the original requirement to preserve identities
and contracts. Coordinator strengthened that same test without changing its
policy: the exact conflict record and ledger remain equal, no receipt is
invented, and JSON roundtrip retains the transformed World. The targeted test
passed for both merge and dissolve; evidence:
`/tmp/opencode/fde-g08-conflict-lifecycle-characterization.log`. Automatic
successor re-parenting remains an explicit non-claim, not a reason to replace or
weaken the existing fail-closed test.

Social reputation mutation has a genuine prerequisite: `groups.rs` currently
uses `support_matches_current`, and `split.rs` validates historical support from
current reputation, because reputation is immutable after bootstrap today.
Adding runtime reputation updates without phase-specific historical support
would invalidate legitimate earlier groups/splits. The future observation
journal must provide exact before-phase reputation evidence; it must NOT accept
"any historical matching value" or weaken the existing anti-forgery tests.
Coordinator confirmed these call sites in current source after checking prior
memory as historical evidence. This dependency is now visible before coding.

## Bounded free-action completion — actual defect and correction

Coordinator added `tests/world_free_actions.rs` while workers owned disjoint
contract/relation paths. The first execution was **1 passed, 1 failed**:
completing the duration-three free action returned `Economy(UnknownLedger)`.
Evidence: `/tmp/opencode/fde-g08-free-actions-first.log`. `validate_actions`
looked up `LedgerId(0)` when a correctly free action had no ledger rows.

The correction in `world/actions.rs` uses the existing retained rules ownership
sequence for ledger-free receipts, while paid receipts keep their exact
owner-at-ledger check. It creates no fake ledger entry and does not waive
ownership checks. A further regression rejects a free receipt forged to use
another person's existing account.

Focused GREEN: **3 free-action, 13 paid-action and 8 status tests passed**,
`/tmp/opencode/fde-g08-free-actions-green.log`. The six free action families are
all exercised for duration, capability requirements, once-only completion,
clamped relief, no minted stock/money and pending/completed JSON roundtrip.
`ShareInformation` relief is explicitly not a claim of delivered information;
the separate belief-observation/message task remains open. Relevant test Clippy
and diff checks passed. Commit: `e3ec490`. Independent review/full verification
of this new slice remain pending, distinct from the earlier capacity acceptance.

The strengthened conflict lifecycle characterization is committed as `ffd69f5`.
No new production behavior or automatic successor hostility was added.

## Directed relations characterization — DeepSeek submission and coordinator run

The numbered Synthetic worker added only `tests/world_relations.rs`, preserving
the existing World/Economy public behavior. **Five tests passed on first run**
and on a coordinator rerun, with no production changes. The worker strengthened
the proposed fixture with a real nonempty organizational membership, explicit
axis separation and unequal reverse-lane trust, rather than testing vacuous
membership vectors. Coordinator read the test bodies, reran all five and reran
relevant Clippy successfully. Evidence:
`/tmp/opencode/fde-deepseek-relations-first.log`,
`/tmp/opencode/fde-deepseek-relations-final.log`,
`/tmp/opencode/fde-g08-relations-coordinator.log`. Commit: `15a01fc`.

These are characterization results, not a claimed failing-before-implementation
sequence. Demand, supply and alternatives remain explicit caller assumptions;
delivery trust is directional and distinguishes `None` from known zero. Raw
shared-risk load is deliberately account/network exposure, not a supplier-only
score or a character's automatically inferred perception. The tests pin that
same affected account can face route risk while considering either supplier.
Declared institutional relation axes stay independent from delivery scores and
do not imply membership, employment, hostility or universal knowledge.

Production is now assigned to a disjoint numbered DeepSeek worker: new
`world/production.rs` (optional child replay), new `tests/world_production.rs`,
production-only root `world.rs` hooks, and only schema-fixture adaptations in
`tests/world_capacity.rs`. Planned schema 9 must retain explicit schema-8
capacity-presence checks. The existing ledger-availability helper visibility
remains owned by the local-contract worker, not by the production worker.
No observed production RED/GREEN or schema-9 acceptance is claimed at dispatch.

## Integrated headless scenario — coordinator characterization

New `tests/world_integrated_scenario.rs` composes a concrete chain through the
existing public World API: 20 depot fuel permits two patrols; an actual remote
30-fuel delivery raises capacity to the three-vehicle bottleneck; a supplier
merger while cargo is in transit preserves historical dispatch parties; three
executed patrols consume 30 real fuel; a treasury grant funds a distinct supplier
payment and a separately declared court investigation cost. Confirmed director
custody is followed by an explicit scenario supply-suspension command, not a
universal automatic custody-to-cancellation rule. The legal outcome remains
unset, the independent payee stays unaffiliated, and suspended supply stops
future dispatch while preserving its paid period.

The first compile exposed a test-construction field mismatch (`OperationRequest`
uses `assets`, not separate vehicle/facility vectors). Correcting the fixture
changed no assertions and no production. The scenario then passed, including
all-bucket conservation, in-flight/final JSON roundtrips and rejection of
invented depot stock and a nonexistent shipment identity. Relevant Clippy passed.
Evidence: `/tmp/opencode/fde-g08-integrated-first.log`,
`/tmp/opencode/fde-g08-integrated-second.log`,
`/tmp/opencode/fde-g08-integrated-green.log`. Commit: `c193344`.

This is characterization, not new production behavior or G08 gate acceptance.
After the current workers submit, the scenario should also exercise the new
recipe-backed supply preparation and local independent wage contract before
final review; those extensions are not claimed as implemented here.

## Coordinator verification — 2026-10-26

Before production edits, the coordinator reran
`CARGO_BUILD_JOBS=1 TMPDIR=/tmp/opencode bash scripts/verify.sh` successfully:
697 workspace tests and 667 core-only tests (1,364 passing executions across the
two runs), formatting, strict Clippy and dependency-boundary audit. Evidence:
`/tmp/opencode/fde-g08-baseline-verify.log`. This is current baseline evidence,
not acceptance of the pending G08 slices. Only this ledger has changed so far.

## Production submission — pending independent acceptance

The numbered DeepSeek production worker submitted `world/production.rs`,
`tests/world_production.rs`, production-only `world.rs` hooks and the capacity
schema-fixture adaptation. It reports missing-API RED (43 compiler errors,
`/tmp/opencode/fde-deepseek-production-red.log`) before implementation and nine
production tests passing in the real repository
(`/tmp/opencode/fde-deepseek-production-real.log`). These are worker-reported
results, not coordinator reruns.

Its reported 179 focused, 698 core-only and 728 workspace passes used an isolated
linked-source harness while concurrent contract edits blocked the live tree.
Those counts are NOT frozen-tree repository verification or G08 acceptance.
Coordinator must rerun the real repository after shared-file work settles.

Independent read-only production review is dispatched against the source and
the adversarial checklist. In particular, the worker's claim that every new
input/receipt/store rejects unknown fields needs checking: the submitted
`ProductionReceipt` declaration lacks `deny_unknown_fields`. No production
commit or acceptance is claimed here. Schema 9 remains a submitted change.

The read-only social design also completed, without test execution. It needs
corrections before coding: Charismatic split reputation uses the leader person,
not an organization ID; tick bounds alone cannot independently establish
same-tick split order; and rejecting older incoming claims would change existing
message semantics without an original requirement. Root/shared-file changes
remain serialized after active production/local-contract work.

## Local recurring submission and combined coordinator rerun

The local-contract worker submitted `CreateLocal`, `SettleLocalPeriod`,
`CancelLocal` and `due_local_contract_periods`, reusing the existing contract
journal/replay. Owned changes are `world/contracts.rs`,
`world/logistics/contract_replay.rs`, new `tests/world_local_contracts.rs`, and
only the `ledger_available_at` visibility in `world/split.rs`. The worker
reports actual missing-API RED (14 E0599 errors) and 100 focused passes. Offers
remain a separate unimplemented mandatory slice. No contract acceptance or
commit is claimed from the submission alone.

After both workers completed, the coordinator reran the real shared repository:
**109 passed, zero failed** across production (9), local contracts (15), capacity
(8), contract controls (11), deferral (7), terminal (9), existing contracts (16)
and logistics (34). Evidence:
`/tmp/opencode/fde-g08-production-local-coordinator.log`.

Independent local-contract source review is dispatched. The full real-tree
`scripts/verify.sh` is running with output at
`/tmp/opencode/fde-g08-production-local-verify.log`; no result is claimed yet.
Source/test edits are paused during that verification. Both bounded slice
acceptances and G08 gate acceptance remain pending review and remaining scope.

## Combined real-tree full verification result

The coordinator's `CARGO_BUILD_JOBS=1 TMPDIR=/tmp/opencode bash scripts/verify.sh`
completed successfully on the submitted production/local-contract tree:
**743 workspace tests and 713 core-only tests passed**, zero failures (1,456
passing executions across the two runs). Formatting, strict workspace all-target
Clippy and the transitive core dependency-boundary audit also passed. Evidence:
`/tmp/opencode/fde-g08-production-local-verify.log`. Counts were extracted from
the two actual test-run sections, not taken from the worker harness report.

This is executable verification of this tree, not independent source acceptance,
release-mode verification or final G08 acceptance. Independent reviews remain
pending; local offers, departure, social observations and scenario extensions
remain open. No production/local-contract commit or push is claimed.

## Production review provisional HOLD — regression follow-up dispatched

The independent reviewer returned provisional HOLD, not final acceptance.
Coordinator inspected the submitted apply/replay loops and confirmed duplicate
input rows independently compare against the same available balance, and that
access/maintenance bottlenecks ignore the recipe's requirement flags. The review
also identified missing strict unknown-field handling and a potentially stale
ownership-sequence replay attribution after remapping. These cases were absent
from the nine passing production tests; full green verification does not negate
them.

A bounded coding follow-up owns only `world/production.rs` and
`tests/world_production.rs`. It must first demonstrate regressions, then sum
per-row rounded input needs by resource, preserve valid legacy requirement
flags, enforce phase-correct ownership proof, and reject unknown receipt,
evidence and command fields. Ledger consumption order and existing tests must
remain intact. Reachability of the ownership forgery and legacy zero-input
behavior must be checked against actual Economy/World paths, not assumed.

The previous 743/713 result describes the submitted pre-fix tree only; any
follow-up edits require fresh verification. No correction result, production
acceptance or G08 acceptance is claimed at dispatch.

## Local recurring review HOLD — allocator gaps and bootstrap compatibility

Independent local review returned HOLD. Its external probe creates two local
contracts, cancels the second, then tries to settle the first: settlement fails
with `InvalidReceipt`. Coordinator inspected `touched_reservations` and confirmed
it incorrectly infers new IDs from the highest surviving hold instead of the
monotonic allocator. A second probe found the new local-purpose closure rejects
previously accepted imported unreferenced holds such as `contract_supply`.
These external probes must become repository RED regressions before fixes.

A bounded follow-up owns only `world/contracts.rs`,
`world/logistics/contract_replay.rs` and `tests/world_local_contracts.rs`.
The correction must preserve transient catch-up reservation IDs as well as
surviving next-period holds: an after-minus-before set alone is insufficient
when new holds are consumed in the same call. Bootstrap compatibility must not
permit post-bootstrap forged holds or merely exempt arbitrary small IDs.
Any necessary shared hook/schema decision must come back to the coordinator.

Review confirmed historical funding re-derivation, same-resource reciprocity,
remote/local guard separation, current-live-party cancellation and atomicity
as source-based strengths, not whole-slice acceptance. Cancellation arrears
currently denote unsettled periods, not proof of completed delivery; that
semantic qualification remains explicit pending requirements reconciliation.
Offers remain open. No follow-up RED/GREEN or acceptance is claimed yet.

## Production correction submission — coordinator focused GREEN

The production follow-up changed only `world/production.rs` and
`tests/world_production.rs`. It reports four regression failures before the
fixes and 14 tests passing after them; zero-capacity imported input rows are an
additional characterization guard, not a claimed defect correction. Evidence:
`/tmp/opencode/fde-g08-production-review-red.log` and
`/tmp/opencode/fde-g08-production-review-green.log`.

Coordinator independently reran `cargo test -p fde-core --test world_production`
on the actual shared tree: **14 passed, zero failed**, evidence
`/tmp/opencode/fde-g08-production-review-coordinator.log`. The added cases cover
aggregated duplicate-resource needs, disabled imported requirements, ownership
phase bounds and strict structured decoding. A fresh independent read-only
production review is dispatched; bounded acceptance remains pending.

The ownership regression demonstrates a future owner's attribution to an
earlier receipt via a real merger. The worker disputes the initial review's
opposite-direction allegation; both directions and same-tick boundaries remain
subject to independent source review. No authentication guarantee is implied.
The earlier 743/713 full-run counts are not claimed for this corrected tree.

## Production second review — fixes confirmed, new HOLD

The fresh independent reviewer confirmed the four dispatched fixes, both
ownership-forgery directions, a valid same-tick merge, duplicate-resource
rounding and zero-input legacy compatibility on an isolated source-identical
production snapshot. Its 14 passing tests are not full live-tree verification.

Verdict remains HOLD for new concrete cases: recipe registration replay assumes
`max(recipe IDs)+1`, although a valid imported Economy allocator can be ahead;
replay accepts duplicate production `input_id` values; and nested Economy
`ProductionPlan`/`ProductionRecipe` payloads still discard unknown fields.
The allocator defect prevents future registration in otherwise valid imports.
Duplicate keys make exact retries ambiguous after loading a forged snapshot.

A bounded test-first follow-up owns only production source/tests. It must
preserve allocator gaps without trusting arbitrary receipt IDs, enforce input
key uniqueness, and close nested strict decoding. Any needed Economy/root/schema
hook must be requested rather than edited independently. No new RED/GREEN or
acceptance is claimed at dispatch; original G08 remaining scope is unchanged.

## Local correction submission — residual allocator gap remains blocking

The local follow-up reports four initial failing regressions and 26 local tests
passing after its fixes, including bootstrap local-purpose exemptions recorded
in a defaulted journal map. It changed only its assigned contracts/replay/test
files. Worker-reported workspace/core totals are not coordinator verification.

Its new reservation anchor counts historical reserve ledger rows. This handles
ordinary removed holds and transient catch-up allocations, but the worker
explicitly reports that a valid imported allocator ahead of that count still
makes settlement fail. Coordinator does not accept that residual as merely a
documented limitation: rejecting legal imported state repeats the allocator
compatibility class found in production.

A further bounded follow-up is authorized to read the real reservation allocator
via a minimal `pub(crate)` Economy accessor. That worker exclusively owns this
specific Economy hook and relevant tests, in addition to its local contract
files; production owns no Economy edits. Regression must require successful
settlement with a valid advanced imported counter, while retaining forged-hold
and released-allocation rejection. Any additional schema/shared-contract need
must be escalated. No new result or bounded acceptance is claimed yet.

## Production allocator/key/nested-decode correction — 17 focused passes

The second production correction reports three new RED regressions while the
14 prior tests remained green. It derives the opening recipe allocator from
the final Economy counter minus journal registrations, replays allocations
sequentially and closes against the final counter. It rejects duplicate input
keys and uses strict local wire adapters for embedded plans and recipes. No
schema/root/Economy edits were made. Worker evidence:
`/tmp/opencode/fde-g08-production-second-review-red.log` and
`/tmp/opencode/fde-g08-production-second-review-green.log`.

Coordinator reran the actual repository production suite: **17 passed, zero
failed**, `/tmp/opencode/fde-g08-production-second-review-coordinator.log`.
A new independent read-only review is dispatched. Worker-reported 762/732 full
counts are not coordinator verification or acceptance of this revised tree.

The current counter read serializes Economy to inspect its persisted allocator.
A minimal internal read-only recipe-counter accessor is the intended replacement
after exclusive Economy ownership for the local reservation-counter fix clears;
no overlapping Economy edits are authorized. The live-World invariant that
recipe registration goes through this journal remains explicit. Bounded
production acceptance and G08 acceptance remain pending.

## Local real-allocator follow-up — combined focused coordinator GREEN

The local worker submitted the assigned internal Economy reservation-counter
accessor and revised reservation reconstruction/replay. It reports genuine
RED with 26 passes/3 failures before the fix and 29 local passes after it.
The earlier test expecting rejection of a valid jumped counter was replaced
with successful-settlement coverage plus a separate malformed-provenance guard.
Evidence: `/tmp/opencode/fde-g08-local-allocator-red.log` and
`/tmp/opencode/fde-g08-local-allocator-green.log`.

Coordinator reran both actual shared-tree suites: **29 local-contract and 17
production tests passed**, zero failures,
`/tmp/opencode/fde-g08-allocators-coordinator.log`. Independent local review is
dispatched, including cross-store reserve/release interleavings and the
imported-hold provenance boundary. No local acceptance is claimed yet.

Source/tests are frozen for another real-tree `scripts/verify.sh`; checksums:
`/tmp/opencode/fde-g08-allocators-tree.sha256`; running evidence:
`/tmp/opencode/fde-g08-allocators-verify.log`. No full result is claimed at
dispatch. The optional recipe-counter accessor cleanup is deferred so it does
not invalidate this verification/review input. Production still uses its
documented serialized-counter read in this frozen tree.

## Frozen allocator-tree verification completed

The coordinator's real-tree `scripts/verify.sh` completed successfully:
**766 workspace tests and 736 core-only tests passed**, zero failures.
Formatting, strict workspace all-target Clippy and the transitive core
dependency-boundary audit passed. All captured source/test/script/Cargo
checksums matched after the run, so the verified inputs did not change.
Evidence: `/tmp/opencode/fde-g08-allocators-verify.log` and
`/tmp/opencode/fde-g08-allocators-tree.sha256`.

These results supersede the earlier full-run counts for this frozen tree only.
Independent production/local acceptance remains pending; release-mode checks
and the remaining mandatory G08 slices are not claimed complete.

## Bounded production accepted and committed

Independent final review returned **ACCEPT** for production at pinned source,
test, root and capacity-fixture hashes. Coordinator checked all four hashes
against the current files and rechecked the full frozen-tree checksum manifest.
The review's transient earlier dead-code Clippy failure is superseded for this
tree by the coordinator's successful strict all-target run (766/736 verification).
Full report: `/tmp/opencode/fde-g08-production-independent-acceptance-review.md`.

Coordinator accepts the bounded production slice and committed it as `7a1f160`
(`feat(core): expose audited recipe production through World`). The commit
contains production source/tests, root schema-9 hooks, capacity migration fixture
and only the shared ledger-availability helper visibility. Local contracts and
the reservation-counter accessor remain uncommitted pending their own review.
No push was performed. Release checks and G08 acceptance remain unclaimed.

Accepted limitations: aggregate recipe-local labor, host provenance rather than
authentication, coherent bootstrap replacement outside the consistency guarantee,
and the serialized recipe-counter read (correct but an optional future internal
accessor cleanup). Those are not grounds to invent named-worker or environment
requirements. Independent local-contract acceptance remains pending.

## Claude CLI follow-up review — bounded current-source ACCEPT

At the user's request, coordinator dispatched `claude -p` for a read-only
review of free actions, unresolved conflicts, directed relations and the
integrated scenario. The CLI returned **ACCEPT for all four bounded scopes**,
with no blocking reachable defect. Report:
`/tmp/opencode/fde-g08-claude-followup-review.log`.

Evidence limits: Bash permissions prevented `git show`, so Claude reviewed
current source rather than independently confirming exact commit diffs. It ran
no tests and read no verification logs. The coordinator's frozen 766/736 run
remains the executable evidence; local-contract acceptance remains separate.

The review usefully narrows scenario claims: quantity literals are scaled
integer amounts, not whole canonical units; the custody/suspension happens
after merger (not intervention against a still-independent supplier/director);
and shipment ID 999 is nonexistent, not borrowed from another real shipment.
The ledger's forgery wording above is corrected accordingly. A live-supplier
variant, recipe-backed preparation and local wages remain scenario extensions,
not completed coverage. Other optional test gaps are recorded in the report;
no drive-by behavior changes or G08 acceptance follow from this review.

## Local imported-boundary review HOLD and coordinator correction

The independent local reviewer confirmed allocator gaps, canonical allocation
queues and cross-store reserve interleaving, but reproduced a bootstrap-boundary
bypass: post-bootstrap same-shape reserve rows inflated the outstanding count
for an already released pre-bootstrap hold, permitting its resurrection.

Coordinator added `post_bootstrap_reserve_cannot_back_a_released_imported_hold`
first and observed **one failed test**: the coherent forged World loaded.
The test checks Economy remains internally valid and the legitimate World
roundtrips. Actual RED: `/tmp/opencode/fde-g08-local-boundary-red.log`.
Coordinator then limited the outstanding-count fold to `entry.id <= boundary`,
preserving the other allocation/order/shape and current-hold checks.

Actual combined GREEN: **115 passed, zero failed**, comprising 30 local, 16
existing contracts, 11 controls, 7 deferral, 9 terminal, 34 logistics and 8
capacity tests; `/tmp/opencode/fde-g08-local-boundary-green.log`. The independent
reviewer is rechecking the correction. Earlier 766/736 full verification is
pre-fix evidence and is not re-claimed for this amended tree. No local acceptance
or commit is claimed yet; the design-only local-offer head start remains separate.

## Corrected local-boundary full verification

Coordinator's fresh frozen-tree `scripts/verify.sh` passed **767 workspace tests
and 737 core-only tests**, zero failures. Formatting, strict workspace all-target
Clippy and the transitive dependency-boundary audit passed. All captured
source/test/script/Cargo checksums matched after the run. Evidence:
`/tmp/opencode/fde-g08-local-boundary-verify.log` and
`/tmp/opencode/fde-g08-local-boundary-tree.sha256`.
These results cover the coordinator's boundary correction; final independent
local-contract acceptance is still pending. No G08 gate acceptance is implied.

## Local-offer head start — Claude design returned, not implementation

The read-only `claude -p` offer design completed without edits or tests:
`/tmp/opencode/fde-g08-local-offers-design.log`. It maps real Make/Accept/Cancel/
Fail Economy operations, proposed separate journal/replay, shared allocator
hooks, schema compatibility and 15 proposed regression groups. It is a design
submission, not accepted code or observed RED/GREEN evidence.

Coordinator source inspection confirms proposal reserves seller goods but does
not require buyer funding, acceptance reserves payment before reciprocal
transfers, and expiry is inclusive. Preparation changes no reviewed files.
Before assignment, reconcile proposed policy additions: forbidding zero-price
offers is not an existing invariant, imported valid hold shapes must not be
silently banned, cancellation authority must be explicit, and no schema number
is assigned by this design. Reuse the actual counter-derived reservation anchor,
not a reserve-row ordinal-as-ID assumption. Remote offers and pricing inference
remain separate non-claims. Coding waits for local-contract acceptance.

## Bounded local recurring contracts accepted and committed

Independent re-review returned **ACCEPT** after checking the boundary correction,
mutation-testing the regression and rerunning 115 focused tests plus core unit
tests. Coordinator's corrected frozen-tree full verification already passed
767 workspace / 737 core-only tests with strict quality/boundary checks and
matching checksums. Coordinator rechecked the checksum manifest before commit.

Local recurring contracts are accepted and committed as `c3c8375`
(`feat(core): compose local recurring contracts through World`), containing
contracts, shared contract replay, local tests and only the assigned Economy
reservation-counter accessor/unit test. No push was performed. This does not
complete offers, departure, social observations, scenario extensions or G08.

The next offer test packet is being prepared via read-only `claude -p`, output
`/tmp/opencode/fde-g08-offers-test-packet.patch`. It is not yet applied or run.
Coordinator assigns schema 10 to the upcoming offer journal (departure/social
must use later versions if needed). Preserve Economy-valid zero-price offers;
do not invent zero-quantity invariants or silently tighten valid imports.
Chosen offer control surface: seller revocation via Cancel, either live party
via explicit Fail; no inactive-party host override is added. Exact API and
regression preparation are recorded in the external packet prompt. No offer
implementation, RED/GREEN evidence or acceptance is claimed at dispatch.

## Local offers coding dispatched after Claude test packet

The read-only Claude packet completed: 2,149 patch lines proposing 16 tests in
new `tests/world_offers.rs`. Coordinator inspected its scope/helpers/test list
and assigned a single coding worker to review the entire packet, apply it via
patch, observe actual missing-API RED, then implement offers. No test result is
claimed merely from packet generation.

Exclusive ownership: new offers module/replay and tests; offer-only World root
hooks/schema 10; production migration test literal adaptations only; a minimal
internal Economy offer-counter accessor/unit test only. Accepted contracts,
contract replay, production source, capacity fixtures and other shared files
are frozen. Any additional hook must return to the coordinator. No concurrent
departure/social root editing is authorized.

The assignment requires real historical funding/ownership/allocation proof,
cross-store reservation interleaving, strict nested decoding, imported allocator
gaps and holds, boundary-confined bootstrap provenance, inclusive expiry,
preserved zero-price/zero-quantity Economy semantics and explicit terminal
commands. Source/proof remain audit provenance, not authentication. No offers
implementation, observed RED/GREEN or slice/G08 acceptance is claimed yet.

## Parallel departure preflight returned — unexecuted design

Claude's read-only preflight completed at
`/tmp/opencode/fde-g08-departure-preflight.log`, with 15 proposed regression
groups and concrete shared hooks. No edits or tests were executed. It verifies
additional board-weight history dependencies as well as membership, operation
interruption and suspended case/restoration links. Historical office outcomes
must remain valid after later death, suspension or merger; same-tick departure
ordering needs phase witnesses rather than tick comparisons alone.

The preflight could not read the earlier conversation's completed design from
the external JSON artifact (that file contains a quota error), so it is an
independent source-based refinement, not validation of the earlier design.
Office-coverage policy, pending-link retirement semantics and witness closure
still require coordinator contract review before coding. Departure root edits
remain blocked on exclusive offer ownership; expected next schema 11 is not an
implemented version. No departure or G08 acceptance is claimed.

## Parallel production/wages/live-supplier scenario — focused coordinator GREEN

The disjoint characterization worker submitted only new
`tests/world_production_wages_scenario.rs`: two tests composing accepted
production, remote delivery, operational capacity/paid patrols, independent
local wages and a live supplier director's custody with temporary office cover.
Custody alone leaves stock/ownership/contracts unchanged; deferral/suspension
are explicit subsequent scenario commands. Wages continue during custody.
Conservation includes production input Sinks and output Sources across all four
stock buckets. A forgery borrows a real patrol ledger row, not a nonexistent ID.

Worker reports two passes on the first successful execution after two justified
fixture compile corrections; this is characterization, not behavior RED/GREEN.
Coordinator independently reran the actual new test target: **2 passed, zero
failed**, `/tmp/opencode/fde-g08-production-wages-coordinator.log`.
Read-only `claude -p` review is dispatched to
`/tmp/opencode/fde-g08-production-wages-review.log`. No source edits were made
by this slice; independent acceptance/full-tree verification remain pending.
The active offer implementation and departure preflight remain separate.

## Production/wages scenario review corrections and commit

Claude's read-only review returned HOLD for two test-only issues, finding no
domain-code blocker: the initial patrol assertion message used the wrong unit
scale, and the independent's delivery-trust exclusion was checked before any
arrival (vacuous on an empty table). Coordinator corrected the label to
10.000 units per patrol, moved the trust check after the second wage settlement
and required an actual `SUPPLY_ORIGIN -> DEPOT` delivery record first. The
misleading membership-detention comment was corrected too. No assertion was
weakened and no domain behavior changed.

Coordinator rerun: **2 passed, zero failed**,
`/tmp/opencode/fde-g08-production-wages-review-green.log`. File formatting and
strict test-target Clippy passed. Coordinator accepts this bounded
characterization after addressing the review's concrete requests and committed
it as `9c739c0` (`test(core): compose production wages and live supplier custody`).
No push. The reviewer did not independently rerun the corrected file, and no
fresh full-tree count is claimed during active offer work.

Scope remains precise: this is supplier-authorized scenario deferral/suspension,
not guard-enforced withdrawal prohibition, an inaccessible-stock model or a
death-versus-custody comparative experiment. Those are not silently claimed.

## Parallel departure prerequisite assigned — institutions only

Coordinator identified an independently completable prerequisite: the existing
institutional succession primitive hardcodes `Death`. A disjoint coding worker
owns only `institutions.rs` and new `tests/institutions_succession_reason.rs`
to add a reason-explicit hook accepting Death/Departure while preserving the
existing death method through delegation. Missing-API RED must precede edits.
No World departure journal, root/schema or offer-owned file is assigned.

The hook must retain eligibility, existing selection, history and vacancy
semantics. It does not choose co-holder/temporary-cover priority, clear formal
membership, change custody or decide case restoration. Those stay in the later
World departure integration. No result or acceptance is claimed at dispatch.

## Offers submitted and focused verification

Offers worker reports missing-API RED (25 errors), then 17 offer tests and 283
focused passes. Owned changes are new offers source/tests, offer-only World
schema-10 hooks, the internal offer-counter accessor/unit test and production
migration fixture adaptation. Coordinator reproduced the remaining capacity
fixture failure (schema 10 versus literal 9), updated its current version and
retained explicit schema-8/schema-9/current capacity-journal guards.
Coordinator combined run: **72 passed, zero failed** (17 offers, 8 capacity,
17 production, 30 local), `/tmp/opencode/fde-g08-offers-coordinator.log`.
Independent Claude source review is running; offers are not accepted yet.

## Succession prerequisite accepted and committed

Coordinator inspected the reason-only extraction and reran **57 passing tests**
(7 new, 22 institutions, 3 scope, 8 status, 17 legal lifecycle), evidence:
`/tmp/opencode/fde-g08-succession-reason-coordinator.log`. The RED log contains
nine E0599 missing-method errors. Independent source review returned ACCEPT,
with no new regression found and no independent test execution claimed.
Coordinator corrected the inaccurate primitive-atomicity doc claim before that
review. Existing acting-candidate preparation remains a caller precondition.

Committed the bounded prerequisite as `1a94103`
(`feat(core): preserve departure reason during office succession`). No push,
World departure implementation or G08 gate acceptance is implied.

## Combined verification in progress after formatting correction

The first full script stopped at formatting in the coordinator's capacity
fixture update, before Clippy/tests. Actual output:
`/tmp/opencode/fde-g08-offers-succession-verify.log`. Formatting was corrected
without changing assertions; the fresh full run is now running at
`/tmp/opencode/fde-g08-offers-succession-verify-green.log`, with manifest
`/tmp/opencode/fde-g08-offers-succession-tree.sha256`. No full passing count is
claimed yet. Source/test edits are paused; the prerequisite commit changed no
file contents during this run.

## Offers/succession combined frozen-tree verification completed

The fresh coordinator `scripts/verify.sh` passed **794 workspace tests and
764 core-only tests**, zero failures. Formatting, strict workspace all-target
Clippy and the transitive core dependency-boundary audit passed. All captured
source/test/script/Cargo checksums matched after the run. Evidence:
`/tmp/opencode/fde-g08-offers-succession-verify-green.log` and
`/tmp/opencode/fde-g08-offers-succession-tree.sha256`.
This verifies the current combined tree, including the two scenario tests,
seven succession-reason tests, offer tests and allocator accessor unit test.
Independent offer acceptance remains pending; World departure, social
observations, release checks and G08 final acceptance remain open.

## Independent offer review HOLD — same-tick death ordering

Claude's read-only review returned HOLD on one concrete blocker: offer replay
uses `Dead.at > receipt.tick`, so an offer made while a person is alive followed
by their confirmed death in the same tick is retroactively invalidated. The
death transaction then fails, despite being a valid canonical observation.
The review is `/tmp/opencode/fde-g08-offers-independent-review.log`.

A bounded follow-up owns offers source/tests plus coordinator-assigned minimal
status-order hooks in `world/legal.rs` and only necessary legacy preparation in
the World root. It must first observe repository RED, then distinguish genuine
receipt-before-death from a forged receipt-after-death in the same tick using
consistent phase evidence. Changing `>` to `>=` alone is explicitly disallowed.
Legacy status history and existing case/group/split/operation validation must
remain valid. No new result or acceptance is claimed at dispatch.

The reviewer otherwise confirmed funding/allocator/ledger/strict-decode/schema
guards, with nonblocking bootstrap-purpose/test-strength caveats in its report.
Its related suspicion about production liveness is not yet a verified defect;
the follow-up may reproduce it but is not authorized to edit accepted production
source. The 794/764 full-run evidence is pre-fix and must not be re-claimed for
future edits. World departure remains serialized behind these shared hooks.

## User-authorized tangible read-only replay viewer

The user explicitly approved a read-only web replay before G08 completion and
requested localhost plus tailnet access. It is a laboratory consumer, not a
runtime gate bypass or autonomous simulation. Two disjoint workers own the
existing production/wages test's opt-in canonical snapshot export and new
`lab/replay/` Vue viewer respectively. Neither changes domain behavior or the
active offer/status correction. No UI commit is authorized before user review.

Coordinator added `scripts/serve_replay.py` with tests: initial missing-module
RED, then five passes. A read-only safety review found directory-index symlink
and hidden-target escapes; three new regressions failed with HTTP 200 before
the confinement correction, then **all eight server tests passed**. Evidence:
`/tmp/opencode/fde-replay-server-confinement-{red,green}.log`.
Serving is GET/HEAD only from the build directory, with write rejection,
directory-listing denial and separate loopback/explicit-tailnet binds rather
than wildcard or LAN exposure. No actual viewer/server/browser availability is
claimed until the real export/build and access checks complete.

## Canonical scripted replay export verified

The export worker instrumented only the accepted scenario test fixture with
no-op-by-default observers, preserving the two original test bodies. New
projection validation passes and opt-in export is an ignored test requiring
`FDE_REPLAY_OUTPUT`; ordinary tests perform no filesystem export. Coordinator
reran **3 tests passing, 1 ignored**, then the explicit export **1 passing**:
`/tmp/opencode/fde-replay-export-coordinator.log`.

Generated `lab/replay/public/replay.json` has 13 frames (including distinct
same-tick stages), real World snapshots, 22 final ledger rows and 12 cited
receipts. Coordinator inspected the actual data: depot fuel 20.000 -> 50.000
after arrival -> 20.000 after patrols; independent wages 2.000 -> 4.000.
Immediate patrol capacity correctly drops to zero while vehicles are occupied
until tick 15, then returns to two. Coordinator clarified that frame's prose
so remaining stock is not misrepresented as immediately executable capacity,
and regenerated through the verified exporter (1 passed), evidence:
`/tmp/opencode/fde-replay-export-final.log`. UI/build/network checks remain
pending; no generated data or UI commit was made.

## Independent disruption/recovery worktree started

User approved an isolated characterization task using only committed accepted
APIs. Orca created `fde-disruption-recovery` at
`/home/ai-debian/orca/workspaces/fde/fde-disruption-recovery`, branch
`Danilo/fde-disruption-recovery`. Its default remote base was stale; coordinator
verified the new checkout was clean and fast-forwarded it to exact accepted
`1a941032d02977bb2c21ce97be2349f5771ece70`, without copying main-tree changes.

The configured terminal-agent launch stopped at a permission-bypass warning;
no bypass was approved. The isolated task is assigned through the normal
OpenCode worker (`ses_e84b73d3afferOtHbyhyLtS1Kw`) instead. Exclusive edits:
new `tests/world_disruption_recovery.rs` only, private build target, no commits,
push or integration. Scope is real blocked/diverted/lost supply, later recovery,
capacity/wage/arrears conservation, persistence and atomicity. Real domain
defects must return as reproducing tests, not unauthorized shared-source fixes.
No result or acceptance is claimed at dispatch; main viewer/offers stay separate.

## Offer/status same-tick correction submitted — not yet accepted

The offer follow-up reports 25 offer tests passing after status phase witnesses
in the shared institutional history, with minimal root legacy preparation.
Worker reports 803/773 full counts, not coordinator verification. The new status
marker contract and legacy behavior require independent review before acceptance.
The worker also reports a separate production same-tick-death reproducer and
an imported contract-purpose offer cancellation limitation. Neither is silently
accepted as a harmless limitation or fixed outside scope; coordinator review
and requirements reconciliation remain pending. No new offer commit was made.

## Host naming and named laboratory replay verified

User requested character naming, then faction naming, mixed native/generated
sources across settings, a naming/syncing Markdown note, and laboratory
integration before returning to G08. Added only host-side naming code/data,
examples and tests; no core production dependency, World schema change,
automatic native rename or game sync is introduced. `docs/character-naming.md`
records online orientation, exact-artifact persistence and the distinction
between implemented resolution and proposed synchronization lifecycle.

Observed initial missing-module RED, then behavioral RED (native support not
yet implemented). One initial test wrongly expected namespace inside origin;
corrected it to assert the actual result namespace and cross-scope verification
failure. Final host all-targets run: **26 passed**, strict host Clippy and scoped
formatting clean. Ten authored built-in packs (six character/four faction),
integer weighted grammar, fixed v1 full-result and PRNG/hash vectors, native
Unicode preservation, config bounds and 10,000 sample resolutions verified.
Evidence: `/tmp/opencode/fde-naming-{behavior-red,final-green}.log`.

The separate scenario integration worker changed only the existing test
harness; two new regressions failed before implementation. Coordinator reran
**5 passed, 1 ignored**, then actual host manifest export/readback **1 passed**:
`/tmp/opencode/fde-lab-naming-coordinator.log`. Named fixture labels are supplied
before World creation and receipts; all 13 frames match baseline domain state
after removing only person/organization name fields. Core never imports the
host generator. Full manifest/config/requests/results retained as trusted
fixture provenance, not authenticated by core.

Coordinator rebuilt the viewer: **65 UI tests passed**, typecheck/build passed.
Browser through `http://100.118.107.55:4173/` confirmed all 17 resolved names,
both factions and custody-frame titular/acting labels; names remain stable
across navigation. Named examples: Norin Stonebridge (director), Fenan Fernhill
(deputy), Ela Fairbank (independent), Hazel Crossing Watch and Barleyford
Fuelworks. Raw canonical names exclude role suffixes; UI labels retain roles.
One browser resource warning is an existing missing `favicon.ico` (404), not
a replay fetch or JavaScript failure. Test page closed. No commit or push.

## G08 resumed after named viewer verification

Production same-tick death is assigned exclusively to
`world/production.rs` and `tests/world_production.rs` in worker
`ses_e844b64d0ffes3wytrSaT2y2rk`. It must reuse exact status/production phase
evidence, preserve runtime death rejection, and prove genuine receipt-before-
death alongside rejection of coherent post-death forgery. Naive `>=` is not
acceptable. Shared legal hooks, names, UI and other stores are outside its
edit scope. No result or G08 acceptance is claimed at dispatch.

## Production same-tick death correction coordinator-verified

Worker submitted only `world/production.rs` and its test suite. Replay passes
the production receipt's exact history index to the existing shared status
liveness helper; live validation remains strict and organization policy is
unchanged. No extra shared API or schema change. Four regressions cover valid
same-tick death/retry, coherent post-death forgery, legacy unmarked death and
later-tick witness borrowing. Worker observed real RED (death returned
`InvalidReceipt`) and unsafe-inclusive-comparison mutation failure, then
reported 110 passing/1 ignored across its targeted battery.

Coordinator inspected the production diff and reran production, status,
offers and named/default replay scenario: **60 passed, 1 ignored**, evidence
`/tmp/opencode/fde-g08-production-death-coordinator.log`. This verifies the
bounded correction, not full G08 or a frozen workspace. No commit or push.

## Imported offer/contract ledger-cause collision assigned

Coordinator decision: an Economy-valid imported offer hold with a purpose
equal to `contract_supply_delivery` or `contract_wage_payment` must not load
successfully and then become impossible to Cancel/Fail. The fix must preserve
exact cross-store receipt claims; exempting a whole purpose is unacceptable.
Worker `ses_e8446aaffffewFuDVxfuwPCDEo` owns only the contract replay closure
and offer tests, with test-first positive and coherent-forgery controls.
No result is claimed yet. Isolated disruption tests are concurrently under
read-only source review before any integration.

## Disruption source review: integration held for evidence corrections

Independent read-only review found the four characterization tests meaningful
but two forgery attribution claims overstated. The borrowed loss row also
violates the contiguous ledger window and tick, so its `InvalidReceipt` does
not isolate semantic movement matching. The duplicate-capacity receipt also
retains its original sequence/phase with no new marker, so it does not isolate
duplicate-pool semantics. Passing execution does not resolve these attribution
gaps. Other comments overstate checkpoint roundtrips and fixture counts; wage
arrears reflect all-or-nothing catch-up funding, not an empty retained hold.

Coordinator holds integration and returned only the isolated test file to its
worker for coherent counterfactuals or explicitly narrower claims, plus real
intermediate wage roundtrips and accurate coverage comments. Existing behavioral
assertions must remain intact; no domain defect or bugfix RED is claimed.
The four previously coordinator-passing tests remain unmerged pending correction.

## Offer/contract closure RED exposed reciprocal ownership collision

Worker observed **25 passing, 5 failing** stronger offer tests (both colliding
purposes times Cancel/Fail, plus coexistence with real contract settlement).
The proposed contract-only exact-ID exemption improved standalone closure but
still failed coexistence (**27 passing, 1 failing**): the offer closure also
claims contract rows once its own imported release records the same cause.
That incomplete candidate was removed; stronger failing expectations remain.
Evidence: `/tmp/opencode/fde-g08-offer-contract-closure-{red,candidate}.log`.

Coordinator authorized the worker's edit scope to additionally include
`world/offers.rs`, for reciprocal **exact foreign receipt ID** exclusions only.
Full per-store semantic replay and disjoint claim checks must remain mandatory;
no whole-cause exemption or import-purpose inference. Positive coexistence and
coherent borrowed-row adversaries are required. Main offer tests are currently
intentionally RED pending this correction; no current full-green claim.

## Reciprocal offer/contract correction submitted and targeted rerun passed

Worker updated only `world/offers.rs`, contract replay closure and offer tests.
Each closure now permits exact rows declared by the other store, never all
rows sharing an imported purpose. Whole-World validation independently replays
both stores; offer claims remain disjoint with foreign declarations. Private
per-store closure checks do not independently validate those declarations.

Coordinator inspected both source changes and reran offers, local contracts,
contract controls/terminal, production and the replay scenario: **109 passed,
1 ignored**, including **33 offers**. Evidence:
`/tmp/opencode/fde-g08-offer-contract-closure-coordinator.log`. Worker reported
184 passing/1 ignored in its broader selected battery and failure when either
exemption was removed. Borrow attacks still fail with overlap guards disabled,
so those tests prove rejection but do not isolate the disjointness guard.
Comments explicitly describe the changed imported-purpose mutation behavior.

Independent read-only Claude review is running at
`/tmp/opencode/fde-g08-reciprocal-closure-independent-review.log`; full pre-
departure verification is running at
`/tmp/opencode/fde-g08-pre-departure-verification.log`. These are pending, not
acceptance. No production edits are active during this verification window.
Departure and phase-correct social observations remain unimplemented; the
isolated disruption test correction is still outside main. No commit or push.

## Pre-departure baseline verification passed

Coordinator `CARGO_BUILD_JOBS=1 bash scripts/verify.sh` completed successfully:
**832 workspace tests passed, 1 ignored**, followed by **787 core-only tests
passed, 1 ignored**; zero failures. Workspace formatting, strict all-target
Clippy and the complete transitive core dependency-boundary audit passed.
Counts were calculated from the separate run sections in
`/tmp/opencode/fde-g08-pre-departure-verification.log`, not reused from an older
tree. The ignored test is the explicitly invoked replay-file exporter.

This is a green pre-departure baseline, not G08 completion or release-mode
verification. Independent reciprocal-closure review is still pending, as are
departure, phase-correct social observations and corrected disruption-test
integration. No commit or push.

## Reciprocal closure independently accepted; general ID binding follow-up

Claude source-only review returned bounded ACCEPT for reciprocal exact-ID
closure partitioning, confirming every construction/load/transaction validates
both stores and each exemption remains backed by mandatory semantic replay.
This is not independent execution or G08 acceptance.

The same review found a general offer `verify_ledger` gap: matched row shapes
and counts are checked, but matched row IDs are not explicitly equated with
declared receipt IDs. A past-tail/gapped declared ID could therefore differ
from the row actually matched, subject to other closure checks. Exploitability
was unverified. Coordinator assigned exact-ID binding with a genuinely failing
regression (or an honestly scoped internal verifier test if whole-World
attribution cannot be isolated), plus correction of an outdated comment.
The worker must also establish whether legitimate construction/migration can
place offer and contract bootstrap boundaries differently, not assume equality.

Evidence review: `/tmp/opencode/fde-g08-reciprocal-closure-independent-review.log`.
The earlier 832/787 green baseline predates this follow-up; no claim is made
for amended source until rerun. No commit or push.

## Exact offer ledger-ID binding fixed; mixed-era migration reproduced

Worker added exact equality between matched ledger-row IDs and declared offer
receipt IDs. Its focused verifier test failed before the fix; the whole-World
past-tail attack already rejected before this change, so no new whole-World
exploit is claimed. The outdated imported-purpose comment was corrected.

Boundary investigation found normal construction equal and ordinary migration
offer boundary >= contract boundary. However, schema-4 deserialization can
preserve an explicit offer journal while bootstrapping a missing contract
journal later. A control using real settlement rows loads/roundtrips but cannot
Cancel. Strong regression remains failing: worker selected run **198 passed,
1 failed, 1 ignored**, logs `/tmp/opencode/fde-g08-offer-ledger-binding-{red,green}.log`.

Coordinator chose conservative ingress rejection of reversed boundaries rather
than wider trusted-row exemptions or silently erasing offer history. Worker
may add a minimal invariant in `world.rs` (or common offer validation if
cleaner), enforced through all validation paths, with positive ordinary-
migration controls. No schema bump is authorized without further evidence.
The mixed-era test must fail closed at initial load, not remain a state that
loads and becomes stuck on its next valid command. Completion remains pending.

## Mixed-era rejection and genuine legacy fixture correction verified

Worker added `offer bootstrap boundary >= contract bootstrap boundary` in
common `World::validate`, returning `InvalidConfiguration` on reversal for
all construction/load/transaction paths. No rebootstrap, erasure, wider trust
or schema bump. Removing the invariant makes its initial-load regression fail.

One existing contract migration fixture labelled itself schema 4 while retaining
the current offer journal. Coordinator reproduced its `InvalidConfiguration`
failure (0 passed/1 failed), then removed only that anachronistic journal from
the fixture, preserving every logistics receipt and roundtrip assertion. The
separate offer regression still requires mixed-era ingress rejection. Evidence:
`/tmp/opencode/fde-g08-legacy-fixture-red.log`.

Coordinator reran core library, offers, contracts, local contracts and replay
scenario: **91 passed, 1 ignored**, including 35 offer integration tests and the
focused library binding regression. Evidence:
`/tmp/opencode/fde-g08-ledger-binding-coordinator-green.log`. These targeted
passes do not replace full amended-tree verification. No commit or push.

Corrected isolated disruption tests also reran successfully: **4 passed**, log
`/tmp/opencode/fde-disruption-review-coordinator.log`. Independent source
re-review remains pending; no integration is claimed yet.

## Corrected disruption review accepted; single-file integration assigned

Independent source re-review returned bounded ACCEPT: a one-leaf loss-cause
change isolates semantic consistency (not one individual guard), the original
borrowed-row attack is accurately combined structural/semantic, and a genuine
fourth capacity registration provides a coherent duplicate-pool counterfactual.
Wage recovery now uses an actual FDE-authority production Source and real
catch-up settlement. Coordinator's corrected isolated rerun: **4 passed**.

Integration worker may patch-add only the new test file to main, after tightening
exact recovery balances/period and remaining scope comments. No branch merge,
baseline source copy, commit or push. Main-target rerun and matching file hashes
are required before acceptance. This integration remains pending at dispatch.

## Departure preflight refreshed; implementation sequencing

Read-only current-tree preflight reconciled schema 10, status/offer shared
phase markers, production liveness, exact receipt-ID closure and mixed-era
bootstrap validation. The remaining departure work crosses membership,
offices, historical group/board authorization, legal restoration retirement
and operation interruption. It cannot be a `LifeChange` variant or bare
membership-history mutation; personal/economic relationships remain separate.

Coordinator assigns **schema 11** for the next departure packet, after the
pending integration and frozen baseline check. Public entry is canonical
`record_departure`, with explicit current organization and idempotent input;
exact receipt-backed phase/history validation is required. Existing succession
with `Departure` reason is reused. Legal retirement must preserve prior link
provenance, and appeal may establish innocence without resurrecting departed
membership or office rights. No native-affiliation sync or automatic charismatic
governance redesign is included. One shared-source writer will own the coupled
hooks; social observations remain a later packet. No departure code or schema
change is claimed yet.

## Integrated disruption accepted; frozen departure baseline passed

Coordinator confirmed identical integrated/worktree test bytes, SHA-256
`2fdfa6e2c9858b9c74cb37ce94d832c9df383d6169b1d0ca5d3f1f739c4a5fad`,
and reran all four tests in main: **4 passed**. Exact wage recovery accounting
is now asserted (18.000 worker credits; payroll 1.000 available/3.000 reserved;
next period 7). Semantic cause checks are accurately scoped as ledger/event
consistency rather than one isolated guard. Evidence:
`/tmp/opencode/fde-disruption-integration-coordinator.log`.

Frozen coordinator `scripts/verify.sh` passed on the amended integrated tree:
**839 workspace passed, 1 ignored; 794 core-only passed, 1 ignored; zero
failures**. Formatting, strict all-target Clippy and transitive core boundary
audit passed. All source/config/root-manifest checksums verified unchanged
against `/tmp/opencode/fde-g08-departure-baseline.sha256`. Exact run log:
`/tmp/opencode/fde-g08-departure-baseline-full.log`.

This accepts the bounded receipt/boundary corrections and disruption
characterization into the uncommitted baseline, not G08 completion. No commit
or push. Main source ownership now assigned solely to departure worker
`ses_e841db51effeOxyEfr2vWZVqCH` under the explicit packet
`/tmp/opencode/fde-g08-departure-implementation.prompt`. Schema 11 and exact
shared hooks are authorized there; all unrelated code is excluded. A separate
social-observation preflight is read-only and cannot modify shared files.

## Departure worker interrupted; recovery verified before continuing

Worker `ses_e841db51effeOxyEfr2vWZVqCH` hit a usage limit. Coordinator read its
raw observations and inspected current files: it had removed its prototype
implementation and restored source before ending. All source/config/root
checksums still match `/tmp/opencode/fde-g08-departure-baseline.sha256`.
Only the new `tests/world_departure.rs` survives. Current coordinator rerun
fails compilation with missing departure API (17 errors), evidence
`/tmp/opencode/fde-g08-departure-recovery-current.log`. The old ten-pass
prototype log is obsolete and is not current implementation evidence.

User requested continuation. Fresh single writer
`ses_e8306ef7fffexVAupApDbaSNEX` is assigned a bounded foundation milestone
under the same full-domain packet: real store/API, membership/office effects,
schema 11 and exact group/history closure first; later transformation/board,
legal retirement and operation phases remain explicit follow-up obligations.
Surviving tests must be preserved, substantive RED/GREEN observed, and coherent
source handed back in place instead of erased because the whole packet is
unfinished. No other shared-source writer is active. No full-green,
departure acceptance or G08 claim is made during this recovery. No commit/push.

## Departure foundation preserved; group eligibility fixture adapted canonically

Fresh worker submitted foundation source in place: strict departure input/store,
schema 11 wiring, membership/office effects, exact history markers and historical
group checks. It reports **13 departure tests passing**, not full departure
acceptance. Transformation/board, legal retirement, operations and comprehensive
ingress remain open; formatting/Clippy had not run at its ownership stop.

Coordinator reproduced a group fixture failure: **11 passed, 1 failed** in
`world_internal_groups`, log
`/tmp/opencode/fde-g08-departure-group-fixture-red.log`. The fixture directly
closed membership inside a current-schema serialized snapshot, which now
correctly violates receipt closure. Coordinator replaced only that setup with
canonical `record_departure` followed by JSON roundtrip; original group-rejection
and whole-World atomicity assertions remain. Orphan rejection is tested separately
by the departure suite. The worker resumes bounded foundation verification;
no source rollback, full-green claim, commit or push.

## Departure foundation verification exposed tenure multiplicity regression

Worker reports **270 passed, 1 failed** across 23 targeted suites, with 13
departure, 12 internal-group, 8 status and 7 succession tests passing; scoped
formatting and strict core all-target Clippy passed. The remaining existing
`world_split_review::repeated_zero_tick_cycles_preserve_operation_phase_membership`
fails on `InvalidReceipt`. The new membership closure uses tuple membership
as a set, losing distinct occurrences of identical same-tick tenure tuples.

Coordinator inspected the affected closure and dispatched exact multiset/
transformation-owned occurrence accounting, plus an orphan-duplicate rejection
control. The existing split regression is not authorized for weakening or
editing. Repeated authorized tenures must pass without accepting extra rows
merely because some historical transformation matches. Foundation acceptance
remains held; later board/cases/operation requirements remain unimplemented.

## Departure multiplicity correction submitted; coordinator targets green

Worker replaced set-style membership allowances with event-emitted occurrences
from exact historical tenure replay, retaining bootstrap L/S boundaries.
Bootstrap, departure and post-bootstrap transformation endings form a multiset;
identical tuples remain distinct event-owned occurrences. Three focused tests
cover repeated cycles and institution-valid orphan duplicates/missing rows and
wrong windows. Existing split review test remained unchanged.

Worker reports **274 passed** across 23 suites and scoped formatting/strict
Clippy passing. Coordinator reran departure, split review, internal groups,
status and succession: **55 passed, zero failures**, including 16 departure
tests. Log: `/tmp/opencode/fde-g08-departure-foundation-coordinator.log`.

Independent read-only Claude foundation review and full verification are now
running: `/tmp/opencode/fde-g08-departure-foundation-independent-review.log`
and `/tmp/opencode/fde-g08-departure-foundation-full.log`. Neither is claimed
complete yet. No new production writer is active during these checks.
Foundation is not full departure/G08 acceptance: exact board/transformation
phases, legal retirement and operation interruption remain later obligations.

## Departure foundation full verification passed; review pending

Coordinator `scripts/verify.sh` completed on the foundation tree: **855 workspace
passed, 1 ignored; 810 core-only passed, 1 ignored; zero failures**. Formatting,
strict all-target Clippy and transitive core boundary audit passed. Counts were
derived from separate run sections in
`/tmp/opencode/fde-g08-departure-foundation-full.log`.

Independent foundation review is still pending. These passes establish a green
foundation baseline, not complete departure behavior, release-mode verification,
or G08 acceptance. No commit or push.

## Independent departure foundation HOLD overrides green-suite confidence

Claude source-only review identified four foundation issues requiring concrete
reproduction/correction before building later milestones:

- H1: failed/ambiguous membership replay silently skips a person, potentially
  letting a forged departure claim a merge-owned ending tuple.
- H2: receipt L/S bounds are not tied sufficiently to phase/tick/order, and a
  split-floor off-by-one may admit a departed same-tick actor/voter.
- H3: office outcome kinds/replacement sets are asserted rather than fully
  re-derived; relabelling successor as vacancy may evade historical authority
  exclusion. An existing acting cover can also be mislabelled newly appointed.
- H4: ended service closure keys do not follow office location/remapping after
  later split/merge, breaking valid historical departures/imported service.

Review also flags missing bootstrap temporal binding against partial prefix
laundering. Findings are source-derived until tests reproduce them; the prior
855/810 passes do not prove those counterfactuals safe.

Single source writer is assigned H1/H2 plus bootstrap binding first, with
test-first coherent controls. A separate test-only worker owns only NEW
`tests/world_departure_office_review.rs` to reproduce H3/H4; it cannot edit
production or existing tests. Its failing regressions are intentionally retained
for the next source milestone. No concurrent shared-source writers, acceptance,
commit or push. Review evidence:
`/tmp/opencode/fde-g08-departure-foundation-independent-review.log`.

## Departure office findings reproduced with genuine controls

Test-only worker added only `tests/world_departure_office_review.rs` and
preserved five failing domain regressions. Coordinator reran the target and
confirmed **0 passed, 5 failed**, with successful honest World/Economy, typed
marker, unaltered-claim ordering, and no-departure merge/split controls.

H3 is confirmed: resealed Vacancy, missing acting-replacement and None claims
accept forged pre-appointment authority. H4 is confirmed: real departure then
merge, imported pre-World departure then merge, and departure then office split
all return `InvalidReceipt`. Evidence:
`/tmp/opencode/fde-g08-departure-office-review-coordinator-red.log`.

These RED tests remain intact for the next serialized source milestone.
Existing-cover historical-authority liveness remains an additional untested
control to add. The current sole source writer continues H1/H2; no second
shared-source writer, full-green claim, acceptance, commit or push.

## User priority: drive required G08 work to completion

User explicitly requested progress toward the end of G08. Critical path is
now fixed: close reproduced departure review defects; finish departure board/
transformation phases, legal retirement and operation interruptions; implement
World social observations with exact historical support/authorization; then
freeze for complete debug/release, persistence, conservation and dependency
verification and regenerate the named laboratory replay. Nonblocking polish is
deferred. G07 runtime work and G17 native adapters do not become extra G08 work.

An independent read-only scope audit checks only existing mandatory acceptance
items for omissions, not optional improvements. No user decision is currently
blocking the assigned fixes. Active shared-source ownership remains serialized.

## Bounded G08 scope audit completed; P04 evidence task assigned

Read-only audit confirms remaining implementation scope is departure and
composed belief/message/reputation/trust/fear operations with exact historical
governance phases. It establishes no additional feature blocker and no user
decision. Accepted economy/lifecycle/scenario slices are not reopened; G07
runtime and G17 adapters, rumor diffusion and UI/naming polish stay deferred.

One explicit evidence obligation remains: P04 active-action/resource-loss
composition. A test-only worker owns only NEW
`tests/world_resource_loss_characterization.rs` to establish which canonical
World loss paths can actually affect held action inputs, or demonstrate the
reservation boundary preventing that reachability. It may not add production
loss/confiscation machinery. Real loss, unaffected holds, completion, rollback,
roundtrip and conservation controls are required where expressible. First-pass
characterization is not bugfix RED. Any reachable defect returns as a reproducer
for coordinator review. Existing H3/H4 office RED remains separate and intact.

## P04 reachable resource-loss boundary characterized

Test-only worker added `tests/world_resource_loss_characterization.rs`, with no
production changes. Coordinator inspected its scope and reran the owned target:
**2 passed, zero failures**, log
`/tmp/opencode/fde-g08-resource-loss-coordinator.log`.

Real dispatch cannot draw active-action reserved inputs: attempted overdraw
returns exact `InsufficientAvailable` and rolls back even the staged tariff;
unreserved/available-only controls succeed. Real same-account shipment loss
sinks in-transit cargo while physical/nonphysical action holds survive. Both
actions subsequently complete with receipt-linked consumption sinks; all four
buckets, roundtrips, duplicate-loss atomicity and conservation are checked.

This closes the audit's reachable-path evidence obligation without inventing
new confiscation/loss machinery. `people::resource_lost` still has no World
caller; direct held-input loss/interruption is an unexpressed boundary, not
claimed implemented behavior or a demonstrated reachable defect. Worker fixture
errors were corrected as fixture errors, not domain RED. No full-green or G08
acceptance claim; departure H1/H2 and five H3/H4 regressions remain pending.

## Departure chain/phase corrections submitted; exact audit assertions adapting

Worker reproduced and corrected H1 replay skipping, H2 split-floor/phase
counterfactuals and later-tick partial bootstrap laundering. Changes add exact
split receipt markers, merge marker binding, monotonic/tick/group-compatible
phase placement, bootstrap tick/history bounds and fail-closed relevant chain
replay. Legacy ordering is not invented. Worker reports 23 departure tests
passing, with **274 passed / 7 failed** in its broader battery: all seven
remaining failures are old assertions that recorded split denials add no
institutional history.

Coordinator inspected those assertions and the new split-marker contract,
then authorized narrow updates in four split test files: verify full history
prefix plus exactly one expected `world_split_phase` marker, remove only that
verified last entry for the original full-state comparison. Existing holdings,
economy, people, justice and atomicity expectations remain. Actual rejected
commands still require unchanged World; recorded Denied receipts differ.

Coordinator reran departure and action/resource-loss targets: **25 passed**
(23 + 2), log `/tmp/opencode/fde-g08-departure-chain-phase-coordinator.log`.
The audit-assertion adaptation is pending, as are the five reproduced H3/H4
office defects and later departure/social obligations. No full-green or
acceptance claim, commit or push.

## Exact split-audit assertions green; office correction is current milestone

Worker completed the narrow denial assertions: before-history plus exactly one
receipt-derived marker, then only that verified entry removed from a clone for
the original domain-state comparison. Worker reports **281 passed** across its
23-suite battery, with formatting and strict Clippy clean. Coordinator reran
all four adapted split targets: **55 passed**, evidence
`/tmp/opencode/fde-g08-departure-phase-audit-coordinator.log`.

The same single writer now owns the bounded H3/H4 source correction and the
previously test-only office review file. All five reproduced RED assertions and
their positive controls must remain, with a new existing-cover historical-
authority control. Exact outcome/replacement derivation and office-history
remapping must preserve later valid history, not use convenient historical
matches or broad timestamp rules. No concurrent source writer or G08 acceptance.

## Office outcome/remapping correction submitted; next departure phases active

Worker re-derives office outcomes and replacement sets from bound bootstrap
office anchors and status/departure phases, checks actual history prefixes and
exact tenure occurrences, and maps service facts through office moves. New
`DepartureService.occurrence` distinguishes identical same-tick tenures.
`acting_replacements: None` denotes no new appointment, not necessarily lack
of existing coverage. Original five RED assertions plus three added controls
now pass; worker reports **289 passed** across 24 targeted suites with scoped
formatting/strict Clippy clean.

Coordinator reran departure, office review and split review: **43 passed**,
log `/tmp/opencode/fde-g08-departure-office-coordinator.log`, and checked
Clippy completion and `git diff --check`. This is a bounded correction, not
complete departure acceptance. Split-created office origins still require
integration beyond bootstrap-rooted lineages.

The same writer now owns exact historical board standing and split-created
office lineage integration. A separate test-only worker owns only NEW
`world_departure_cases.rs` and `world_departure_operations.rs`, to prepare
public-behavior RED for legal retirement and interruption; no shared-source
edits or missing-type compilation dependencies are permitted. Those features
remain later serialized source work. No commit, push or full-green claim.

## Legal retirement and operation interruption gaps reproduced

Test-only worker added only `tests/world_departure_cases.rs` and
`tests/world_departure_operations.rs`. Coordinator reran both with
`--no-fail-fast`: **6 passed, 5 failed** (cases 2/3; operations 4/2), evidence
`/tmp/opencode/fde-g08-departure-legal-ops-coordinator-red.log`.

Suspended departure itself succeeds, but later guilty finding, innocence/release,
and pending innocence/departure/release attempt to resolve an already-ended
appointment, yielding `scope must contain unique suspended appointments of the
holder`. Same-/next-tick departure leaves a running operation's interruption
absent. Honest World/Economy and unchanged/nondeparted controls pass. These are
required next-stage domain RED, not fixture/compilation errors or weakening of
existing tests. All five remain for the sole writer's next serialized milestone
after board/office lineage integration. Split-first-cause and personal-work
continuity controls are still additional coverage to add. No full-green claim.

## Board integration exposed a no-departure prerequisite defect

Worker's genuine Board-source merge control fails even without departure.
Coordinator reproduced **0 passed, 1 failed**, with
`Institution("board share holder is not an active member")`, evidence
`/tmp/opencode/fde-g08-board-merge-prerequisite-coordinator-red.log`.
Institutional merge closes source memberships, retains source board weights as
history and marks the source dissolved; organization validation still demands
those historical holders remain active.

Coordinator authorized only the exact Board membership validation block in
`institutions.rs` plus NEW `tests/institutions_board_history.rs`: active Boards
retain active-member requirements; dissolved historical Boards may reference
actual former membership tenures, never unrelated holders. Positive weights,
sorting, uniqueness and checked-total bounds remain mandatory. Direct positive
and negative controls precede the fix. This is a demonstrated prerequisite for
the existing merge contract, not scope expansion or a governance substitution.
Board and split-clone lineage RED remains to resolve afterward; legal/operation
RED is intentionally untouched. No full-green, acceptance, commit or push.

## Board milestone verified; legal/operation writer recovered after usage limit

Board/office-lineage worker submitted 326 passing targeted tests. Coordinator
reran `institutions_board_history`, `world_departure`, `world_departure_board`
and `world_departure_office_review`: **43 passed**, evidence
`/tmp/opencode/fde-g08-board-lineage-coordinator.log`; diff check passed.

The subsequent legal/operation writer reached its usage limit with source
changes preserved in place, without a completed submission. Its broader test
log is NOT fully green: `legacy_case_links_without_phase_keep_tick_bounded_roundtrip_compatibility`
fails JSON loading with `InvalidCase` in `world_lifecycle_provenance_review`.
The coordinator inspected that output and assigned a fresh sole source writer
to reproduce and fix compatibility without weakening the existing test, review
the surviving legal/operation implementation, and finish its required controls
and verification. No concurrent source writer, acceptance, commit or push.

Viewer server and viewer worker are stopped by user request. All viewer work,
including refresh/build, is deferred; only G08 domain completion is active.

## Legal/operation recovery submitted; coordinator checks and review underway

Fresh writer corrected legacy phase-omission compatibility while retaining
exact marker identity and strict present-phase validation. Added ingress and
departing member's reserved-work continuity controls. It reports 475 passing
tests across 37 suites, scoped formatting and strict core Clippy clean. Its
full-core run still failed one old formation assertion, so was not full green.

Coordinator reproduced that formation failure, then required exactly the
receipt-derived denial phase marker before removing only that verified final
audit entry from a clone for the original institution-state comparison. Fixed
commands still reject without mutation; denial totals and capacity assertions
remain unchanged. Coordinator reran formation, departure cases, departure
operations and lifecycle provenance: **45 passed**, log
`/tmp/opencode/fde-g08-legal-ops-coordinator-green.log`. Owned-file formatting
and diff checks passed. RED is in `/tmp/opencode/fde-g08-formation-audit-red.log`.

Full core coordinator verification is running against frozen source. An
independent read-only departure acceptance review is also active; no social
source work starts during that snapshot review. Social composition, final G08
acceptance and safe worktree integration remain outstanding. No commits/push.

## Full core green; independent departure review reproduced scope omission

Coordinator full core run passed **863 tests, zero failures, one ignored**,
`/tmp/opencode/fde-g08-core-post-departure-coordinator.log`. This did not close
departure acceptance: independent review returned HOLD with a reproduced
office-effect omission. A genuine co-holder departure's service/outcome claims
can be cleared, its mirrored ending relabelled as guilt without a finding, and
its marker resealed; JSON then loads and validates against unchanged bootstrap,
bootstrap marker, people, economy and justice. The cause is choosing office
replay scope from the receipt's own `ended_service` claims.

Report and reproducer: `/tmp/opencode/fde-g08-departure-final-review.log` and
`/tmp/opencode/fde-g08-departure-final-review-probe.rs`. Coordinator inspected
the evidence and assigned the sole recovery writer to first add the exact RED
regression, then derive all affected open services independently from anchored
pre-state and validated phases. Existing legitimate case/status/clone/remap
histories must remain valid. No social source work, commits or push while this
demonstrated acceptance blocker is corrected.

## Independent service-scope fix submitted for re-review

Writer added exact co-holder and acting-service omission regressions, observed
both RED, then derived projection scope from anchored lineage birth and
phase-bounded ownership/remaps rather than receipt effect claims. Worker
reports 173 targeted passes and full core **865 passed, zero failed, one
ignored**, with scoped formatting and strict core Clippy clean.

Coordinator reran departure, office review, departure cases and operations:
**58 passed**, `/tmp/opencode/fde-g08-departure-scope-coordinator.log`; diff
check passed. The original independent reviewer is rechecking the exact
exploit and adjacent scope boundaries against frozen source. Departure is
still HOLD pending that result, and G08 remains open. No social source edits,
viewer activity, commits or push.

## Departure bounded re-review PASS; social composition is the active slice

Independent reviewer closed the demonstrated scope HOLD: original unchanged
exploit now rejects `InvalidReceipt`, genuine roundtrip remains valid, and six
omission/adjacent controls pass. Evidence:
`/tmp/opencode/fde-g08-departure-scope-rereview.log`. This is departure-only
bounded acceptance evidence, not full G08 acceptance or exhaustive ingress
proof.

A fresh sole source writer now owns composed World observations, explicit
belief delivery, audience reputation and independent trust/fear updates, with
exact historical governance reputation queries and versioned replay evidence.
Existing immutable-current-reputation guidance was checked: its no-mutation
premise must be replaced by exact decision-phase reconstruction, never by
accepting any matching historical value. Prior departure/source changes stay
preserved. No automatic legal-to-social effects, rumor diffusion, viewer work,
G07 scheduler or G17 adapter expansion. Test-first behavior and fresh full-core
verification are required before submission and independent review.

## Social slice submitted; schema fixtures reconciling under source freeze

Writer submitted four explicit social commands, replay receipts and schema 12,
with exact phase reputation hooks for groups/splits. It reports 199 targeted
passes including 12 new tests, scoped formatting/strict Clippy clean. Full core
was **863 passed, 14 failed, one ignored**, not acceptance. Coordinator inspected
failures: 13 current-schema assertions still expect 11; one availability test
rewrites reputation after World creation, violating the new captured journal.

Only narrow test updates are authorized: current-version assertions to 12,
leaving historical schema thresholds untouched; seed the same -20 reputation
and prior-zero history through People before World creation, retaining honest
support 40 and forged-support-50 rejection. Rewriting journal bootstrap or
switching this regression to runtime social mutation is not permitted.

Production source is frozen while fixtures reconcile and an independent
read-only social replay/governance review runs. Whole-bootstrap authentication,
automatic rumors/legal-social effects and viewer/runtime work remain outside
scope. No full-green or G08 acceptance, commit or push.

## Social fixtures green; coordinator frozen-tree verification started

Writer completed only authorized fixture changes, preserving historical schema
thresholds and the exact-bootstrap support forgery control, and added explicit
unreceipted reputation tamper rejection. It reports **877 core tests passed,
zero failed, one ignored**, formatting and strict core Clippy clean.

Coordinator reran social observations/governance, group availability and
departure office review: **28 passed**, evidence
`/tmp/opencode/fde-g08-social-coordinator.log`; diff check passed. Independent
social review remains active. The standard `scripts/verify.sh` is now running
against frozen source: workspace formatting, strict all-target Clippy,
workspace tests, core-only tests and transitive dependency audit. Evidence will
be `/tmp/opencode/fde-g08-frozen-workspace-verify.log`. Release evidence and
requirement reconciliation still follow; no acceptance claim from targeted
counts alone, no viewer work, commit or push.

## Frozen debug checks green; bounded independent social review PASS

The first standard verification run exited 101 with a truncated log while
`/tmp` was full; its partial counts are not success evidence. Coordinator moved
an old probe build cache to disk without deleting evidence, freeing temporary
space, then reran the complete script successfully. Retry evidence:
`/tmp/opencode/fde-g08-frozen-workspace-verify-retry.log`: formatting, strict
workspace/all-target Clippy, workspace tests, core-only tests and transitive
dependency audit passed; combined test executions **1799 passed, zero failed,
two ignored** across workspace and core-only runs.

Independent social review returned bounded PASS: exact-phase support and
charismatic authorization, replay/marker/final-state closure, retry atomicity,
lazy anchoring, schema 1–11 migration and P05/P06 behavior. Stable social tests
12/12 pass; isolated harness 18/18 includes those same 12 plus six controls,
not 30 distinct tests. Evidence:
`/tmp/opencode/fde-g08-social-independent-review-report.md`. Full legal appeal,
paid-action and merger interleavings were not newly executed by that reviewer;
it makes no exhaustive or full-G08 acceptance claim.

Frozen release core verification and a read-only mandatory requirement/evidence
reconciliation are active. No source changes, viewer work, commits or push.

## Mandatory evidence reconciliation completed; two-run choice assertion added

Read-only reconciliation identified no new demonstrated domain defect and no
requirement for an omnibus G07 replay harness in G08. Pending/completed saves,
legacy/tampered ingress, conservation and independent nonmembership relations
are covered by named domain tests. Determinism evidence is bounded accurately:
foundation transfers run twice; social commands compare uninterrupted versus
repeatedly decoded continuation; the cross-domain scenario checks each World
checkpoint and four-bucket conservation, not resumed omnibus execution.

One mandatory evidence gap from FDE-03 section 10.8 was closed by strengthening
`people::decisions_filter_infeasible_then_score_deterministically`: independently
cloned identical state/input now produces an equal complete decision, retaining
the original selected-action and rejected-action assertions. First run passed
(characterization, not a bugfix RED); log
`/tmp/opencode/fde-g08-choice-determinism-debug.log`. Formatting/diff check passed.
This is a test-only addition after the frozen workspace run, so final checks
must include it. Release core run is still pending; no acceptance claim yet.

## Full release core verified; final standard verification running

Initial release command timed out during compilation with no completed test
result. Coordinator retried without the time limit: **877 passed, zero failed,
one ignored**, `/tmp/opencode/fde-g08-core-release-retry.log`. This includes
the strengthened complete two-run decision equality assertion. Production
source remains unchanged since the independent social review.

Coordinator started the final standard verification after that test addition:
`/tmp/opencode/fde-g08-final-verify.log`. Gate decision follows its actual
result, together with bounded departure/social reviews, requirement mapping,
release, persistence, conservation and determinism evidence. The ignored test
is the opt-in laboratory export, not a required domain test or viewer work.
Disruption worktree changes remain integrated but uncommitted; branch closure
is separate from domain acceptance. No automatic commit or push.

## G08 coordinator acceptance

**Status: accepted.** Coordinator accepts the documented G08 domain slice
against the current verified working tree, not as a committed or published
release. G07 becomes ready, not implemented or accepted; G17 remains blocked.

Final evidence:

- `scripts/verify.sh` completed successfully after the determinism test update:
  workspace formatting, strict all-target Clippy, workspace tests, core-only
  tests and complete transitive core dependency audit. Combined workspace and
  core-only executions: **1799 passed, zero failed, two ignored**. Log:
  `/tmp/opencode/fde-g08-final-verify.log`.
- Full release core, no default features: **877 passed, zero failed, one
  ignored**. Log: `/tmp/opencode/fde-g08-core-release-retry.log`.
- Departure review's demonstrated scope omission was observed RED, corrected,
  coordinator-rerun and independently re-reviewed PASS:
  `/tmp/opencode/fde-g08-departure-scope-rereview.log`.
- Bounded independent social review PASS, including exact phase support and
  charismatic authorization, replay closure and explicit P05/P06 composition:
  `/tmp/opencode/fde-g08-social-independent-review-report.md`.
- Requirement reconciliation found no remaining demonstrated mandatory domain
  blocker. Complete two-run decision equality now explicitly supplements
  foundation determinism and social save/load continuation. Domain tests cover
  pending/completed persistence, legacy migration, coherent tampering,
  reservation/cargo boundaries and four-bucket conservation. Individual review
  boundaries remain stated above; acceptance does not claim exhaustive proof.
- Final diff check passed. Ignored executions are the same opt-in laboratory
  export across runs, deliberately not invoked because viewer work is deferred.

Accepted limits: host authority/authentication is outside core; coherent total
bootstrap replacement is not authenticated; legacy absent phases provide only
their documented bounded compatibility; direct held-input resource loss has no
canonical World path and is not claimed implemented. G07 scheduling/runtime
replay and G17 concrete adapters remain separate gates. Viewer regeneration,
rumor diffusion and optional polish are not G08 conditions.

No commit, push, worktree merge or cleanup occurred as part of this decision.
The disruption test file is integrated and verified, but its separate branch
closure remains pending safe Git integration of the uncommitted working tree.

## User-authorized integration into master

User explicitly requested integrating both accepted main-tree work and the
disruption/recovery worktree into `master`, without requesting a push.
Disruption's four tests were rerun on its original branch and committed as
`17141ce`. Main-tree naming, G08 composition and named scenario checkpoints
were committed separately as `56faae7`, `7330cb1` and `ee01270` respectively.
Deferred viewer/server files and research artifacts remain untouched and are
not staged. Acceptance documentation is being committed before the branch
merge, so no tracked local edits are carried across integration. No push.

## Integration complete and verified on master

Disruption/recovery branch merged without conflicts as `bb4ed4a`; its committed
test file matches the previously integrated and verified bytes. Both the G08
composition and disruption branch are now in local `master` history. Orca's
disruption worktree is marked completed, not removed.

Post-merge `scripts/verify.sh` passed: **1799 combined workspace/core-only test
passes, zero failures, two ignored executions**, formatting, strict all-target
Clippy and transitive dependency audit. Evidence:
`/tmp/opencode/fde-master-post-integration-verify.log`. Diff check passed.
Deferred `lab/`, server scripts, reports and research notes remain untracked and
untouched. No push occurred.
