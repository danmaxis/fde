# Worker report — Stage 2 travel design packet (revision 2, review corrections)

Task: `task_cf19849fab5c`, dispatch `ctx_cba2902647b3`, base `84da46a` (+ prior packet commit
`4b86090`). Outcome: **blocking review findings corrected in the packet; no production code,
contract, manifest or original documentation changed.** Stage 2 remains gated after the pending v1
freeze and G17.

## Files

- Modified (committed): `docs/plans/2026-10-30-stage2-travel-packet.md` — revision 3, 362 lines.
- Modified (untracked, for coordinator archival): `WORKER_REPORT.md` (this file).
- No other file edited; no root `Cargo.toml`/`Cargo.lock`, `AGENTS.md`, `IMPLEMENTATION.md` or
  `FDE_Documentacao_v0.2` change.

## Review findings and how each was resolved

1. **Physical conservation (blocking).** The purse now has a real departure boundary instead of one
   state doing both jobs. `Reserved` (stock `reserved` on the origin account, actor still
   `KnownAt(origin)`) is the only releasable state, and `cancel` is the only exit to origin
   `available`. `InTransit` (stock `in_transit` on the origin account, owner retained, no location
   asserted) exits only to `Credited`, `Recovered` or `Inaccessible`; custody/death/interruption
   call `retain` and never credit origin. A `Credited`/`Recovered` state requires a confirmed
   arrival or a receipted host recovery/return observation, so a mid-trip death can no longer
   teleport stock home. For `FdeLogical` authority reservation and departure are the same
   transaction, so the unsafe window does not exist at all.
2. **Primitive protection.** The purpose-string prefix is demoted to a ledger annotation and is
   explicitly not a guard. The economy operation is a private capability: `TravelCargoProof` lives
   in `world::travel_cargo` as `pub(super)` with private fields and a `pub(super)` constructor, and
   `apply_cargo_transition` is `pub(crate)`, accepts `&TravelCargoProof`, and takes no account
   argument (`CreditAt`/`RecoverAt`/`ReleaseAt` derive the account from the validated proof). World
   validates the receipted journey (`Arrived`, `to == destination`, arrival tick, `KnownAt`), the
   same-owner endpoints and the cargo's `journey_id` before constructing the witness.
3. **Positive destination spending.** New §3.5 proposes `rebind_actor_account(actor, account)` —
   validated owner/location/no-pending/no-journey, rewrites only `ActorBinding.account`, records
   history and a `RulesSnapshot`, and leaves the home wallet's location and balances untouched.
   New test 6 is the full positive acceptance: funded outward trip → confirmed arrival → rebind →
   real `ActionKind::Work` settlement at the destination → funded return → confirmed home arrival,
   with per-resource totals and a replay hash. The existing wrong-site negative is retained as
   test 7.
4. **Real signatures.** Test specs now use `apply_relocation(RelocationObservation{input_id,
   subject, observed_at, position, source, proof})` and `apply_status(StatusObservation{input_id,
   subject, observed_at, change, source, proof})`. I verified that `LifeChange::Detained` **does**
   exist (`crates/fde-core/src/world/legal.rs:17-21`, `Detained | Released | Dead`), so the specs
   use it with the verified field set rather than a guess.
5. **Runtime tick order.** §3.7 places cargo transitions inside the verified order (commands with
   status first → arrivals/maintenance/production/contracts → needs → decisions → prior activities
   → journeys with arrival credit → planning cadence) instead of a new ad-hoc phase.
6. **Policy is configuration.** §3.4 now states 30/60/4 are audited, replayable **profile
   defaults**, changed through a versioned rules revision with a `RulesSnapshot`; only §4 remains
   non-configurable. The emergency threshold is recorded as an open proposal (10 suggested, not
   approved) and appears in the decisions list.
7. **Native expiry.** Release on route `expires_at` applies to `Reserved` only; departed cargo is
   never refunded by expiry, and an unresolved native confirmation stays retained (test 9).
8. **Construction duplication.** §3.6 is now a summary with constraints and a link to the
   coordinator-owned contract; the conflicting `Blueprint`/`ConstructionProject` struct definitions
   were removed.
9. **Execution-map synthesis (second follow-up).** Destination policy and the organization planner
   are now runtime-owned (§3.4, §3.7); core only accepts the ordered `DestinationDecision` and
   validates invariants, never scoring. Construction completion must install `ServiceBinding` rows
   and access lists, not a definition alone (invariant 11, test 13); payroll is explicitly distinct
   from a supply contract's goods price; a person holds one named claim per tick across actions,
   staffing, operations and construction (invariant 12); and the materials/renewable/fuel/parts
   catalogue is scenario-owner owned, with this packet's alternatives left as proposals.

## Exact checks run

Read-only investigation only; no builds, no tests (docs-only task):

- `rg`/`sed` on `crates/fde-core/src/world/legal.rs` to confirm `LifeChange` variants (`:17-21`)
  and `StatusObservation` fields (`:25-32`), and on `world/actions.rs` for `bind_actor` /
  `configuration_open` (`:245-267`) and `bound_wallet_is_elsewhere` (`:1043`).
- Re-read `crates/fde-runtime/src/lib.rs:1130-1200` to confirm journey progress runs after needs,
  decisions and prior activities (`:1149-1172`).
- `awk` section-length check and `wc -l` on the packet; `git diff --stat`.
- `orca orchestration check` at the start of this follow-up and again before completion.

## Tests NOT run

None. No build, `cargo test`, `cargo fmt`, Clippy, viewer tests or browser checks; the change is a
single Markdown document and the task excluded builds. The test specs are proposals, not executed
evidence.

## Decisions and known gaps

1. Packet is 362 lines, above the 150–250 guidance, because the conservation state table, the
   private-capability contract, the runtime/core ownership split and 13 test specs were kept
   explicit across two review rounds; earlier revisions were 285 and 324 lines. The second
   follow-up asked for targeted patches rather than regeneration, and the remaining changes were
   applied as patches.
2. Open for the coordinator: the private capability vs `Shipment` fallback; `rebind_actor_account`
   placement in core; the versioned service-registration path for completed construction; cadence
   placement; the emergency threshold value; native purse timing.
3. No acceptance is claimed; agent completion is not coordinator acceptance.
