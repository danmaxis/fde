# Stage 2 ledger

Authoritative plans: `docs/plans/2026-10-30-stage2-execution-map.md`, the travel packet
`docs/plans/2026-10-30-stage2-travel-packet.md`, and the Wave 0 travel contract
`docs/plans/2026-11-17-stage2-travel-wave0.md`.

ADR-0006 (v1 freeze) is still proposed. The user started Stage 2 on 2026-11-17 without
approving the freeze, so every Stage 2 change stays additive and byte-neutral for
existing saves until the freeze question is answered.

## Travel slice 1 — conserved purse (coordinator, 2026-11-17)

Base `62610c5` (`refactor(fde-core): split World ingress and integrity checks out of
world.rs`).

- **RED:** `cargo test -p fde-core --test world_travel_cargo` failed to compile with 12
  errors (E0432 for `CargoLine`, `CargoStatus`, `TravelCargoRequest`; E0599 for
  `start_travel_with_cargo`, `travel_cargo`, `recover_travel_cargo`).
- **GREEN:** the same command, 10 passed, 0 failed. Full `scripts/verify.sh` (with
  `CARGO_INCREMENTAL=0`): exit 0, 2,429 passed, 0 failed, 5 ignored. A first run hit
  "No space left on device" while linking; the regenerable `target/debug/incremental`
  (38 GB) was removed before the rerun.
- **Mutation checks:** disabling `validate_travel_cargo` fails
  `tampered_cargo_state_is_refused_at_load`; removing the arrival credit fails
  `arrival_credits_the_destination_exactly_once`. Both were restored.
- **Changed files:** `crates/fde-core/src/economy.rs` (cargo records, `validate`
  accounting, witness-gated `cargo_depart`/`cargo_settle`, four ledger operations),
  `crates/fde-core/src/world/travel_cargo.rs` (new), `crates/fde-core/src/world/movement.rs`
  (accessors and the arrival, relocation and status hooks), `crates/fde-core/src/world.rs`
  (module, re-exports, validation order), `crates/fde-core/tests/world_travel_cargo.rs`
  (new).
- **Decisions:** see the Wave 0 note. Native-observed actors get no purse; the economy
  owns the records because its `in_transit` invariant must explain them.
- **Known gaps:** recovery of `Inaccessible` cargo after release or death; native
  carriage; a person-account ownership remap while cargo is live would fail validation
  (no current rule remaps person accounts); the return-leg acceptance with local
  spending waits for the wallet rebind (slice 3).

## Travel slice 2 — recorded opportunity knowledge (coordinator, 2026-11-17)

Base `7fa05a9`. Packet §3.1 and test spec 10, core half.

- **RED:** `cargo test -p fde-core --test world_travel_knowledge` failed to compile with 25
  errors (E0432 for `OpportunityKind`, `OpportunityKnowledge`, `OpportunityRecord`,
  `RecordedAvailability`; E0599 for `apply_opportunity_record`, `opportunity_knowledge`,
  `known_opportunities`).
- **GREEN:** the same command, 8 passed, 0 failed. Full `scripts/verify.sh`
  (`CARGO_INCREMENTAL=0`): exit 0, 2,445 passed, 0 failed, 5 ignored.
- **Mutation checks**, each failing at least one test and then restored: no
  `validate_knowledge`; exclusive instead of inclusive expiry; no superseding of older
  records; no observer existence check.
- **Contract:** `OpportunityRecord { schema_version: 1, input_id, observer, site, kind,
  subject, availability, observed_at == tick, expires_at >= observed_at (inclusive),
  source, proof }`. Kinds rank Service, Job, Route, Market. `Known { capacity: 0 }` is a
  known zero, distinct from `Unknown`, `Unsupported`, `TemporarilyUnavailable`, a stale
  record and `NotRecorded`. The latest record per `(observer, site, kind, subject)` wins.
  `known_opportunities` lists current records by `(kind, input_id)`. Idempotent by
  `input_id`; a different payload is `ConflictingInput`. Stored as the World field
  `knowledge`, omitted when empty and refused when explicitly `null`.
- **Changed files:** `crates/fde-core/src/world/knowledge.rs` (new),
  `crates/fde-core/src/world.rs`, `crates/fde-core/src/world/wire.rs`,
  `crates/fde-core/tests/world_travel_knowledge.rs` (new).
- **Known gaps:** no host, CLI or server path injects records yet (Wave 3); the
  "no travel without a record" half of test 10 belongs to the runtime policy (Wave 2);
  records are never pruned, so long runs grow the list.

## Travel slice 3 — explicit post-travel wallet rebind (coordinator, 2026-11-18)

Base `b65e47f`. Packet §3.5 (decision §8.2) and test spec 6.

- **RED:** `cargo test -p fde-core --test travel_destination_spending` failed to compile
  with 9 × `E0599 no method named rebind_actor_account`, the RED named by test spec 6.
- **GREEN:** the same command, 4 passed, 0 failed. Full `scripts/verify.sh`
  (`CARGO_INCREMENTAL=0`): exit 0, 2,453 passed, 0 failed, 5 ignored. A first run failed one case because the
  test itself was mis-specified: it used the already-bound home wallet as the "wrong site"
  wallet, which is a documented no-op. The case now uses the unbound purse at the home site.
- **Mutation checks:** removing the site check fails
  `rebind_refuses_invalid_selections_without_changing_anything`; removing the rules
  snapshot fails all three state-changing tests; removing the pending-action check fails
  `rebind_waits_for_a_pending_action`; removing the movement check fails
  `rebind_waits_for_a_native_departure_to_resolve`. All were restored. Removing the early
  owner check survives, because the transaction's `validate_actions` refuses a foreign wallet
  with the same `InvalidBinding` and leaves the World unchanged; the early check is defence
  in depth. A separate "wallet already bound to another actor" check was removed as dead
  code, since `validate_actions` already requires every bound wallet to be owned by its actor.
- **Contract:** `World::rebind_actor_account(actor, account) -> Result<ActorBinding,
  WorldError>`. `InvalidBinding` for an unbound actor or an unknown or foreign wallet;
  `Busy` while an action is pending; `InvalidMovement` unless the actor is `KnownAt(site)`
  with no active journey or native request and the wallet sits at that site. It rewrites
  only `ActorBinding.account`, bumps `rules_revision` and captures a `RulesSnapshot`, which
  is the history entry: earlier snapshots keep the previous binding, so earlier receipts
  keep validating. It is open after receipts exist, unlike `bind_actor`. Rebinding to the
  wallet already bound is a no-op without a new revision. No new canonical state, so saves
  stay byte-identical.
- **Round trip (test 6):** home settlement → cargo leg home→town → wrong-site evaluation
  stays `KnownUnavailable` → rebind to the town wallet → autonomous `Work` paid at the town
  → cargo leg back funded from the town wallet → rebind home. The home wallet never
  relocates, each receipt names the wallet local to the actor, per-resource totals over all
  accounts equal the opening, the save round-trips, and a replay is byte-identical.
- **Changed files:** `crates/fde-core/src/world/actions.rs` (the rebind; the packet's
  `world/actors.rs` does not exist, bindings live in `actions.rs`),
  `crates/fde-core/tests/travel_destination_spending.rs` (new).
- **Known gaps:** no host, CLI or server command issues a rebind yet; the runtime never
  rebinds on its own (the policy that would, after arrival, is Wave 2); a rebind does not
  check life or legal status, which action admission still gates.
