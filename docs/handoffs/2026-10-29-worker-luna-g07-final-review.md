# Independent G07 acceptance review

Reviewed exact commit `2cea34779059dcbbb04825ead9cdb2d3d65da547`, including the complete `3324b5b..HEAD` correction history, `AGENTS.md`, `IMPLEMENTATION.md`, all original v0.2 documentation, plan §3.B, prior review findings F1–F5, ADR-0005, proposed ADR-0006, the G07 ledger continuation, and final scheduler/connected-laboratory/browser worker reports.

## Verdict: HOLD

The source review and narrow Rust suites support closure of prior findings F1–F5 and substantive implementation of the requested sequential runtime, connected fixture, tuning consumer, and host input refusal. Coordinator follow-up confirms integrated browser checks, frontend tests/typecheck/build, strict workspace Clippy and formatting passed at this revision; full integrated `scripts/verify.sh` is still running, so this exact revision is **not yet ready to ask the user to freeze v1**. ADR-0006 also requires an exact acceptance record and explicit user approval. G17 remains gated and has not started; user approval is still required after G07 acceptance and is not implied here.

## §3.B verdicts

| Contract area | Verdict | Basis and limits |
|---|---|---|
| Ordered tick phases, causes, persistence | PASS in source and focused tests | Commands, scheduled work, needs/admissions, activities/travel, operations, justice, institutions, then validation/hash are explicit in `crates/fde-runtime/src/lib.rs:261-329,880-915,1212-1227`. Operation and institution cursors have stable order, due tick validation, causality, replay validation, idempotent retries and save/load coverage. ADR-0005 resolves immediate justice at step 1 and scheduled justice at step 8; status facts remain step 1. |
| Governance and lifecycle coverage | PASS in focused runtime tests | `InstitutionCommand` covers merge, dissolve, split/attempt-split, form, internal-group creation, strategic-conflict open/resolve, and departure/succession (`crates/fde-runtime/src/institutions.rs:37+`). The 21-test suite includes actual effects, denied/downgraded split receipts, stable ordering, phase order and replay. |
| Per-tick estimator and retention preflight | PASS in source and focused tests | Version 2 estimator gives phase work/event bounds and separately checks explicit retained-event capacity (`crates/fde-runtime/src/budget.rs:1-10,92-176`). Twelve tests cover one-below/exact bound, save/restore refusal, bounded dual scheduler bursts, deterministic version and atomic later exhaustion. This is declared-job estimation, not an OS memory guarantee. |
| Connected three-faction map, travel and remote supply | PASS in source and focused tests | Connected FDE-15 has three authored logical faction sites, routes, facility map data, account locations, one-way conserved shipment/payment flow and autonomous actors retained. Away actors are treated as temporarily unavailable at their wallet site; wallets/stocks do not travel or teleport (`crates/fde-runtime/src/scenario.rs:1205-1212,1253-1304,1345-1381`). Seven runtime tests cover connected placement, route arrival/replay, conservation, invalid authored maps, continuation/reset and autonomous decisions. Browser smoke evidence is worker/coordinator report evidence, not rerun here against this exact integrated checkout. |
| Audited tuning and reset semantics | PASS in reported source and narrow server tests | UI exposes typed metadata and validated changes, server applies revisioned tuning through the audited route, and same-kind resets preserve applied tuning as the new baseline per ledger. Eight tuning tests passed here; real browser tuning concurrency evidence is in the archived coordinator ledger, not independently rerun in this review. |
| Strict unknown/null refusal | PASS in source and focused tests | Host parser has the explicit admitted subset and omitted-null probe (`crates/fde-server/src/lib.rs:707-764`); 14 host-control tests include unknown null fields at every nesting level and supported connected commands. The former TCP F4 reproduction is recorded as fixed by a regression; this review did not repeat a standalone network probe. |
| Pure synchronous core boundary | PASS by source/contract inspection | Runtime/core APIs are synchronous; geometry, world authority, browser, HTTP and process diagnostics remain host/addon responsibilities. No new boundary violation found in reviewed paths; coordinator owns the final dependency audit. |
| UI concurrency and browser evidence | PASS by integrated coordinator report | Prior background-refresh race has a specific component fix and held-GET Chromium regression. Coordinator reports integrated `smoke:connected`, `smoke:fde15` and `smoke:live` passing, including 59 autonomous decisions, journey once, conserved remote supply/payment, post-resupply production, preserved justice story, canvas/navigation check, population-101 reset/identity rotation, and CLI hash parity; frontend 312 tests, typecheck and build also pass. Logs: `/tmp/fde-integrated-final-{connected,story,live,ui,types,build}.log`. I did not rerun browser checks. Full Rust integration verification remains pending. |
| Freeze / G17 | HOLD | ADR-0006 is proposed only. No v1 freeze or G17 start is authorized. |

