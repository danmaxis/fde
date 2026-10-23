# G08 worker: complete economy

Blocked until coordinator accepts G13. Read AGENTS.md, domain-acceptance.md, world-execution-contract.md, FDE-05 and resources.rs. Own only `crates/fde-core/src/economy.rs` and `crates/fde-core/tests/economy.rs`. Coordinator owns root manifests/lib module declarations. Use fde-types, serde, and crate::resources only; do not couple to people/institutions or providers.

Implement E01-E08 as finite executable policies:

- Typed account owners (person/organization), optional stock locations; JSON-safe map keys and stable IDs for contracts/reservations/shipments/offers/entries. All mutations checked/atomic. Explicit initialization/import/production/consumption/loss reasons and ledger causes.
- Available/reserved/in-transit/inaccessible quantities, conservation, transfers, consume, reserve/release and reservation settlement. Same-account and duplicate IDs diagnosed; insufficient resources or target overflow changes nothing. Reject physical inter-location transfer without explicit shipment; ownership transfer at same stock location is valid.
- Catalogue validation on every ingress; stock must be transferable when used in a trade. The stock convenience constructor currently defaults `transferable=false`, so fixtures must explicitly opt in.
- Conditional production with declared source, capacity, labor, access, maintenance and required inputs; only FDE-authoritative flows credit FDE stock. No feature-only production or native-capacity-to-stock conversion.
- Offers, acceptance, reserve both goods/payment, settlement/cancel/fail; local settlement vs shipment; recurring supply/work contracts, cadence, wages, arrears, partial-failure handling, paid-once per period. No free money from trading. Deterministic bounded scarcity pricing.
- Shipment dispatch/arrival/blocked delay/diversion/explicit loss/tariffs/capacity; dispatch removes available origin stock, delivery credits only once. Accept prevalidated immutable route summaries and durations; never query provider or invent a route. Without locations local abstract supply remains functional.
- Operational capacity min over resources/personnel/vehicles/facilities/access/authorization; actual execution atomically consumes costs; influence/dependence helpers preserve direction and alternatives. No single universal resource enum or power score.
- Validation and complete JSON roundtrip for all state; history persists. Reject malformed data with errors, not panics. Expose straightforward public constructors/accessors and `validate()` for a future composed World. No hidden mutable clock; methods receive Tick.

Test FIRST and observe failures. Add named tests covering each requirement family, including all failure atomicity and idempotent completion, no negative/duplicate spending, native authority, nonbinding bottleneck, wages/arrears, trade cancellation, shipping delivery/blockage/loss/diversion, pricing/dependence, and JSON state with nonempty maps. Preserve existing tests. Run targeted tests and clippy; do not claim an API or enum is implemented behavior. Return exact API/integration hooks, failure/pass outputs, changed files and gaps. No subagents/commits/root edits.
