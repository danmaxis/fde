# FDE implementation progress

**Status**: in progress — G08 is not accepted.

Code baseline: `7489b1b`; repository baseline: `ab7141b` on `master`.
Verified G08-L1 implementation commit: `462e0fe`.
Verified G08-L2 commits: `a779ea1` (exact scopes) and `4892231` (World integration).
This is the current resumable plan. The [implementation ledger](../../IMPLEMENTATION.md)
preserves earlier decisions and verification history; its last recovery assignments
predate the completed recovery recorded below and are not active worker assignments.

## Gate order

Work proceeds **11 → 12 → 13 → 08 → 07 → 17**. Passing a slice or a test suite
does not accept a whole gate. Coordinator review and full verification are required.

| Gate | Status | Scope / exit condition |
| --- | --- | --- |
| 11 | Accepted | Shared checked types, deterministic foundation, dependency boundary. |
| 12 | Accepted | Resource ontology, environment contracts, host authority/configuration policies. |
| 13 | Accepted | Optional semantic graph environment and validated routing/supply behavior. |
| 08 | In progress | Full composed domain behavior, conservation, lifecycle/legal history, validated snapshots. |
| 07 | Blocked by G08 | Ordered tick pipeline, runtime/CLI, auditable configuration controls, snapshots and deterministic replay. |
| 17 | Blocked by G07 | Fake adapter recovery, portability/adversarial tests, benchmarks, independent final review. |

Acceptance references: [full-domain catalogue](../domain-acceptance.md),
[World task packet](../tasks/g08-world.md), and
[execution contract](../world-execution-contract.md).
The original specification remains under [FDE v0.2](../../FDE_Documentacao_v0.2/docs/).

## Verified G08 slices

- [x] People needs, beliefs, feasible decisions, activities, and completion-time effects.
- [x] Economy transfers, reservations, contracts, escrow, shipments, tariffs, arrears, and conservation regressions.
- [x] Institutional governance, scoped suspension/restoration, succession, and justice subsystem corrections.
- [x] World paid eating, purchasing, wages, ledger-backed receipts, interruption/resumption, and rollback.
- [x] Confirmed custody/release/death, co-holder/temporary cover, and succession without deleting assets or identity.
- [x] World legal costs, explicit case-office associations, canonical order confirmations, and scoped findings/restoration.
- [x] Personal movement, route observation gaps, native relocation reconciliation, and inventory/residence separation.
- [x] Account ownership history with same-tick ledger boundaries and historical entity validation.
- [x] Immutable rule snapshots: old receipts and pending payroll retain agreed terms and selected accounts across successive mergers.
- [x] Standalone canonical asset registry and explicit real-contract bindings, with atomic remaps and validated ingress.
- [x] G08-L1: historical case-office keys survive merger/dissolution chains;
  findings and restoration resolve current offices without rewriting original audit identity.
- [x] G08-L2: paid legal history survives novation; exact, explicit successor
  authority and lifecycle-boundary corroboration preserve operational provenance.

The rules-history and standalone registry items are recovered prerequisites,
**not full lifecycle integration**. L1 and L2 close only the case-office and
legal-history/authority slices.
Simple World account/member mergers and dissolution-to-successor exist, but their
complete acceptance packet remains open. Asset/contract labels are still refused
by the current World lifecycle path; the standalone registry is not wired into it.

## Remaining G08 plan

**G08-L1 and G08-L2 are coordinator-verified; G08-L3 is next.** Production and
test ownership has been released. Independent review recommended accepting the
corrected L2 slice, and coordinator workspace/release verification passed.
G08 remains open; G07 remains blocked.