## Prior findings F1–F5

- **F1 — RESOLVED in current source/tests.** Runtime payloads now represent aggregate operations and institutional inputs; step 7 runs operations after journeys, step 8 runs justice then institutions. Focused suites cover each command family, causal ordering, bounded due bursts and persistence. Static/specific test evidence does not replace coordinator's full replay and verification run.
- **F2 — RESOLVED in current source/tests and coordinator integrated browser evidence.** Connected FDE-15 replaces the formerly disconnected fixture state with three logical sites, facilities, routes, account location binding, travel and routed remote supply. Actors remain enabled, and tests assert autonomous decisions around travel. No stock/account is moved with a traveler. Coordinator reports `smoke:connected` passing against the integrated binary.
- **F3 — RESOLVED as a product path and coordinator browser evidence.** Runtime tuning metadata, revision checks, host route, UI editor, accepted/applied audit semantics and reset preservation are present. Server tuning tests pass here; coordinator reports frontend tests/typecheck/build and live browser smoke passing. The earlier tuning held-GET Chromium regression is recorded in the ledger.
- **F4 — RESOLVED.** Null-key handling no longer accepts the old unknown-null exploit: the typed echo plus omitted-null replacement probe rejects unknown members while allowing known optional nulls. `host_controls` and `tuning` targeted suites passed, including nested unknown-null regressions.
- **F5 — RESOLVED.** Versioned estimator and explicit one-tick retention preflight now refuse undersized budgets before execution without silently enlarging them; runtime tests cover boundaries, persistence and atomic exhaustion.

No new blocking semantic defect was found in the requested review scope. This is not a claim that the whole documented domain has no latent defects: G17 adapter behavior, broad adversarial verification, final whole-workspace checks and exact integrated browser acceptance remain open.

## Verification run in this review

All commands used a private on-disk target, one Cargo job, incremental compilation off and debug symbols off; no broad workspace or 240-tick test was run.

```text
CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=target/codex-g07-review CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 cargo test -p fde-runtime --test operations_schedule --test institutions_schedule --test budget_preflight --test connected_laboratory -j1
PASS: budget_preflight 12/12; connected_laboratory 7/7; institutions_schedule 21/21; operations_schedule 12/12.

CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=target/codex-g07-review CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 cargo test -p fde-server --test host_controls --test tuning -j1
PASS: host_controls 14/14; tuning 8/8.
```

Total focused tests passed: **74**, zero failed. No failing test was induced or claimed in this read-only review. Not run here: `scripts/verify.sh`, workspace/core-only suites, release 240-tick replay, dependency audit, frontend tests/typecheck/build, or real integrated browser/listener smoke. Coordinator follow-up supplies frontend/browser/strict Clippy/fmt PASS evidence listed above, but the integrated Rust `scripts/verify.sh` is still running and remains the verification gate. No production code, tests, manifests, docs, fixtures or golden files were changed. Only this `WORKER_REPORT.md` was created.

