# ADR-0001: Core, host and environment boundaries

Status: accepted for implementation, subject to executable gate verification.

## Context

The v0.2 dossier describes a portable institutional simulator, an optional environment, game adapters and a separate visual laboratory. The user's full-domain request expands domain scope but does not make geography or presentation mandatory.

## Decision

- `fde-types` owns small serializable cross-layer IDs and checked quantities.
- `fde-core` owns deterministic social/economic/institutional rules and invariants. It does not query providers, access wall time, perform I/O, or choose between competing game observations.
- Environment interfaces describe immutable observations with provenance and availability. Concrete semantic/synthetic environments are addons, never core dependencies.
- The host resolves world-specific authority, source precedence, external-input tie-breaking, safety restrictions and manual balancing. Canonical resolved inputs are recorded before core execution.
- The runtime is a single writer; internal deterministic phase order and action eligibility remain core execution contracts. Host authority does not permit negative inventories, duplicate identities, or invalid office assignments.
- Native effects remain requests until confirmed. Protected-character policy can block requests, but cannot falsify a death already authoritatively observed.

## Institutional rule

Detention suspends an incumbent without deleting their assignment. A serving eligible co-holder covers the office when possible; otherwise an eligible temporary holder is appointed. A guilty finding removes the suspended holder. An innocent finding restores them and ends temporary service. The legal world profile defines when a finding is effective. Death is not suspension and cannot be undone by acquittal.

## Configuration

Rates, weights, thresholds, costs, durations and capability policies are validated and versioned. Sliders, presets and buttons consume metadata outside core. Runtime changes are recorded inputs; invariant checks cannot be disabled by a preset. No browser UI is claimed by a metadata-only implementation.

## Consequences

Shared contracts must not depend on domain crates. Integration tests must execute without any provider and with partial/semantic providers. Repeated observations, expired measurements and unknown capabilities cannot manufacture stock, routes, custody, or native effects. Save/epoch identities and input cursors must survive snapshots.
