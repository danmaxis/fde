# Worker report — Stage 2 construction design packet

Task: `task_b76231d9c43e` (direct review follow-up on `task_22588684a574`),
dispatch `ctx_5831435ef21b`. Base: `84da46abb03626e76723a19ff374aa08998f42b6`.
Outcome: corrected design packet, **no source code change**.

## Files

- `docs/plans/2026-10-30-stage2-construction-packet.md` — updated, 248 lines,
  corrections committed as `docs(stage2): correct construction packet
  accounting, bindings and continuity` on top of `c7e865f`.
- `WORKER_REPORT.md` — this file, intentionally untracked for coordinator
  archival.

No source, root manifest, `AGENTS.md`, `IMPLEMENTATION.md`, original
documentation or preview was touched.

## Corrections from the second review (A–H)

- **A. No independent version reservation.** All `13`/`2` literals are gone;
  the packet uses `v_next`, defined as the coordinator-reserved schema and
  service version assigned after the freeze/G17 gates. The only remaining
  mention of `13` is the explicit disclaimer "not `13` here".
- **B. Exact per-tick accounting.** Materials
  `initial == remaining + consumed + released`; wages
  `initial == remaining + paid + released` with `initial =
  wage_per_worker_tick × labor_ticks × reserved_slots` and `reserved_slots`
  frozen at `HireLabor`. One `WageRow` per labor tick; `Work(t)` releases that
  row then transfers to same-site worker accounts inside one
  `World::transaction`, so un-released rows stay spendable-blocked; a cross-site
  worker yields `Blocked([CrossSitePay])` with rollback. `Complete` uses
  `settle_reservation`; `Cancel` releases only unsettled/unpaid rows.
- **C. Real binding installation.** Completion atomically installs the dynamic
  definition **and** the `ServiceBinding` rows plus their matching
  `ActionBinding`s; a definition alone grants nothing. Tests assert the real
  `ServiceAssessment` fields (`service_id`, `is_available()`) rather than
  fabricating `Unavailable(...)`. 6/7/8 are marked daily_life fixture examples.
- **D. Start/Resume evidence.** Both variants now carry `HostSiteEvidence`; a
  stale attestation is `Blocked([StaleEvidence])`, the project's own claim never
  counts as `occupied`, and `site_claims` blocks a second project on the same
  site.
- **E. Authority continuity.** `Authorize` records an `authority_office`;
  completion/resume accept any active titular or acting holder, so an active
  co-holder or eligible temporary holder continues the project and only a vacant
  office yields `Interrupted(AuthorityUnavailable)`.
- **F. Workforce replacement and exclusivity.** `ReplaceWorker` keeps
  `reserved_slots`/`wage_initial`/`wage_remaining` and inherits remaining rows; a
  wrong crew size is `Blocked([WorkforceCountMismatch])`; a named worker cannot
  also hold a pending/suspended action, be in operations personnel, move, or sit
  in another project's `labor_use`, and a construction-claimed facility cannot
  admit `Produce` in the same tick (production labor stays anonymous).
- **G. RED wording.** The section is titled "PROPOSED RED, expected but **not
  observed here**" and states every RED is a prediction, not an observation.
- **H. Chain alignment.** The parts-workshop fuel is a versioned blueprint
  parameter, not an invariant, and the replenishable materials chain is an open
  interface to be reconciled with the recovery packet through the coordinator.

## Synthesis decisions received during the follow-up (applied)

- **`v_next` only** for shared schema numbers — no independent `13`/`2` claim.
- **Dynamic completion installs bindings and access**, not a definition alone.
- **One named worker per tick** across every store: actions, service staffing,
  operations and construction; production labor stays anonymous.
- **Payroll is a payment resource** (`wage_resource`) and is never derived from a
  goods catalogue price, keeping the payroll/goods-price distinction explicit.
- **Scenario owner reconciles the single chain catalogue**
  (finite materials / renewable access / fuel / parts); the packet's blueprint
  numbers and fuel-at-completion values remain proposals.
- Existing previews were left untouched, and no implementation was started.

## Checks run (read-only)

- `wc -l` → **248** lines (target 150-250); four code fences (two balanced
  blocks); all `../../crates/...` links resolve.
- `rg` for stale claims: no `version: 2`, `version 2`, `SCHEMA_VERSION 12` or
  fixed `13`; the only `13` is the explicit "not `13` here" disclaimer.
- Verified against source before writing: `stage_transfer` enforces same
  location and spends only `available` (reservation-excluded)
  [economy.rs:1964-1998]; `settle_reservation` and private `transfer_reserved`
  semantics [economy.rs:2197-2263]; `ActionBinding` fields
  [actions.rs:32-38]; `validate_services` binding requirement
  [services.rs:844-857]; office `Assignment`/`titular`/`acting`
  [institutions.rs:121-157, 761-790].

## Tests NOT run (by instruction)

No build, test, clippy, fmt, viewer or browser run. The 12 specs are proposed;
none was executed and none is reported as observed failing.

## Decisions / open items

- Wage rows are one-per-labor-tick so partial settlement is exactly
  representable without partial-release APIs; recommended coordinator hook is
  exposing `Economy::transfer_reserved` to avoid a transient available balance.
- `reserved_slots` is immutable by design; changing crew size requires a future
  explicit re-budget command, not an implicit recompute.
- Coordinator decisions remain in §9: `v_next` assignment, `fde-types` IDs,
  dynamic-service store shape, `SCHEMA_VERSION` freeze at G17,
  `RESERVED_CAUSES`/`CapacityPool` ownership, and recovery-packet chain
  alignment.
- Stage 2 still gated on the pending v1 freeze and G17. Nothing frozen, pushed
  or merged. No rate-limit or model-switch event occurred.
