# Worker report: facility backed service admission

## Outcome

Implemented versioned World service definitions and separate actor/action
bindings backed by real facility assets, owner/site identity, and the existing
`AssetRole::Facility` capacity. Admission assessment and action start use the
same availability rules; current claims, tick quota use, staff, and lifecycle
events are validated and serialized, with empty service state omitted to keep
legacy empty World serialization unchanged.

An authorized organization merge that novates an actively claimed facility
suspends the dependent physical action inside the lifecycle transaction,
releases its reservations, staff, and service capacity, and preserves the
original intent and interruption history. A later resume fails atomically
while the service declaration still names the prior owner; completed service
history remains valid after a later merge.

## Changed files

- `crates/fde-core/src/people.rs`
- `crates/fde-core/src/world.rs`
- `crates/fde-core/src/world/actions.rs`
- `crates/fde-core/src/world/services.rs` (new)
- `crates/fde-core/src/world/rules.rs`
- `crates/fde-core/src/world/operations.rs`
- `crates/fde-core/src/world/legal.rs`
- `crates/fde-core/src/world/lifecycle.rs`
- `crates/fde-core/tests/world_services.rs` (new)
- `WORKER_REPORT.md` (new, intentionally not committed)

## Test evidence

- RED: before service implementation, `cargo test -p fde-core --test
  world_services` failed to compile because the public service types and
  bootstrap/assessment APIs were absent.
- RED: the first full core-only run found empty-service World deserialization
  rejected with `InvalidConfiguration`; `validate_services` was requiring a
  service declaration snapshot even when no service state existed.
- GREEN: after the empty-store ingress fast path,
  `cargo test -p fde-core --no-default-features` passed, including the six
  library tests, existing integration targets, and doc tests. This full run
  preceded the later narrow lifecycle suspension hook.
- RED/GREEN: the overstaffed claim plus matching forged event regression first
  passed ingress, then failed after exact staffing validation was added.
- RED/GREEN: the active service merge regression first failed with
  `InvalidReservation`; after the approved lifecycle hook it passes and checks
  suspended state, released staff, save/load equality, failed resume rollback,
  and failed authorization rollback.
- GREEN on final source: `cargo test -p fde-core --test world_services` passed
  **19 tests**; `cargo test -p fde-core --test world_lifecycle_assets --test
  world_status` passed **12 + 8 tests**. `git diff --check` passed.

## Decisions and known gaps

- A usable facility has `AssetDescription.type_name = "facility"`, nonempty
  `metadata.facility_kind`, a declared owner and logical site, and a registered
  `AssetRole::Facility` capacity. Bootstrap checks aggregate concurrent limits
  for service definitions sharing one facility.
- Service definitions and bindings are immutable version 1 bootstrap state,
  captured in `RulesSnapshot`; claims and events retain action, intent, and
  rules-revision provenance. Per-tick quota lookup uses ordered binary search;
  full event replay runs on World ingress, while normal admission inspects only
  live claims and the current tick.
- `ActivityInterruptionReason::ServiceUnavailable` is additive. Staff custody
  or death suspends dependent work and permits explicit resume only after
  current staffing checks succeed.
- Full `fde-core` and workspace suites were not rerun after the final lifecycle
  follow-up; the coordinator owns those final acceptance runs. No 1000-tick
  characterization was run. Site changes outside the authorized organization
  merge path have no service-specific lifecycle suspension hook.
- Runtime/scenario/CLI integration remains runtime/coordinator-owned.

## Commits

- `434210a` `feat(fde-core): add facility-backed service admission`
- `4719b55` `fix(fde-core): suspend services on asset novation`
- `d602adb` `test(fde-core): cover service lifecycle provenance`
- `12b641d` `test(fde-core): harden service capacity ingress checks`
