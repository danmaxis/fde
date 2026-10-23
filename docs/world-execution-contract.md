# World execution integration contract

Status: implementation target for gates 08/07, not evidence that the composed runtime exists.

## Ownership

One composed core World owns one tick, people, economy, institutions, justice, rule configuration and causal events. Subsystem state must not contain independent clocks that can advance separately. The host supplies resolved canonical observations, route/capability summaries and explicit authority outcomes; no live provider/game query occurs while resolving a tick.

People produce costed action intents and feasibility explanations. Economy alone owns inventory/reservations. Institutions receive eligibility summaries derived from the same people state. Justice supplies findings/custody outcomes; cross-store suspension/restoration happens transactionally in World, never by assuming arrest means guilt.

## Atomicity

Every cross-store operation validates against a candidate state and commits only if all dependent effects and invariant checks succeed. This includes food purchase plus need relief, wages plus employment effects, shipment reservation plus dispatch, custody plus suspension/temporary appointment, and organizational transforms plus remapping assets/contracts/offices/relationships.

If an individual command is rejected, that command changes no domain data. Other accepted operations and ordinary tick progression can still occur in the same tick. Rejection records are audit results, not false domain facts. Unexpected tick/invariant failure rolls back the complete candidate tick and its staged events.

## Versioned phase order

1. Validate ordered canonical inputs, optimistic versions, message IDs and required capabilities.
2. Apply authoritative life/custody/location observations before any decisions, preserving unknown/stale states.
3. Update deliveries and availability.
4. Apply declared production and maintenance without duplicating native flows.
5. Apply consumption, contract settlement, wages and arrears.
6. Update needs and eligibility.
7. Generate and explain feasible actions, then select according to configured policies.
8. Resolve costed activities and operational events.
9. Process legal findings, suspension/vacancy, governance and lifecycle; revalidate any affected activities.
10. Validate all references, balances, assignment/cardinality and life/custody invariants.
11. Commit events/diffs and calculate canonical domain hash.

Within each phase use stable IDs. External authority and world-specific precedence were resolved by the host, not reinterpreted here. New same-tick follow-up work is bounded and explicitly queued; event handlers do not recursively trigger an unbounded cascade.

## Persistence and control

Record scenario/schema/rules/engine versions, seed and random strategy, ordered external observations/commands/configuration edits, acceptance order, deduplication results, pending effects and save/epoch identity. Snapshots continue from a tick; replay reconstructs from the same inputs. Do not treat the explanatory event log as a substitute for the input log.

Canonical hashes exclude presentation, wall-clock performance, pacing, diagnostics and browser connection state. Domain facts, rule configuration and pending domain commitments are included. Internal random outcomes must derive from a versioned seed/identity/system/tick strategy or persist sequential RNG state.

Pause/resume/speed affect pacing only. Explicit step advances exactly the validated requested count within a bounded batch. Read-only inspectors and configuration metadata queries do not mutate World. Actual parameter changes are explicit audited inputs; reset uses a retained immutable scenario, not the already-mutated current state.
