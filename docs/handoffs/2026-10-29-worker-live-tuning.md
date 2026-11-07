# WORKER_REPORT — G07 F3 live tuning

Worktree: `live-tuning`, branch base `948ca8a` (`g07-integration`).
Deliverable: the uncommitted diff in this worktree. Nothing was committed or pushed.
Scope: F3 only (validated/versioned tuning metadata, audited tuning route, UI consumer).
No shared files outside the assigned set were edited; `crates/fde-runtime/src/lib.rs` received
exactly the two tuning lines (`pub mod tuning;`, `pub use tuning::{…};`).

## Changed files

New:

- `crates/fde-runtime/src/tuning.rs` — metadata types, `describe(&Runtime)`, named-change
  `apply_change`, typed `TuningError`, and 6 unit tests.
- `crates/fde-server/tests/tuning.rs` — 8 HTTP/runtime route tests.
- `lab/replay/src/model/tuning.ts` — metadata projection, shape/range checks, summary.
- `lab/replay/src/model/tuning.test.ts` — 6 model/client tests.
- `lab/replay/src/components/TuningPanel.vue` — tuning editor + audit list.
- `lab/replay/src/components/TuningPanel.test.ts` — 5 SSR tests.

Modified:

- `crates/fde-runtime/src/lib.rs` — two lines only (module + re-export).
- `crates/fde-server/src/lib.rs` — additive `BackendSnapshot.tuning`, `Control::Tuning`,
  `revision`/`changes` envelope members, `/simulation/tuning` route and dispatch entry.
- `crates/fde-server/src/runtime_backend.rs` — snapshot projection and audited enqueue of
  `CommandPayload::SetNeeds`; typed `TUNING_*` mapping.
- `crates/fde-server/tests/transport.rs` — Fake snapshot supplies default tuning metadata;
  Fake control match covers `Control::Tuning`.
- `docs/g07-live-protocol.md` — additive “Tuning metadata and `POST /simulation/tuning`”
  subsection inside “Controls”.
- `lab/replay/src/model/live.ts` — `TuningMetadata`/`TuningParameter` types and snapshot
  validation of the additive member.
- `lab/replay/src/model/hostCommands.ts` — `CommandKind` includes `tuning`; shared state label.
- `lab/replay/src/model/liveClient.ts` — `tune(changes)`, generalized `send`, tuning audit record.
- `lab/replay/src/components/LiveSimulation.vue` — mounts `TuningPanel`, `submitTuning`.
- `lab/replay/src/components/HostControls.vue` — reuses the shared state label (no behavior change).

## RED evidence (test-first, actual output)

### Rust runtime metadata — API absent

Command (before implementation):
`CARGO_INCREMENTAL=0 cargo test -p fde-runtime --lib tuning -j2`

```text
error[E0425]: cannot find type `TuningMetadata` in this scope
error[E0425]: cannot find type `TuningParameter` in this scope
error[E0425]: cannot find value `TUNING_SCHEMA_VERSION` in this scope
error[E0425]: cannot find value `ACTIVITY_KINDS` in this scope
error[E0425]: cannot find function `describe` in this scope
error[E0433]: cannot find type `TuningKind` in this scope
error[E0425]: cannot find function `apply_change` in this scope
error: could not compile `fde-runtime` (lib test) due to 28 previous errors; 1 warning emitted
```

Exit 101. Log: `/tmp/live-tuning-red-runtime.log`.

### Rust server route — route absent

Command: `CARGO_INCREMENTAL=0 cargo test -p fde-server --test tuning -j2`

```text
test result: FAILED. 1 passed; 7 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.33s
...
assertion `left == right` failed: {"error":{"code":"NOT_FOUND","message":"Unknown API route"}}
  left: 404
 right: 200
...
assertion `left == right` failed
  left: Null
 right: 1        # snapshot["tuning"]["schema_version"]
```

The one pass was the direct-runtime replay test, which only depended on the already
implemented `SetNeeds`. Log: `/tmp/live-tuning-red-server.log`.

### Vitest — model and component absent

Command: `npm test` in `lab/replay`

```text
 Test Files  2 failed | 14 passed (16)
      Tests  291 passed (291)
Error: Cannot find module './TuningPanel.vue' imported from …/TuningPanel.test.ts
Error: Cannot find module './tuning' imported from …/tuning.test.ts
```

Exit 1. Log: `/tmp/live-tuning-red-vitest.log`.

## GREEN evidence (actual output)

### Runtime tuning tests (6/6)

`CARGO_INCREMENTAL=0 cargo test -p fde-runtime --lib tuning -j1`

```text
running 6 tests
test tuning::tests::unknown_and_out_of_range_names_are_typed_and_mutate_nothing ... ok
test tuning::tests::metadata_lists_only_tunable_decay_parameters ... ok
test tuning::tests::every_advertised_name_is_writable ... ok
test tuning::tests::advertised_bounds_match_need_config_validation ... ok
test tuning::tests::the_runtime_rejects_an_out_of_range_set_needs_at_apply_without_mutation ... ok
test tuning::tests::an_applied_named_change_updates_metadata_and_replays ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 4 filtered out; finished in 0.34s
```

