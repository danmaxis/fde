# FDE implementation progress

**Status**: in progress — G08 is not accepted.

## G08 completion continuation — 2026-10-26

The user requested continued implementation through G08 and a complete ledger.
Current requirement-by-requirement coverage, remaining mandatory work and new
RED/GREEN evidence are tracked in [g08-ledger.md](g08-ledger.md). Historical
checkpoints below remain evidence of their own phase, not current completion.

The four earlier commits were successfully pushed through `616a18b`. Repeated
Forgejo failures were caused by the temporary credential helper treating an
assignment-form token file as the password; extracting its value fixed fetch
and push. The generic server error did not establish token expiry. No credential
value is recorded here.

Fresh baseline verification passed 697 workspace and 667 core-only tests plus
formatting, strict Clippy and dependency-boundary audit. Source-person identity
validation then observed two behavioral failures before its guard and passed
all 10 social-reference plus 4 belief tests afterward (`4733c77`). New finance
integration characterization passed two tests under hierarchy and council,
without production changes (`5752130`). These new commits are local only.

Runtime capacity registration reached focused GREEN: eight new tests and 73
related tests passed. Schema 8 adds the required capacity journal and historical
pool-map replay (`cccdbe0`). Independent Sonnet review returned ACCEPT, no
blockers; full verification then passed **710 workspace, 680 core-only and 91
selected release tests**, plus formatting, strict Clippy and dependency-boundary
checks. All nine checksums matched. It is preparatory scope, not a mandatory
original G08 blocker. No final gate acceptance is claimed.

After the Claude Code session quota blocked further Sonnet work, the user
explicitly selected the numbered Synthetic/OpenCode revision
`synthetic/hf:deepseek-ai/DeepSeek-V4.1-Flash-1017`. Disjoint workers now handle
local recurring contracts, E08/I07 characterization and departure design.
The [current ledger](g08-ledger.md) records ownership, decisions and evidence.

The full audit exposed mandatory missing composed World paths for production,
local offers/contracts, membership departure and people-state observations.
E08/I07 behavioral integration and the integrated demonstration still need
evidence. Amendments, terminal-debt forgiveness and broader proposed financing
sources are not silently made mandatory. G07/G17 remain gated. `IMPLEMENTATION.md`
and the original documentation remain unchanged.

## Publication requested; plan continues

The user explicitly authorized committing the verified work and confirmed
`origin/master` as the push destination, then requested continued implementation.
Focused code commits are:

- `b83092e` — validate World belief and audience references.
- `3291d02` — compose remote contract lifecycle controls and retained arrears.
- `fa7b759` — governed budget earmarks, real payments and flexible cancellation.

These commits preserve the exact source/test checksums from the completed
**697 workspace / 667 core-only / 122 release** verification and independent
reviews. This progress commit records the test-first evidence below. Publication
must inspect fetched remote history and use a normal push to the confirmed
branch; no merge, history rewrite or force-push is authorized. Earlier "no
commit/push" statements below describe their historical checkpoints, not this
new authorization. After publication, continue the open G08 work using Claude
Code Sonnet through `claude -p`; G07/G17 remain gated.

## Continuation — Claude Code Sonnet workers

The user requested Claude Sonnet for this round and clarified the route is
`claude -p`, not OpenCode's connected model catalog. Local Claude Code 2.1.310
successfully answered a no-tools probe with `--model sonnet`; its JSON usage
identified **claude-sonnet-5-5**. Evidence:
`/tmp/opencode/fde-sonnet-cli-check.json`. No provider/configuration or credentials
were modified, and no model substitution was made.

All nine prior final source/test checksums still match; `git diff --check` passes.
The previous reviewed baseline remains **674 workspace, 644 core-only and 99
selected release tests**, not a claim about future edits. Prior work remains
uncommitted, with no unrelated changes identified.

Two parallel Sonnet test-construction workers are running through the CLI:
explicit `DeferPeriod` contract commands and World social/reputation audience
references. They have only read tools and return scoped patch text; the
coordinator applies repository edits using the patch tool, observes actual RED,
and owns subsequent integration/verification. Exclusive proposed test paths are
`tests/world_contract_deferral.rs` and `tests/world_social_references.rs` under
`crates/fde-core/`. Production targets are disjoint: contract command/shared replay
versus the World person-reference validation loop. No new production, failing
test result, schema increment or gate acceptance is claimed by this dispatch.

Coordinator applied the two Sonnet test packets. Actual contract-deferral RED:
**3 E0599 compiler errors** for missing `DeferPeriod`,
`/tmp/opencode/fde-sonnet-deferral-red.log`. Actual social RED initially
**3 passed, 3 failed**; an additional coordinator history-only regression made
it **3 passed, 4 failed**, `/tmp/opencode/fde-sonnet-social-red.log` and
`/tmp/opencode/fde-sonnet-social-history-red.log`.

Sonnet then constructed disjoint production patches, applied and inspected by
the coordinator. `DeferPeriod {by, contract, cause}` keeps an idle remote contract
active, releases standing holds once and carries all elapsed unpaid periods as
arrears through the existing checked Economy deferral operation. Shared replay
validates exact reservation/ledger/event identities, owner, cursor and accrued
quantity. It rejects early/repeated-period/pending-cargo/local/unauthorized
deferral atomically, preserves immutable retries and rejects cursor overflow.
Later real shipment/payment settles catch-up once; no payment or goods are
created by deferral.

World social audience validation now requires organization identity to exist
for reputation, social-standing and reputation-history audiences. It does not
require liveness, membership or present competence; dissolved audiences and dead
holders remain valid historical references. Standalone Individual validation is
unchanged. No social scoring, source-person validation, belief propagation or
automatic fact-to-knowledge bridge is claimed by this bounded check.

Coordinator focused GREEN: **7 deferral tests and 7 social-reference tests**,
`/tmp/opencode/fde-sonnet-first-green.log`. No existing test assertions were
removed or weakened. Incremental changed paths this round are
`crates/fde-core/src/world.rs`, `src/world/contracts.rs`,
`src/world/logistics/contract_replay.rs` (latter two also under that crate), new
`tests/world_contract_deferral.rs` and `tests/world_social_references.rs`, plus
this progress file. Root manifests, original documentation and schema 7 remain
unchanged; all previous uncommitted work is retained.

Fresh independent Sonnet CLI source reviews both returned **ACCEPT**, no blockers:
`/tmp/opencode/fde-sonnet-contract-review.json` and
`/tmp/opencode/fde-sonnet-social-review.json`. These reviewers had only read tools
and make no executable-test claims. Coordinator full workspace/core-only/release
verification is running, with destinations
`/tmp/opencode/fde-sonnet-final-{verify,release}.log` and
`/tmp/opencode/fde-sonnet-final.sha256`. No final GREEN count, commit or G08
acceptance is claimed yet.

Intentional compatibility tightening: historical snapshots containing dangling
typed audience OrganizationIds now fail World ingress rather than silently
retaining invalid references. This does not reject actual dissolved organizations
or make invariants configurable. Source-person references on social/reputation
records remain a separate open check, not covered by this audience-only slice.
Contract whole-cancellation/failure, amendments/capacity registration, remaining
financing and E08/I07 behavioral integration still remain open before the
integrated demonstration. G08 is not accepted; G07/G17 remain blocked.

The user requested continued work while verification runs. A further Sonnet CLI
worker returned a nine-test proposal for whole-contract `Cancel`/`Fail`, saved
only outside the repository at `/tmp/opencode/fde-sonnet-terminal-tests.patch`.
It is not yet applied or behavior-tested. The prior full verification log has
reached the successful dependency-boundary audit; the separate release build is
still compiling, so repository production/test inputs remain frozen until that
command reports completion. No polling loop or model fallback is used.

Proposed terminal semantics reuse provider control and existing Economy terminal
operations: cancel pending cargo, capture only uncovered active due periods as
arrears, release holds once, then stop future activity without deleting historical
payments or accrued obligations. Suspended intervals must not accrue new debt.
Collection/forgiveness of retained terminal debt is not implemented by this
proposal. Actual API RED and implementation authorization follow only after
coordinator applies/reviews the test packet; no terminal GREEN is claimed.

The deferral/social verification has now completed successfully: **688 workspace
tests, 658 core-only tests and 113 selected release tests passed**, zero failures;
formatting, strict all-target Clippy and dependency-boundary checks passed.
All eleven source/test checksums matched; `git diff --check` passed. Evidence:
`/tmp/opencode/fde-sonnet-final-verify.log`,
`/tmp/opencode/fde-sonnet-final-release.log`,
`/tmp/opencode/fde-sonnet-final.sha256`. Both source-only independent reviews
returned ACCEPT and coordinator acceptance is limited to these bounded slices.
No commit or publication was performed. The terminal test packet can now be
applied without invalidating that frozen completed evidence.

Coordinator applied the Sonnet terminal packet in new
`crates/fde-core/tests/world_contract_terminal.rs`: nine tests, each exercising
both cancellation and failure, with shared fixtures. Assertions were retained;
comments/formatting were adapted and only that new file was formatted. Actual
API RED: **6 E0599 errors** for absent `Cancel`/`Fail` variants,
`/tmp/opencode/fde-sonnet-terminal-red.log`. Sonnet production construction is
now authorized exclusively for `world/contracts.rs` and
`world/logistics/contract_replay.rs`, with no shared Economy/schema/root changes.
Provider control, retained accrued debt, suspended-period non-accrual, pending
cargo rollback and exact receipt replay are mandatory; no terminal GREEN or
acceptance is claimed while construction runs.

Sonnet terminal production was received, inspected and applied to the two owned
contract files. Live commands share a private terminal helper; shared replay
reconstructs the same pending-cargo cancellation, uncovered active-period
deferral, exact releases and final Cancelled/Failed event. Suspended periods do
not accrue, known arrears and paid history remain, and fresh terminal no-ops
reject. No shared Economy/schema or public persistence fields were changed.

Coordinator first focused run passed **9 terminal, 11 suspension/control, 7
deferral, 16 contract and 34 logistics tests**, zero failures:
`/tmp/opencode/fde-sonnet-terminal-first-run.log`. Formatting and
`git diff --check` passed. Fresh Sonnet independent source review and coordinator
full/core-only/release verification are running, with result destinations
`/tmp/opencode/fde-sonnet-terminal-review.json`,
`/tmp/opencode/fde-sonnet-terminal-final-{verify,release}.log` and
`/tmp/opencode/fde-sonnet-terminal-final.sha256`. No final terminal acceptance or
completed-run count is claimed yet. Retained terminal arrears are history and an
obligation, not a new spendable balance or an implemented collection mechanism.

Independent terminal source review returned **ACCEPT**, no concrete blockers,
after reading all nine test bodies. It confirmed provider authority before
effects, matching cancel/defer/terminal ordering, exact reservation-list closure,
unchanged single-escrow requirements for CancelShipment/Lose, event/ledger/state
replay and overflow rollback. It did not execute tests. Owner-drift-specific and
prior-deferral terminal scenarios remain optional coverage gaps rather than
verified new defects. Coordinator full/release verification still determines
executable acceptance; no final terminal count or commit is claimed yet.

Final terminal coordinator verification completed: **697 workspace tests, 667
core-only tests and 122 selected release tests passed**, zero failures.
Formatting, strict all-target Clippy and the transitive dependency-boundary audit
passed. All twelve source/test checksums matched and `git diff --check` passed.
Evidence: `/tmp/opencode/fde-sonnet-terminal-final-verify.log`,
`/tmp/opencode/fde-sonnet-terminal-final-release.log`,
`/tmp/opencode/fde-sonnet-terminal-final.sha256`.

Coordinator accepts the bounded whole-contract cancellation/failure slice,
following the accepted deferral and audience-reference slices. This completes
the Claude Code Sonnet round; all coding/review CLI runs identified
`claude-sonnet-5-5`, with coordinator-applied patches and actual test-first
execution. Incremental files for the terminal follow-up are
`crates/fde-core/src/world/contracts.rs`,
`crates/fde-core/src/world/logistics/contract_replay.rs`, new
`crates/fde-core/tests/world_contract_terminal.rs`, and this progress file.
All previous uncommitted work is preserved; no commit or push was performed.

Remaining G08 work includes amendments/runtime capacity registration, local
offer/contract composition, terminal-debt collection/forgiveness, remaining
institutional financing, E08/I07 behavioral integration and the integrated
demonstration. Social source-person references remain outside the audience-only
guard; generic imported holds and historical consent retain their documented
consistency-not-authentication limits. No workers remain active, no full G08
acceptance is claimed, and G07/G17 remain blocked.

## Recovery — 2026-10-25, Synthetic parallel workers

Resumed from clean HEAD `51e4e73`. At the user's request, parallel work uses
`synthetic/hf:deepseek-ai/DeepSeek-V4.1-Flash-1017`; the coordinator remains
responsible for integration and observed verification. The previous voluntary
Dotation acceptance remains bounded; G08 is open and G07/G17 remain blocked.

Current-tree baseline command:
`CARGO_BUILD_JOBS=1 TMPDIR=/tmp/opencode bash scripts/verify.sh`.
Observed success: **638 workspace tests and 608 core-only tests**, zero failures,
formatting, strict all-target Clippy and dependency-boundary audit passed.
Evidence: `/tmp/opencode/fde-resume-baseline.log`.
The recovered financing suite also passed independently in release mode:
`CARGO_BUILD_JOBS=1 TMPDIR=/tmp/opencode cargo test -p fde-core --release --test world_finance`
(**13 passed, zero failures**), `/tmp/opencode/fde-resume-finance-release.log`.

Parallel assignments: read-only next-budget/spending packet; read-only E08/I07
behavioral-gap audit; test-first composed contract suspension/resumption.
The coding worker exclusively owns `world/contracts.rs`,
`world/logistics/contract_replay.rs` and new `tests/world_contract_controls.rs`.
Coordinator owns shared integration and this tracker. No new implementation or
gate acceptance is claimed by these assignments.

The next-financing worker returned a read-only budget/earmark packet. It is
planning input, not an implemented or accepted contract. The proposal correctly
separates authorization ceilings from real account balances, reserves actual
stock for an explicit payee, and uses atomic release-plus-transfer rather than a
consumption sink. Reservation purposes must avoid `world:`, which belongs to
pending personal actions. Before implementation, settle cancellation/release
authority and owner-drift handling: an abandoned or remapped commitment must not
silently become an unreleaseable balance. Any schema increment must retain the
schema-6 finance presence requirement (not just equality with the latest version),
along with older contract/logistics presence checks. No budget production code or
new failing budget test is claimed.

The user subsequently chose flexible cancellation policy: restoring headroom,
requiring fresh authorization, or allowing the competent decision-maker to choose
per cancellation. Authority follows the organization's existing governance;
historical ownership does not authorize control of a successor's account.
Actual funds are always released by cancellation, never destroyed or counted
twice. Policy selection and authorized decisions must be immutable versioned
inputs with historical consent and phase linkage. This authorizes construction
of the bounded budget/earmark test packet, not a gate-acceptance claim. The next
coordinated schema would be 7; the read-only report's proposed jump to 8 is not
adopted.

The flexible-budget worker supplied 15 new tests in `tests/world_budget.rs`.
Coordinator reviewed construction before production: fixed three accesses to
use the specified commitment's immutable `input` fields, and corrected one
impossible fixture expectation (with a second 30-unit reservation still active,
available stock is 70, not 100; now assert both available 70 and reserved 30).
No assertion was removed. Actual coordinator API RED: **91 E0432/E0599 errors**,
`/tmp/opencode/fde-world-budget-coordinator-red.log`.

Budget production is assigned exclusively to `world/finance.rs` and new helper
files under `world/finance/`. Coordinator owns World exports/schema-7 migration,
all tests and this tracker. Schema-6 finance regression now explicitly loads a
version-6 snapshot rather than asserting that the latest version remains 6;
all its finance and earlier contract-presence rejection checks are retained.
No budget GREEN or acceptance is claimed while this implementation is running.

The worker subsequently submitted the budget implementation in `finance.rs` and
new `finance/budgets.rs`. Coordinator added three more regressions and observed
**17 passed, 2 failed**: the old grant-settlement entrypoint returned
`InvalidReceipt` rather than `ConflictingInput` for budget input-ID collisions;
two terminal commitments could reuse one historical reservation ID when their
matching phase copies were rewritten. Fixed the shared namespace guard and made
reservation-ID insertion reject lifetime reuse. The focused rerun passed **19
budget tests and 13 grant tests**, `/tmp/opencode/fde-world-budget-coordinator-review-green.log`.
The preceding failure evidence is
`/tmp/opencode/fde-world-budget-coordinator-review-red.log`.

The third regression initially characterized rejection through an unrelated
obsolete-rules witness. Coordinator corrected its fixture to use the actual
post-merger rules revision, then observed **0 passed, 1 failed**: ingress could
authorize a successor commitment against the former owner's budget even though
the live command rejects that inheritance. Added the missing historical line-owner
match to commitment replay. RED:
`/tmp/opencode/fde-world-budget-successor-red.log`. No test assertion was weakened.
Independent reviews of budget and contract controls are pending. Complete
coordinator verification and selected release runs are now running, with evidence
destinations `/tmp/opencode/fde-flexible-budget-final-{verify,release}.log` and
`/tmp/opencode/fde-flexible-budget-final.sha256`; no result is claimed yet.

That complete coordinator run finished successfully: **668 workspace tests,
638 core-only tests and 93 selected release tests passed**, zero failures.
Formatting, strict workspace/all-target Clippy and the transitive core dependency
audit passed. All nine frozen source/test checksums matched. Evidence is in the
three destinations above. Independent budget and contract-control reviews are
still pending; this executable result alone does not accept the whole financing
addendum or G08. No commits or publication were performed in this recovery.

Independent budget review held acceptance for a real split-ownership liveness
gap: the account moved legally, but neither owner could release its earmark.
Coordinator reproduced **0 passed, 1 failed** (`InvalidBinding` on successor
cancellation), `/tmp/opencode/fde-world-budget-split-red.log`. Added finance-only
novation validation over the exact account ownership-event sequence, anchoring
each move to an existing split receipt or lifecycle journal entry. Successors
may release inherited reservations using their current governance, not inherit
the old spending authorization. No shared split/lifecycle contract was changed.
Regression covers split-only and split-then-merge, old-owner denial, unchanged
funds and JSON restoration; **20 budget tests passed** after correction.

Coordinator also reproduced the review's live/ingress locality discrepancy and
an unchecked commitment input ID: rewritten phase copies with a remote payee or
empty input ID both loaded (**0 passed, 1 failed**, observed rejection vector
`[false, false]`), `/tmp/opencode/fde-world-budget-ingress-shape-red.log`.
Commitment replay now applies the same location and input-shape checks as live
commands; all **21 budget tests passed**,
`/tmp/opencode/fde-world-budget-review-corrections-green.log`.

The reviewer withdrew the purported consent-binding blocker after checking the
trust boundary: per-case choice is recorded in the canonical cancellation input
and its phase marker, while governance establishes who may decide. Coherently
replacing all canonical inputs and witnesses is outside consistency validation;
duplicating the choice into another untrusted struct would not authenticate it.
Unrestricted budget lines are approved spending envelopes consumed by trusted
host commands, not an authentication API. Successor spending reauthorization
remains unimplemented (release plus new approval is available). Relabelled older
schema documents with still-present valid budget fields are not authenticated as
historical saves. These limitations do not make conservation configurable.

