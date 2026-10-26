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
| Local offers/contracts composition | RUNNING: LOCAL RECURRING CONTRACTS | Real offer lifecycle and local recurring supply/wages through World; conservation and terminal history |
| World production | REQUIRED | Declared recipe/source/labor/input/access/capacity; no native-authoritative synthetic stock |
| World membership departure | REQUIRED | End membership/office consistently without erasing employment, residence, supply, protection or custody |
| World people-state updates | REQUIRED | Sourced beliefs/social observations, historical source validation and bounded free-action coverage |
| Institutional finance composition | VERIFIED MINIMAL INTEGRATION | Minimal grant-to-service integration under hierarchy/council; broader proposed extensions remain optional |
| E08/I07 behavioral integration | RUNNING: CHARACTERIZATION | Directed dependence/influence/relations, alternatives/trust/risk, no implied membership or hostility |
| Integrated domain demonstration | PENDING | Real operations and obligations across stores; persistence, rollback and conservation |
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
| P07 | Real costed food, work and bounded need-restoring actions | PARTIAL: `world_actions.rs` paid eating/work; free-action World characterization pending |
| P08 | Distinct death, detention, release and departure | PARTIAL: `world_status.rs`; World departure command missing |
| E01 | Scenario ontology, quantities, assets and labor distinct from inventory | BASELINE: `resources.rs`, `assets.rs`, typed economy query tests |
| E02 | Atomic conserved transfers, consumption, reservations and ledger | BASELINE: `economy.rs`, `world_actions.rs` late-overflow rollback |
| E03 | Available, reserved, transit and inaccessible balances | BASELINE: `world_logistics.rs::dispatch_delay_arrival_conserve_balances_summaries_and_link_receipts` |
| E04 | Conditional production, native authority and no feature-only stock | MODULE ONLY: `economy.rs` production tests, `resources.rs` native guard; World API required |
| E05 | All operational bottlenecks; potential capacity differs from execution | BASELINE: `world_operations_assessment.rs` plus execution/interruption/capability suites |
| E06 | Offers, contracts, wages, arrears, settlement and scarcity pricing | PARTIAL: remote contract suites verified; local offers/contracts are module-only and need World composition |
| E07 | Geographic shipments, routes, limits, tariffs and explicit disruptions | BASELINE: `world_logistics.rs`, `world_contracts.rs`; runtime pools are additional preparatory scope |
| E08 | Directed dependence/influence, trust, alternatives and shared risks | PARTIAL: `economy.rs::assess_dependence`; World integration evidence required |
| I01 | Persistent institutional identity, assets, resources and dimensions | BASELINE: `institutions.rs`, `world_actions.rs` derived resources; independent-dimension characterization pending |
| I02 | Office, assignment and acting delegation separation and eligibility | BASELINE: institution cardinality/eligibility tests and `world_status.rs` acting-holder death |
| I03 | Finite executable configured governance policies | BASELINE: `institutions.rs::all_governance_policies_authorize_or_deny_with_explicit_inputs` and vote/board tests |
| I04 | Eligible succession or vacancy preserving organization and assets | BASELINE: `world_status.rs` no-successor/co-holder/successor tests |
| I05 | Suspension, co-holder/temporary service, guilt and innocence history | BASELINE: `world_status.rs`, `world_cases.rs` scoped guilt/innocence/appeal restoration |
| I06 | All lifecycle policies, real holdings remaps and native confirmation | BASELINE: `world_l4_closure.rs`, formation/split/lifecycle/native-confirmation suites; conflict interaction under review |
| I07 | Separate directed trust, hostility, cooperation and dependence | PARTIAL: institution relation storage/remaps; directed World behavioral test required |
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

## Coordinator verification — 2026-10-26

Before production edits, the coordinator reran
`CARGO_BUILD_JOBS=1 TMPDIR=/tmp/opencode bash scripts/verify.sh` successfully:
697 workspace tests and 667 core-only tests (1,364 passing executions across the
two runs), formatting, strict Clippy and dependency-boundary audit. Evidence:
`/tmp/opencode/fde-g08-baseline-verify.log`. This is current baseline evidence,
not acceptance of the pending G08 slices. Only this ledger has changed so far.
