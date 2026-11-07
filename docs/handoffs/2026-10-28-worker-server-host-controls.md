# WORKER_REPORT — server-host-controls (base e3abc52, uncommitted)

## Changed files
- `crates/fde-server/src/lib.rs` — `Control::Reset{kind}`, new `Control::Command{command_id, payload: Box<CommandPayload>}`, `ControlRequest.kind/payload`, `host_payload` subset gate, `command` route in `dispatch`; re-exports `CommandPayload`, `LaboratoryKind`.
- `crates/fde-server/src/runtime_backend.rs` — real kind in `scenario.id`, kind-switch reset, command enqueue, `limits`/`profiler_enabled` fields, `check_authored_people` (extracted, same behavior).
- `crates/fde-server/src/main.rs` — `--laboratory-kind standard|fuel_shortage|fde15`, `HELP`.
- `crates/fde-cli/src/main.rs` — `run --laboratory-kind` (same values; `--spatial` incompatible).
- `crates/fde-server/tests/host_controls.rs` (new, 8 tests), `tests/runtime_backend.rs` (HELP/usage/args test updates; `kind: None` in 5 `Control::Reset` literals), `tests/transport.rs` (Fake backend match arm for the new variant), `crates/fde-cli/tests/cli.rs` (1 new test).
- `docs/g07-live-protocol.md` — "Controls" section only.
Nothing else touched (no runtime/core/Cargo files).

## RED (before implementation)
`cargo test -p fde-server --test host_controls` → `0 passed; 8 failed`:
- `the_fde15_story_…`: `left: "laboratory" right: "laboratory-fde15"`
- `retries_conflicts_…`, `a_domain_rejection_…`, `only_the_small_…`, `an_oversized_…`: `404 {"error":{"code":"NOT_FOUND","message":"Unknown API route"}}` (expected 200/400/413)
- `reset_with_kind_…`: `reset to-fde15: {"error":{"code":"INVALID_JSON",…}}`
- `startup_scenario_id_…`: `left: "laboratory" right: "laboratory-fuel-shortage"`
- `invalid_kind_resets_…`: `left: 400 right: 422` (`INVALID_JSON`)

`runtime_backend` HELP test (after the transport change, before `main.rs`): `server_help_usage_lists_every_accepted_option_and_current_scheduling` FAILED `usage misses --laboratory-kind`.
`fde-cli` `laboratory_kind_selects_the_scarcity_fixture_and_replays`: `usage: unknown or inapplicable flag: --laboratory-kind`.
Caveat: the two new invalid-arg vectors in `binary_help_is_honest…` (`--laboratory-kind bogus`, `fde15 --population 4`) would also fail before the feature (unknown option), so they were not discriminating RED; the fde15/pop-4 case is meaningful only as a regression after.
Note: the story test needed two fixes of MY test (not weakening): the account owner JSON is `{"kind":"organization","id":1}`, and the court's single judge must be idle for legal staff, so the case is opened one tick after the custody tick (same cadence as `fde15_scenario.rs`). The release restores the titular assignment only after a real Innocent finding, so the story drives the whole case over HTTP.

## GREEN
- `cargo test -p fde-server -p fde-cli -j2`: fde-cli `cli` 10 passed; fde-server `host_controls` 8, `runtime_backend` 12, `transport` 13 passed; 0 failed.
- `cargo test -p fde-runtime --test admission_batch --test laboratory_kind --test fde15_scenario -j2`: 4 / 14 / 10 passed.
- `cargo clippy --workspace --all-targets -j2 -- -D warnings`: clean (after boxing the `Command` payload, `large_enum_variant`).
- `cargo fmt --all -- --check`: clean; `git diff --check`: clean. I ran `rustfmt --edition 2024` on the 8 Rust files I edited/created only (baseline was clean, so only my hunks changed).

## Wire shapes (all under `/api/v1/simulation`, same envelope as other controls)
- `POST /reset` `{…envelope, "seed":u32, "population"?:usize, "kind"?:"standard"|"fuel_shortage"|"fde15"}`. `kind` on any other route → 400 `INVALID_CONTROL`; unknown value → 400 `INVALID_JSON`. Runtime refusal → 422 `RUNTIME_INVALID_SCENARIO`, no mutation, no new instance ID, no revision change.
- `POST /command` `{…envelope, "payload":{"kind":"inject"|"status"|"justice", …}}`:
  - `inject`: `account, resource, amount (scaled int), cause`
  - `status`: `observation:{input_id, subject, observed_at, change:"detained"|"released"|"dead", source, proof}`
  - `justice`: `input:{input_id, observed_at, source, proof, due?, command:{kind:…}}` (runtime `JusticeCommand`)
  - Response: snapshot after acceptance (tick unchanged, `command_accepted` event, new hash/`state_version`). Applied at the next step with `command_applied`/`command_rejected`.
  - `request_id` = runtime `command_id`.
- `scenario.id`: `laboratory`, `laboratory-spatial` (unchanged), `laboratory-fuel-shortage`, `laboratory-fde15`.

## Decisions
- Subset = `inject`, `status`, `justice` only; everything else → 400 `INVALID_CONTROL`. Unknown-field check: the payload is parsed into the runtime's own `CommandPayload`, re-serialized and compared (nulls stripped) with the input, so nested types that lack `deny_unknown_fields` are still covered. Envelope uses the existing `deny_unknown_fields`.
- Body limit stays the existing 64 KiB; retry cache, instance/version checks and history accounting reused unchanged.
- The server fills the runtime Command envelope via `Command::new` (current tick/version/epoch), so it never produces a runtime `VersionConflict`; the caller-facing optimistic check is the transport one.
- Kind switch builds a brand-new `Runtime` (host limits and profiler on/off preserved, built fully before replacing the old one). Switch from a spatial laboratory is rejected (no space-capable constructors for scarcity kinds; FDE-15 refuses a space). Imported-map people check is kept for switches.
- Startup: scarcity kinds + `--tiled-map` → `INVALID_ARGUMENT`; fde15 population < 5 → `SCENARIO_ERROR` before binding.

## Requested shared-contract changes (not made)
1. **`Runtime::reset_to_scenario(Scenario)` (or `reset_kind(kind, seed, population)`)** public, using `reset_scenario`. My kind switch constructs a fresh `Runtime`, so the epoch restarts at 0 (a same-kind reset increments it) and the profiler sample window is not carried over. The transport instance ID still rotates, but epoch monotonicity across kind switches needs the runtime to own the swap.
2. A public `Scenario` constructor by kind that accepts an optional `LaboratorySpace` (`rebuild` is private), so `--laboratory-kind fuel_shortage` could be spatial and "FDE-15 with a space" could be reported by the runtime at startup instead of the host's `--tiled-map` check.

## Known gaps
- The `observed_at` rule (next tick) is the caller's responsibility; a stale value is a runtime `command_rejected` at the step, as designed.
- A justice case needs its stage commands in order and legal staff idle: the host may see `command_rejected` and must retry (documented behavior of the domain, not decided by the server).
- Nested payload types are validated by serde only (no extra size caps beyond the 64 KiB body).
- No real-listener (TCP) test added; the in-process router covers the new route and the real-listener path is untouched.
- Orca card updates were sent at checkpoints.