The corrected implementation is undergoing full coordinator verification and
selected release tests again; destinations:
`/tmp/opencode/fde-flexible-budget-reviewed-{verify,release}.log` and
`/tmp/opencode/fde-flexible-budget-reviewed.sha256`. Delta budget review and
independent contract-control review remain pending. No final corrected-run
result or full-domain gate acceptance is claimed yet.

Independent delta budget review returned **ACCEPT for the bounded slice**, with
all 21 focused budget tests rerun successfully. It confirmed the exact
ownership-sequence/receipt anchors, mixed split/merge release path, unchanged
spending-owner binding, current-governance authority, transaction rollback and
live/ingress locality symmetry. No introduced blocker was found. Existing-line
reauthorization remains absent; a successor can release the reservation and
authorize a new budget line, not silently amend the predecessor's approval.
Full financing and G08 remain open; coordinator corrected-run verification and
the independent contract-control review still determine their own outcomes.

Corrected-run coordinator verification finished: **670 workspace tests, 640
core-only tests and 95 selected release tests passed**, zero failures; formatting,
strict all-target Clippy and the transitive dependency-boundary audit passed.
All nine source/test checksums matched and `git diff --check` passed. Evidence:
`/tmp/opencode/fde-flexible-budget-reviewed-verify.log`,
`/tmp/opencode/fde-flexible-budget-reviewed-release.log`,
`/tmp/opencode/fde-flexible-budget-reviewed.sha256`.

Coordinator accepts the bounded flexible-budget slice with the recorded trust
boundary and remaining limitations. Implemented policies are RestoreHeadroom,
RequireReauthorization and AuthorizedDecision; the line's immutable versioned
approval selects the policy, and current faction governance authorizes
cancellation. Cancellation always releases real stock; approval headroom is
separate. Budget planning never creates a wallet, payments reach the explicit
payee, and only actual reservations block other spending. World-belief clock/
provenance corrections are also coordinator-verified. Contract-control tests
pass, but their independent review remains pending and is not replaced by the
budget review. Full financing, remaining G08 integration and the demonstration
remain open; G07/G17 remain blocked. No commit or push was made.

Independent contract-control review returned a blocker (despite its contradictory
"ACCEPT with one blocker" label): suspension/resumption at an already-due period
could advance the cursor without retaining the owed supply/payment. Coordinator
held acceptance and reproduced **7 passed, 3 failed** with new regressions for an
instant due-boundary suspension before/after payment, repeated boundary pauses,
and pending cargo suspended several periods late. Evidence:
`/tmp/opencode/fde-contract-controls-due-red.log`.

Correction is assigned only to `world/contracts.rs` and shared
`world/logistics/contract_replay.rs`: cancel pending cargo first, defer only the
still-uncovered active due periods through existing Economy semantics, then
suspend. This must preserve existing arrears exactly once, keep pre-due pauses
unchanged, and replay exact release/event order. No Economy/shared schema change
is authorized. Full test counts above remain historical to that prior tree, not
evidence for this pending correction.

The review also noted generic imported Economy reservations outside the remote
prefix. Each real contract-bound hold is already checked against replay regardless
of its purpose, while arbitrary generic reservations are not globally attested.
Changing Economy's existing resume-purpose convention or claiming every generic
hold belongs to a remote contract is outside this correction. Imported zero-
quantity/unusual mixed-hold contracts can fail closed on control commands; no
complete support for such imported states is claimed.

After the user requested continuation, coordinator added an overflow-atomicity
regression: suspending a period-one contract at `u64::MAX` must reject the
unrepresentable next-period cursor without releasing either hold. Actual RED:
**0 passed, 1 failed** (the old command instead returned a successful suspension),
`/tmp/opencode/fde-contract-controls-overflow-red.log`. The existing checked
Economy deferral operation is expected to supply the required rollback; no
separate unchecked counter or overflow fallback is permitted.

Contract correction submitted and coordinator-rerun focused tests passed:
**11 controls, 16 contracts, 34 logistics, 21 budgets, 13 grants and 4 belief
tests**, zero failures (`/tmp/opencode/fde-recovery-corrected-focused.log`).
Live suspension now explicitly cancels pending cargo, defers only uncovered
active due periods, and suspends; shared replay matches the exact disjoint
arrears and reservation-release order. Pre-due behavior is unchanged. Overflow
rejects without releasing either hold. No original assertion was weakened; the
worker's broad formatter also reformatted the coordinator-owned new tests and
this was inspected as formatting-only, not accepted as file-ownership precedent.
Independent correction review and final full/release verification are running;
evidence destinations `/tmp/opencode/fde-recovery-final-{verify,release}.log`
and `/tmp/opencode/fde-recovery-final.sha256`.

Final corrected-tree coordinator run completed successfully: **674 workspace
tests, 644 core-only tests and 99 selected release tests passed**, zero failures;
formatting, strict all-target Clippy and the transitive dependency-boundary audit
passed. All nine source/test checksums matched and `git diff --check` passed.
Evidence is in the final destinations above. Independent contract-correction
review remains pending; no reviewed-contract acceptance or full G08 completion
is inferred from these executable results alone.

Independent contract-correction review has now returned **ACCEPT**. It reran
all 11 control tests and targeted compatibility suites, checked the review's
original evasion scenarios, disjoint pending/deferred arrears, exact reservation
ordering and forged-ID rejection, current-owner authority and overflow rollback.
Its additional matrix/fuzz results are reviewer evidence, not included in the
coordinator's repository test counts. Coordinator rechecked all nine final
source/test checksums after review: unchanged, all matched; `git diff --check`
passed. The completed full/release verification therefore applies to the reviewed
source without another redundant run.

Coordinator accepts the bounded contract suspension/resumption slice and its
arrears correction, alongside the flexible-budget slice and World-belief ingress
fix. No workers remain active. The recovery is complete at this bounded scope,
not at full G08: mandatory funding, service remuneration/fines/in-kind work,
existing-line reauthorization, remaining contract controls/amendment/capacity
registration, E08/I07 behavioral integration and the integrated demonstration
remain open. G07/G17 remain blocked. Generic imported holds are not globally
authenticated; zero-quantity imported remote contracts can fail closed. No
commit or push was performed.

Recovery changed-file manifest (all core paths below are under `crates/fde-core/`):

- `src/world.rs`: belief clock/provenance, budget exports and schema-7 migration.
- `src/world/contracts.rs`: composed suspension/resumption and due-period capture.
- `src/world/logistics/contract_replay.rs`: exact contract-control replay.
- `src/world/finance.rs`: merged grant/budget persistence and validation.
- New `src/world/finance/budgets.rs`: governed budget/earmark/payment/cancellation.
- New `tests/world_belief_integration.rs`, `tests/world_budget.rs` and
  `tests/world_contract_controls.rs`: additive behavioral/ingress regressions.
- `tests/world_finance.rs`: explicit schema-6 compatibility fixture.
- `docs/progress/plan.md`: recovery decisions, evidence and remaining gaps.

Root manifests/lock, AGENTS.md, IMPLEMENTATION.md and original specifications
remain unchanged. No commit, push, UI, scheduler or full-domain acceptance is
claimed by this submission.

Coordinator applied four adapted World-belief regressions from the independent
E08/I07 audit. Actual current-tree RED: **1 passed, 3 failed**, rejecting neither
future-dated beliefs nor nonexistent source people at construction/JSON ingress
(`/tmp/opencode/fde-world-beliefs-red.log`). Added World-level clock and person
reference checks in `world.rs::validate`; rerun **4 passed**. Current beliefs
with absent or existing-person provenance still permit the real purchase while
missing knowledge rejects it. This does not invent an automatic delivery-to-NPC
knowledge bridge or validate locations against a nonexistent location registry.
Coordinator focused run also passed **7 contract-control, 16 contract and 34
logistics tests** (`/tmp/opencode/fde-resume-focused-green.log`). Independent
contract-control review and final full-workspace verification remain pending.

Coordinator then ran
`CARGO_BUILD_JOBS=1 TMPDIR=/tmp/opencode bash scripts/verify.sh` successfully:
**649 workspace tests and 619 core-only tests**, zero failures, formatting,
strict all-target Clippy and dependency-boundary audit passed. Evidence:
`/tmp/opencode/fde-resume-controls-beliefs-verify.log`. This verifies the current
belief fix and contract-control implementation before any budget test or code is
applied; independent contract-control review is still pending. No budget or full
G08 acceptance follows from this run.

## Scope clarification: institutional financing before demonstration

The user confirmed that the previously deferred extension was institutional
financing and requested its implementation before the simulation demonstration.
Finish the current contract/escrow composition prerequisite, then implement and
verify the financing domain described in the separate addendum before the
demonstration. Preserve original specifications and distinguish this additional
acceptance work from the original G08 requirements. This authorization does not
automatically approve every political-regime proposal in the addendum.

Financial credit, banks, interest, inflation and multiple currencies remain
possible later extensions, not guaranteed deliveries in the current roadmap.
No implementation or acceptance of institutional financing is claimed here.

Parallel read-only financing and E08/I07 audits were received and returned for
semantic refinement, not accepted as implementation contracts. Financing must
retain multiple accounts per owner, require valid source control for voluntary
transfers, avoid blanket detention payment freezes, permit virtual in-kind
contributions, and version persistence explicitly. Reserved settlement must not
use a consumption sink as a substitute for payment to a real counterparty.
For affected-party views, contract counts are not alternative-supplier counts,
stock is not automatically a period supply rate, and audit facts are not NPC
knowledge. Historical account attribution and potential versus realized impacts
must remain explicit. These are review findings; no new behavior was verified.

The refined E08/I07 audit is accepted as planning input only: expose recorded
contract terms, exact delivery-trust records, exposure account IDs and each
person's own belief provenance without synthesizing dependence scores. Existing
account-owner lookup needs no duplicate wrapper. Historical owners require an
exact ledger/phase witness; same-tick approximation is not acceptable, and
missing evidence must remain unknown. Current-owner views must be labelled as
current. Proposed read-only views alone do not satisfy behavioral integration
or close E08/I07. Source-only claims about missing behavior still require
coordinator verification before changes. No view API or implementation is
accepted by this research review.

The refined financing report is accepted as planning input, not an API contract.
Its first candidate slice is voluntary institutional grants: explicit source
control and beneficiary conditions, no balance effect at registration, real
conserved transfer on settlement, and an accepted audited deferral distinct
from invalid-input rejection. Period/catch-up arithmetic must be tested without
double-counting arrears. Tax, fines, earmarks, services and remap/replay coverage
remain visible follow-ups; the small slice alone cannot fulfill the addendum.
Source and beneficiary authorization semantics still need coordinator checks
against the actual governance APIs before test/API approval.

Two report assumptions are not adopted: finance cannot independently claim
schema 5, which is proposed for the in-flight contract integration; it must use
the next coordinated version and preserve all earlier presence requirements.
Also, release followed by transfer inside one staged atomic World transaction
has no external interleaving window. Whether that path or a reserved-transfer
API safely preserves earmarks is a later tested contract decision, not settled
by the report. No new public Economy API is authorized by this research alone.

The proposed voluntary-grant test packet was returned before application for
fixture borrow/mutability fixes and a period-accounting correction. Financing
must not count repeated attempts as additional debt. The selected first-slice
model keeps the oldest unpaid period as the cursor: a deferred retry does not
advance it, and one successful period payment advances it exactly once. A
redundant attempt-based `due_periods` counter is not approved. Standing grant
registration must retain its original replay result even after later payments.
The amount submitted to governance authorization must match the grant quantity;
tests must reject a larger grant paired with a smaller authorization request.
This is construction review; no financing test file or implementation is
applied or verified yet.

Coordinator subsequently applied a corrected first financing test packet in
`tests/world_finance.rs`, fixing the draft's moved governance value and immutable
fixture borrows. The actual test run observed **17 E0432/E0599 errors** for the
missing funding types/methods, `/tmp/opencode/fde-world-finance-red.log`; no
funding implementation has been applied. Tests pin dual consent, exact amount
authorization, no ledger effect on registration, real conserved same-location
or abstract transfer to the institution rather than its judge, immutable late
registration replay, no attempt-counted debt, and schema-6 presence checks that
retain the schema-5 contract journal requirement. Synthetic construction of
`world/finance.rs` is now authorized for this bounded voluntary-grant slice.
Mandatory sources, budgets, earmarks and full FIN/INT acceptance remain open.

The first financing implementation draft was received but not applied.
Coordinator review found missing ingress due/future-tick checks, no actual
independent institutional history anchor despite its description, consent
requests not bound back to registration inputs, and a manually duplicated
governance algorithm. The replacement construction uses the other authorized
Synthetic fallback, `synthetic/hf:deepseek-ai/DeepSeek-V4.1-Flash-1017`, read-only
session `ses_e8dcb5db4ffe7VTsIf8CqF35ke`. It must reuse the existing authorization
implementation with frozen evidence and retain exact independent phase links.
No funding production code is applied; the 17-error API RED remains the only
observed financing test result.

### Voluntary institutional grants: coordinator implementation and review

Coordinator applied and adapted the complete DeepSeek construction in
`world/finance.rs`, with schema-6 wiring in `world.rs`. Only voluntary Dotation
is exposed: no unimplemented funding kinds, taxes, budgets or fines are named
as operational variants. Both organizations authorize their own side using
canonical World-derived eligibility and the existing `Organization::authorize`
implementation on frozen organization copies. Registration does not mutate
Economy or create a spendable budget. Original registration results are retained
for late exact retries; the current unpaid-period view is derived with checked
arithmetic and returns `Result<Vec<FundingObligation>, WorldError>`.

Each successful payment transfers one real period from the registered account
to the institution, never to its judge implicitly. Insufficiency records an
accepted Deferred attempt with no financial effect and no attempt-counted debt.
Current owner drift blocks new payment pending explicit reauthorization, but
does not erase or invalidate the old grant. Original authorizer detention/death
does not automatically freeze an already authorized standing grant. Governance
history and payment evidence are bound to independent full-record finance phase
markers. Consistency is not authentication.

The first actual financing run passed **5 tests**:
`/tmp/opencode/fde-world-finance-first-run.log`. Coordinator then reproduced a
historical-owner defect (**0 passed, 1 failed**) where a grant blocked a later
legitimate merger, and corrected historical validation to use the recorded
owners rather than requiring today's owners still be distinct:
`/tmp/opencode/fde-world-finance-owner-drift-red.log`.
The schema-5 contract presence regression initially failed its old literal
current-version assertion (6 versus 5); it now explicitly loads a version-5
snapshot and retains all its presence checks.

Independent read-only review identified the imported-ledger-gap defect.
Coordinator reproduced it (**0 passed, 1 failed**) and removed the unjustified
`boundary + 1` ID-density requirement. Live payment still appends exactly one
entry; ingress requires the claimed entry to be the sole actual ledger row
between the recorded boundary and claim, allowing unused ID gaps without
allowing intervening unrelated entries:
`/tmp/opencode/fde-world-finance-ledger-gap-red.log`.

Two further cross-reference regressions each failed **0 passed, 1 failed**:
unknown people in frozen eligibility and in ignored authorization ballots.
Historical consent/request references are now checked without substituting
today's life/custody status for the preserved authorization evidence:
`/tmp/opencode/fde-world-finance-consent-reference-red.log`,
`/tmp/opencode/fde-world-finance-ballot-reference-red.log`.
The expanded run before the final ballot guard passed **12 financing tests**,
including actual refund-then-settle, preserved merger history, authorizer
unavailability, ingress forgeries with matching phase copies, and ledger gaps:
`/tmp/opencode/fde-world-finance-regressions-green.log`.

Complete verification (including the final thirteenth financing test) is running
with one build job in background command `sh_17299d2b4001zIwVFk0KowK4Eo`.
Evidence destinations:
`/tmp/opencode/fde-world-finance-final-verify.log`,
`/tmp/opencode/fde-world-finance-final-release.log`,
`/tmp/opencode/fde-world-finance-final.sha256`.
No final green count, commit or financing acceptance is claimed yet.

The complete coordinator verification has now finished: **638 workspace tests,
608 core-only tests and 97 selected release tests passed**, including **13
financing tests** and all prior composed-contract/logistics compatibility
targets. Formatting, strict all-target Clippy and the transitive dependency
boundary audit also passed. All four frozen source/test checksums matched the
evidence destinations above. No completed verification was rerun to replace
missing evidence; the background command returned its observed results.

Coordinator accepts the bounded voluntary Dotation slice, not the full financing
addendum or G08. It introduces no second wallet, grants no legal competence and
does not implement bank credit, inflation, mandatory tax, fines or budget
earmarks. The original specification and manifests remain unchanged. The next
financing work is explicit budget authorization and reservation-backed spending,
with remaining FIN/INT obligations visible below. Publication is not authorized
by this packet; commits remain local.

P1 limits remain explicit: deferred historical availability is a preserved
phase-bound witness, not a full independent replay of every historical balance;
owner-change reauthorization and automatic cancellation are not implemented;
frozen consent snapshots have storage cost. Mandatory funding, budget/earmark
execution, service remuneration, fine distribution, complete FIN/INT acceptance,
remaining contract commands, E08/I07 behavior and the integrated scenario remain
open before demonstration. No original specification, manifest or invariant was
changed by the grant slice. G08/G07 acceptance remains unchanged.

## Composed remote-contract test packet after `5bc10ef`

### Coordinator verification: first composed contract vertical

Coordinator applied the complete live-command construction and completed the
shared replay, isolating contract replay in
`world/logistics/contract_replay.rs`. The implemented commands are only
CreateRemote, DispatchPeriod and Arrive, all real Economy operations inside the
World transaction. Contract receipts retain exact ledger/shipment-event IDs,
contract-event start/count, reservation identities, historical parties and an
independent institutional phase witness. Both journals retain local input IDs;
their replay is merged by phase order without sorting away stored journal order.

World schema is now 5. Current snapshots require a non-null contract journal;
schema 4 still requires logistics and asset witnesses. Genuine legacy absence
creates a trusted contract bootstrap, not an authenticated past. The existing
schema-4 logistics regression still uses an explicitly version-4 snapshot,
rather than merely changing its asserted version. Ordinary shipment validation
remains active; historical shipping effects are not pre-claimed on migration.

Initial observed failure: **14 E0432/E0599 compiler errors** for the absent API,
`/tmp/opencode/fde-world-contracts-red.log`. The first integrated run passed
**4 contract tests**, `/tmp/opencode/fde-world-contracts-first-run.log`.
Compatibility initially failed the old literal current-version assertion
(5 versus 4); the regression was retained as an explicit schema-4 fixture and
rerun, not removed. Expanded coverage passed **11 contract tests**, including:
two paid recurring periods, exact dispatch/arrival ledger counts, insufficient
resources/invalid-authority rollback, early/no-op rejection, late exact retries,
mixed-journal IDs and shared pools, terminal escrow-ID forgery, journal mutation
and reorder rejection, imported pending-contract settlement, honest schema-4
migration retaining ordinary receipts, same-tick merger followed by settlement,
and sorted read-only due queries.
Evidence: `/tmp/opencode/fde-world-contracts-expanded-review.log`.

Independent source-only review `ses_e8e04ca82ffebXqt4kGMfT9alE` found no concrete
blockers and requested additional coverage; coordinator added the migration,
merger and read-only controls. That report is not executable verification and
does not prove historical liveness. The final coordinator run passed **620
workspace tests, 590 core-only tests and 79 selected release tests**, plus
formatting, strict Clippy and the transitive dependency-boundary audit. All six
frozen source/test checksums matched:
`/tmp/opencode/fde-world-contracts-final-verify.log`,
`/tmp/opencode/fde-world-contracts-final-release.log`,
`/tmp/opencode/fde-world-contracts-final.sha256`.
Earlier default-parallel verification attempts timed out after 300 and 600
seconds during compilation; the machine showed saturated swap. The successful
verification used `CARGO_BUILD_JOBS=1`, without changing repository build config.