| ID | Status | Work and required proof |
| --- | --- | --- |
| G08-L1 | Verified slice | Original case-office keys retained through merge/dissolution chains; suspended, guilty-ended and restored history, post-transfer guilt/innocence/appeal, scoped restoration, rollback and JSON ingress covered. See evidence below. |
| G08-L2 | Verified slice | Paid history survives novation; exact explicit successor scope, same-tick phase witnesses, rollback, ingress and bounded v1 migration verified. See final evidence below. |
| G08-L3 | Ready — next | Integrate canonical assets and real contract references into World transformations. Preserve actual accounts, locations, reservations, cargo, escrow and liabilities; reject ambiguous local-label collisions atomically. Support necessary asset-only and contract-only references rather than inferring IDs from labels. |
| G08-L4 | Pending | Compose formation, splits and internal groups with real people/resources/offices/relations and explicit lifecycle capability policies. No invented native faction materialization. |
| G08-O1 | Pending | Execute operational actions using actual local accounts and eligible personnel, authority, vehicle/facility/schedule bottlenecks. Assessment must not spend resources; successful execution must pay actual costs. |
| G08-O2 | Pending | Compose strategic conflicts with validated achievable capacity and real resource costs for both parties. Test insufficient-funds rollback, capability limits and duplicate resolution. |
| G08-A1 | Blocked by remaining G08 items | Independent integrated review, complete acceptance-catalogue audit, and coordinator full verification before accepting G08. |

### G08-L1 regression history (resolved)

Before L1, merging an organization with a case-linked suspended office returned
`InvalidReference`. The original reproduction used the real core through a separate local
harness at `/tmp/opencode/fde-lifecycle-audit/Cargo.toml`:

```sh
cargo test --offline --manifest-path /tmp/opencode/fde-lifecycle-audit/Cargo.toml suspended_case_office_must_survive_real_merger
```

Observed result: **0 passed, 1 failed** at `merge_organizations(...).unwrap()`.
Evidence: `/tmp/opencode/fde-lifecycle-case-audit-red.log`.
The original evidence is outside the workspace suite. G08-L1 has now brought
`suspended_case_office_must_survive_real_merger` into `tests/world_cases.rs`.
The coordinator ran:

```sh
cargo test -p fde-core --test world_cases suspended_case_office_must_survive_real_merger
cargo test -p fde-core --test world_lifecycle_merge lifecycle_ingress
```

Observed before production changes: **0 passed, 1 failed** with `InvalidReference`
for the repository merger reproduction; **0 passed, 3 failed** because erased,
duplicate and unrelated-destination office remaps were accepted on JSON ingress.
Logs: `/tmp/opencode/fde-l1-repository-red.log` and
`/tmp/opencode/fde-l1-coordinator-red.log`. The ingress fixture was corrected first
to use globally unique office IDs; only the subsequent assertion failures are
behavioral red evidence. Existing lifecycle (5) and scoped-institution (3) tests
passed separately before production changes.

During correction, the coordinator added replayed-source-transfer and rules
revision-boundary ingress regressions. The first rerun observed **4 passed,
1 failed**: a duplicated journal entry with a new sequence was still accepted.
Log: `/tmp/opencode/fde-l1-journal-red.log`. This is additional review evidence,
not final verification of the in-progress tree.

Independent review requested stronger corroboration than mutable transfer-history
strings. Coordinator regressions then observed **5 passed, 2 failed**: nonexistent
but consecutive rules revisions and coordinated remap/history-marker redirection
were accepted (`/tmp/opencode/fde-l1-cross-evidence-red.log`). Correction uses the
existing rules snapshots and reverse reconstruction of deterministic office-ID
allocation; no new persistence fields or shared subsystem contracts are required.

Coordinator review also observed whole-journal erasure accepted (**0 passed,
1 failed**, `/tmp/opencode/fde-l1-erased-journal-red.log`). Bidirectional linkage
from World-authored received-office markers now rejects that erasure without
rejecting ordinary pre-World institutional transfer history. A remapped unresolved
assignment could also be reassociated under a new current key; the test worker
captured that failure in `/tmp/opencode/fde-l1-assoc-red.log` before the production
worker corrected the resolved-key conflict check.

