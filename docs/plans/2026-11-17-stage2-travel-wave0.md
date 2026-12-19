# Stage 2 travel — Wave 0 contract and first slice

Status: started by the user on 2026-11-17 ("commit it and start stage 2 with travel").
Base: `62610c5` on `g07-integration`.

This note settles the travel packet's coordinator decisions
(`2026-10-30-stage2-travel-packet.md` §8) that the first slice depends on, and fixes the
first slice's exact contract. The execution map's shared decisions still apply.

## Freeze compatibility

ADR-0006 (v1 byte-for-byte freeze) is still **proposed, not approved**: starting Stage 2
was not taken as approval. Stage 2 work therefore stays additive so that freezing `62610c5`
later stays possible:

- No change to the v1 runtime pipeline, phases, inputs, events or reason codes.
- New canonical state is omitted when empty, so every existing save, fixture and replay
  serializes to the same bytes and hash.
- No World or Economy schema bump yet. The coordinator reserves the Stage 2 version
  together with the runtime pipeline version when the first populated field reaches a
  runtime profile (Wave 2).

## Decisions (packet §8)

1. **Private capability, not a shipment (§8.1): approved.** The purse is economy state,
   because `Economy::validate` ties every `in_transit` bucket to the records that explain it.
   The economy holds `travel_cargo` records. Only a crate-private `CargoWitness`, which
   only `world::travel_cargo` can build, unlocks the economy's cargo transitions. There is
   no public economy entry point and no purpose-string guard.
2. **Wallet rebind in core (§8.2): approved, deferred to slice 3.** The home wallet is
   never moved or auto-selected.
3. **Construction registration path (§8.3): not decided here.** Owned by the
   construction wave.
4. **Planner cadence (§8.4): profile data, Wave 2.**
5. **Emergency threshold (§8.5): still the user's decision.** No value is approved, and
   the emergency override stays off until one is.
6. **Native-observed purse timing (§8.6): no purse until host confirmation.** Core cannot
   observe a native departure, so a native actor's travel cargo is refused
   (`InvalidMovement`) with no balance change. This removes the packet's `Reserved`
   window and its release-on-expiry rule. Native carriage is a recorded gap until the host
   contract gives core a confirmed departure.

## Slice 1 — conserved purse on FDE-logical journeys

Departure, arrival, interruption and recovery are one transaction each. There is never a
state in which departed stock is `available` at the origin.

| Status | Stock sits | Reached by |
|---|---|---|
| `InTransit` | `in_transit` on the purse (origin) account | `start_travel_with_cargo` |
| `Credited` | `available` on the destination account | arrival in `progress_travel` |
| `Stranded` | `in_transit` on the purse account | relocation that interrupts the journey |
| `Inaccessible` | `inaccessible` on the purse account | detention or death that interrupts it |
| `Recovered` | `available` on a confirmed site account | `recover_travel_cargo` from `Stranded` |

API (core):

- `World::start_travel_with_cargo(actor, route_id, TravelCargoRequest { purse,
  destination_account, lines }) -> (TravelOutcome, cargo_id)`. Both accounts are
  `Person(actor)`-owned, the purse at the route origin and the destination account at the
  route destination, distinct. Lines are strictly increasing by resource with
  `quantity > 0`. Route costs and fees are paid from the purse, as in `start_travel_at`.
- Arrival credits the bound cargo inside `progress_travel`, so a confirmed arrival and its
  credit cannot be separated.
- `World::recover_travel_cargo(cargo_id, relocation_input_id, account)` requires a
  recorded relocation of the actor to `KnownAt(site)` at or after the interruption, the
  actor still at that site, and an actor-owned account at that site.
- `World::travel_cargo()` reads the records.

Ledger: `cargo_depart` and `cargo_retain` are bucket movements; `cargo_arrival` and
`cargo_recovery` are transfers. Every entry's cause is `travel_cargo:{id}`.

Invariants checked on every validation, including at load: each record links to exactly
one journey of its actor; the accounts match the journey's endpoints; the status agrees
with the journey (`InTransit` while travelling or paused, `Credited` only after arrival,
`Stranded`/`Inaccessible` only after a recorded relocation or status interruption); and
`Economy::validate` counts `InTransit` and `Stranded` lines in the `in_transit` bucket.

Known gaps after slice 1: recovery of `Inaccessible` cargo after release (closed
2026-11-19 by `reclaim_travel_cargo`, see the ledger) or death (estate), native carriage, the return-leg acceptance with spending (slice 3, needs the
rebind), recorded opportunity knowledge (slice 2), and runtime policy (Wave 2).

## Next slices

2. `world/knowledge.rs` recorded opportunities (packet §3.1, test 10).
   Done 2026-11-17 (core half); see the Stage 2 ledger.
3. `rebind_actor_account` and the positive round trip with local spending (§3.5, test 6).
   Done 2026-11-18; see the Stage 2 ledger.
4. `DestinationDecision` validation in core (§3.4, test 11 core half).
   Done 2026-11-19; see the Stage 2 ledger. Coordinator decision: an accepted
   decision starts its journey in the same transaction (no separate travel command),
   so a validated decision cannot go stale before departure.
5. Runtime travel policy and cadence (Wave 2, coordinator reserves versions first).