Coordinator accepts this bounded vertical only. Remaining contract commands
(including suspension, failure, deferral and shipment interruption), runtime
capacity registration/amendment, local offers/settlement, E08/I07 behavior and
the integrated scenario remain open. Standing holds are not recreated on
arrival; later dispatch revalidates funds/goods. Catch-up can exceed fixed route
or pool capacity and must reject; no amendment path exists yet. New reservation
IDs are witnessed and checked monotonically with gaps allowed, not proven from
private Economy allocation counters. Historical controller liveness remains
apply-time-only. Institutional financing is authorized before demonstration,
but none of its new funding domain is implemented by this contract packet.
G08 remains unaccepted; G07/frontend remain blocked.

### Next contract interruption packet

Coordinator applied three adapted tests for contract-cargo Block, Delay,
CancelShipment and Lose. The worker draft omitted advancing World to tick 10
before dispatch; coordinator corrected the fixtures before execution and used
actual ledger tails instead of fixture-specific numeric ledger IDs. A generated
untracked root `functions.patch` created by the read-only worker was inspected
and removed; it was not executed or committed.

Observed compiler RED: **6 E0599 errors** for the four absent command variants,
`/tmp/opencode/fde-world-contract-interruptions-red.log`. DeepSeek construction
of the bounded live handlers and shared replay is pending in read-only session
`ses_e8dc14913ffewuSd4JQW23qqH3`. No interruption production patch or green
result is claimed. The tests require real escrow release, goods return or
explicit loss sink, failed-delivery trust, preserved phase/history, and correct
catch-up without double-counting arrears. Whole-contract suspension/resumption,
deferral/cancellation and other original G08 obligations remain open.

Coordinator later applied the interruption handlers and shared replay. The first
actual repository run passed **14 contract tests**,
`/tmp/opencode/fde-world-contract-interruptions-first.log`. An additional
semantic regression then observed **0 passed, 1 failed**: a cancelled shipment's
receipt could omit the consumed escrow ID if its copied phase witness was
changed consistently. Evidence:
`/tmp/opencode/fde-world-contract-interruptions-reservation-red.log`.
Coordinator added explicit replay checks: CancelShipment/Lose must witness the
exact escrow ID, while Block/Delay must witness no consumed reservations.

After that correction, **84 focused core-only tests passed**, including **16
contract tests**, and strict Clippy for the library and selected compatibility
targets passed. Modified production/test files passed rustfmt checks. Evidence:
`/tmp/opencode/fde-contract-interruptions-final-core.log`,
`/tmp/opencode/fde-contract-interruptions-clippy.log`,
`/tmp/opencode/fde-contract-interruptions-final.sha256`.
Following the server restart, all three frozen checksums matched; these completed
checks were not repeated. The prior release command had timed out during
compilation and had no passing result. Only the pending selected release suite
was relaunched with one build job, background command
`sh_172800fc5001w6VUVnEaKC44lr`. No interruption commit/acceptance or release
success is claimed yet. Full workspace verification is also not claimed while
the independent financing test target intentionally remains API-RED.

The resumed release command completed successfully: **84 selected release
tests passed** across five suites, matching the **84 focused core-only tests**.
All three frozen checksums matched again. Evidence:
`/tmp/opencode/fde-contract-interruptions-final-release.log`.
Coordinator accepts the bounded Block/Delay/CancelShipment/Lose contract-cargo
vertical, including the explicit consumed-reservation regression correction.
The accompanying source/test commit excludes the unrelated API-RED financing
test file. Strict Clippy and formatting evidence above are targeted checks,
not a fresh all-target workspace pass; the last full workspace result remains
the earlier 620-test contract-creation/dispatch/arrival verification. No G08 or
financing acceptance follows from this interruption packet. No push is made.

Coordinator received the Sonnet test construction and applied a smaller,
normally formatted initial packet in `tests/world_contracts.rs`, rather than
the draft's formatting-suppressed fixture module. The tests require two real
recurring periods, standing goods/escrow reservations, exact ledger counts,
early-arrival and pending-dispatch rollback, late retry idempotence, JSON
round-trip, and schema-5 ingress preserving schema-4 witness requirements.

Observed compiler RED: **14 E0432/E0599 errors** for the missing contract types
and World methods, `/tmp/opencode/fde-world-contracts-red.log`. Sonnet is now
constructing the separate contract store and shared shipping replay. A second
read-only construction covers mixed logistics capacity and journal forgeries.
No contract implementation or green result is claimed yet. Remaining contract
commands, local settlement, E08/I07 and the integrated G08 scenario stay open.

The first implementation construction was received but not applied. Coordinator
review found an unrequested cross-journal input-ID restriction in both the live
path and shared replay, contrary to the approved journal-local identity scope.
It also derived a terminal shipment's escrow reservation identity from the
final record instead of an independent receipt witness. A revised construction
is pending; tests now explicitly pin local IDs and terminal escrow identity.
The pending artifact is
`/tmp/opencode/fde-world-contracts-implementation-revised.json`.
That revision attempt exited with status 1 and returned `is_error: true`:
`You've hit your session limit · resets 4:40am (America/Sao_Paulo)`.
It contains no corrected implementation. The previously authorized Synthetic
fallback `synthetic/hf:zai-org/GLM-5.3-Flash` is constructing the revision in
read-only session `ses_e8e311189ffeMXBkziJaM2z9dy`. Coordinator application,
independent review and observed verification remain required. No production
contract patch has been applied or accepted.

The Synthetic construction was received and returned for bounded corrections,
not applied. It fixed local input namespaces and proposed exact escrow IDs,
but coordinator review found missing dispatch claims/liveness checks, sibling
module visibility errors, an omitted approved contract-event start witness,
and duplicate bootstrap risk storage that would reject mixed ordinary cargo.
Migration pre-claiming of arbitrary old shipping effects and reordering stored
journals before sequence validation also need correction rather than weakened
tests. The same read-only worker is revising those concrete issues. Existing
compiler RED remains the only observed contract-packet test result.

## Recurring-contract preparation after `bfdfadf`

The read-only plan at `/tmp/opencode/fde-world-contracts-plan.json` recommends a
separate contract receipt surface sharing the shipping replay, since creation
and status changes do not always have a shipment. That architecture has not yet
been accepted or implemented; schema-5 and API suggestions remain proposals.

Coordinator source inspection confirmed two prerequisite arithmetic paths need
runtime regressions before composition: remote catch-up includes prior arrears
in `contract_period_count`, but completion advances `next_period` by that total;
failure adds the same total back onto arrears already included in the shipment.
Coordinator applied Sonnet's tests and observed **2 passed, 2 failed** at
runtime: catch-up completion returned cursor 5 instead of 4, and the second
failed catch-up returned 3 arrears instead of 2. The existing assertions remain
intact; new controls pin exact conservation, next-period delivery and delayed
arrival using the dispatch period. A draft placeholder conservation assertion
was rejected before applying the worker submission. Evidence:
`/tmp/opencode/fde-remote-period-red.log`.
Coordinator applied the bounded Sonnet correction at three Economy sites:
remote completion and failure advance to the shipment's dispatch period plus
one using checked division/addition; failure retains `arrears = count`, since
the count already includes previous unpaid periods. Delivered-state validation
uses the dispatch-derived lower bound. Goods, payments, escrow movement and
the failure event's starting-period meaning were not changed. No new wire
field or schema was added. The worker did not read the new tests; coordinator
source review and execution are the evidence, not its construction claim.

The focused remote run passed **4 tests**, and the complete Economy test file
passed **30 tests**. An additional legacy control preserves an old overshot
cursor and settled-event values byte-for-byte on load rather than silently
rewriting history. Such already-inflated arrears/cursors remain a known legacy
data-repair gap, not retroactively fixed by this mutation correction.
Evidence: `/tmp/opencode/fde-remote-period-green.log`,
`/tmp/opencode/fde-remote-period-expanded-green.log`.

Final coordinator verification passed **606 workspace tests, 576 core-only
tests and 76 selected release tests**, plus formatting, strict Clippy and the
dependency-boundary audit. Both frozen source/test checksums matched:
`/tmp/opencode/fde-remote-period-final-verify.log`,
`/tmp/opencode/fde-remote-period-final-release.log`,
`/tmp/opencode/fde-remote-period-final.sha256`.
The cursor/arrears prerequisite is accepted; composed remote contract/escrow
operations and G08 acceptance remain open.

World continues to reject contract diversion and other contract cargo commands
until escrow/contract effects are explicitly receipted. The proposed Economy
diversion guard and validation strengthening now have independent regressions:
coordinator observed **0 passed, 2 failed** for diversion to a third party and
an altered destination on JSON ingress, followed by **0 passed, 1 failed** for
a delivered shipment whose provider, customer, resource and amount could each
be rewritten without rejection. Evidence:
`/tmp/opencode/fde-remote-endpoint-red.log`,
`/tmp/opencode/fde-remote-cargo-binding-red.log`.
Coordinator applied Sonnet's bounded correction: `divert_shipment_with_claims`
rejects contract cargo before any mutation, and every contract shipment status
validates provider/customer account IDs, resource and exact per-period quantity
times the shipment's period count. These references do not bind current account
ownership, so organizational remaps remain compatible. No contract-amendment
API, wire field, schema change or host authority policy was introduced.

The focused Economy/logistics/lifecycle run passed **79 tests**, including the
three runtime-red regressions and unchanged ordinary-diversion controls:
`/tmp/opencode/fde-remote-endpoint-green.log`. Final coordinator verification
passed **609 workspace tests, 579 core-only tests and 79 selected release
tests**, plus formatting, strict Clippy and the dependency-boundary audit.
Both frozen source/test checksums matched:
`/tmp/opencode/fde-remote-endpoint-final-verify.log`,
`/tmp/opencode/fde-remote-endpoint-final-release.log`,
`/tmp/opencode/fde-remote-endpoint-final.sha256`.
This prerequisite is coordinator-accepted, not composed-contract or G08 acceptance.
Previously persisted invalid contract diversions/cargo bindings now reject
instead of silently redirecting or rewriting history; an explicit recovery
migration for such invalid state is outside this correction. Valid historical
contract shipments and ownership remaps remain covered by the passing suite.
Local offers/contract settlement and affected-party
integration remain visible acceptance work; no narrowed E07 claim is made.

## Remaining non-contract shipment lifecycle after `b46cb4d`

Coordinator applied Sonnet-constructed tests for Block, Divert, ResumeDiverted,
Cancel and Lose, correcting a proposed helper-name collision before execution.
The initial run observed compiler RED: **7 E0599 errors** for the five missing
command variants, `/tmp/opencode/fde-logistics-lifecycle-red.log`.
Implementation construction is in progress, confined to `world/logistics.rs`;
no passing result or acceptance is claimed yet.

Coordinator applied the Sonnet construction, adapting the missing `None`
argument on dispatch replay's route check and removing unused draft bindings.
The first lifecycle run passed **31 logistics tests**:
`/tmp/opencode/fde-logistics-lifecycle-first-green.log`. Additional diversion
coverage includes the full pool without self-double-counting, aggregate claims,
bad authority/evidence, new-destination trust on loss and terminal rejection.
Source review confirmed Economy's final validation already rejects live
diversion pool overclaims; the test worker's contrary claim was not adopted.

Coordinator then reproduced two historical-ingress gaps, each **0 passed,
1 failed**: terminal cargo concealed duplicate pool claims whose sum exceeded
the historical pool, and cancelled concurrent cargo concealed inconsistent
capacity declarations for the same route. Both mutated Economies pass their
standalone final-state validation. Evidence:
`/tmp/opencode/fde-logistics-lifecycle-historical-pool-red.log`,
`/tmp/opencode/fde-logistics-lifecycle-route-capacity-red.log`.
The replay must enforce those invariants at each historical command, including
after cargo stops reserving current capacity. Independent Sonnet review and
bounded construction arrived at
`/tmp/opencode/fde-logistics-lifecycle-review.json`. Coordinator applied the
checked aggregate-new-claims correction and the review's route-capacity equality
check, after independently reproducing both defects. Duplicate claims remain
legal when their combined load fits; an explicit positive control pins that.
No Economy code, manifest, schema, original specification or lifecycle shared
contract was changed in this packet.

The corrected suite passed **34 logistics tests**, including both runtime-red
historical regressions and the positive duplicate-claim control. Combined
logistics/lifecycle-asset/legal-lifecycle verification passed **63 tests**.
Evidence: `/tmp/opencode/fde-logistics-lifecycle-historical-green.log`.
Final coordinator verification passed **603 workspace tests, 573 core-only
tests and 63 selected release tests**, plus formatting, strict Clippy and the
dependency-boundary audit. Both frozen checksums remained unchanged:
`/tmp/opencode/fde-logistics-lifecycle-final-verify.log`,
`/tmp/opencode/fde-logistics-lifecycle-final-release.log`,
`/tmp/opencode/fde-logistics-lifecycle-final.sha256`.

Coordinator accepts the non-contract shipment lifecycle vertical. The independent
review was source-only and did not read the complete Economy mutations; actual
coordinator source checks and execution remain the acceptance evidence. Divert
and Cancel are new controller orders, requiring the active source owner;
Divert additionally requires control of its tariff payer. Block, ResumeDiverted
and Lose are canonical host observations, not authenticated claims. No arbitrary
host-source precedence is implemented in core. Historical owner liveness still
has the previously documented replay limit. Contract-bound cargo still rejects
before any authority check to prevent unreceipted escrow side effects.
G08, recurring-contract integration and affected-party views remain open.

The tests require real cancellation returning cargo but not tariff payments,
loss as an explicit ledger sink with failed-delivery trust and realized risk,
blocked/diverted cargo unavailable until valid progress, a second tariff for
diversion, exact receipt coverage and replay, and aggregate pool release.
Contract-bound cargo remains rejected until the separate escrow/contract
integration is implemented. This packet does not close recurring contracts,
E08/I07 views, the integrated scenario or G08 acceptance.

## World logistics construction after `adbfcca`

The next bounded vertical is real dispatch, delay and explicit arrival through
transactional World commands using the existing Economy implementation. Sonnet
is constructing regression-first integration tests; the coordinator will apply
and run them before production changes. A separate read-only review is checking
receipt/event/ledger validation and bootstrap/migration boundaries.

The intended receipt preserves the canonical input, exact shipping events and
ledger IDs, plus historical account owners. Identical retries must not repeat
effects, including after the World tick advances. Shipment progress is explicit,
not an implicit scheduler or a simulated personal delivery action. Historical
ownership must remain valid after lifecycle remaps. New logistics persistence
must preserve the schema-3 requirement for asset witnesses when migrating.

This first vertical does not close E07: block/divert/resume/cancel/loss, recurring
remote contracts/escrow and capacity registration remain required follow-ups.
E08/I07 affected-party views and the integrated scenario remain pending too.
Coordinator applied the Sonnet-constructed first integration tests and observed
compiler RED: **29 E0432/E0599 errors** for the absent logistics types and World
methods. Evidence: `/tmp/opencode/fde-logistics-red.log`. This is a new-feature
API failure, not a runtime conservation regression. Implementation construction
is now authorized; coordinator-owned World wiring/migration is in progress.
No green logistics run or completed production implementation is claimed yet.

Coordinator applied and adapted the Sonnet construction in `world/logistics.rs`
and wired it into `world.rs`. The public surface has only implemented commands:
Dispatch, Delay and Arrive, with explicit due queries, a logistics-local receipt
sequence, historical owner/ledger witnesses and exact event/ledger linkage.
Coordinator adaptations sort parties by account ID and reject zero-quantity
dispatches. The new schema is 4: current snapshots require an explicit non-null
logistics store; schemas 1/2 retain their existing legal/asset migration, while
schema 3 still requires both asset fields before upgrading. The existing
schema-3 regression remains explicitly schema 3, rather than being silently
retargeted to the new version.

The first focused run passed **13 logistics, 5 asset-migration and 12 lifecycle
asset tests**, including mid-flight same-tick merger, identical live/restored
arrival, delayed arrival, actual tariffs, conservation, replay and forged trust.
Evidence: `/tmp/opencode/fde-logistics-first-run.log`. The coherent trust
forgeries are accepted by standalone Economy validation but rejected by World.
An initial strict Clippy run found two unnecessary test clones; those were
replaced with borrowed singleton slices without changing assertions.

Full coordinator verification then passed **582 workspace tests, 552 core-only
tests and 30 selected release tests**, plus formatting, strict Clippy and the
dependency-boundary audit. Four source/test checksums stayed unchanged:
`/tmp/opencode/fde-logistics-final-verify.log`,
`/tmp/opencode/fde-logistics-final-release.log`,
`/tmp/opencode/fde-logistics-final.sha256`.
Independent source review and additional shared-pool/contract-bound-cargo
coverage are pending before first-vertical packet acceptance. These results
do not close E07 or accept G08.

Independent source review arrived at
`/tmp/opencode/fde-logistics-source-review.json` and found a concrete ordering
gap for ledger-free delays around same-tick ownership remaps. Coordinator
reproduced it at runtime: **0 passed, 1 failed**, because changing the delay's
owner witness to its pre-merger phase was accepted. Evidence:
`/tmp/opencode/fde-logistics-delay-phase-red.log`. A separate first-receipt
rules-revision rewrite after legacy import was also reproduced: **0 passed,
1 failed**, `/tmp/opencode/fde-logistics-rules-phase-red.log`.
The earlier full green run does not close these newly demonstrated gaps.
Coordinator applied the Sonnet-constructed correction: each receipt now points
to an independent append-only institutional phase marker, retaining its tick,
ownership sequence, pre-command ledger tail and rules revision. Marker indices
are ordered and validated against the receipt, while the bootstrap retains the
rules revision in force at import. Both runtime regressions now pass, with an
additional inverse-order delay/merge regression and honest round-trip controls.
Schema-1/2 tests without the logistics field also pass, exercising actual
migration rather than just legacy version labels on current-shaped state.

Expanded coverage passed **21 logistics tests**, including shared pool capacity
held across dispatches and released on arrival, claim input/state forgery,
insufficient stock, excessive risk and checked tick overflow. Imported contract
cargo is preserved, but a World arrival through this bounded API rejects
atomically without spending escrow. The combined logistics/asset migration/
lifecycle/legal-history run passed **55 tests**. Evidence:
`/tmp/opencode/fde-logistics-capacity-green.log`,
`/tmp/opencode/fde-logistics-phase-green.log`.

Renewed verification passed **590 workspace tests, 560 core-only tests and 55
selected release tests**, plus formatting, strict Clippy and the dependency
audit. The combined command hit its 120-second limit during release compilation
after `verify.sh` completed; the release suite was rerun separately with a
longer timeout and passed. All four frozen source/test checksums matched:
`/tmp/opencode/fde-logistics-phase-final-verify.log`,
`/tmp/opencode/fde-logistics-phase-final-release.log`, and
`/tmp/opencode/fde-logistics-phase-final.sha256`.
Coordinator accepts this bounded Dispatch/Delay/Arrive vertical, not G08.

Remaining limits/decisions: old version labels carrying an explicit logistics
store retain and validate that store instead of discarding it; genuine legacy
absence creates the trusted bootstrap, and explicit null always rejects.
Phase markers and receipts can be coherently rewritten together: consistency
is not authentication. Controller liveness is checked for new dispatches but
not reconstructed historically; delay/arrival rely on already canonical host
authority. Delay may extend arrival to any checked integer tick; there is no
implicit timeout or scheduler. Account locations and registered pools are not
editable through World in this vertical. Validation replays retained receipts,
not an optimized streaming index. Recurring contract/escrow commands, remaining
shipment events, E08/I07 views and the integrated acceptance scenario remain
required before G08 acceptance and G07.

