# FDE implementation progress

**Status**: in progress — G08 is not accepted.

Code baseline: `7489b1b`; repository baseline: `ab7141b` on `master`.
Verified G08-L1 implementation commit: `462e0fe`.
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

The rules-history and standalone registry items are recovered prerequisites,
**not full lifecycle integration**. L1 closes only the case-office slice.
Simple World account/member mergers and dissolution-to-successor exist, but their
complete acceptance packet remains open. Asset/contract labels are still refused
by the current World lifecycle path; the standalone registry is not wired into it.

## Remaining G08 plan

**G08-L1 is coordinator-verified; G08-L2 is next.** GPT-6 Luna workers used
disjoint production/test ownership and independent read-only review. All workers
have finished and released their files. No worker is active. Accepting this
bounded slice does not accept G08 or unblock G07.

| ID | Status | Work and required proof |
| --- | --- | --- |
| G08-L1 | Verified slice | Original case-office keys retained through merge/dissolution chains; suspended, guilty-ended and restored history, post-transfer guilt/innocence/appeal, scoped restoration, rollback and JSON ingress covered. See evidence below. |
| G08-L2 | Ready — next | Preserve historical legal-cost receipts and bindings through account novation. Define and implement operational authority succession; a dissolved source must not retain unchecked operational authority. Test paid historical costs and post-transfer case operations. |
| G08-L3 | Pending | Integrate canonical assets and real contract references into World transformations. Preserve actual accounts, locations, reservations, cargo, escrow and liabilities; reject ambiguous local-label collisions atomically. Support necessary asset-only and contract-only references rather than inferring IDs from labels. |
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
- L2 paid legal history and operational authority succession remain unresolved;
  the tests intentionally do not grant a dissolved source authority by inference.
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
