You are an independent reviewer (Codex) of the FDE Rust/Vue workspace, in a fresh worktree named `review-latest-merges`, created at the head of `g07-integration`. The coordinator (Claude Opus, main checkout /home/ai-debian/projects/fde) merged the work you are reviewing. This is a READ-ONLY review. Do not edit tracked files, commit or push. Your only output is REVIEW_REPORT.md at the worktree root (untracked).

## Scope: the three latest coordinator integrations on g07-integration
1. **Parallel round 1** (G07 continuation): host `CommandPayload::Contract`, scheduled remote arrivals with the `shipment_causes` cursor, the reserved `contract:settle:`/`contract:arrive:` prefixes, and the read-only ScheduledWorkPanel UI with its projections.
   - This round was committed inside the bundled commits b075f75 (runtime) and a05c463 (lab).
   - Look mainly at: `CommandPayload::Contract` and `arrive_shipment` in crates/fde-runtime/src/lib.rs; crates/fde-runtime/tests/contract_commands.rs and remote_arrivals.rs; lab/replay/src/components/ScheduledWorkPanel.vue; the scheduled-work part of lab/replay/src/model/projections.ts; lab/replay/src/model/scheduledWork.test.ts.
   - Reports: docs/handoffs/2026-10-28-worker-g07-contract-commands.md and docs/handoffs/2026-10-28-worker-g07-ui-scheduled-work.md.
2. **justice-schedule** (commit 9f43340, `git show 9f43340`): crates/fde-runtime/src/justice.rs, the `CommandPayload::Justice` wiring, and tests/justice_commands.rs and justice_schedule.rs. Report: docs/handoffs/2026-10-28-worker-justice-schedule.md.
3. **maintenance-fuel-lab** (commit 1d59105, `git show 1d59105`; later commits 7b0ad62 and 8dd20f1 only touch scripts/worktree.sh and are out of scope): crates/fde-runtime/src/maintenance.rs, the `scenario.rs` fuel-shortage laboratory, tests/maintenance_schedule.rs and fuel_shortage.rs. It includes the coordinator's merge resolution with justice in lib.rs and the coordinator's overflow fix. Report: docs/handoffs/2026-10-28-worker-maintenance-fuel-lab.md.

The coordinator's acceptance notes for all three are in docs/progress/g07-ledger.md, section "Claude continuation — 2026-10-28", under "Parallel round" and "Parallel round 2".

## Read first
- AGENTS.md: the binding rules, which are your review criteria.
- docs/plans/2026-10-28-g07-g17-simul-tick.md: the authoritative plan, section 3.B, pipeline steps 2, 3, 4 and 8.

## What to check
- **Determinism and replay.** Canonical cursors (`shipment_causes`, `justice_pending`, `maintenance_jobs`) must be omitted when empty, hashed, replay-checked, and rebuilt identically by save, `load_json` and continuation. The 12-tick golden hash in tests/admission_batch.rs must be unchanged.
- **Single authority and idempotency.** Look for reserved-prefix holes, host takeover of scheduler-owned IDs, exact-retry versus conflicting-retry handling, exactly-once firing, and missing or wrong cause edges.
- **Error classification.** Domain refusals are audited with no effects. Invariant, arithmetic and serialization failures must discard the tick, never be audited as a block or rejection. The coordinator just fixed this in maintenance.rs; check whether justice.rs, `arrive_shipment` and `settle_local_contract` have the same class of bug.
- **Domain rules** in AGENTS.md:
  - custody is not guilt;
  - suspension preserves the titular assignment, with cover from a co-holder or an eligible temporary holder;
  - guilt removes; proven innocence restores and ends temporary service;
  - history is preserved;
  - unknown, unsupported, temporarily unavailable, stale and known zero stay distinct.
- **Merge correctness.** Look for lost or duplicated hunks in lib.rs, pipeline phase order (deliveries, then maintenance and production, then contracts, …, with justice after journeys), and `scheduled_work` profiler counting.
- **Test quality.** Find tests that pass for the wrong reason, weakened assertions, and untested claimed invariants. Also tell apart decisions that are reasonable but documented from real defects.
- **Process.** Did each round follow the AGENTS.md parallel worktree routine and test-first rule, as evidenced by the reports and ledger?

You may run read-only verification in your worktree:
- cargo test -p fde-runtime -j2 -- --skip two_hundred_forty_ticks_preserve_world_and_finite_credit_stock
- cargo clippy --workspace --all-targets -j2 -- -D warnings
- in lab/replay: npm test and npm run typecheck. node_modules is not in your worktree; if it's missing, say so rather than installing.

You may also write throwaway probe tests to confirm a suspected defect. If you do, delete them before finishing and paste their output in the report.

## Deliverable: REVIEW_REPORT.md
- A verdict per integration: ACCEPT, ACCEPT WITH FOLLOW-UPS, or HOLD.
- Findings ranked by severity, each with file:line, a concrete failure scenario, evidence (a probe output or a code quote), and a suggested fix. Separate CONFIRMED (reproduced) from PLAUSIBLE.
- Process observations and gaps the ledger does not already record.
- Exact commands you ran and their results.

Update the Orca card at checkpoints with:
/home/ai-debian/.config/orca/cli/bin/orca worktree set --worktree active --comment "<short status>" --json