Coordinator source review corrected a fixture error before implementation:
Economy tariff transfers require payer and recipient at the same location.
The fixture now has a separate tariff recipient at origin while cargo travels
to the destination account. It still asserts the real tariff debit/credit,
all-bucket conservation and organization summaries, without weakening the
location invariant or making currency teleport between physical accounts.

Read-only validator review received:
`/tmp/opencode/fde-logistics-validator-review.json`. It confirms that Delay has
an event but no ledger entry, and that Economy's repeated Arrive is a no-op.
World must not issue a fresh receipt for that no-op. The selected validation
direction is replay over bootstrap shipment state plus reverse event/ledger
coverage, rather than copies of the whole Economy per receipt. Arrival changes
delivery trust too; its baseline and increments must be validated, not silently
left outside the receipt boundary. Commands on contract-bound shipments remain
unsupported until contract-event/escrow bookkeeping is implemented.

Bootstrap is trusted imported state, not authenticated history. In particular,
a migrated schema-3 World can already have ledger entries after the first rules
snapshot, so its logistics boundary cannot be forced equal to that snapshot's
boundary. Historical owners need ownership-sequence and ledger-order witnesses;
comparing a receipt against today's account owner would break lifecycle remaps.
Input identities remain scoped to logistics; no unverified global namespace
restriction or shared transaction counter is introduced by this design.

## Demonstrable scenario preparation after `7480f27`

The user authorized the following direction: close the remaining G08 composition
blockers, build an integrated Rust scenario with real economic/operational/legal
effects, then implement minimal G07 tick controls only after G08 acceptance.
No frontend or expanded institutional-financing implementation is authorized by
this packet; the separate financing addendum remains proposed scope.

First target is reverse personnel overlap: legal advancement already excludes
members in active operations, but operation assessment/admission does not reserve
availability for ongoing legal work. A Sonnet regression-construction worker is
examining the actual APIs and release transitions before a production correction.
A second read-only worker is preparing the integrated scenario/acceptance map.
Coordinator baseline: **62 focused tests passed** in
`/tmp/opencode/fde-staffing-baseline.log`. The Sonnet-constructed reverse-overlap
regression compiled and observed **0 passed, 1 failed**: assessment reported one
two-person operation when a legal case already held one of two available people.
Evidence: `/tmp/opencode/fde-staffing-reverse-red.log`.

Correction construction preserves per-stage admission caps: the existing test
permits one investigation and one hearing when two people are available even
with `legal_staff = 1`. The aggregate workforce must nevertheless subtract one
anonymous slot per admitted Investigating/Hearing case. Observed/Reported and
non-staffed stages do not reserve workers; exclude the current case from its own
admission check. Shortage must leave cases intact, not reject a death/custody
observation. No named staffing or historical filing-authority rewrite is inferred.
Personal needs/actions are not hard-locked indefinitely by this institutional
reservation; their priority/interruption semantics require separate review.
The coordinator applied the Sonnet-constructed correction in `world/cases.rs`
and `world/operations.rs`: both legal admission and operation assessment now
use the same raw live/idle member population; operations subtract all ongoing
legal slots with saturation, and cases enforce their existing stage cap plus
the aggregate workforce. No persisted fields, schema or historical validators
changed. Movement validation already requires InTransit positions to reference
active journeys, so the shared journey/native-request exclusion preserves that
availability check. World also rejects future-dated membership at ingress;
the worker's suggested future-join selection bypass is not reachable in a
validated World and no unrelated fix was added.

The first related run passed **63 tests**, including the reverse-overlap
regression; expanded `world_cases` passed **33 tests** with spare-person,
cross-stage occupancy and shortage-after-detention controls. Logs:
`/tmp/opencode/fde-staffing-reverse-green.log`,
`/tmp/opencode/fde-staffing-expanded-green.log`.
Coordinator full/release verification passed: **566 workspace tests, 536
core-only tests and 43 selected release tests**, zero failures, plus formatting,
strict Clippy and the transitive dependency audit. All three source/test
checksums remained unchanged. Evidence:
`/tmp/opencode/fde-staffing-final-verify.log`,
`/tmp/opencode/fde-staffing-final-release.log`, and
`/tmp/opencode/fde-staffing-final.sha256`.
Independent Sonnet source review found no production blocker:
`/tmp/opencode/fde-staffing-final-review.json`. The review ran no tests and did
not read the original domain specifications; coordinator source/spec review
and execution remain the acceptance evidence. Its proposed dual-membership
limitation was rejected: World already requires each person's active organization
memberships to equal its singular membership relation. No unreachable-state
limitation or unrelated code change was added.

The review identified useful missing characterization coverage: aggregate-only
case rejection, sole-worker finding self-exclusion, and authority isolation.
Follow-up coverage is complete: aggregate-only admission rejection with retry
after release, sole-worker finding self-exclusion with hearing-duration and
history-prefix checks, and isolation between independent courts. The first
follow-up run observed **35 passed, 1 failed** because the worker expected two
operations from two members with a two-person template. Coordinator corrected
the unit error to one operation and added an equal baseline assertion before
the other court's case; no domain assertion or existing test was removed.
The corrected focused suite passed **36 tests**.

Renewed coordinator verification passed **569 workspace tests, 539 core-only
tests and 46 selected release tests**, plus formatting, strict Clippy and the
dependency-boundary audit. Frozen checksums for both production files and the
test file remained unchanged. Evidence:
`/tmp/opencode/fde-staffing-followup-green.log`,
`/tmp/opencode/fde-staffing-followup-verify.log`,
`/tmp/opencode/fde-staffing-followup-release.log`, and
`/tmp/opencode/fde-staffing-followup-final.sha256`.
The personnel-sharing packet is coordinator-accepted; this does not accept G08.
Historical
operation receipts are not retroactively capacity-checked against later cases;
filing-authority remapping through transforms is not invented by this packet.
G08 remains unaccepted.

Integrated-scenario reconnaissance also confirmed a World composition gap:
Economy implements shipments, delays, arrivals, remote contracts/escrow and
delivery trust, but World exposes only read-only Economy inspection and no
shipping/arrival commands. `docs/tasks/g08-world.md` explicitly requires true
shipping/transit conservation in the composed World. This is not narrowed away
or satisfied by faking delivery as a personal action. A read-only API planner
is preparing a transactional World integration around the existing Economy
behavior. E08/I07 affected-party wiring also remains part of the integrated
audit; separately passing module tests do not close it. No logistics code or
integrated scenario is claimed implemented yet.

## Strategic indicator implementation after `36aa10a`

The user authorized Synthetic GLM 5.3 Flash for construction while Claude's
session quota was exhausted, and evaluation of Synthetic DeepSeek V4.1 Flash
1017 as another fallback. Exact available model IDs were resolved before use:
`synthetic/hf:zai-org/GLM-5.3-Flash` and
`synthetic/hf:deepseek-ai/DeepSeek-V4.1-Flash-1017`. The requested background
timer checked Claude after 18:40 São Paulo and confirmed `claude-sonnet-5-5`
available. Existing worker submissions were retained; Sonnet was assigned final
source review. Synthetic fallback applies when Claude is quota-blocked.

GLM constructed the regression and correction; the coordinator applied the
patches and observed **0 passed, 1 failed** at the missing `strategic_cost`
receipt field before changing implementation. Evidence:
`/tmp/opencode/fde-indicator-red.log`. An initial coordinator patch placement
error caused three `E0425` compile errors; it was corrected without changing
the test. This compile failure is not the regression's red evidence.

`ConflictReceipt` and the independent canonical Justice audit marker now carry
optional `StrategicCost`. New resolutions retain Justice's calculated indicator;
old absent fields remain absent on serialization and replay, preserving old
marker canonical bytes and schema v3. Present values are checked independently
against Justice's exact checked/truncating arithmetic, and receipt/marker values
must agree. World currently exposes no legal-profile mutation path; any future
profile revision feature must introduce historical witnesses before revalidating
old indicators against a new profile. No economic debit was added.

All **15 focused conflict tests passed** in
`/tmp/opencode/fde-indicator-expanded-green.log`, including known-zero fractional
results, malformed/forged values, receipt-stripped marker validation, legacy
canonical roundtrip/replay and unchanged operation-only charges. The expanded
coverage and final full verification below supersede this focused run.

Sonnet's independent read-only review found no production blockers. It identified
coverage gaps for a markerless receipt's independent bound and one-sided removal
of the indicator; Sonnet constructed three follow-up tests, applied and executed
by the coordinator. All **18 focused tests passed** in
`/tmp/opencode/fde-indicator-final-focused.log`. It also flagged the
pre-existing Justice `/1000` normalization: this continuation preserves its exact
result and does not reinterpret it as currency. The addendum now documents that
scale explicitly; changing it would require a separate versioned decision.
Review: `/tmp/opencode/fde-indicator-sonnet-final-review.json`.

The first full run stopped on Clippy `collapsible_if` in the legacy test. The
coordinator collapsed the condition without changing assertions or suppressing
the warning. Failed-run evidence: `/tmp/opencode/fde-indicator-verification.log`.
An intermediate full/release run failed its final checksum comparison because
the follow-up tests were added while it ran. That run is not counted as final
verification. A fresh checksum-bound final run uses frozen source/test files.

Final coordinator verification passed with **560 workspace tests, 530 core-only
tests and 18 selected release tests**, zero failures; formatting, strict Clippy
and the transitive core dependency boundary audit also passed. Both source/test
checksums remained unchanged. Evidence:
`/tmp/opencode/fde-indicator-final-verified.log`,
`/tmp/opencode/fde-indicator-final-release.log`, and
`/tmp/opencode/fde-indicator-final.sha256`.

Implementation and eight new regressions were committed as `fe9c4f6`. Changed
files: `world/conflicts.rs`, `tests/world_strategic_conflicts.rs`, the financing
addendum and this tracker. The coordinator reviewed the patch, observed the red
and executed all verification; Sonnet's read-only review did not run tests.
The additional DeepSeek review subsequently completed against committed
`fe9c4f6`/`927ed89` (session `ses_e902d0ba0ffeghRDOZNKmm15iC`). It found no
production blocker. It performed source/log inspection, not an independent
test run; test execution remains coordinator evidence.

Known limits: coherently removing the optional indicator from both records can
still represent trusted legacy; rewriting the profile and both records is not
snapshot authentication. Future profile changes require historical witnesses.
The pre-existing normalization is unchanged. Institutional financing, reverse
legal-personnel occupancy and the other integrated G08-A1 questions remain
open. This verified slice does not close G08 or unblock G07/G17.

### DeepSeek review closure

The coordinator accepted the profile-history and downgrade-compatibility caveats.
Two additional characterization tests derived from the review now pass: a valid
standalone Justice profile edit is rejected by World when it disagrees with
already-recorded indicators, and a zero-power conflict retains a present zero
indicator in both records without payments or replay mutation. The focused
suite passed **20 tests**, zero failures:
`/tmp/opencode/fde-indicator-deepseek-focused.log`. These tests passed on arrival;
they pin existing behavior, not new regression-first production corrections.
Coordinator full/release verification of the added coverage passed:
**562 workspace tests, 532 core-only tests and 20 selected release tests**, zero
failures, plus formatting, strict Clippy and the dependency boundary audit.
Both source/test checksums remained unchanged. Evidence:
`/tmp/opencode/fde-indicator-review-closure-verify.log`,
`/tmp/opencode/fde-indicator-review-closure-release.log`, and
`/tmp/opencode/fde-indicator-review-closure.sha256`.

Compatibility is one-way: this reader accepts old canonical markers, but a
pre-`fe9c4f6` reader rejects new marker fields through `deny_unknown_fields`, even
though World schema remains v3. No downgrade/export migration or friendly
unsupported-version diagnostic is claimed. G17 must settle that compatibility
story; do not relax audit validation merely to make older readers accept data.

One proposed DeepSeek overflow recipe was rejected during coordinator evaluation:
for the fixture's powers 2 and 1, `i64::MAX * power / 1000` still fits in i64.
Changing that fixture's profile to `i64::MAX` may reject a mismatch, but does not
exercise arithmetic overflow as the reviewer suggested. No overflow coverage
claim is based on it. The existing comment already requires historical witnesses
before legal-profile revisioning; no speculative runtime feature was added.

Model evaluation is task-scoped, not a benchmark: GLM supplied a usable failing
test and bounded implementation; DeepSeek supplied useful compatibility analysis
but also the incorrect overflow recipe above; Sonnet found independent coverage
gaps and constructed the follow-up tests after its quota returned. All proposals
were coordinator-reviewed and only executed results are treated as verification.
Synthetic remains the user-authorized fallback while Claude is quota-blocked.

## Institutional financing and political-regime addendum

At the user's request, a separate Portuguese domain proposal was added:
[Financing, institutional incentives and political regimes](../adendo-financiamento-instituicoes-regimes.md).
It separates institutional revenue, worker/provider remuneration, real resource
costs and informational strategic indicators. It covers non-democratic as well
as democratic profiles without equating financing with legal authority or
declaring new governance variants implemented. Original documentation is unchanged.

The addendum records proposed accounting/authorization rules, anti-double-counting
semantics, arrears, earmarking, political dependency and future acceptance tests.
Additional financing sources and political profiles are proposed extensions,
not silent additions to G08 acceptance. No runtime/API/schema change is included.

## Strategic cost indicator continuation after `cc6075c`

The legal staffing correction (`4007abd`) and verification/publication tracker
(`cc6075c`) were published to `origin/master`; `ls-remote` confirmed
`cc6075cccb673b23e1fd148237ea1c38781cf007`.

Read-only Sonnet analysis confirmed that Justice calculates `StrategicCost`
from `LegalProfile.conflict_cost_per_power`, but World retains only the outcome.
The profile supplies no resource/account for an additional payment. The user
explicitly chose **an auditable informational indicator**, not an additional
charge. Actual costs remain the operations' real input consumption; do not
invent a second debit, resource or account policy. Initial regression construction
was blocked by Sonnet's session quota; the newer implementation/review section
above supersedes that hold using the user-authorized Synthetic fallback.
Snapshot compatibility and independent audit consistency must be preserved. The separate financing
addendum above does not turn this indicator into an extra charge. G08 remains open.

## Legal staffing continuation after `5dfe147`

Sonnet 5.5 constructed a regression using the real World case fixture and a
cost-free operation occupying both court members. The coordinator applied it
and observed **0 passed, 1 failed** at the intended assertion: an Investigating
transition accepted while all members were operating. Idle-control advancement
and operation occupancy checks passed before the failing assertion. Evidence:
`/tmp/opencode/fde-legal-operation-red.log`.

A bounded correction excludes active operation participants using the existing
`is_operating` predicate. All **29 world_cases tests passed**, including atomic
rejection and advancement after the operation ends. Coordinator full verification
passed: **552 workspace tests, 522 core-only tests, one selected release
regression**, formatting, strict Clippy and dependency boundary audit. Source
and test checksums remained unchanged. Evidence:
`/tmp/opencode/fde-legal-operation-green.log`,
`/tmp/opencode/fde-legal-operation-verify.log`,
`/tmp/opencode/fde-legal-operation-release.log`,
`/tmp/opencode/fde-legal-operation.sha256`.
Changed files are `world/cases.rs`, `tests/world_cases.rs` and this tracker.
This does not resolve reverse-direction operation admission against
anonymous legal staffing slots, cross-stage legal pool sharing, or personal
activity/pending/native-request occupancy. No named legal assignments or new
snapshot contract are inferred. G08-A1 remains open.

## Current continuation after `1b7f6c8`

The coordinator reconciled Claude Code's newer L4 corrections and O1/O2 work
instead of reapplying the old correction packet. Delegation now uses
`claude -p --model sonnet`; the CLI reported `claude-sonnet-5-5`, as requested
by the user. Sonnet constructs patches; the coordinator applies, reviews and
executes them. The user subsequently authorized publication to `origin/master`.
Initial fetch authentication attempts failed. The user supplied `.forgejo_token`
and clarified it is dotenv-formatted; parsing its token value allowed fetch and
non-force publication. No remote-only commits or incoming diff were present.
Remote `refs/heads/master` was independently confirmed via `ls-remote` as
`5dfe147366ead12b55c59bc28b61051cdfab6a31`. Credentials were used ephemerally,
not printed or persisted in Git configuration. The new legal correction was
not included in that publication.

Baseline `scripts/verify.sh`: **547 workspace and 517 core-only tests passed**,
plus formatting, strict Clippy and dependency audit. Evidence:
`/tmp/opencode/fde-o2-coordinator-baseline.log`.

Two bounded changes completed final verification and were committed as
`950f37e` and `76ca77a` (evidence recorded by `5dfe147`):

- **Conflict provenance:** a new regression observed **0 passed, 1 failed**:
  deleting conflict receipts allowed changing Justice's outcome while retaining
  the real operation/ledger evidence. World resolutions now record canonical
  typed audit markers in Justice history; ingress checks outcome, parties, tick,
  powers and actual operation references independently of the receipt collection.
  Valid receipt-stripped saves remain loadable. Markerless bootstrap/older saves,
  or coherent deletion/rewrite of both evidence stores, remain trusted legacy;
  this is consistency checking, not snapshot authentication. Duplicate/malformed
  markers reject. Red log: `/tmp/opencode/fde-conflict-erasure-red.log`.
- **Shared capabilities:** the user explicitly chose concurrent capacity shared
  per `(organization, capability)`, replacing the prior per-request ceiling.
  The observed state remains Known(n); assessment subtracts active commitments
  across templates, and ingress checks aggregate historical overlaps against the
  observation pinned at each operation's start. Later observations do not
  retroactively invalidate earlier operations. No rate/day units were invented.
  The regression observed **0 passed, 1 failed** (remaining capacity 2 instead
  of 0). The earlier test asserting no concurrent consumption was updated only
  after the user's explicit contract decision. Red log:
  `/tmp/opencode/fde-capability-shared-red.log`.

The 19 focused tests passed in `/tmp/opencode/fde-o2-corrections-expanded.log`.
Independent Sonnet 5.5 source review found no blocker in the constructed fixes:
`/tmp/opencode/fde-sonnet-o2-final-review.json`. Coordinator inspected the patch
and executed the regressions; the review itself ran no commands. Existing
same-tick cancellation ordering remains trusted. Mixed-template, cancellation
and later-lower-observation pool cases merit additional dedicated tests; they
are not claimed covered by the two new capability regressions.
The server interrupted the first full verification with SIGTERM; it is not
counted as a successful run. The resumed checksum-bound final run passed:
**551 workspace tests, 521 core-only tests and 19 selected release tests**, zero
failures. Formatting, strict Clippy and the dependency audit passed; all four
source/test checksums remained unchanged. Logs:
`/tmp/opencode/fde-o2-corrections-verified.log`,
`/tmp/opencode/fde-o2-corrections-release.log`, and
`/tmp/opencode/fde-o2-corrections.sha256`. No completed reviews or red runs
were repeated solely because of the restart.

Changed files: `world/conflicts.rs`, `world/operations.rs`,
`tests/world_strategic_conflicts.rs`, `tests/world_operations_capability.rs`,
and this tracker. G08-A1 remains open. Other review hypotheses (legal staff
occupancy, profile conflict-cost semantics, scenario capability naming and
canonical host commitment authority) are not claimed corrected or reproduced
by these two fixes. They require integrated acceptance review before G08 closes.

