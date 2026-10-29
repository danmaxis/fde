# Worker report: daily life service review fixes

## Changed files

- `crates/fde-core/src/world/actions.rs`
- `crates/fde-core/src/world/movement.rs`
- `crates/fde-core/src/world/services.rs`
- `crates/fde-core/src/world/split.rs`
- `crates/fde-core/tests/world_services.rs`

## Behavior implemented

- Added transactional `cancel_suspended_action`: missing people error, no pending action returns `false`, active actions return `Busy`, and suspended actions clear the pending action and service claim while recording cancellation without settling benefits.
- Prevented cancelled activity from being admitted again during the same tick, which could recreate its original `IntentId`; ingress rejects duplicate original `Admitted` event identities even when a cancellation event intervenes.
- Prevented same-tick re-admission after a cancellation, which could otherwise recreate the same `IntentId`; service history ingress also rejects duplicate original `Admitted` identities.
- Rejected service-bound action templates with `requires_freedom == false` in service validation. This applies during bootstrap validation and persisted World ingress; non-service templates are unchanged.
- Accepted relocation now suspends active service claims for the relocated recipient or staff member when their observed position no longer matches the facility site. Same-site relocation does not suspend. Logical travel by currently claimed staff is rejected as `Busy`.
- Successful resumes now consume per-tick quota through the same helper as admissions. Replay validation counts both `Admitted` and `Resumed` at their event tick.
- Authorized split suspends claims only when their bound facility is among the selected moved assets; the enclosing World transaction preserves rollback behavior.
- Renamed the malformed asset-history ingress regression and made it prove rejection with service claims/declarations removed. The existing valid authorized merge tests continue to cover service suspension on lifecycle ownership change.
- Added regressions for same-site versus away staff relocation, claimed-staff logical travel rejection, cancellation after all eligible staff die, save roundtrip after cancellation, and tampered quota history.

## RED/GREEN evidence

- Cancellation API initial target compile failed with `E0599: no method named cancel_suspended_action`; after implementation the explicit cancellation service test passed.
- Same-tick cancellation regression RED: `cancellation_does_not_allow_same_tick_intent_id_reuse` failed because a second action start succeeded. GREEN: test passes after the activity-history guard; next-tick admission succeeds with a distinct intent.
- Relocation RED: `authoritative_relocation_suspends_service_and_preserves_intent` failed because the authoritative relocation returned an error while an active service claim remained. GREEN: relocation succeeds and the activity is suspended with `ServiceUnavailable`, preserving the claim intent.
- Resume quota RED: `resumes_consume_the_service_per_tick_quota` failed because a second suspended action resumed successfully on the same tick. GREEN: second resume rolls back unchanged; it succeeds on the next tick with the original intent.
- Nonphysical ingress RED: `ingress_rejects_nonphysical_service_action_templates` accepted a crafted World with current actions and all rule-history templates consistently changed to `requires_freedom == false`. GREEN: service validation rejects it.

Focused passing commands:

- `CARGO_TARGET_DIR=.task-target CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 cargo test -p fde-core --test world_services` — 27 passed.
- `CARGO_TARGET_DIR=.task-target CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 cargo test -p fde-core --test world_movement` — 14 passed.
- `CARGO_TARGET_DIR=.task-target CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 cargo test -p fde-core --test world_split_assets` — 13 passed.
- `cargo fmt --all` completed.

## Gaps / limits

- The nonphysical-template rejection has crafted consistent-ingress RED/GREEN coverage, but no separate genuine builder-only regression was added.
- Split suspension is hooked after the authorized asset move and existing split asset tests pass, but a composed authorized split fixture with moved and unmoved active services plus failure rollback was not added in this worker slice.
- No broad workspace/core suite was run; coordinator owns final broad verification.
