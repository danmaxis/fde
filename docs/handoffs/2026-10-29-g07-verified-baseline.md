# G07 verified sequential baseline — freeze approval pending

Candidate supported v1 baseline:
`2cea34779059dcbbb04825ead9cdb2d3d65da547`.

All implementation, browser and independent review evidence below applies to
that exact integrated source revision. Later commits only archive reports and
verification records; `git diff 2cea347 -- crates lab scenarios scripts
Cargo.toml Cargo.lock` is empty. This is technical acceptance evidence, not an
activated byte-for-byte freeze. G07 remains awaiting that approval; G17 has not
started. Nothing was pushed.

## Resolved implementation findings

- F1: actual identified, bounded operation/institution jobs with phase order,
  causal cursors, governance/lifecycle effects, audit, persistence and replay.
- F2: connected faction sites/facilities/routes, canonical travel and delayed
  remote supply/payment; autonomy retained, fixed wallets/stocks do not move.
  Away-wallet evaluation preserves configured weights and rejection order.
- F3: validated revisioned needs tuning through runtime, HTTP and Vue;
  same-kind reset retains applied tuning as the new epoch baseline.
- F4: recursive unknown-field refusal including null-valued unknown members.
- F5: versioned estimator v2 and explicit retention preflight, including
  operation/institution cursor scans and bounded due bursts.

User approved immediate judicial inputs in step 1 and scheduled inputs in step
8; ADR-0005 records that choice. ADR-0006 records the proposed complete freeze
boundary and pre-freeze-save policy. The existing nonspatial FDE-15 fixture
and Standard golden remain unchanged; connected behavior has separate runtime,
server, CLI and real browser verification.

## Coordinator execution

`scripts/verify.sh` completed with **exit 0** using one Cargo job,
`CARGO_INCREMENTAL=0`, dev/test debug symbols off, a private disk target
`target/codex-coordinator` and disk TMPDIR `target/codex-tmp`.

| Check | Result |
|---|---|
| Workspace/all-target tests | **1,227 passed**, 0 failed, 2 ignored, 0 filtered; 124 result summaries |
| Core-only/no-default-features | **892 passed**, 0 failed, 1 ignored, 0 filtered; 79 result summaries |
| Debug runtime suite | **18 passed**, including actual 240 ticks; suite body 473.69 s |
| Release 240-tick regression | **1 passed**, 0 failed, 17 filtered; body 105.80 s |
| Strict workspace/all-target Clippy | PASS, `-D warnings` |
| Workspace formatting/diff whitespace | PASS |
| Transitive pure-core dependency audit | PASS |
| Frontend | **312 passed**, typecheck and scratch production build PASS |
| Chromium connected scenario | PASS: one journey arrival, delayed delivery tick 5, conserved power 3000/wage 8000, 59 autonomous decisions, post-resupply production, final tick 16 |
| Chromium FDE-15 story | PASS: 13 applied commands, commander restored, temporary deputy service ended, final tick 14 |
| Chromium general live map | PASS: canvas, no navigation mutations, step, 101-person reset/rotated identity, CLI/server hash parity |
| Actual listener restart | PASS: new instance observed by explicit resnapshot, controls recover, SSE reconnects, no mutation retries/page errors, both SIGTERM exits 0 |

Logs: `/tmp/fde-integrated-final-rust.log`,
`/tmp/fde-integrated-final-release240.log`, and
`/tmp/fde-integrated-final-{ui,types,build,connected,story,live,reconnect}.log`.
The ignored cases remain explicit opt-in export/measurement tests; no behavior
test was filtered out of the full debug run. Browser checks reported no page
errors. The tracked frontend bundle was restored after the live script used a
temporary link to the scratch build.

## Independent review and ownership

Fresh Codex Luna review at the candidate revision found no new blocking
semantic defect and resolved F1–F5. **74** focused Rust tests independently
passed. Its report held acceptance only for the then-pending full integrated
verification and user freeze approval. The full verification gate is now
satisfied by the coordinator results above; approval remains pending.

Report: `2026-10-29-worker-luna-g07-final-review.md`. Flash implementation and
browser reports are archived alongside it. All workers settled and were
released; completed worktrees/branches were removed through the guarded
routine. No active or reclaimable worker remains.

## Required next decision

The user-requested handoff explicitly says: **“Ask the user before any v1
byte-for-byte freeze.”** See
`2026-10-28-coordinator-handoff-to-codex.md`, next step 5. Request approval to
activate ADR-0006 at the candidate revision, freezing the complete sequential
contract (fixtures, events, IDs/order, causes, hashes, versions and persistence)
together. On approval, record activation, close G07 and proceed to G17 in the
approved gate order. G17 adapter/reconciliation/adversarial work and the later
simultaneous pipeline remain outside this acceptance record.