Code baseline: `7489b1b`; repository baseline: `ab7141b` on `master`.
Verified G08-L1 implementation commit: `462e0fe`.
Verified G08-L2 commits: `a779ea1` (exact scopes) and `4892231` (World integration).
Verified G08-L3 commits: `dafa2e5` (registry) and `b8bf57d` (World integration).
Verified G08-L4a implementation: `9d2db62` (governed internal groups).
Verified G08-L4b-1 implementation: `edeccc2` (World organizational split).
Verified G08-L4b-2 implementation: `5e8a745` (receipted native confirmation of split targets).
Verified G08-L4b-3 implementation: `77b27aa` (lifecycle consistency).
Verified G08-L4b-4 implementation: `0c0e318` (asset and contract-label moves in splits).
Verified G08-L4b-5 implementation: `c254afb` (suspended and case-linked office moves).
Verified G08-L4b-7 implementation: `a4823bd` (operating capacity returns on merge/dissolve).
Verified G08-L4b-6 implementation: `5d23827` (receipted internal-group departures).
Verified G08-L4b-8 implementation: `416d8ea` (World formation without minting).
Verified G08-L4b-9 implementation: `315769a` (explicit Denied/Downgraded split outcomes).
Verified G08-L4b-10 closure: composed L4 lifecycle and same-tick membership rows (see L4b-10 evidence below).
G08-L4 reaccepted after the R1–R8 and formation available-stock correction packet
(see "Correction packet final verification" below). G08 as a whole is not accepted.
Verified G08-L4b-11: `6e78d96` (recorded resource/infrastructure split denials).
Verified G08-O1a: `4ee547f` (operational configuration and read-only assessment).
Verified G08-O1b: `7892d55` (atomic costed operation execution with occupancy).
Verified G08-O1c: `240c086` (operation interruption and cross-store occupancy).
Verified G08-O1d: environment capability input for operations (see O1d evidence below).
Verified G08-O1d: `544afdd`.
G08-O1 is verified as a gate slice (O1a–O1d).
Verified G08-O2: strategic conflicts composed from real operations (see O2 evidence below). Integrated G08 acceptance remains open.
World snapshot schema at this historical checkpoint: **3**.
Publication through `3b06a8b` succeeded after the credential retry. The local
`origin/master` tracking ref still points to that commit; no new fetch or push
has been performed during the current review. Claude's 20 subsequent commits
through `4ac3910` are under independent review, not yet reaccepted by this
coordinator. Earlier blocked-publication notes below are historical.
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
- [x] G08-L3: canonical asset and real-contract references participate in World
  merge/dissolution with bootstrap/journal corroboration and complete Economy preservation.
- [x] G08-L4a: governed internal-group creation uses real members/support,
  preserves native/domain stores and retains validated historical receipts.
- [x] G08-L4b-1: governed Dynamic split moves selected real members, Economy
  accounts (owner history only) and offices into a core-only organization;
  InternalOnly records a denial, Fixed rejects; ingress re-derives receipts.
- [x] G08-L4b-2: host native confirmation of split targets is receipted,
  idempotent and the only way a split-created organization becomes native_confirmed.
- [x] G08-L4b-3: same-tick rejoin through merge, conserved operating capacity
  for split targets, and legal-order/native input-id symmetry.
- [x] G08-L4b-4: splits move selected canonical assets (with label closure) and
  contract labels; registry replay corroborates every split move at ingress.
- [x] G08-L4b-5: splits move suspended and case-linked offices with all holders;
  case-office resolution follows splits, findings apply in the target.
- [x] G08-L4b-7: merge/dissolve move operating capacity to the successor with
  journal witnesses; capacity is conserved across split and merge-back.
- [x] G08-L4b-6: plain internal-group members depart through splits with
  receipted departures; original group receipts are never rewritten.
- [x] G08-L4b-8: `World::form_organization` founds a Dynamic organization from a
  source split plus a charter; viability checked; nothing minted.
- [x] G08-L4b-9: opt-in `World::attempt_split` records Denied(FixedMode /
  InternalOnly / InsufficientSupport) or Downgraded(group) with cause.
- [x] G08-L4b-10: composed formation/confirmation/split/denial/merge/dissolve
  closure; repeated same-tick zero-length membership rows representable.

The rules-history and standalone registry items were recovered prerequisites.
L1–L3 now close case-office, legal-history/authority and canonical asset/contract
reference integration for merger and dissolution. This is **not full lifecycle
acceptance**: formation, splits/internal groups and operational/conflict-cost
composition remain open.
L4 (L4a + L4b-1..10) now closes formation, splits and internal groups; operational
and conflict-cost composition (G08-O1/O2) and integrated acceptance remain open.

## Remaining G08 plan

**Review fixes in progress after Claude's L4b implementation.** The review baseline
is `4ac3910`; changes since `3b06a8b` cover formation, splits and native/group
history. Three independent read-only reviews cover split/formation execution,
assets/offices/lifecycle preservation and native/group provenance. Coordinator
baseline `TMPDIR=/tmp/opencode bash scripts/verify.sh` passed **455 workspace
tests and 425 core-only tests**, formatting, strict Clippy and the core dependency
audit. Log: `/tmp/opencode/fde-claude-review-baseline.log`. Passing the baseline
does not by itself reaccept L4 closure. Independent review reproduced eight more
defects in addition to the formation availability gap; L4 reacceptance is held.
G08 remains open; G07/G17 remain blocked.

### Current continuation — formation availability correction

The coordinator reproduced the acknowledged L4b-8 ingress gap: a World holding
25 credits with 20 reserved rejects formation requiring 10 available credits,
but a plain split could be relabeled as a formation in its receipt, charter and
history and then loaded successfully. No ledger, ownership event, policy or
reservation was modified. This violates the execution-time available-stock
precondition, not an authenticity guarantee against a complete state rewrite.

Observed test-first failure:

```sh
cargo test -p fde-core --test world_formation formation_ingress_cannot_count_reserved_stock_as_available_support
```

**0 passed, 1 failed** at the snapshot rejection assertion. Log:
`/tmp/opencode/fde-review-formation-available-red.log`.

`world/split.rs` now reconstructs available stock for selected accounts from
canonical ledger operations through the receipt's exact ledger boundary, rather
than comparing `required_available` to totals across all four buckets. Settlement
and shipment loss do not debit available stock twice. New regressions reject
reserved/inaccessible-stock forgeries and retain a valid formation after a later
same-tick reservation consumes its currently available balance. No public API,
schema, source specifications or root manifests changed.

All 12 formation tests pass; full verification also passed in
`/tmp/opencode/fde-review-formation-verification.log` (**458 workspace, 428
core-only**). A subsequent real-Economy unit regression compares historical
available balances at every recorded boundary across initialization, production,
imports, reservations/releases/settlement, transfers/trade, accessibility changes
and shipment dispatch/arrival/cancellation/loss; it passes separately in
`/tmp/opencode/fde-review-available-ledger.log`. These counts predate the other
review corrections. Independent review of the
larger Claude implementation found the correction packet below; these checks are
not a final L4 acceptance or a claim that G08-O1/O2 are implemented.

### Current independent review correction packet

Read-only reviewers pinned reproductions to exported `4ac3910` trees, excluding
the coordinator's concurrent formation correction. Their passing suite counts
are scoped evidence, not whole-gate acceptance:

| Finding | Reproduction / required correction |
| --- | --- |
| R1 — historical board weights | A weighted member cannot merge back, and a retained split voter cannot later leave: old receipts compare weights to current ownership. Reconstruct operation-time weights. |
| R2 — split leader availability | A valid bootstrap-dead leader or a detention explicitly ordered before the split is accepted on ingress. Validate historical leader/member availability, not only authorizer/voters. |
| R3 — rejoined authorizer | Split, same-tick merge-back, then another split authorized by a returned member fails. Membership must follow the combined transformation timeline. |
| R4 — split maintenance stock | An ordinary split succeeds with all selected maintenance resources reserved despite `required_available`; formation rejects the same holdings. Enforce real spendable-resource preconditions for applied splits too. |
| R5 — group and unrelated incoming merge | A group created in a split target prevents an unrelated same-tick incoming merger. A later incoming membership event must not erase earlier actual membership. |
| R6 — historical group governing office | Group approval cannot resolve its original office through merge, office split and merge-back. Resolve the combined office timeline, retaining original audit keys. |
| R7 — explicit zero/null capacity downgrade | Explicit `0`/`null` witnesses are treated as absent legacy fields, discarding capacity provenance and allowing changed capacities. Preserve absence information and anchored conservation. |
| R8 — impossible original case key | A case associated at tick 5 can claim the split target created at tick 6 as its original office owner when its mirrored audit key is also changed. Validate association-time organization/office provenance. |

External baseline evidence:

- `/tmp/opencode/fde-split-independent-review/`: **25 passed, 6 failed** in
  the reproduction harness (23 original split tests plus controls/regressions).
  Original formation/capacity/outcome suites also passed separately.
- `/tmp/opencode/fde-review-native-groups/`: **4 passed, 2 failed** in the
  external harness; 62 unchanged focused repository tests passed separately.
- `/tmp/opencode/fde-l4-independent-review/`: **12 passed, 3 failed** in the
  capacity/legal harness; 143 scoped repository tests passed separately.

The coordinator reran all three pinned-baseline reproduction harnesses and
observed those failures directly. Logs:
`/tmp/opencode/fde-review-split-coordinator-red.log`,
`/tmp/opencode/fde-review-groups-coordinator-red.log` and
`/tmp/opencode/fde-review-provenance-coordinator-red.log`.

Exclusive correction ownership (maximum three workers):

- Split worker: `world/split.rs` and new `tests/world_split_review.rs`, retaining
  the coordinator's available-stock fix and its real-ledger replay unit test.
- Group worker: `world/groups.rs` and new `tests/world_group_lifecycle_review.rs`.
- Provenance worker: `world.rs`, `world/lifecycle.rs`, `world/cases.rs` and new
  `tests/world_lifecycle_provenance_review.rs`.
- Coordinator: existing `tests/world_formation.rs`, tracker, cross-worker contract
  decisions and independent final verification. No concurrent shared-file edits.

Native confirmation scoping/replay checks passed without a concrete new defect,
but a capability-name string does not prove negotiated Unknown/Unsupported
semantics. H02/H06 and G07/G17 are not accepted by this review. G08-O1/O2 remain
pending while these corrections are made.

R5/R6 correction submitted and coordinator-inspected: group membership uses the
shared combined transformation-phase resolver for members, authorizers and voters;
governing offices use the existing combined office-location timeline. The new
`tests/world_group_lifecycle_review.rs` observed **3 passed, 4 failed** before
implementation and now passes **8 tests**, including typed, canonical receipt
forgeries that substitute later-arriving people. Coordinator reran the new suite,
old group-ingress and internal-group suites: **31 passed, zero failures**. Log:
`/tmp/opencode/fde-review-groups-coordinator-green.log`. These two files are frozen;
the shared resolver and the other correction packets still require final review.

### Correction packet final verification

Continuation after the coordinator session stopped (last edit 11:53, idle since).
The working tree held all packets: split (R1–R4, `world/split.rs`,
`tests/world_split_review.rs`, 12), groups (R5/R6, `world/groups.rs`,
`tests/world_group_lifecycle_review.rs`, 8), provenance (R7/R8, `world.rs`,
`world/lifecycle.rs`, `world/cases.rs`, `tests/world_lifecycle_provenance_review.rs`,
10) and the formation available-stock replay (`tests/world_formation.rs`, 12;
`tests/world_split_offices.rs`, 9). Red evidence for each finding is in the
coordinator logs listed above and `/tmp/opencode/fde-lifecycle-provenance-review-red.log`.

The first full verify failed only on rustfmt for `tests/world_formation.rs`
(formatting only). After formatting: `TMPDIR=/tmp/opencode bash scripts/verify.sh`
exit 0, **950 tests passed, zero failures**, strict Clippy and the core dependency
audit. Log: `/tmp/opencode/fde-review-packet-claude-verify.log`.

Two independent read-only reviews (split/formation availability; provenance and
groups) both ACCEPT with no BLOCKER or SHOULD-FIX. The real-Economy unit regression
matches replayed available balances at every ledger boundary. Recorded notes:

- R4 measures `required_available` on the moved accounts only (as formation does),
  while merge measures source plus successor; a plain split moving a thin account
  is rejected even from a rich source.
- `attempt_split` with insufficient available maintenance stock returned
  `Err(InvalidConfiguration)` rather than recording a denial; closed by L4b-11.
- Snapshots saved by the unpublished `4ac3910` code are not all loadable: legacy
  merge entries re-serialized with explicit `0`/`null` capacity witnesses, and
  applied plain splits of reserved-only maintenance stock, are now rejected. No
  migration is provided; those commits were never published.
- A modern merge entry with both capacity fields deleted and capacities restored
  by hand passes as legacy when no earlier anchor exists (trusted legacy path;
  needs a schema-version gate to close). Legacy status witnesses without
  `existing_split_receipts` read as before same-tick splits.
- `member_at_transformation_phase` is polynomial (timeline rebuilt per call);
  30 same-tick split/merge cycles round-trip in 62 ms (debug). Available-stock
  replay scans the ledger per receipt when `required_available` is non-empty.

| ID | Status | Work and required proof |
| --- | --- | --- |
| G08-L1 | Verified slice | Original case-office keys retained through merge/dissolution chains; suspended, guilty-ended and restored history, post-transfer guilt/innocence/appeal, scoped restoration, rollback and JSON ingress covered. See evidence below. |
| G08-L2 | Verified slice | Paid history survives novation; exact explicit successor scope, same-tick phase witnesses, rollback, ingress and bounded v1 migration verified. See final evidence below. |
| G08-L3 | Verified slice | World canonical references, independent label namespaces, complete Economy preservation, same-tick chained transfers, collisions, validated ingress and bounded schema-v3 migration verified. See final evidence below. |
| G08-L4 | Verified slice | L4a + L4b-1..10 with correction packet R1–R8 and formation available-stock replay, regression-first and independently reviewed. G08 itself is not accepted. |
| G08-L4a | Verified slice | Atomic, governed internal groups with canonical eligibility/support, parent preservation, historical availability and independent status/rules/lifecycle phase witnesses. |
| G08-L4b | Verified slice | Correction packet R1–R8 applied and verified. No invented native faction materialization; full G08 remains open. |
| G08-L4b-1 | Verified slice | Governed Dynamic split of members, owner-only account remaps and offices; InternalOnly denial receipts; historical support/authorizer/ballot ingress checks. Assets/contracts, formation and native confirmation remain open. |
| G08-L4b-2 | Verified slice | Receipted Pending/Rejected/Confirmed native confirmation of split targets; idempotent input identity; biconditional `native_confirmed` ⇔ applied receipt at ingress. |
| G08-L4b-3 | Verified slice | Same-tick rejoin rows, conserved split-target operating capacity with ingress chain, legal/native input-id symmetry. |
| G08-L4b-4 | Verified slice | Selected asset/label-closure and contract-label moves in splits; combined bindings atomic; binding-referenced accounts move only with all their bindings; split-aware registry replay. |
| G08-L4b-5 | Verified slice | Suspended/case-linked office moves; split-aware case-office resolution; every titular/acting/temporary holder must move. |
| G08-L4b-7 | Verified slice | Capacity returns on merge/dissolve; `moved_capacity` and `successor_capacity_before` journal witnesses; legacy only when both are absent. Relation ingress is a recorded non-claim. |
| G08-L4b-6 | Verified slice | Receipted plain-member group departures; group leader/authorizer/voters still block; groups cannot be emptied; legacy witnesses derived. |
| G08-L4b-8 | Verified slice | Formation from an existing organization; `FormationEvidence`; `formed_from` marker; capacity and required-available viability. Formation from scratch is a recorded non-claim. |
| G08-L4b-9 | Verified slice | Opt-in `attempt_split` with `DowngradeGroup`; recorded denial causes and downgrade to an L4a internal group; existing entry points unchanged. |
| G08-L4b-11 | Verified slice | `attempt_split` records Denied(InsufficientCapacity / InsufficientResources); `requested_capacity` witness derived for legacy receipts; refusal accounts must have been source-owned. |
| G08-L4b-10 | Verified slice | Composed I06 closure test in one World with tamper checks; membership row key includes `left`, identical zero-length rows may repeat. |
| G08-O1 | Verified slice | Execute operational actions using actual local accounts and eligible personnel, authority, vehicle/facility/schedule bottlenecks. Assessment must not spend resources; successful execution must pay actual costs. |
| G08-O1a | Verified slice | Versioned operational configuration (templates, asset roles, schedule slots) and pure `assess_operation` with per-bottleneck limits. Execution not yet implemented. |
| G08-O1b | Verified slice | `execute_operation` revalidates selection and capacity, pays count × per-operation costs from available stock through ledger-linked WORLD receipts, idempotent input, occupancy of people/assets/slots until `ends_at`. |
| G08-O1c | Verified slice | Death/detention of a participant and merge/dissolve/split touching the operation interrupt it in the same transaction (first cause wins, no refund); `cancel_operation`; occupied people cannot start/resume actions or travel; travelling/pending people are not idle personnel. |
| G08-O1d | Verified slice | `CapabilityObservation` host inputs (idempotent, versioned, expiring); templates may require capabilities; Missing/Unknown/Unsupported/TemporarilyUnavailable/Stale/Known(0) stay distinct; receipts pin the observation used. |
| G08-O2 | Verified slice | World opens/resolves strategic conflicts; each party's power is the count of an operation it really executes through the O1b path (costs from its own accounts, occupancy, authority, capabilities); armed conflicts need required capabilities; atomic rollback; idempotent replay. |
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

- L2 introduced **schema v2** (L3 subsequently advances it to v3). Unambiguous v1 legal history with no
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
- At L2 acceptance, L3 canonical asset/contract integration, L4 transformations and
  O1/O2 operational composition remained open. G08 was not accepted.
- Verified implementation is committed locally as `a779ea1` and `4892231`;
  the latter records the schema-v2 breaking change explicitly. No push was
  requested or performed.

### G08-L3 reconnaissance (read-only)

At reconnaissance, `AssetRegistry::Binding` required both a canonical asset and a real
contract. It cannot represent independent asset-only or contract-only label
bindings, while institutional asset/contract labels live in separate namespaces.
L3 needed to settle that explicit reference representation before World integration;
labels must never be parsed into canonical IDs. World then had no registry field
and deliberately refused source labels during lifecycle operations.

Suggested disjoint ownership after L2 freezes: standalone reference model and
asset tests; World registry persistence/validation plus lifecycle integration;
new composed asset/lifecycle regressions. Preserve account IDs and compare the
complete economy state, allowing only authorized ownership/history changes:
reservations, cargo, escrow, real contracts and liabilities must survive. Reject
unmapped labels, stale references and successor collisions atomically. No L3
implementation or acceptance is claimed by this reconnaissance.

### G08-L3 implementation packet

- Add independent asset-label and real-contract-label collections in
  `AssetRegistry`. Category namespaces remain separate; original combined
  `Binding` checks and its 16 regressions remain unchanged.
- Bootstrap World with an explicitly supplied registry; existing `World::new`
  uses an empty registry and cannot silently accept unresolved labels. Active
  institutional label sets must exactly match their canonical category bindings.
- Transfer all source-owned canonical assets, including unlabeled assets, and
  contract-only bindings within the existing account/institution transaction.
  Reject same-category successor collisions; never parse a label into an ID.
- Preserve the complete Economy except authorized account ownership/history
  changes. Journal corroboration must validate same-tick chained asset transfers
  and retained historical references on snapshot ingress.