Independent final production review recommended accepting the bounded L1 slice,
subject to final tests and coordinator verification. Coordinator narrow rerun:
3 institutional scope, 12 lifecycle and 11 rules-history tests passed. Strict
Clippy then reported `collapsible_if` in the new lifecycle validation; the
coordinator made the suggested style-only correction and reran strict workspace
Clippy successfully. These are interim results, not the final workspace evidence.

### G08-L1 coordinator acceptance evidence

Changed files:

- `crates/fde-core/src/world/cases.rs`: immutable historical association keys;
  current-office resolution for findings/restoration/validation; resolved-key
  reassociation conflict rejection.
- `crates/fde-core/src/world/lifecycle.rs`: received-office audit markers;
  reverse deterministic office-ID reconstruction; journal sequence/chronology,
  rules-snapshot anchoring and bidirectional marker validation.
- `crates/fde-core/tests/world_cases.rs`: 9 added composed regressions.
- `crates/fde-core/tests/world_lifecycle_merge.rs`: 8 added ingress regressions.
- `docs/progress/plan.md`: current status and evidence.

Final coordinator commands and observed results:

```sh
bash scripts/verify.sh
cargo test -p fde-core --release --test world_cases --test world_lifecycle_merge
git diff --check
```

- **256 workspace tests passed; 226 core-only tests passed; zero failures.**
- Formatting, strict workspace/all-target Clippy and transitive core dependency
  audit passed in the same verification run.
- **32 release tests passed**: 19 composed case tests and 13 lifecycle tests.
- `git diff --check` passed. Tracker links and recorded totals were checked separately.
- Logs: `/tmp/opencode/fde-l1-final-verification.log` and
  `/tmp/opencode/fde-l1-release-verification.log`.
- Pre-commit rerun of `bash scripts/verify.sh` confirmed the same 256 workspace
  and 226 core-only passing totals, formatting, strict Clippy and dependency
  audit. Log: `/tmp/opencode/fde-l1-commit-verification.log`.

Coverage includes suspended-office merger/dissolution, same-tick multi-hop
remaps, preserved guilty-ended/innocence-restored/appeal-restored history, actual
guilt/initial innocence/appeal restoration after transfer using an independently
authorized active court, release-not-innocence, temporary-service termination,
unrelated-office preservation, failed-operation rollback and JSON roundtrip.
Adversarial ingress rejects missing/duplicate/redirected remaps, coordinated
marker redirection, nonexistent rule revisions, repeated transfers and erased
journals. No existing assertion was weakened.

Decisions and remaining limits:

- No shared subsystem contract, root manifest, dependency, schema field or
  public API change was required. Original audit keys remain immutable.
- Reverse office reconstruction assumes no unjournaled World office
  creation/deletion/rekeying; any future such API must extend the provenance model.
- Validation establishes internal consistency, not authenticity against a fully
  coherently rewritten snapshot. Legacy World snapshots with office transfers
  but without received-office provenance have no migration implemented here;
  persistence compatibility/versioning still needs G07 review.
- At L1 acceptance, L2 paid legal history and authority succession remained
  unresolved; the L1 tests did not grant a dissolved source authority by inference.
- G08 remains open for L2–L4 and operational/conflict composition. After explicit
  authorization, `ebad6c5` records the commit-permission update and `462e0fe`
  records the verified L1 implementation/tests. No push was requested or performed.

### G08-L2 reconnaissance (not implementation)

Independent read-only review confirmed that legal account bindings currently
require original authority ownership even after novation, while historical
receipts depend on those bindings. Merger/dissolution also leaves justice grants
without an explicit operational succession policy. L2 must preserve original
receipt/binding identity and ledger evidence, disable dissolved-source operations,
and require explicit competency/jurisdiction authority for successor operations.
Account ownership alone must not confer legal powers. No L2 code or acceptance
is claimed by this audit.

### G08-L2 implementation and review history

Coordinator reproduced the new repository regressions with:

```sh
cargo test -p fde-core --test world_legal_lifecycle
```

