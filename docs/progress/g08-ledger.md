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