- Registry worker owns `assets.rs` and new `tests/asset_labels.rs`; World worker
  owns `world.rs`, `world/lifecycle.rs` and new `world/assets.rs`; test worker owns
  only new `tests/world_lifecycle_assets.rs`. Root manifests, original specs,
  `AGENTS.md` and `IMPLEMENTATION.md` are not assigned for editing.
- Snapshot schema evolution must retain unambiguous old label-free Worlds and
  existing L2 legal migration, while rejecting unresolved legacy labels rather
  than inventing canonical IDs. No L3 behavior has yet been accepted.

Observed pre-implementation evidence:

- `cargo test -p fde-core --test world_lifecycle_assets -- --nocapture`:
  **0 passed, 1 failed**, merge returned `InvalidBinding`. The baseline fixture
  can carry institutional labels but the existing World API cannot attach their
  canonical registry. The expanded fixture will supply explicit real references.
  Logs: `/tmp/opencode/fde-l3-world-red.log` and coordinator rerun
  `/tmp/opencode/fde-l3-world-coordinator-red.log`.
- Coordinator `cargo test -p fde-core --test world_asset_migration`:
  **0 passed, 2 failed**. Legacy label strings were accepted without canonical
  references; schema-v2 legal history needs an explicit upgrade to schema v3.
  Log: `/tmp/opencode/fde-l3-migration-red.log`.

World implementation is now authorized in its assigned files. Its immutable
bootstrap registry plus lifecycle transfer witnesses will corroborate the final
registry, including retained pre-World ownership history, without claiming
authentication of entirely rewritten serialized input. Schema v3 migration may
supply an empty registry only for unambiguous legacy label-free snapshots.
Coordinator additionally owns `tests/world_asset_migration.rs`; no worker may
edit that file or weaken its preservation assertions.

Registry submission and coordinator checks:

- Registry test-first API run failed to compile with missing symbols before
  implementation (`/tmp/opencode/fde-l3-registry-red.log`). Ten new registry
  tests and all 16 unchanged original asset tests subsequently passed.
- Coordinator review found combined bindings incorrectly occupying both new
  namespaces. Two new coordinator tests in `tests/asset_reference_namespaces.rs`
  failed with `Duplicate` after correcting a nontransferable-resource fixture;
  the earlier fixture error is not behavioral red evidence. The registry now
  checks combined, asset-label and contract-label collisions separately, allowing
  optional combined constraints to coexist with explicit label mappings.
  Behavioral red log: `/tmp/opencode/fde-l3-namespaces-red.log`.
- Coordinator rerun passed **48 tests** across original assets, new labels,
  namespace coexistence, schema migration and existing legal lifecycle tests.
  Log: `/tmp/opencode/fde-l3-registry-and-migration.log`.
- The schema-v3 bump initially failed three old legal migration assertions that
  hardcoded output version 2. Those assertions now require
  `World::SCHEMA_VERSION`, preserving all original history/receipt checks;
  the new schema migration test independently requires version 3.
- A current-schema field-erasure regression passes: both registry fields are
  mandatory for v3, even when empty. V2 legal history upgrades without changing
  the Justice or Economy state; unresolved legacy labels are rejected.

Registry edit ownership is released. Its worker is independently reviewing the
World integration; composed tests and World implementation remain in progress.

World's initial submission implements schema v3, immutable bootstrap registry
replay and journal transfer witnesses. Eight initial composed tests passed, but
the test worker explicitly identified missing in-transit cargo, arrears and paid
receipt evidence. Those gaps and same-tick merge/dissolution coverage remain
required before accepting L3; the earlier eight tests are not full acceptance.

Coordinator added `legacy_transferred_label_history_requires_explicit_recovery`
and observed **0 passed, 1 failed**: an old snapshot with cleared current labels
but retained `asset_transferred:` history was accepted with an empty registry.
The migration must reject such unrecoverable history rather than invent IDs.
Log: `/tmp/opencode/fde-l3-legacy-history-red.log`. World source ownership is
temporarily reassigned for this migration correction; independent review is
read-only and the test worker continues only in its assigned test file.

The migration correction passed coordinator tests. Five migration/provenance
tests now cover v2 legal evidence preservation, current-schema field presence,
unresolved current and historical labels, imported pre-World ownership history,
nonempty downgrade rejection, and isolated registry erasure/redirection/location
tampering with the bootstrap unchanged. Each mutated registry is first checked
as contextually valid in isolation; World must still reject its inconsistency.
Log: `/tmp/opencode/fde-l3-migration-green.log`.

Registry changes are locally committed as `dafa2e5`, after coordinator reran all
28 original/new registry and namespace tests and library Clippy. This is a
verified prerequisite, not acceptance of World integration or G08. Independent
World review found no concrete production defect and recommends acceptance
conditional on the outstanding composed cargo/arrears/receipt tests and final
coordinator verification. The original L2 external forgery harness still reports
`REJECTED: InvalidLegalOrder` with the current source
(`/tmp/opencode/fde-l3-l2-external-regression.log`). Nothing has been pushed.

The expanded composed suite now has 11 passing tests, including an explicitly
nonempty in-transit shipment, reserved remote-payment escrow, active arrears,
and a real paid investigation receipt before same-tick merge then dissolution.
The expected result is a complete Economy clone changed only by the two exact
ownership remaps; the original receipt and ledger entry remain identical.

An early workspace run stopped at **8 failing status tests** because their shared
fixture still used an unresolved `headquarters` label with `World::new`.
Coordinator upgraded that fixture to `new_with_assets` with a declared canonical
headquarters and explicit asset-label binding. All original assertions remain;
detention now additionally asserts the complete canonical registry is unchanged.
Coordinator rerun passed all 11 composed tests and all 8 status tests.
Logs: `/tmp/opencode/fde-l3-workspace-integration.log` (failure) and
`/tmp/opencode/fde-l3-composed-final.log` (passing focused rerun).

A final pure labeled-asset-only World regression was added separately from
unlabeled assets and contract-only organizations. The composed suite now has
12 tests. Independent coverage audit also requested exact escrow-reservation
linkage and original contract-label identities; the final test follows the
shipment's reservation ID and verifies account/resource/quantity/purpose/contract,
then compares complete label-to-ContractId mappings allowing only the owner to
change. All 12 tests pass with those stronger assertions.

### G08-L3 coordinator acceptance evidence

Independent World production review found no concrete blocker. Its conditional
coverage requirements were completed and independently audited, then coordinator
verification passed on frozen files. SHA-256 checks before and after verification
confirmed that no worker changed the verified source/test files during the run.

Changed files:

- `crates/fde-core/src/assets.rs`: independent asset/contract bindings, isolated
  namespace validation, additive legacy defaults and atomic organization remaps.
- `crates/fde-core/src/world.rs`: private registry/bootstrap ownership, explicit
  constructor, read-only inspection and schema-v3 migration/ingress dispatch.
- `crates/fde-core/src/world/assets.rs`: contextual reference checks, bootstrap
  replay through lifecycle witnesses, label equality and dissolved-owner checks.
- `crates/fde-core/src/world/lifecycle.rs`: registry/account/institution transfer
  transaction and captured source asset IDs plus category bindings.
- `crates/fde-core/tests/asset_labels.rs`: 10 new registry regressions.
- `crates/fde-core/tests/asset_reference_namespaces.rs`: 2 coordinator regressions.
- `crates/fde-core/tests/world_asset_migration.rs`: 5 coordinator migration and
  provenance tests, including contextually valid isolated registry mutations.
- `crates/fde-core/tests/world_lifecycle_assets.rs`: 12 composed lifecycle tests.
- `crates/fde-core/tests/world_legal_lifecycle.rs`: 3 output-version assertions
  updated to require the current schema; historical evidence assertions unchanged.
- `crates/fde-core/tests/world_status.rs`: canonical headquarters fixture and
  additional whole-registry preservation assertion; all original checks retained.
- `docs/progress/plan.md`: current status, evidence, decisions and next work.

Final coordinator commands:

```sh
bash scripts/verify.sh
cargo test -p fde-core --release --test assets --test asset_labels --test asset_reference_namespaces --test world_asset_migration --test world_lifecycle_assets --test world_lifecycle_merge --test world_legal_lifecycle --test world_status
git diff --check
```

Observed: **315 workspace tests, 285 core-only tests and 83 selected release
tests passed, zero failures**. Formatting, strict workspace/all-target Clippy and
the transitive core dependency audit passed in the same verification run. The
16 original standalone asset tests are unchanged and passing. Original specs,
`AGENTS.md`, `IMPLEMENTATION.md`, dependency manifests and lockfile are unchanged.

Logs: `/tmp/opencode/fde-l3-final-verification.log`,
`/tmp/opencode/fde-l3-release-verification.log`,
`/tmp/opencode/fde-l3-world-assets-final.log` and
`/tmp/opencode/fde-l3-l2-external-regression.log`. File checksums are recorded in
`/tmp/opencode/fde-l3-verified-files.sha256`; those temporary files are evidence,
not versioned deliverables.

Decisions and known limits:

- World snapshots now use **schema v3**. Existing label-free v2 legal history
  upgrades without rewriting Justice or Economy data. Existing unambiguous v1
  legal migration is retained. Unresolved legacy labels, institutional label
  transfer markers or nonempty registry metadata require explicit recovery;
  canonical IDs are never inferred from label text.
- Current-schema registry and bootstrap fields are mandatory, even if empty.
  An explicitly supplied bootstrap may contain valid pre-World ownership history.
- Asset-label and contract-label namespaces are separate. Combined bindings
  retain their original own namespace and ownership checks as optional additional
  constraints. Same-category successor collisions reject atomically, even when
  the canonical contract is the same.
- All source assets move, including unlabeled assets. Contract-only and labeled
  asset-only organizations work without inventing the missing category. Account
  IDs, locations, reservations, shipment cargo/escrow, real contracts/arrears,
  legal receipts and original ledger entries remain unchanged by novation except
  authorized ownership and appended ownership-history records.
- There is no arbitrary runtime registry replacement/declaration API. The
  bootstrap witness plus lifecycle replay covers the agreed mutation boundary;
  later asset creation or other transformations need explicit validated APIs.
- Provenance checking establishes internal consistency, not authentication of a
  coherently rewritten entire snapshot. Host trust and replay/input-log integrity
  remain outside this bounded L3 slice.
- **Next: G08-L4** formation, splits and internal groups with real domain stores
  and capability policies. G08-O1/O2 and integrated acceptance remain open;
  G08 is not accepted and G07/G17 remain blocked. No push was requested/performed.
- Verified L3 implementation is committed locally as `dafa2e5` and `b8bf57d`;
  the latter explicitly records the schema-v3 breaking change.

### G08-L4a packet — internal groups, not full L4

Read-only reconnaissance found that full formation/split needs selected account,
asset/contract and office transfers, with independent legal phase semantics:
splitting must not revoke all source powers as a dissolution does. Those remaining
L4 requirements are not accepted or silently deferred by implementing groups.

Agreed first slice:

- World derives leader support/eligibility from canonical people and the existing
  lifecycle support threshold, and requires real parent governance approval.
- Fixed parents reject groups. Active internal-only/dynamic parents may create
  groups without creating organizations, changing membership/native projection,
  transferring resources, or granting legal authority.
- Leader must be a live, free selected parent member. Selected members are ordered,
  unique, nonempty, live active parent members. A detained non-leader can retain
  group membership; membership does not grant operational authority.
- Group creation is transactional, with typed receipts in institutional/group
  histories and validated correspondence. Existing bootstrap groups remain valid.
- Lifecycle entries capture pre-transformation group IDs so same-tick receipt
  phases can be corroborated independently of mirrored audit claims.
- Production worker owns only new `world/groups.rs`; test worker owns only new
  `tests/world_internal_groups.rs`; reviewer is read-only. Coordinator owns root
  wiring, lifecycle phase hooks, adversarial regressions and acceptance.
- Production remains blocked until coordinator observes the approved missing-API
  tests fail. No native formation/materialization API is implemented by this slice.

L4a observed evidence and corrections:

- Coordinator `cargo test -p fde-core --test world_internal_groups` failed with
  the missing approved request type/method (3 compiler diagnostics), before
  production authorization. Log: `/tmp/opencode/fde-l4a-coordinator-red.log`.
- Root wiring and lifecycle group-ID phase witnesses are coordinator-owned;
  production is restricted to new `world/groups.rs`. Receipts include the exact
  authorization request as well as its result, retaining actor/ballot identity.
- Initial test expectations were corrected from the source contract: neutral
  reputation maps to support 50, and successful creation appends the existing
  institutional marker plus the explicitly required World receipt marker.
- Coordinator ingress regression rejected accepting a raw `member_left:` string
  as proof of a World membership departure. Observed **4 passed, 1 failed** before
  correction; World-created groups now require exact receipt/current membership
  until a validated leave/split protocol exists. Markerless bootstrap groups
  remain compatible. Log: `/tmp/opencode/fde-l4a-group-invariants-red.log`.
- Another targeted ingress test changed only `created:0` to `created:999` while
  retaining the exact World receipt and observed **0 passed, 1 failed**. The
  creation-history timestamp must agree with the receipt rather than merely have
  matching receipt copies. Log: `/tmp/opencode/fde-l4a-group-history-red.log`.

L4a is not yet accepted. Full L4 formation/split and native materialization
capability/confirmation remain open regardless of these focused test results.

Independent review held L4a for receipt ingress invariants and historical policy
provenance. Coordinator corrected an adversarial-test flaw: rewriting a receipt
as a generic JSON map changed canonical field order, so prior rejection could be
format-only. The tests now deserialize and reserialize the typed receipt before
mutating both audit copies. The corrected run observed **0 passed, 1 failed**,
accepting invalid leader, unknown/foreign authorizer, noncanonical name,
unsupported threshold and empty decision reason. Log:
`/tmp/opencode/fde-l4a-canonical-receipt-red.log`. Earlier format-only rejections
are not acceptance evidence for those semantic checks.

The agreed correction captures `rules_revision` in each receipt and compares its
support threshold to the immutable rules snapshot. Rules snapshots also capture
existing group IDs, with prior/next revision bounds, so a same-tick policy change
cannot retroactively reattribute group creation to another threshold. Coordinator
owns `world/rules.rs`; a format-only worker assignment may change whitespace but
not its behavior or the coordinator's ingress assertions. Old markerless groups
and omitted legacy watermark fields must remain valid without invented receipts.

Further coordinator verification:

- Missing witnesses with World-authored receipts were initially accepted:
  **0 passed, 1 failed**, `/tmp/opencode/fde-l4a-missing-witness-red.log`.
  Presence-aware ingress now rejects that case. Markerless legacy groups seed
  their known bootstrap IDs in missing witness sets, without fabricated receipts.
- A first full workspace run exposed **3 failing action roundtrips**: generic
  Serde flattening lost numeric actor-map-key decoding in rules snapshots. A
  typed rules-snapshot wire fixed this; all 13 action tests pass again without
  assertion changes. Logs: `/tmp/opencode/fde-l4a-workspace-red.log` (early
  failed run) and `/tmp/opencode/fde-l4a-actions-regression.log` (focused pass).
- A wire regression separately verifies duplicate keys and null witness values
  remain rejected, rather than weakening parsing while inspecting field presence.
- Final review required actual creation-time life/custody checks. A raw death-field
  mutation was initially invalid as an Individual and was not counted as semantic
  evidence. Replacing the person with a valid `Individual::die(0)` result produced
  **0 passed, 1 failed**: a bootstrap-dead selected member was accepted. Log:
  `/tmp/opencode/fde-l4a-dead-member-red.log`.
- Status observations now retain pre-observation group IDs. Historical availability
  is reconstructed from status changes and those witnesses, preserving groups
  whose members/leaders die or are detained later, including at the same tick.
  Legacy omitted status witnesses are accepted only without World-authored receipts.
- World currently has no people-reputation mutation API. Within this boundary,
  recorded support must equal the actual immutable reputation-derived score,
  not any earlier score appearing in bootstrap history. Future World reputation
  mutation must add its own operation-time provenance before relaxing that check.

Coordinator's 11 ingress regressions now pass, including canonical paired-marker
forgeries, status witness erasure/redirection, valid same-tick later death and
legacy bootstrap continuation. Log: `/tmp/opencode/fde-l4a-status-witness-review.log`.
Independent final review and full verification remain pending.

### G08-L4a coordinator acceptance evidence

Independent final source review found no remaining production blocker. Its final
condition concerned a test that edited life/custody fields directly while claiming
a later status change. Coordinator replaced those raw edits with real
`World::apply_status` operations at the same tick, retained every membership check,
and added whole-World roundtrip equality. This is consistent with the new witness
contract rather than weakening it. The early failing run is preserved at
`/tmp/opencode/fde-l4a-history-fixture-red.log`; all corrected tests pass.

Changed files:

- `crates/fde-core/src/world/groups.rs`: public World request/receipt and atomic
  creation; canonical mirrored audit records, historical membership/availability,
  actual governance, exact support, and rule/status/lifecycle provenance checks.
- `crates/fde-core/src/world.rs`: module/exports, validation hook, presence-aware
  ingress and explicit legacy bootstrap witness preparation.
- `crates/fde-core/src/world/legal.rs`: pre-observation group-ID witnesses and
  historical life/custody reconstruction without retroactively rejecting actors
  who become unavailable later.
- `crates/fde-core/src/world/lifecycle.rs`: pre-transform group IDs and phase bounds.
- `crates/fde-core/src/world/rules.rs`: rules revision group-ID witnesses and typed
  wire decoding that preserves numeric actor-map keys and duplicate/null rejection.
- `crates/fde-core/tests/world_internal_groups.rs`: 12 new composed group tests.
- `crates/fde-core/tests/world_group_ingress.rs`: 11 coordinator ingress regressions.
- `crates/fde-core/tests/world_group_availability.rs`: 6 availability/support tests;
  initial targeted run observed 4 failures and 2 passes before correction.
- `crates/fde-core/tests/world_group_wire.rs`: numeric-wire safety regression for
  duplicate/null rejection; existing action roundtrips cover nonempty actor maps.
- `crates/fde-core/tests/world_legal_lifecycle.rs`: legacy fixture explicitly omits
  the new group watermark so the real legacy default path is tested.
- `docs/progress/plan.md`: acceptance, next work and the blocked push.

Final coordinator verification:

```sh
bash scripts/verify.sh
cargo test -p fde-core --release --test world_group_availability --test world_group_ingress --test world_group_wire --test world_internal_groups --test world_status --test world_lifecycle_merge --test world_legal_lifecycle --test world_rules_history --test world_actions
git diff --check
```

Observed **345 workspace tests, 315 core-only tests and 92 selected release tests
passed, zero failures**. Formatting, strict workspace/all-target Clippy and the
transitive core dependency audit passed. Source/test checksums remained unchanged
through final verification. An initial summary calculation expected 102 release
tests in error; the actual log contains 92 passing tests and that corrected total
is used here. Protected specs, root manifests/lockfile, `AGENTS.md` and
`IMPLEMENTATION.md` were not changed.

Logs: `/tmp/opencode/fde-l4a-final-verification.log`,
`/tmp/opencode/fde-l4a-release-verification.log`,
`/tmp/opencode/fde-l4a-availability-red.log`,
`/tmp/opencode/fde-l4a-availability-final-check.log`,
`/tmp/opencode/fde-l4a-ingress-corrections.log` and
`/tmp/opencode/fde-l4a-verified-files.sha256`.

Decisions and known limits:

- World schema remains **3**: the extension is additive, and markerless legacy
  groups load without invented World receipts. Missing old witness fields seed
  the known bootstrap IDs; World-authored receipts require explicit witnesses.