Before production changes: **0 passed, 4 failed**. Paid legal history blocked a
real lifecycle transfer with `InvalidBinding`; dissolved-source case reporting,
order issuance and order execution were incorrectly accepted. Logs:
`/tmp/opencode/fde-l2-tests-red.log` and
`/tmp/opencode/fde-l2-coordinator-red.log`.

Approved bounded contract:

- Original legal grants, account bindings, filings, orders and paid receipts keep
  their historical identities. Successor settlement accounts must be explicitly
  bound; no account is guessed or binding rewritten.
- `LifecycleRequest.authority_successions` is empty by default. Explicit ordered
  competency/jurisdiction pairs may pass to the specified successor only when
  the source held those exact powers before the transformation. Neither stock,
  offices, staffing nor organizational ownership implies legal authority.
- Exact scalar authority scopes supplement historical Justice grants; they must
  not create new Cartesian-product combinations when organizations hold different
  competencies in different jurisdictions. World validates their journal origin.
- World legal uses retain their lifecycle sequence so same-tick transformations
  cannot retroactively authorize an operation. Dissolved authorities cannot
  perform new operations, while old receipts and orders retain real provenance.
- Legal staffing/capacity remains separate. Succession cannot manufacture staff
  capacity or resources, and failed operations roll back their audit metadata too.

Disjoint implementation ownership was `world/cases.rs` and `world/lifecycle.rs`
for the production worker; `justice.rs` and new `tests/justice_authority_scopes.rs`
for the shared-contract worker; and new `tests/world_legal_lifecycle.rs` for the
integration-test worker. Coordinator retained root integration, adversarial
coverage, progress and acceptance. Those submissions were not gate acceptance.

The shared Justice contract was submitted and independently inspected by the
coordinator. Four exact-scope tests (including a coordinator-added scoped
judgment/history case) and all twelve existing Justice tests passed in
`/tmp/opencode/fde-l2-justice-coordinator.log`.

Further observed coordinator regressions in `tests/world_cases.rs`:

- Equal same-tick legal costs could exchange their actual ledger receipt IDs
  (`/tmp/opencode/fde-l2-receipt-identity-red.log`).
- A pre-dissolved bootstrap authority could still issue orders without a World
  lifecycle journal (`/tmp/opencode/fde-l2-bootstrap-red.log`).
- An appeal by a different active court invalidated the original judge's finding
  provenance (`/tmp/opencode/fde-l2-appeal-authority-red.log`).
- Valid preexisting uncosted case history could no longer enter through
  `World::new` (`/tmp/opencode/fde-l2-bootstrap-history-red.log`).
- A pre-dissolution sequence could authorize an order dated after dissolution,
  or a same-tick stamp could rewrite its original issuer
  (`/tmp/opencode/fde-l2-authority-timing-red.log` and
  `/tmp/opencode/fde-l2-authority-stamp-red.log`).

Each targeted command failed **0 passed, 1 failed** before its correction. These
findings required correction before final acceptance. The coordinator
owns the new `world.rs` bootstrap initialization hook and explicit snapshot
schema v2 dispatch. Unambiguous v1 legal snapshots will migrate with checked
ledger/provenance reconstruction; snapshots whose lifecycle ordering cannot be
recovered must fail rather than invent an authority sequence. New-format audit
metadata cannot be discarded by merely claiming the old schema version.

The first coordinator rerun after wiring schema-v2 dispatch stopped at `E0599`
for the not-yet-submitted `migrate_legacy_legal_history` hook. This temporary
cross-file integration blocker is not counted as a test result or final-tree
verification (`/tmp/opencode/fde-l2-coordinator-review-cases.log`).

Production subsequently submitted the bootstrap and migration hooks, exact
finding-filing links, typed legal-use/order/binding/settlement audit markers and
authority-sequence timing checks. Coordinator narrow verification passed 25
World case tests, 4 exact-scope tests, 13 lifecycle tests and 11 rules-history
tests. Two legacy compatibility fixtures still contained v2-only order-audit
fields/markers; the test worker compared the actual `e66ffc7` v1 structures and
corrected only that projection, retaining all migration assertions.