### Server tuning tests (8/8)

`CARGO_INCREMENTAL=0 cargo test -p fde-server --test tuning -j1`

```text
running 8 tests
test an_oversized_tuning_body_is_refused_before_parsing ... ok
test the_snapshot_advertises_typed_tuning_metadata ... ok
test unknown_parameters_and_stale_revisions_are_typed_refusals ... ok
test retries_are_idempotent_and_conflicting_content_is_refused ... ok
test out_of_range_values_are_typed_refusals_without_mutation ... ok
test unknown_fields_including_null_are_refused_without_mutation ... ok
test the_saved_runtime_replays_the_same_tuning ... ok
test an_accepted_tuning_change_applies_at_the_next_step_and_is_audited ... ok

test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.61s
```

### Full specified Rust suite

`CARGO_INCREMENTAL=0 cargo test -p fde-runtime -p fde-server -p fde-cli -j2 -- --skip two_hundred_forty_ticks_preserve_world_and_finite_credit_stock`

Exit 0; **205 passed, 0 failed, 0 ignored** (the 240-tick case was skipped as instructed).
Log: `/tmp/live-tuning-rust-tests-final.log`.

### Clippy / fmt / diff

- `CARGO_INCREMENTAL=0 cargo clippy --workspace --all-targets -j2 -- -D warnings` → exit 0.
- `cargo fmt --all -- --check` → exit 0, empty output. `cargo fmt` itself was not run;
  `rustfmt --edition 2024` was run only on the two created Rust files.
- `git diff --check` → exit 0.

### Frontend

- `npm test` → **16 files, 302 tests passed**, exit 0 (`/tmp/live-tuning-green-vitest.log`).
- `npm run typecheck` → exit 0.
- `npm run build -- --outDir /tmp/live-tuning-dist` → exit 0 (only the pre-existing
  >500 kB chunk warning). No tracked `dist/` was created.
- `FDE_STATIC_ROOT=/tmp/live-tuning-dist FDE_CHROMIUM_EXECUTABLE=… npm run smoke:fde15` →
  exit 0:

```json
{"status":"PASS","scenario":"laboratory-fde15","commands_applied":13,"final_tick":14,"commander_restored":true,"deputy_service_ended":true,"resupply_ledger_rows_visible":2,"page_errors":[]}
```

- `smoke:live` → exit 0. Its script hard-codes `lab/replay/dist`; `dist` did not exist and
  was not built. A temporary symlink `lab/replay/dist -> /tmp/live-tuning-dist` was used for
  the run and removed immediately (no tracked file changed, no rebuild of a tracked dist):

```json
{"status":"PASS","canvas":true,"map_navigation_mutations":0,"tick_after_step":1,"reset_population":101,"reset_identity_rotated":true,"cli_hash_equal":true,"map_source":"generated.v1","page_errors":[]}
```

## New wire shapes

Snapshot gains one additive member (independent version):

```json
"tuning": {
  "schema_version": 1,
  "revision": 0,
  "parameters": [
    {"name":"needs.base_decay.satiety","group":"needs.base_decay","type":"integer",
     "unit":"need points per tick","min":0,"max":100,"value":1,"default":1},
    {"name":"needs.activity_decay.working.satiety","group":"needs.activity_decay",
     "type":"integer","unit":"need points per tick","min":0,"max":100,"value":0,"default":0}
  ]
}
```

Six base-decay entries plus six activity kinds × six needs = 42 parameters. `min`/`max`
are inclusive; `revision` is `Runtime::needs_revision()`.

Audited route (`POST /api/v1/simulation/tuning`), same envelope/cache/64 KiB rules:

```json
{"schema_version":1,"request_id":"t1","expected_instance_id":"…","expected_state_version":7,
 "revision":1,"changes":{"needs.base_decay.satiety":2}}
```

- `revision` must equal snapshot `tuning.revision + 1`; otherwise `422 TUNING_REVISION_CONFLICT`.
- Unknown parameter name → `422 TUNING_UNKNOWN_PARAMETER`.
- Value outside the advertised inclusive range (including negative) → `422 TUNING_OUT_OF_RANGE`.
- Empty/oversized `changes`, unknown envelope members (including null), null `changes`/values/
  `revision`, `payload` on this route, or `revision`/`changes` on any other route → `400`.
- Exact retry → cached response; same ID with different content → `409 REQUEST_ID_CONFLICT`.
- Success is acceptance: tick/world/values/revision unchanged, `command_accepted` appended.
  The runtime applies the internal `SetNeeds` at the next step with `command_applied` /
  `command_rejected`; only then do `tuning.revision` and values change.

## Decisions

### Route: dedicated `POST /simulation/tuning` (not `set_needs` on `/command`)