- Rust callers constructing public `RulesSnapshot` or `LifecycleJournalEntry`
  literals must supply the new group-ID witness fields; the implementation
  commit records this source-level breaking change explicitly.
- Group IDs are globally unique and not deleted/reused by this World API.
  Native affiliation, hostility, organization identity, offices, stocks, canonical
  assets/contracts and legal powers are not changed by joining an internal group.
- Fixed/dissolved parents reject creation. Active internal-only/dynamic parents
  use actual governance approval, canonical ordered living membership and derived
  support. Detained nonleaders may belong; the leader and governance actors/voters
  must have been alive/free at creation. Historical receipts survive later status
  changes, including same-tick death or custody.
- Current World people-reputation data is immutable after bootstrap. Supporting
  a future reputation-mutating World operation requires explicit historical
  support provenance, not accepting arbitrary earlier bootstrap scores.
- This is internal consistency checking, not authentication of a coherently
  rewritten complete snapshot or a substitute for the G07 ordered input log.
- **Full L4 remains open.** Next implement selected formation/split transfers,
  acting/titular office consistency, exact original case/rule/account history,
  partial asset/contract remaps, resource/capacity preconditions and native
  capability/individual confirmation. Membership departures need their own
  validated protocol; raw history strings are not authorization.
- G08-O1/O2 and integrated acceptance remain pending; G08 is not accepted and
  G07/G17 remain blocked. The requested push to `origin/master` through `19e6b70`
  has not occurred because the configured token returns HTTP 401. New L4a work
  also remains local; no force-push or credential persistence was performed.
- L4a implementation is committed locally as `9d2db62`. Next is G08-L4b, not
  gate acceptance or operational/conflict-cost completion.

### G08-L4b-1 packet and coordinator acceptance evidence

Read-only recon (Sonnet) found `Institutions::split` moved only institutional
mirrors: no Economy accounts, People membership, journal or ingress. The
lifecycle journal assumes merge/dissolve-only replay, so splits use a separate
`split_receipts` store. Coordinator contract: new public
`OrganizationSplitRequest`, `SplitReceipt`, `SplitOutcome`, `SplitDenial`,
`World::split_organization` and `World::split_receipts`. Workers: test worker
owned only `tests/world_split.rs`; production worker owned new `world/split.rs`
plus assigned minimal wiring and strictly additive validator extensions;
independent reviewer read-only.

Observed red evidence:

- Missing approved API: `cargo test -p fde-core --test world_split` failed with
  17 compiler diagnostics (E0432 imports, E0599 methods) only.
  Log: `/tmp/opencode/fde-l4b1-coordinator-red.log`.
- Independent review held the first implementation: ingress accepted a forged
  receipt support of 100 (actual 50) and a forged authorizer (Hierarchical was
  unconditionally allowed; no historical availability). Regression run observed
  **20 passed, 3 failed** before correction. Log:
  `/tmp/opencode/fde-l4b1-review-red.log`. The positive control for later
  same-tick/later-tick death/detention already passed.
- Coordinator made lint-only test edits (`type` aliases and
  `slice::from_ref`) before review; no assertion changed.

Changed files:

- `crates/fde-core/src/world/split.rs` (new): request/receipt types, atomic split,
  InternalOnly denial receipts, ingress cross-checks against organization history,
  membership rows, `world_split` ownership events, re-derived moved resources,
  rules/ledger windows, exact derived support and historical governance
  (available actor/voters, governing-office holder, ballots, recorded moved board
  weights).
- `crates/fde-core/src/world.rs`: module/exports, `split_receipts` store with
  `#[serde(default)]` wire and validation hook. Schema remains **3**.
- `crates/fde-core/src/world/legal.rs`: additive status split-count witness
  (`existing_split_receipts`, legacy default) ordering same-tick status versus split.
- `crates/fde-core/src/world/lifecycle.rs`: office replay/chain follows split moves;
  behavior identical without splits (reviewed).
- `crates/fde-core/src/world/assets.rs`: owner unwind/replay interleaves split
  ownership changes; stricter, not relaxed.
- `crates/fde-core/src/world/cases.rs`: two read-only accessors.
- `crates/fde-core/tests/world_split.rs`: 23 composed split tests.

Final coordinator verification:

```sh
TMPDIR=/tmp/opencode bash scripts/verify.sh
git diff --check
```

Observed exit 0: **368 workspace tests and 338 core-only tests passed (706 in the
log), zero failures**; formatting, strict Clippy and the core dependency audit
passed. Test checksum stayed `a11295dc…` through final verification. Log:
`/tmp/opencode/fde-l4b1-final-verification.log`.

Decisions and known limits:

- Fixed or dissolved sources reject without a record. InternalOnly records a
  `Denied(InternalOnly)` receipt only after World-level prechecks; it creates no
  organization and moves nothing. Dynamic targets are core-only:
  `native_confirmed == false`, `native_projection_pending == true`.
- Accounts change owner only (`world_split` cause, shared tick/ledger boundary);
  balances and ledgers are untouched. Accounts referenced by rules/action
  bindings, actor wallets, legal/case-cost or asset bindings are rejected.
  Reservations and shipments are account-keyed; escrow pairing is enforced by Economy.
- Source keeps identity, governance, unselected offices and all legal authority.
  Offices with suspended assignments, case links or unselected active holders,
  and members in World group receipts, are rejected (deferred, not silently moved).
- Same-tick merge of a split target back into its source fails in
  `Institutions::merge` (duplicate `(person, joined)` membership row). It is
  pre-existing and Err-only with full rollback; tracked for L4b-2.
- Missing status split witnesses default to zero (fail-closed for availability),
  not presence-aware rejection as for group receipts. A member joining at
  exactly the split tick is not phase-ordered. Consistent rewriting of a whole
  snapshot remains outside internal-consistency checks (G07 input log).
- Full L4/L4b remain open; G08 is not accepted and G07/G17 remain blocked.
  No push was requested for this slice.

### G08-L4b-2 packet and coordinator acceptance evidence

Recon (Sonnet, read-only) found split targets stayed permanently unconfirmed and
the only path to `native_confirmed` was the unreceipted
`Institutions::confirm_native_projection`, so a forged `native_confirmed: true`
loaded. Coordinator chose native confirmation alone; the riskier same-tick
merge-back fix was split out to L4b-3. Contract: `NativeConfirmationInput`,
`NativeConfirmationReceipt`, `World::record_native_confirmation`,
`World::native_confirmations`. Identical resend is checked first and returns the
stored receipt; same id with a different payload is `ConflictingInput`.

Observed red: `cargo test -p fde-core --test world_native_confirmation` failed
with 26 missing-API diagnostics only (E0432/E0599). Log:
`/tmp/opencode/fde-l4b2-coordinator-red.log`. Production passed the locked
12 tests without test edits.

Independent review accepted with no blocker. Its scratch experiments confirmed
rejection of observed_at before the split, rules-revision forgeries, witness
underflow, receipts claiming to follow a dissolution, and chained-split targets
flagged without a receipt; no other code path sets `native_confirmed`. Two
coverage regressions were then ported (passing, behavior already correct).

Changed files:

- `crates/fde-core/src/world/native.rs` (new): input/receipt types, recording,
  ingress validation (contiguous sequences, unique ids disjoint from legal-order
  inputs, split/target resolution, tick/rules/lifecycle/split witness windows,
  no receipt after dissolution, at most one applied receipt, biconditional flag).
- `crates/fde-core/src/world.rs`: additive module/exports, `native_confirmations`
  store with `#[serde(default)]` wire and validation hook. Schema remains **3**.
- `crates/fde-core/tests/world_native_confirmation.rs`: 14 tests.

Final coordinator verification:

```sh
TMPDIR=/tmp/opencode bash scripts/verify.sh
git diff --check
```

Observed exit 0: **734 tests passed in the log (workspace plus core-only), zero
failures**; formatting, strict Clippy and the dependency audit passed. Log:
`/tmp/opencode/fde-l4b2-final-verification.log`.

Decisions and known limits:

- Only Confirmed changes state (`native_confirmed`); Pending/Rejected append a
  receipt only. No relations, hostility, membership, Economy, assets, offices or
  legal state change. `SplitReceipt.native_projection_pending` stays immutable history.
- Bootstrap organizations not created by splits are not constrained.
- `observed_at` can be forged within the open window between the split/preceding
  events and the actual record tick; a forged applied receipt preceding a
  same-tick dissolution is indistinguishable from the legitimate ordering.
  Both need an intra-tick ordered input log (G07).
- `execute_legal_order` does not check native input ids: a reused id fails closed
  at validation with full rollback but a misleading error (L4b-3).
- Split targets receive no operating capacities, so a target cannot split again
  through public APIs alone; the chained-split regression sets capacity through
  validated JSON ingress (L4b-3).
- Full L4/L4b remain open; G08 is not accepted and G07/G17 remain blocked.

### G08-L4b-3 packet and coordinator acceptance evidence

Scope: (h) `execute_legal_order` rejects an input id used by a native
confirmation; (f) same-tick leave-and-rejoin through merge; (g) conserved
operating capacity for split targets (`World::split_organization_with_capacity`,
`Institutions::split_with_capacity`, receipt `moved_capacity` and
`source_capacity_before` with legacy defaults).

Observed red evidence:

- Compile red: 13 missing-API diagnostics only. Log:
  `/tmp/opencode/fde-l4b3-coordinator-red.log`.
- Runtime red with (g) in place and (f)/(h) unfixed: **7 passed, 4 failed**:
  legal order reusing a native id returned `InvalidReference`; the two-hop
  same-tick round trip failed with "membership history overlaps or has duplicate
  join tick"; plus the capacity fixture issue below. One-hop merge-back already
  worked. Log: `/tmp/opencode/fde-l4b3-runtime-red.log`.
- The production worker stopped rather than relax pre-existing split shape rules:
  the locked test's second split moved one member and no account. The coordinator
  corrected only that fixture (three movers in the first split, two movers plus an
  account in the second, mirroring the proven chained-split fixture); no assertion
  changed.

Changed files: `institutions.rs` (membership key `(person, joined, open)`,
zero-length-then-open rows allowed, `split_with_capacity`), `world/split.rs`
(capacity API, receipt fields, ingress capacity chain), `world/cases.rs`
(input-id guard), `tests/world_lifecycle_consistency.rs` (11 tests).

Independent review accepted with no blocker. Forged duplicate zero-length rows,
reversed rows, two open rows and cross-organization active membership are
rejected; witness readers use `.any`/open-row lookups and remain correct.

Final coordinator verification: `TMPDIR=/tmp/opencode bash scripts/verify.sh`
exit 0, **756 tests passed in the log, zero failures**. Log:
`/tmp/opencode/fde-l4b3-verify-pre-review.log`.

Known limits:

- Superseded by L4b-10: repeated same-tick leave-and-rejoin cycles, and closing a
  same-tick rejoin row, are now representable.
- Capacity seeds are trusted: the first recorded value of a bootstrap source and
  capacity of targets split with `moved == 0` have no earlier witness. Dissolved
  tracked organizations are not compared; capacity moved to a target remains with
  it after merge-back until L4b-7.
- L4 remains open; see the L4b-4..10 completion plan above.

### G08-L4b-4 packet and coordinator acceptance evidence

Contract: `SplitHoldings { operating_capacity, assets, contract_labels }`,
`World::split_organization_with_holdings` (`with_capacity` delegates),
`AssetRegistry::split_move`, receipt `moved_assets`, `moved_asset_labels`,
`moved_contract_labels` (always serialized, legacy default). Combined
asset+contract bindings move only when both their asset and a selected contract
label for the same contract move.

Observed red: 15 missing-API compiler diagnostics only. Log:
`/tmp/opencode/fde-l4b4-coordinator-red.log`. Production passed the locked
13 tests; the coordinator applied one lint-only type alias afterwards.

Changed files: `assets.rs` (`split_move`), `world/assets.rs` (split-aware forward
replay including trailing splits; pre-first-journal splits are unwound before the
bootstrap registry is validated against its true historical economy),
`world/split.rs` (holdings API, receipt fields, ingress), `world.rs` (export),
`tests/world_split_assets.rs` (13 tests).

Independent review accepted with no blocker: forged bootstrap registries, asset
history ticks/boundaries/causes/owners, receipt witnesses, mirrors, contract-label
namespaces and moved bindings are rejected; chained splits and same-tick
split/merge orders replay exactly; the bootstrap reordering validates the correct
historical state and is not a relaxation.

Final coordinator verification (pending L4b-5/L4b-6 red test files temporarily
set aside and restored with unchanged checksums):
`TMPDIR=/tmp/opencode bash scripts/verify.sh` exit 0, **782 tests passed, zero
failures**. Log: `/tmp/opencode/fde-l4b4-final-verification.log`.

Known limits: target-namespace collisions are unconstructible through the API and
enforced by registry validation at ingress; replay's known-organization set
includes organizations created later (pre-existing pattern, guarded by replay
equality).

### G08-L4b-5 packet and coordinator acceptance evidence

No new API: the L4b-1 rejections of suspended assignments and case-linked offices
are replaced by one rule — every active titular (including suspended), acting and
temporary holder of a selected office must move with it. `resolve_case_office`
now walks the journal+split timeline (`office_location_after`); case-office key
identity is never rewritten.

Observed red: the locked tests compiled and failed **0 passed, 8 failed** with
`InvalidReference` from the split. Log: `/tmp/opencode/fde-l4b5-coordinator-red.log`.
The production worker stopped rather than relax the pre-existing nonempty-account
split rule for one test; the coordinator corrected only that fixture (the
merge-then-split chain now selects the fixture account). No assertion changed.

Changed files: `world/split.rs` (holder rule, removed rejections),
`world/cases.rs` (split-aware resolver; unused `case_links_reference_office`
removed), `tests/world_split_offices.rs` (8 tests).

Independent review accepted with no blocker: links created after a split resolve
in the target without mis-walking; merge-then-split chains resolve; behavior is
identical without splits; suspended/temporary holders spanning moved and retained
offices are rejected atomically; forged office locations are rejected.

Final coordinator verification (pending L4b-6/L4b-7 red test files set aside and
restored with unchanged checksums): `TMPDIR=/tmp/opencode bash scripts/verify.sh`
exit 0, **798 tests passed, zero failures**. Log:
`/tmp/opencode/fde-l4b5-final-verification.log`.

Known limits: the resolver walks from the start of the timeline and relies on
(organization, office) pairs never being reused after leaving an organization
(guaranteed today by globally unique office ids, merge remaps above the maximum
and new split targets); the resolver rebuilds the timeline per call (performance
note, not correctness).

### G08-L4b-7 packet and coordinator acceptance evidence

World merge/dissolve move the source's "operating" capacity to the successor
(source entry removed; successor before + c; other kinds untouched; checked
arithmetic). `LifecycleJournalEntry` gains `moved_capacity` and
`successor_capacity_before` (both `#[serde(default)]`, always serialized). The
split capacity chain interleaves journal entries by timeline and now compares
dissolved organizations too.

Observed red: compile red (4 missing-field diagnostics), log
`/tmp/opencode/fde-l4b7-coordinator-red.log`; earlier probe showed capacity not
moved and forged values accepted.

Independent review held for one SHOULD-FIX: `successor_capacity_before = null`
on a new entry, or `moved_capacity = 0` with the before witness kept, loaded as
"legacy". Regression run observed **8 passed, 1 failed** (three forgeries
accepted). Log: `/tmp/opencode/fde-l4b7-review-red.log`. Fix: an entry is legacy
only when both fields are absent; `moved > 0` without a before witness is
rejected; all other entries are replayed. The coordinator corrected the older
legacy fixture's legacy-state half to strip both fields (it predated the second
field and otherwise had exactly the forged shape); the zero-capacity half that
must load equal was left unchanged. No assertion changed.

Changed files: `world/lifecycle.rs`, `world/split.rs`,
`tests/world_lifecycle_capacity.rs` (9 tests).

Final coordinator verification (pending L4b-6/8/9 red test files set aside and
restored with unchanged checksums): `TMPDIR=/tmp/opencode bash scripts/verify.sh`
exit 0, **816 tests passed, zero failures**. Log:
`/tmp/opencode/fde-l4b7-final-verification.log`.

Known limits and non-claims:

- A fully self-consistent forgery of an organization never anchored by a prior
  capacity witness, or a forged entry stripped to the legacy shape when the source
  had zero capacity, cannot be distinguished without a world-level version marker.
- Organization relations are bootstrap data copied by core split/merge; World has
  no relation mutation API and no relation bootstrap witness, so ingress does not
  authenticate relations (snapshot authentication, not lifecycle behavior).

### G08-L4b-6 packet and coordinator acceptance evidence

`SplitReceipt.group_departures` and `InternalGroupReceipt.existing_split_receipts`
(both `#[serde(default)]`). Plain members of the source's internal groups depart
with the split; group leaders, authorizers and voters still block it; a split that
would empty a group is rejected. Ingress replays departures from each group's
original receipt and requires the exact `member_left_split` history.

Observed red: compile red (12 missing-field diagnostics). Log:
`/tmp/opencode/fde-l4b6-coordinator-red.log`. The production worker stopped on a
fixture defect (the chained split's first hop gave the target no operating
capacity, blocked by the pre-existing minimum); the coordinator set source capacity
to 2 and moved 1 in that hop, plus lint/format fixes. No assertion changed.

Independent review accepted with one SHOULD-FIX: a world from earlier L4b slices
with a group created at a later tick than a split failed to load because legacy
markers defaulted the witness to 0. Regression observed **9 passed, 1 failed**.
Log: `/tmp/opencode/fde-l4b6-review-red.log`. Fix: absent witnesses are derived
(splits strictly earlier, or same-tick with a lower lifecycle sequence); the
legacy marker is rewritten to that canonical value only if it is exactly the
canonical encoding without the field. Legacy worlds contain no departures, so the
ambiguous same-tick case is read group-first safely.

Changed files: `world.rs`, `world/groups.rs`, `world/split.rs`,
`tests/world_split_groups.rs` (10 tests).

Final coordinator verification (pending L4b-8/L4b-9 red test files set aside and
restored with unchanged checksums): `TMPDIR=/tmp/opencode bash scripts/verify.sh`
exit 0, **836 tests passed, zero failures**. Log:
`/tmp/opencode/fde-l4b6-final-verification.log`.

Known limits: group leaders, authorizers and voters cannot leave through a split;
bootstrap groups without World receipts are only shape-checked (pre-existing);
status split witnesses are not cross-checked against group witnesses.

### G08-L4b-8 packet and coordinator acceptance evidence

`World::form_organization(request, holdings, charter)` composes the split path
(`split_or_form`); the caller supplies only validated charter text. The formed
organization's charter is `vec![charter]`, its history gets
`formed_from:{source}:{tick}`, and the receipt carries
`formation: Some(FormationEvidence { charter, resource_support })` with
`resource_support == moved_resources`. Viability: moved operating capacity > 0
and >= policy minimum; AVAILABLE balances of moved accounts meet every
`required_available` entry. Fixed/dissolved sources error; InternalOnly records a
Denied receipt without formation. Ingress re-checks charter, marker iff formation,
resource support, and capacity/required viability against the rules snapshot at
the receipt.

Observed red: compile red (20 missing-API diagnostics). The production worker
stopped on a fixture defect (a reservation at tick 5 before `World::new` at tick 0,
rejected by the pre-existing ledger-tick rule); the coordinator moved the
reservation to `Tick::ZERO`. No assertion changed.

Changed files: `world.rs`, `world/split.rs`, `tests/world_formation.rs` (9 tests).