Coordinator `bash scripts/verify.sh` initially stopped at formatting differences
in two new test files. Style-only patch corrections retained every assertion;
the rerun passed **283 workspace tests and 253 core-only tests**, formatting,
strict workspace/all-target Clippy and transitive core dependency audit.
Release verification passed **46 tests** across `world_cases`,
`world_legal_lifecycle` and `justice_authority_scopes`. Logs:
`/tmp/opencode/fde-l2-final-verification.log` and
`/tmp/opencode/fde-l2-release-verification.log`. At that run final independent
review was pending; those passing runs did not accept G08.

Final independent review **held acceptance** after an external harness rewrote
a successor order's issuer, sequence, audit row and mirrored history marker to
claim pre-transfer source authority. The unchanged lifecycle entry did not yet
corroborate that claim. Coordinator added the order repro and analogous filing
and execution regressions to `tests/world_cases.rs` and ran:

```sh
cargo test -p fde-core --test world_cases lifecycle_boundary_rejects_coordinated_same_tick
```

Observed: **0 passed, 3 failed** with acceptance of the forged snapshots. Log:
`/tmp/opencode/fde-l2-coordinated-authority-red.log`. Earlier green totals are not
final acceptance evidence. Correction will capture actual pre-transformation
order-ID, filing-count, effect-count and execution-input boundaries in each
lifecycle entry, then constrain legal-use phases against those independent
boundary records. This is internal consistency checking, not authentication of
a wholly coherently rewritten canonical state.

### G08-L2 coordinator acceptance evidence

The corrected journal captures pre-transformation order IDs, per-case filing
counts, effect counts, order-input IDs and legal-binding keys. Legal uses must
fall between the prior and next lifecycle boundaries, even when all operations
share one tick. Independent final review reran the original external forgery
harness and recommended accepting this bounded slice. Coordinator independently
reran it and observed **`REJECTED: InvalidLegalOrder`**.

Changed files:

- `crates/fde-core/src/justice.rs`: exact scalar `AuthorityScope` and validated
  historical authorization without Cartesian-product scope expansion.
- `crates/fde-core/src/world.rs`: schema-v2 dispatch, checked v1 migration and
  bootstrap initialization for preexisting valid uncosted legal history.
- `crates/fde-core/src/world/cases.rs`: historical binding/receipt validation,
  current authority checks, exact finding-filing identity and typed operation audits.
- `crates/fde-core/src/world/lifecycle.rs`: opt-in authority succession, effective
  scope replay and independent pre-transformation legal-operation boundaries.
- `crates/fde-core/tests/justice_authority_scopes.rs`: 4 new exact-scope tests.
- `crates/fde-core/tests/world_legal_lifecycle.rs`: 17 new composed/migration tests.
- `crates/fde-core/tests/world_cases.rs`: 9 additional coordinator regressions.
- `docs/progress/plan.md`: current results, next slice and remaining limits.

Final coordinator commands:

```sh
bash scripts/verify.sh
cargo test -p fde-core --release --test world_legal_lifecycle --test world_cases --test justice_authority_scopes --test world_lifecycle_merge --test world_rules_history
cargo run --offline --manifest-path /tmp/opencode/fde-l2-final-world-audit/Cargo.toml
git diff --check
```

Observed after the boundary correction and server restart:

- **286 workspace tests and 256 core-only tests passed, zero failures.**
- Formatting, strict workspace/all-target Clippy and transitive core dependency
  audit passed in that same run.
- **73 release tests passed** across the five listed case, authority, lifecycle
  and rules-history targets.
- The three coordinated same-tick reattribution regressions pass, and the
  independent external harness rejects its formerly accepted order forgery.
- The v1 headless fixture explicitly omits all new journal watermark keys;
  successful migration therefore exercises the actual zero/empty defaults.
