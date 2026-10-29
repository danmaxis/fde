You are the independent G07 acceptance reviewer (Codex, GPT-6.1-Sol) of the FDE Rust/Vue workspace, in a fresh worktree named `g07-acceptance-review`, created at commit 4e1a88b, the head of `g07-integration`. The user assigned this review to you. The coordinator (Claude Opus, main checkout /home/ai-debian/projects/fde) integrated all of the work under review.

This is a READ-ONLY review. Do not edit tracked files, commit or push. Your only output is REVIEW_REPORT.md at the worktree root (untracked).

## The question
Does `g07-integration` satisfy plan §3.B, "Completar e aceitar G07", in docs/plans/2026-10-28-g07-g17-simul-tick.md? Answer with ACCEPT, ACCEPT WITH FOLLOW-UPS or HOLD for G07 as a whole, plus a verdict per §3.B item.

The plan says the v1 fixtures, events, hashes and contracts freeze only after acceptance. Name concretely anything that must change BEFORE a byte-for-byte v1 freeze, because changing it later would break v1.

## Scope
All 31 commits in `git log b47bbc1..4e1a88b`, where b47bbc1 is the verified master integration. Your earlier review (docs/handoffs/2026-10-28-review-latest-merges.md) covered round 1, justice and maintenance; its findings F1–F4 were resolved by commit 08f7d78 and the UI round. Verify those fixes hold, but spend most of your effort on what came after:
- 3a49e9f / 38a6796: core `consume_resource`; maintenance consumes stock.
- e713359: runtime follow-ups (custody travel cursor, profiler `extend`, arrears unreachability).
- 15da617 / 7db2ac1: integrated FDE-15 scenario plus the real fixture.
- 1e7f74c, then 4e1a88b: `LaboratoryKind`, then the runtime-owned kind reset and `scenario.epoch`.
- e3abc52, 0da9f52: read-only Institutions and Economy panels.
- c801c61: server laboratory kind and audited `POST /simulation/command`.
- f0cfbd6: HostControls plus the real-browser FDE-15 story smoke.

Worker reports are in docs/handoffs/2026-10-28-worker-*.md. The coordinator's acceptance notes and known gaps are in docs/progress/g07-ledger.md, section "Claude continuation — 2026-10-28".

## Read first
- AGENTS.md: binding rules and your criteria.
- The plan, §2 (configuration, tuning and limits) and §3.B, including its "Aceitação" line: 1/24/240-tick scenarios, separate CLI processes, save/continuation/replay, frontend and E2E with the real server, independent review and an acceptance run.
- docs/g07-live-protocol.md (wire contract), docs/world-execution-contract.md and docs/domain-acceptance.md.

## What to check, against §3.B
1. **The pipeline.** All nine ordered steps really scheduled, each with explicit cadence, identity, cause and limit. "Existing APIs do not count as implemented scheduling." Look for steps that are only API-reachable, and for phase-order violations.
2. **The laboratory.**
   - three factions, independents, facilities, resources and routes connected to the real runtime;
   - the 24×24 world and 32×32 quadrant in the environment addon, outside core, extending the Vue UI;
   - inspectors for people, factions, accounts, contracts, logistics and the causal DAG;
   - audited controls and validated tuning;
   - a profiler separated into engine, transport and browser.
3. **The integrated scenario:** fuel scarcity, operational reduction, economic consequences, the commander's arrest, institutional cover, and recovery after resupply.
4. **Domain rules:**
   - suspension preserves the titular;
   - cover comes from an active co-holder or an eligible temporary holder;
   - guilt removes; proven innocence restores and ends temporary service;
   - history is preserved;
   - custody is not guilt;
   - unknown, unsupported, temporarily unavailable, stale and known zero stay distinct;
   - features are not stocks, and native production is not counted twice.
5. **Server:**
   - a real local listener, reconnection and resnapshot, identity reset and clean shutdown;
   - the new command route's authority boundary: only inject, status and justice; unknown-field refusal; idempotency; acceptance is not execution;
   - the request-ID cache across a kind-switch reset;
   - `scenario.epoch` non-canonical and excluded from the hash.
6. **Determinism and v1 freeze readiness:**
   - canonical cursors omitted when empty, hashed, replay-checked, and rebuilt by save/load/continuation;
   - the golden 12-tick hash `d885ba8d…5647` unchanged;
   - the `LaboratoryKind` wire form is skipped when Standard, and a pre-marker binary silently reads a scarcity save as Standard. Is that acceptable for v1?
   - anything still unversioned on the wire.
7. **Test quality and process:** tests that pass for the wrong reason, weakened assertions, claimed invariants with no test. Also check whether each round followed the AGENTS.md worktree routine and test-first rule, and whether ledger claims match the code.

## Verification you may run (read-only) in your worktree
- cargo test --workspace -j2 -- --skip two_hundred_forty_ticks_preserve_world_and_finite_credit_stock
- cargo test --release -p fde-runtime --test runtime two_hundred_forty_ticks -j2
- cargo clippy --workspace --all-targets -j2 -- -D warnings ; cargo fmt --all -- --check
- in lab/replay: node_modules was copied in by the coordinator. Run npm test and npm run typecheck. For the browser smokes, first run `cargo build -p fde-server -p fde-cli -j2`, then:
  FDE_CHROMIUM_EXECUTABLE=$HOME/.cache/ms-playwright/chromium_headless_shell-1223/chrome-headless-shell-linux64/chrome-headless-shell npm run smoke:fde15
  and the same for smoke:live. smoke:live needs a built `dist`: build to a throwaway outDir only if the script allows it, and otherwise report that.
- Do not download anything, use the network, or install packages.

You may write throwaway probe tests to confirm a suspected defect. Delete them before finishing and paste their output in the report.

## Deliverable: REVIEW_REPORT.md
- An overall G07 verdict, plus a verdict per §3.B item and per "Aceitação" criterion.
- Findings ranked by severity, each with file:line, a concrete failure scenario, evidence (probe output or code quote) and a suggested fix. Mark each CONFIRMED (reproduced) or PLAUSIBLE.
- A "must fix before v1 freeze" list, separate from "acceptable follow-ups for G17 or later".
- Process observations, and gaps the ledger does not already record.
- The exact commands you ran, with their results.

Update the Orca card at checkpoints with:
/home/ai-debian/.config/orca/cli/bin/orca worktree set --worktree active --comment "<short status>" --json