Final coordinator verification (pending L4b-9 red test file set aside and restored
with an unchanged checksum): `TMPDIR=/tmp/opencode bash scripts/verify.sh` exit 0,
**854 tests passed, zero failures**. Log:
`/tmp/opencode/fde-l4b8-final-verification.log`.

Independent review: ACCEPT. Known limits and non-claims:

- Ingress viability is necessary-only for the available bucket: it checks moved
  totals (verified against the ledger) against `required_available`, so a
  hand-edited snapshot can mark a plain split as a formation whose available funds
  were short while reserved/in-transit/inaccessible funds covered the totals.
  Exact replay of bucket movements up to `ledger_boundary` is deferred; no holding
  can be minted this way.
- Formation from scratch (`Institutions::form`, no source) is not exposed in World.

### G08-L4b-9 packet and coordinator acceptance evidence

`SplitDenial` gains `FixedMode` and `InsufficientSupport`; `SplitOutcome` gains
`Downgraded { cause, group_id }`; `World::attempt_split(request, holdings,
Option<DowngradeGroup>)` runs the hard prechecks, then records Fixed ->
Denied(FixedMode), InternalOnly -> Downgraded (new L4a group from the request,
same transaction) or Denied(InternalOnly), Dynamic with support below the minimum
-> Denied(InsufficientSupport); otherwise it splits exactly as
`split_organization_with_holdings`. Refused receipts move nothing. Legacy entry
points keep their order and errors (attempt-only changes gated). Ingress
re-derives each cause from the source mode and the rules snapshot, and binds a
Downgraded receipt to a unique group whose creation receipt equals the request
(tick, parent, leader, members, authorization, lifecycle sequence, rules revision,
`existing_split_receipts == index`).

Observed red: compile red (29 missing-API diagnostics). Log:
`/tmp/opencode/fde-l4b9-coordinator-red.log`. The production worker stopped on a
fixture defect (source capacity 1 moving 1, blocked by the pre-existing
minimum-remainder rule); the coordinator set source capacity to 2. No assertion
changed.

Coordinator-accepted change: ingress no longer requires
`minimum_support <= support` on Denied(InternalOnly) receipts, because
`attempt_split` legitimately records that denial with low support (InternalOnly
precedes support in the contract order). Denied receipts move nothing and are
excluded from applied-split sequences, timelines and group replay, so the check
protected no state. Split receipts keep it.

Changed files: `world.rs`, `world/groups.rs`, `world/split.rs`,
`tests/world_split_outcomes.rs` (10 tests).

Final coordinator verification (no pending files): `TMPDIR=/tmp/opencode bash
scripts/verify.sh` exit 0, **874 tests passed, zero failures**. Log:
`/tmp/opencode/fde-l4b9-final-verification.log`.

Independent review: ACCEPT, no SHOULD-FIX. Notes: InternalOnly with a downgrade
group and support below the L4a threshold returns `Err` (atomic) per the contract,
while the no-downgrade case records Denied(InternalOnly); a group created through
`create_internal_group` with an identical request at the same position can be
wrapped by a forged Downgraded receipt, which claims an equivalent state and moves
nothing.

### G08-L4b-10 packet and coordinator acceptance evidence

`tests/world_l4_closure.rs` (3 tests) composes I06 in one World: formation with a
charter, assets, contract label, office, capacity and a plain group-member
departure; native confirmation; re-split; a recorded Denied(FixedMode) attempt;
merge-back; dissolution into the original source. After every step the World
validates and round-trips byte-stably; at the end resource totals, operating
capacity, asset/contract/office ownership, memberships, history markers, receipts
and journal capacity witnesses are asserted. Seven tampered snapshots of the final
world are rejected and an unmodified control loads.

Production defect found by the closure test: a member who leaves in a same-tick
re-split and rejoins through a same-tick merge-back got rows with equal sort keys
once the rejoin row closed, so the organization could never be dissolved or
merged away ("collections must be uniquely sorted", atomic). Observed red **2
passed, 1 failed**. Log: `/tmp/opencode/fde-l4b10-coordinator-red.log`. Fix in
`institutions.rs`: member row key `(person, joined, left.is_none(), left)` at all
sort sites and in validation; equal keys are accepted only for identical
zero-length closed rows. The key refines the old key, so previously valid
serialized orders stay canonical. The coordinator corrected the reproduction test,
which asserted byte-equality before unwrapping (valid only for failure): equality
is asserted on `Err`, success is followed by validation, round-trip and membership
checks. No other assertion changed.

Changed files: `institutions.rs`, `tests/world_l4_closure.rs`.

Final coordinator verification: `TMPDIR=/tmp/opencode bash scripts/verify.sh` exit
0, **880 tests passed, zero failures**. Log:
`/tmp/opencode/fde-l4b10-final-verification.log`.

Independent review: ACCEPT, no SHOULD-FIX. Every membership-row consumer tests
existence or openness, never counts rows, so a forged duplicate zero-length row
changes no derived outcome; dissolve at T+1 and a second same-tick cycle were
reproduced through the APIs and load. Note: the tamper cases all surface the same
`InvalidReference`, so the test proves rejection, not which check rejects.

### G08-L4 closure summary (non-claims)

The prior implementation session marked L4 verified as a gate slice, not as G08
acceptance. The current R1–R8 review hold above supersedes that acceptance until
the correction packet is independently verified. Recorded non-claims and
limits: formation from scratch is not exposed in World; formation viability at
ingress was necessary-only for the available bucket (now being corrected above);
organization relations are
not authenticated at ingress; capacity seeds and coherent rewrites of unanchored
organizations are trusted; group leaders/authorizers/voters cannot depart through
a split; bootstrap groups are shape-checked only; the `observed_at` window and
intra-tick input log are deferred to G07. `docs/domain-acceptance.md` remains the
unchanged requirements catalogue (I06).

### G08-L4b-11 packet and coordinator acceptance evidence

Spec 04 asks for unsupported splits to be recorded with a cause. `SplitDenial`
gains `InsufficientCapacity` and `InsufficientResources`, recorded only by the
opt-in `World::attempt_split` after every hard precheck, in the order FixedMode >
InternalOnly/Downgraded > InsufficientSupport > InsufficientCapacity >
InsufficientResources. Existing entry points keep `Err(InvalidConfiguration)` with
a byte-equal World. `SplitReceipt.requested_capacity` is always serialized; a
receipt without the field is legacy and derives it on load (Split ->
`moved_capacity`, refusals -> 0); explicit null is a decode error. Ingress: applied
splits require `requested_capacity == moved_capacity`; capacity denials are
re-derived from `source_capacity_before` (checked against the source capacity at
the receipt, rebuilt by undoing later hops; fails closed behind a legacy journal
entry), `requested_capacity` and the snapshot minimum; resource denials replay
available balances at `ledger_boundary` under the snapshot policy;
`source_capacity_before` is zero for every other cause; every refusal's
`request.accounts` must have been owned by the source at the receipt (all five
causes).

Observed red: compile red (15 diagnostics). Log:
`/tmp/opencode/fde-l4b11-coordinator-red.log`. The coordinator added a type alias
in the test file for a clippy `type_complexity` lint (no assertion change).
Independent review: ACCEPT with one SHOULD-FIX (a resource denial could name a
person-owned, nonexistent or foreign account). Regression observed **8 passed, 1
failed** (three forgeries accepted). Log: `/tmp/opencode/fde-l4b11-review-red.log`.
Fixed with an owner-at-receipt replay through later hops' `old_owners`.
Regression tests also cover capacity denials followed by a merge into, and
dissolution of, the source, and a same-tick denial after an applied split.

Changed files: `world/split.rs`, `tests/world_split_viability_outcomes.rs` (9 tests).

Final coordinator verification: `TMPDIR=/tmp/opencode bash scripts/verify.sh` exit
0, **968 tests passed, zero failures**. Log:
`/tmp/opencode/fde-l4b11-final-verification.log`.

Known limits: `requested_capacity` on Fixed/InternalOnly/Support refusals is not
verifiable (it cannot change the derived cause); other refusal request fields
beyond accounts carry the earlier trusted-request limits; formation shortfalls
still return `Err` (no opt-in formation attempt API).

### G08-O1a packet and coordinator acceptance evidence

FDE-05 §5: `max_operations = min_r floor(q(r)/d(a,r))`, also bounded by workers,
vehicles, schedule, infrastructure, authority; capacity is not execution. O1 is
sliced: O1a assessment, O1b bookings, O1c costed execution, O1d duration and
interruption, O1e environment capability input.

Coordinator defaults (user direction: follow recommendations, keep room for manual
balance): vehicles/facilities are World assets with a configured role and
capacity, occupied rather than consumed; inputs such as fuel are consumed Economy
resources; personnel are current members alive, not detained and not in an
activity (outsiders and wages are out of O1); authority is the lifecycle- and
succession-aware `has_current_operational_authority`, and zero capacity never
revokes jurisdiction; costs come from caller-selected organization-owned accounts
(location filtering deferred); operational configuration is validated, versioned
scenario tuning captured in rules snapshots and may change after actions start.

`world/operations.rs`: `AssetRole`, `OperationTemplate`, `OperationalConfig`,
`Bottleneck`, `OperationAssessmentRequest`, `OperationAssessment`;
`World::configure_operations` (atomic, new rules revision),
`World::operational_config`, `World::assess_operation` (`&self`, every input
derived from World state). `RulesSnapshot.operations` and the World `operations`
field are serde-default; legacy worlds load with an empty configuration.

Observed red: compile red (33 missing-API diagnostics). Log:
`/tmp/opencode/fde-o1a-coordinator-red.log`. The coordinator removed one unused
`mut` in the test file for clippy (no assertion change).

Changed files: `world.rs`, `world/rules.rs`, `world/operations.rs`,
`tests/world_operations_assessment.rs` (12 tests).

Final coordinator verification: `TMPDIR=/tmp/opencode bash scripts/verify.sh` exit
0, **992 tests passed, zero failures**. Log:
`/tmp/opencode/fde-o1a-final-verification.log`.

Independent review: ACCEPT, no SHOULD-FIX; an operations-only revision leaves
pending and paid action receipts valid. Notes: convicted (not detained) members
and suspended office holders still count as personnel; potential saturates at
`u32::MAX` when one tiny cost is the only limit; historical snapshots are checked
structurally, current configuration against current assets/organizations/resources
(assets are never deleted, organizations only flagged dissolved).

### G08-O1b packet and coordinator acceptance evidence

`OperationRequest`/`OperationReceipt` and `World::execute_operation`,
`World::operation_receipts` (JSON `operation_receipts`, serde default). Input
identity is checked first (identical replay returns the original receipt;
otherwise `ConflictingInput`). Execution revalidates tick, template, organization,
accounts, authority, personnel (exactly count × requirement, eligible and idle),
assets (owned now, with a required role; supersets allowed and occupied), and
count <= the current assessed potential, then pays count × per-operation costs
from available stock in ascending account order through
`Economy::execute_costs` (op `consume`, Sink, cause `operation:{sequence}`), all
in one transaction. Active receipts occupy their people and assets for
`[tick, ends_at)` and consume schedule slots by count; assessment accounts for
them. Ingress: dense sequences, unique inputs, template equals the snapshot in
force, `ends_at`, cost totals, exact cost-line ↔ ledger-entry correspondence,
every operation payment (consume/Sink/`operation:{n}`) owned by one receipt,
account ownership at the ledger, asset ownership at the receipt, no overlapping
occupancy, schedule limits.

Observed red: compile red (32 diagnostics). Log:
`/tmp/opencode/fde-o1b-coordinator-red.log`. The production worker stopped on a
fixture defect (schedule test gave a role to a nonexistent asset, rejected by the
O1a rule); the coordinator added the asset to that fixture and removed an unused
`mut`. No assertion changed. Independent review held for one SHOULD-FIX: a forged
`ledger_ids[0] = 0` panicked ingress (subtraction overflow). Regressions observed
**8 passed, 2 failed** (that panic, and a host ledger entry whose free-form cause
starts with `operation:` being rejected as an orphan payment). Log:
`/tmp/opencode/fde-o1b-review-red.log`. Fixed with checked/saturating arithmetic
and an exact operation-payment predicate.

Changed files: `world.rs`, `world/operations.rs`,
`tests/world_operations_execution.rs` (10 tests).

Final coordinator verification: `TMPDIR=/tmp/opencode bash scripts/verify.sh` exit
0, **1012 tests passed, zero failures**. Log:
`/tmp/opencode/fde-o1b-final-verification.log`.

Known limits: participant liveness/detention/idleness and organization authority
at the receipt are trusted at ingress (no stored history; execution checks them);
same-tick membership changes are accepted in either order; for zero-cost
templates asset ownership is tick-only; request accounts without a cost line are
not ownership-checked; the first-fit account split is not re-derived; personal
actions, transfers, leaves and dissolution are not yet blocked during an active
operation (O1c).

### G08-O1c packet and coordinator acceptance evidence

`OperationInterruption {ParticipantDied, ParticipantDetained,
OrganizationTransformed, Cancelled}` and `OperationInterruptionRecord {at, cause,
witness}`; `OperationReceipt` gains `interrupted`, `lifecycle_entries_before` and
`split_receipts_before`; `StatusEvent` gains operation/lifecycle witnesses (all
serde-default, skipped when absent). Hooks in `apply_status_inner` (changed
Dead/Detained only), after the lifecycle journal push (operating org is source or
successor) and after a performed split (org is source/target, or an occupied
person/asset moves) interrupt active operations in the same transaction; the first
cause wins and nothing touches the ledger or the original request. Transforms are
never refused. `World::cancel_operation(sequence, tick)` is a trusted command.
Effective end `min(ends_at, interrupted.at)` drives occupancy and slots.
`start_action`, `resume_action` and `start_travel` return `Busy` for a person in an
active operation; people with a pending action, an active journey or a native
movement request are not idle personnel. Ingress rebuilds the earliest forcing
event from status events, journal entries and split receipts with same-tick
witnesses (fail closed), rejects both unjustified and missing records, and checks
active participants are idle in every store.

Observed red: compile red (7 diagnostics). Log:
`/tmp/opencode/fde-o1c-coordinator-red.log`. Coordinator-added regressions:
travel while occupied and travelling members as personnel (**8 passed, 2 failed**,
log `/tmp/opencode/fde-o1c-travel-red.log`), fixed by the coordinator in
`movement.rs`/`operations.rs`; split interruption tests added. Independent review:
ACCEPT with SHOULD-FIX: a same-tick death event with a forged zero operation
witness let a missing interruption load. Regression observed **10 passed, 1
failed** (log `/tmp/opencode/fde-o1c-review-red.log`); fixed: a participant death
inside the window always forces interruption (participants are alive when
selected), independent of the witness.

Changed files: `world.rs`, `world/operations.rs`, `world/legal.rs`,
`world/lifecycle.rs`, `world/split.rs`, `world/actions.rs`, `world/movement.rs`,
`tests/world_operations_interruption.rs` (11 tests).

Final coordinator verification: `TMPDIR=/tmp/opencode bash scripts/verify.sh` exit
0, **1034 tests passed, zero failures**. Log:
`/tmp/opencode/fde-o1c-final-verification.log`.

Known limits: `Cancelled` is a trusted record (a forged cancel can legitimize a
later overlapping receipt at that tick, and a cancel cannot be ordered against a
same-tick status event); worlds saved by unpublished `7892d55` code with a
participant who died or was detained mid-operation, or legacy same-tick status
events without witnesses next to a participant event, no longer load (no
migration); ingress checks idleness only for currently active operations, not
historical windows.

### G08-O1d packet and coordinator acceptance evidence

`CapabilityStatus {Known{capacity}, Unknown, Unsupported, TemporarilyUnavailable,
Stale}`, `CapabilityObservation` (input id, organization, capability, status,
schema 1, observed/expiry ticks, source, proof) and `CapabilityState` (adds
`Missing`). `World::apply_capability_observation` follows the route-observation
idiom (identical replay `Ok(false)`, conflict `ConflictingInput`, strict
validation, `observed_at == tick`). `OperationTemplate.required_capabilities`
(serde default, strictly ascending names); `Bottleneck::Capability(name)`
(after Schedule, before Authority; `Bottleneck` is no longer `Copy`);
`OperationAssessment.capabilities` in template order. The latest applied
observation per organization and capability is effective; expiry yields Stale;
Known(n) limits to n (0 is a real zero); all other states limit to 0 with a
distinct reason; templates without requirements need no environment. Execution
records `capability_inputs` and the same-tick witness
`capability_observations_before`; ingress re-derives that each input was the
latest Known, unexpired observation with sufficient capacity before the receipt
(fail closed without a witness).

Observed red: compile red (42 diagnostics). Log:
`/tmp/opencode/fde-o1d-coordinator-red.log`. The production worker added
`required_capabilities: vec![]` to template literals in the three earlier operation
test files (mechanical, no assertion change); the coordinator removed an unused
type alias in the new test file for clippy.

Changed files: `world.rs`, `world/operations.rs`,
`tests/world_operations_capability.rs` (7 tests), one-line literal updates in
`tests/world_operations_{assessment,execution,interruption}.rs`.

Final coordinator verification: `TMPDIR=/tmp/opencode bash scripts/verify.sh` exit
0, **1048 tests passed, zero failures**. Log:
`/tmp/opencode/fde-o1d-final-verification.log`.

Independent review: ACCEPT, no SHOULD-FIX. Notes: a same-tick observation of the
receipt's own pair cannot be ordered against the receipt beyond the stored witness
(inherent); observations for merged/dissolved organizations are accepted but inert.

### G08-O2 packet and coordinator acceptance evidence

New `world/conflicts.rs`: `ConflictCommitment {operation: Option<OperationRequest>}`,
`ResolveStrategicConflict`, `ConflictReceipt` (sequence, request, kind, powers,
operation sequences, outcome); `World::open_strategic_conflict`,
`resolve_strategic_conflict`, `conflict_receipts` (serde default). Open/resolve
require tick == World tick, live parties and an actor party with lifecycle-aware
current `ResolveConflict` authority, then delegate to Justice. Resolution runs
both commitments through `apply_operation` (made `pub(super)`) in one
transaction: fresh input ids, own organization, conflict jurisdiction, count >= 1,
armed -> template requires capabilities; power = count (0 for none); the Justice
outcome is stored. Identical replay returns the stored receipt; a different
request is `ConflictingInput`. Ingress cross-checks receipts against operation
receipts (request, party, tick, count, jurisdiction, armed capability, unshared)
and the Justice conflict (resolved at the tick, outcome, opened before).

Observed red: compile red (34 diagnostics, missing API). Log:
`/tmp/opencode/fde-o2-coordinator-red.log`. Independent review: ACCEPT;
SHOULD-FIX was an untested orphan case. The coordinator added a
characterization test `dissolved_party_leaves_conflict_unresolvable` (passes on
arrival; it pins fail-closed behavior, not a fix).

Changed files: `world.rs`, `world/conflicts.rs`, `world/operations.rs`
(visibility only), `tests/world_strategic_conflicts.rs` (8 tests).

Final coordinator verification: `TMPDIR=/tmp/opencode bash scripts/verify.sh` exit
0, **1064 tests passed, zero failures**. Log:
`/tmp/opencode/fde-o2-final-verification.log`.

Known limits: a conflict whose party is dissolved or merged while open cannot be
resolved (no successor re-parenting); a hand-edited conflict receipt can cite any
real same-tick operation of the party; conflict receipts stripped from a save load
as legacy Justice resolutions; actor authority at resolution is not re-derived at
ingress; power is the committed count only.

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
