# ADR-0006 — Proposed sequential v1 baseline and pre-freeze save policy

Status: proposed; no byte-for-byte freeze has been approved.

Note (2026-12-18): asked whether the freeze had been approved, the user
answered "Dont freeze". This policy is not in force. The pinned-output check
(`scripts/check-v1-freeze.py`) stays as a guard against unintended change
and promises no compatibility.

## Activation

The first supported sequential v1 baseline will be one exact integrated Git
revision, named in a subsequent acceptance record after all G07 blockers are
resolved, independent review is addressed, full verification passes, and the
user explicitly approves the freeze. Earlier successful component checks do
not activate this policy. G17 implementation remains gated behind G07.

## Compatibility boundary

The accepted baseline freezes the complete sequential contract together:
pipeline phases and job order, immediate and scheduled input semantics, seed
and builder rules, IDs, events and causal parents, payloads, reason codes and
canonical messages, persisted cursors, JSON/hash views, versions and golden
fixtures. ADR-0005 records the approved judicial phase behavior. Profiler,
browser and process diagnostics remain outside canonical state.

Future changes that alter those bytes require an explicit versioned contract
or migration; the simultaneous pipeline gets its own version and preserves
the accepted v1 replay contract. Optional fields omitted when empty are not
permission to silently reinterpret populated data.

## Files written before activation

Pre-freeze snapshots and scarcity fixtures have no forward-compatibility
guarantee. A file may be loaded only when the normal validated loader accepts
its declared versions and reproduces its full canonical state and hash. A
successful load is evidence for that file, not a promise to support every
earlier builder revision.

Incompatible files are refused with the existing typed version, snapshot or
replay validation error. No missing kind, unknown value, stale observation or
unsupported feature is silently translated into Standard, known zero or a
different authority. The original file remains intact. No automatic migration
or byte-for-byte support for old scarcity builders is promised.

If migration is added later, it must be an explicit operation with declared
source/target versions, preserved provenance, testable domain invariants and
a newly validated output. It must never bypass canonical load validation or
mutate original documentation or save files in place.

## Remaining evidence before activation

Connected spatial laboratory and its real-listener browser scenario; final
integrated runtime/core-only/frontend/replay and 240-tick checks; dependency
boundary audit; independent acceptance review; an exact accepted revision;
and the user's approval. No current revision is represented as frozen here.
