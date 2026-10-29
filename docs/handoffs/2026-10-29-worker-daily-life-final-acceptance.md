# Independent Stage 1 acceptance review

## Revision and scope

- Reviewed exact checkout `14fdb41420e9ae32525dab14a01887e3b4865d63` (`14fdb41`), including semantic core `9a42f47`, runtime `8ba2e9b`, UI `69b9233`, service correction `d77ea9d`, and historical-rule correction `9a42f47`.
- Read `AGENTS.md`, `IMPLEMENTATION.md`, the approved recovery plan, the prior service review and fixes report, and the relevant FDE-03/04/05/06/07/08/11/12/14/15/17 source documents.
- Review was read-only except for this report. No source, test, manifest, or lockfile was changed; no commit or push was made.

## Findings and disposition

No concrete, reproducible Stage 1 blocker was found in the reviewed service fixes or their runtime/UI wiring.

| Prior finding | Reviewed correction and evidence |
|---|---|
| F1: interrupted action could leave a person permanently busy | Suspended service actions can be explicitly cancelled; cancellation clears the pending action and service claim, records history, and does not produce a completion receipt. The service tests exercise all-staff loss, cancellation, save round-trip, and subsequent action use; the composed split test also checks no benefits and later ordinary action. |
| F2: nonphysical service templates could reject authoritative status changes | Builder and current ingress reject `requires_freedom == false`; historical rules validation applies the same invariant to earlier revisions. `world_service_split` covers builder and earlier-history ingress. |
| F3: authoritative relocation could be rejected for active service participants | An accepted relocation suspends a claim when actor or staff leaves its site; same-site observation remains active. Claimed staff logical travel is refused as busy. Tests cover the relocation and travel cases. |
| F4: resume was quota-gated but not counted | Resume consumes the service's per-tick quota, and history replay counts `Resumed` together with `Admitted`. The regression verifies same-tick quota rejection, rollback, and successful next-tick resume preserving the intent. |
| F5: moved-facility ingress test did not isolate service behavior | The malformed asset-history test now proves rejection with service state removed, while split behavior has its own funded, authorized fixture. |
| F6: split could move an active service facility without interruption handling | Split suspends only claims whose facility is moved, after the asset move within the enclosing transaction. Regression covers an unmoved active service, failed authorization preserving the world, successful moved-only interruption, intent/history, balances, save round-trip, and cancellation. |

Additional reviewed invariants include original intent identity and rules revision preservation, cancellation history and same-tick ID reuse prevention, service quota/history tamper rejection, and atomic rollback on failed authorization. The reviewed runtime configuration explicitly describes finite openings, no automatic fuel/parts refill, and no remote dispatch in DailyLife (`crates/fde-runtime/src/scenario.rs:1599-1614`). The server help names `daily_life`, keeps remote dispatch host-controlled, and explicitly says autonomous dispatch/construction are not delivered (`crates/fde-server/src/main.rs:20-46`). The live Activity panel derives totals from full `world.receipts`, distinguishes incomplete/malformed receipt evidence, and labels outstanding remote work as host dispatch; its prior worker report records tests for these behaviors. No Stage 2 autonomous travel/recovery/construction is claimed here.

## Focused independent verification

Command run from this worktree with its own `.task-target` (no shared target):

```text
CARGO_TARGET_DIR=.task-target CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 cargo test -p fde-core --test world_services --test world_service_split --test world_rules_history
```

Result: **41 passed, 0 failed** — `world_rules_history` 11/11, `world_service_split` 3/3, `world_services` 27/27. The first invocation compiled locally in 1m00s; all three test binaries completed successfully.

No RED tests were authored during this read-only review. The specific red/green evidence for the corrections is recorded in the prior fixes report and coordinator disposition above; I did not re-label that earlier evidence as a new run.

## Stage 1 boundary and recommendation

Stage 1 acceptance is the finite 240-tick healthy daily-life run plus a separate 1,000-tick depletion/operating-cost characterization. It does not mean healthy operation forever. The prior 1,000-tick characterization reached tick 600 with satiety at zero under finite supply; this is expected finite-horizon characterization evidence, not a 240-tick failure. The review task states later generic fixes do not add resume/cancel/move/staff/split behavior to this profile, so that earlier characterization was not rerun or attributed to `14fdb41`.

**Recommendation:** accept the reviewed F1-F6 corrections and the service slice. No independent review blocker remains. Final Stage 1 acceptance remains with the coordinator, contingent on its in-progress integrated verification and its revision-specific 240-tick/runtime/browser/CLI evidence. The 1,000-tick result should remain labeled as finite-horizon characterization, and Stage 2 autonomous travel/recovery/construction should remain out of this acceptance claim.

## Remaining evidence owned by coordinator

- Integrated `scripts/verify.sh` and broad workspace/core boundary evidence.
- Revision-specific 240-tick release run and connected live/browser/CLI/hash evidence.
- Coordinator disposition of the previously run 1,000-tick characterization and any final acceptance ledger update.