`/command` is documented as the small domain subset (`inject`, `status`, `justice`) and its
payload is the raw `CommandPayload`. Adding `set_needs` there would force clients to build a
complete `NeedConfig` (version, all six base keys, nested activity maps) and a raw revision,
duplicating the runtime’s internal shape and moving config assembly into the browser. The
dedicated route accepts named changes, resolves them through the runtime’s own tuning module,
validates the candidate with the runtime’s `NeedConfig` rules, and enqueues the runtime’s own
`SetNeeds` internally. It keeps the `/command` contract and its explicit refusal of `set_needs`
unchanged, while giving typed `TUNING_*` refusals. It reuses the existing envelope, request-ID
cache, optimistic instance/state-version check, 64 KiB limit and strict unknown-field handling.

### Registry: do not reuse `fde_host::ConfigRegistry`

`ConfigRegistry` is a host-side generic parameter catalogue (`Number`/`Enum`/`Button`) with its
own version/history; it has no `NeedConfig` awareness and its `Number` bounds are declared
independently of core validation. Reusing it would create a second authority that can drift
from `NeedConfig::validate` and would separate its history from the runtime’s audited
`needs_revision`. The runtime must remain the authority, so metadata is generated by
`fde_runtime::tuning::describe(&Runtime)` from the live config/revision, and the route enqueues
a real runtime command. `ConfigRegistry` remains available for host-only parameters, but it is
not the live tuning registry.

### Validation authority

`describe` uses `fde_core::people::NEED_MAX` (the same 100 bound `NeedConfig::validate`
enforces). The runtime test `advertised_bounds_match_need_config_validation` proves, for every
advertised name, that `min`/`max` pass `NeedConfig::validate` and `max + 1` fails it, plus a
direct raw-value check for base and activity maps. A second runtime test enqueues an
out-of-range `SetNeeds` and observes `command_rejected` (`invalid_input`) with unchanged
`needs_revision` and config. The server also pre-checks with the same functions and returns a
typed 422 before enqueueing, so an invalid value never mutates and never enters the queue.

Invariants are never advertised: the metadata contains only `needs.base_decay.*` and
`needs.activity_decay.*`; `version`, budgets, population, seed, actors, schedules and epoch are
excluded and asserted absent.

## Requested changes (coordinator)

1. **`ActivityKind::ALL` in core (optional).** Core has `Need::ALL` but no equivalent for
   `ActivityKind`. `tuning.rs` keeps a local six-variant list. Adding a core `ALL` would make
   a future variant a compile-time obligation instead of relying on the current tests.
2. **Snapshot section of the protocol doc.** The brief limited edits to the “Controls” section,
   so the additive `tuning` member is documented there. If the Snapshot section should also
   list it, that is a coordinator edit.
3. **`BackendSnapshot` is a struct addition.** Any out-of-tree `LabBackend` implementation must
   now provide `tuning`. The in-tree Fake was updated; no other implementers exist in this repo.

## Known gaps / limits

- The live tuning surface is intentionally limited to `NeedConfig` decay values, the only
  configuration with an existing audited runtime command (`SetNeeds`). Budgets, production/
  maintenance schedules, population, seed and actors remain reset/config-time options and are
  not advertised as live-tunable. This matches “never make invariants configurable”.
- The panel uses number inputs, not sliders/presets/buttons. The task required a validated
  editor and audit consumer; presets are a later consumer of the same metadata.
- Two different request IDs carrying the same next revision can both be accepted before the
  first applies; the runtime then rejects the second at apply with its normal audit. The UI
  shows that rejection rather than predicting it. Blocking in-flight revisions client-side was
  deliberately avoided because a tuning acceptance can fall outside the returned 256-event
  window, which would permanently disable the panel.
- `smoke:live` needed a temporary `dist` symlink because the script hard-codes `../dist` and
  does not accept `FDE_STATIC_ROOT`; the symlink was removed. No tracked dist was rebuilt.
- The 240-tick release test was skipped by the specified verification command; this change does
  not touch its pipeline. No `cargo fmt` was run; only the check plus rustfmt on created files.
- The diff is uncommitted for coordinator review/merge. Agent completion is not acceptance.

## Exact verification commands

```sh
CARGO_INCREMENTAL=0 cargo test -p fde-runtime -p fde-server -p fde-cli -j2 -- \
  --skip two_hundred_forty_ticks_preserve_world_and_finite_credit_stock
CARGO_INCREMENTAL=0 cargo clippy --workspace --all-targets -j2 -- -D warnings
cargo fmt --all -- --check
git diff --check
cd lab/replay
npm test
npm run typecheck
npm run build -- --outDir /tmp/live-tuning-dist
FDE_STATIC_ROOT=/tmp/live-tuning-dist \
  FDE_CHROMIUM_EXECUTABLE=$HOME/.cache/ms-playwright/chromium_headless_shell-1223/chrome-headless-shell-linux64/chrome-headless-shell \
  npm run smoke:fde15
# smoke:live: temporary `dist -> /tmp/live-tuning-dist` symlink, removed after the run
```