- No existing assertion was weakened. Original specifications/archives,
  dependency manifests and lockfile were not changed.

Logs: `/tmp/opencode/fde-l2-final-verification.log`,
`/tmp/opencode/fde-l2-release-verification.log`, and
`/tmp/opencode/fde-l2-external-audit-final.log`. Runs interrupted by the server
restart were rerun to completion and are not treated as passing evidence.

Decisions and known limits:

- New Worlds serialize as **schema v2**. Unambiguous v1 legal history with no
  lifecycle changes migrates using checked original grants, ownership/debit
  evidence and recorded host confirmations; old identities and ledger entries
  remain intact. Headless v1 journals without legal history also migrate.
- V1 legal history mixed with lifecycle transformations, ambiguous ownership or
  debit evidence, and deferred/rejected order inputs lacking a recorded executor
  are rejected rather than assigned invented provenance. Wider compatibility
  remains a G07 persistence concern.
- Historical grants and paid receipts are not rewritten. Successor powers must
  be explicitly selected under both organizations' governance approval; successor
  payment accounts must be explicitly bound. Staff/capacity is never created by
  a grant, and dissolved authorities cannot perform new legal operations.
- Boundary corroboration proves internal ordering consistency, not authenticity
  of an entirely coherently rewritten snapshot. External trust and input-log
  authenticity remain host/runtime responsibilities.
- L3 canonical asset/contract integration, L4 transformations and O1/O2 operational
  composition remain open. G08 is not accepted; G07/G17 remain blocked.
- Verified implementation is committed locally as `a779ea1` and `4892231`;
  the latter records the schema-v2 breaking change explicitly. No push was
  requested or performed.

### G08-L3 reconnaissance (read-only)

The existing `AssetRegistry::Binding` requires both a canonical asset and a real
contract. It cannot represent independent asset-only or contract-only label
bindings, while institutional asset/contract labels live in separate namespaces.
L3 must settle that explicit reference representation before World integration;
labels must never be parsed into canonical IDs. World still has no registry field
and deliberately refuses source labels during lifecycle operations.

Suggested disjoint ownership after L2 freezes: standalone reference model and
asset tests; World registry persistence/validation plus lifecycle integration;
new composed asset/lifecycle regressions. Preserve account IDs and compare the
complete economy state, allowing only authorized ownership/history changes:
reservations, cargo, escrow, real contracts and liabilities must survive. Reject
unmapped labels, stale references and successor collisions atomically. No L3
implementation or acceptance is claimed by this reconnaissance.

## Baseline verification (historical)

`bash scripts/verify.sh` passed immediately before the baseline commits:

- **239 workspace tests**; separately **209 core-only tests**.
- Formatting, strict workspace/all-target Clippy, and transitive core dependency audit passed.
- Recovered slices: **16 asset tests** and **11 rules-history tests**, also passing in release mode.
- Test-first recovery evidence included missing-module `E0583`, four asset remap/history failures,
  malformed direct-ingress acceptance, and chained payroll settlement returning `InvalidReceipt`.
  Their corresponding repository regressions now pass.

Local evidence: `/tmp/opencode/fde-precommit-verification.log`,
`/tmp/opencode/fde-recovery-final-verification.log`, and
`/tmp/opencode/fde-recovery-release-slices.log`.
These temporary logs/harnesses are not versioned artifacts; rerun verification
when continuing. A passing historical run is not evidence for later code changes.

## Keeping this tracker current

- Update after each bounded implementation, review, or verification result, and before pausing work.
- Record changed files, exact failing/passing commands and results, decisions, and remaining gaps.
- Use stable task IDs above; mark running only when work is actually active.
- Keep submitted, verified-slice, and accepted-gate states distinct; never weaken tests to close a task.
- Retain the detailed historical ledger rather than rewriting earlier evidence as current success.
- Preserve the core/host/environment boundary and all non-configurable invariants in `AGENTS.md`.
