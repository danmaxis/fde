# WORKER_REPORT — D4 tuning presets (`data-presets`)

Task: `docs/plans/2026-11-06-data-contracts.md` §Wave 2 detail, **D4 tuning presets**
(`data-presets`). Worktree `data-presets`, branch `Danilo/data-presets`, base
`7e4a6a8`. Nothing was pushed. This report is intentionally untracked.

## 1. Items

| # | D4 item (plan) | Status | Commit(s) | Tests |
|---|---|---|---|---|
| 1 | `TuningMetadata` gains `presets: Vec<TuningPreset>` | done | `b3307ed` | `tuning::tests::presets_are_read_only_metadata_that_never_perturbs_canonical_state` |
| 2 | Preset shape `{id, version, title, description, origin, changes}`; `origin` is `built-in` / `laboratory-draft`; `changes` is an ordered name→value map | done | `b3307ed` | same test (wire JSON, both origin strings); `crates/fde-server/tests/tuning.rs::presets_are_read_only_and_never_perturb_canonical_state` |
| 3 | Validation: unique ids; every change names an existing parameter and stays in `min..=max`; applying all changes to the defaults yields a valid `NeedConfig`; invariants never configurable | done | `b3307ed` | `shipped_presets_are_valid_unique_and_versioned`, `duplicate_and_empty_preset_ids_are_refused`, `a_preset_without_a_version_is_refused`, `presets_only_name_advertised_parameters_in_range`, `applying_a_preset_to_the_defaults_is_a_valid_need_config` |
| 4 | One `built-in` **Defaults** preset with the current default values | done | `b3307ed` | `the_defaults_preset_covers_every_advertised_parameter_with_its_default` (42/42 advertised names, value == advertised default) |
| 5 | Two or three `laboratory-draft` variants with stated intent | done | `b3307ed` | `shipped_presets_are_valid_unique_and_versioned` (3 drafts, non-empty id/version/title/description); `presets_are_read_only…` (origin strings) |
| 6 | Drafts may use non-zero `needs.activity_decay` values within range | done | `b3307ed` | `applying_a_preset_to_the_defaults_is_a_valid_need_config` (working satiety > 0) |
| 7 | No new mutation path | done | `b3307ed` | none added; application still `POST /simulation/tuning` → runtime `SetNeeds` (existing `tests/tuning.rs`) |
| 8 | Preset picker: title, origin chip, visibly labelled laboratory draft, description, picked state | done | `46a68d3`, `5a8c73c` | `src/components/TuningTab.presets.test.ts` (4), `src/model/tuningPresets.test.ts` (10) |
| 9 | Choosing a preset builds `revision = current + 1` and `changes` = preset values that differ from current, shown as a pending diff | done | `46a68d3` | `tuningPresets.test.ts` "builds a pending revision with only the values that differ…" + `readTuningDiff`; picker SSR test |
| 10 | User confirms to queue it through the existing tuning route; no preset applied without confirmation | done | `46a68d3` | `TuningTab.presets.test.ts` "applies no preset by itself"; `smoke:connected` selects a draft and asserts **zero** POSTs |
| 11 | Existing grid keeps working | done | `46a68d3` | existing `tuningGrid.test.ts` (15), `tuning.test.ts` (6), `TuningPanel.test.ts` (5), `responsive.test.ts` (7) unchanged and passing |
| 12 | Document the presets in `docs/g07-live-protocol.md` under the tuning section | done | `092d9b9` | — |
| 13 | Fix all-zero `needs.activity_decay` defaults only if the specification gives values, else record a gap | done (gap recorded) | — | docs 03 §3 gives qualitative reductions only; §8 “Data gaps” below |
| 14 | Read-only: field must not change `state_version`, hash, event log or canonical state | done | `c101e1d` | `presets_are_read_only_and_never_perturb_canonical_state` (two reads identical; 24 HTTP ticks == bare canonical runtime, same hash/events) |

Commits (Conventional Commits, no push): see §9.

## 2. RED → GREEN (verbatim)

### 2.1 Runtime presets (`crates/fde-runtime/src/tuning.rs`)

RED, tests written before the API existed (`cargo test -p fde-runtime --lib tuning::`):

```
error[E0425]: cannot find function `built_in_presets` in this scope
error[E0425]: cannot find function `validate_presets` in this scope
error[E0433]: cannot find type `PresetError` in this scope
error[E0609]: no field `presets` on type `tuning::TuningMetadata`
error[E0609]: no field `presets` on type `tuning::TuningMetadata`
error[E0433]: cannot find type `TuningPresetOrigin` in this scope
error: could not compile `fde-runtime` (lib test) due to 29 previous errors
```

GREEN:

```
running 13 tests
test tuning::tests::a_preset_without_a_version_is_refused ... ok
test tuning::tests::applying_a_preset_to_the_defaults_is_a_valid_need_config ... ok
test tuning::tests::duplicate_and_empty_preset_ids_are_refused ... ok
test tuning::tests::shipped_presets_are_valid_unique_and_versioned ... ok
test tuning::tests::presets_only_name_advertised_parameters_in_range ... ok
test tuning::tests::the_defaults_preset_covers_every_advertised_parameter_with_its_default ... ok
test tuning::tests::presets_are_read_only_metadata_that_never_perturbs_canonical_state ... ok
… (6 pre-existing tests also ok)
test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 7 filtered out
```

### 2.2 Server read-only contract (`crates/fde-server/tests/tuning.rs`)

RED, before the types existed (`cargo test -p fde-server --test tuning --no-run`):

```
error[E0425]: cannot find type `TuningPreset` in module `fde_runtime::tuning`
   --> crates/fde-server/tests/tuning.rs:406:43
error[E0425]: cannot find function `validate_presets` in module `fde_runtime::tuning`
   --> crates/fde-server/tests/tuning.rs:409:30
error: could not compile `fde-server` (test "tuning") due to 2 previous errors
```

GREEN:

```
running 10 tests
test the_snapshot_advertises_typed_tuning_metadata ... ok
test presets_stay_static_across_an_applied_tuning_revision ... ok
test presets_are_read_only_and_never_perturb_canonical_state ... ok
… (8 pre-existing tests also ok)
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.31s
```

### 2.3 UI preset model and picker (`lab/replay`)

RED (`npx vitest run src/model/tuningPresets.test.ts src/components/TuningTab.presets.test.ts`):

```
FAIL  src/model/tuningPresets.test.ts
Error: Cannot find module './tuningPresets' imported from …/src/model/tuningPresets.test.ts

FAIL  src/components/TuningTab.presets.test.ts > TuningTab presets > shows each preset with its title, origin chip and stated intent
AssertionError: expected '<section aria-labelledby="tuning-titl…' to contain 'Defaults'
Expected: "Defaults"
Test Files  2 failed (2)
Tests  1 failed | 2 passed (3)
```

GREEN:

```
✓ src/model/tuningGrid.test.ts (15 tests)
✓ src/model/tuningPresets.test.ts (9 tests)
✓ src/model/tuning.test.ts (6 tests)
✓ src/components/TuningTab.presets.test.ts (3 tests)
Test Files  4 passed (4)
Tests  33 passed (33)
```

The picked-preset highlight was a later, separate commit (`5a8c73c`); it added one
model test and one SSR test, bringing those two files to 10 + 4 and the full UI suite
to 722.

### 2.4 Connected smoke step (new D4 assertion)

RED, first run after adding the picker step (the old regex expected whitespace that
`textContent` does not have):

```
{"browser_failure":"AssertionError [ERR_ASSERTION]: The input did not match the regular expression /needs\\.activity_decay\\.working\\.satiety\\s+0\\s+2/. Input:\n\n'Pending revision 1 (not yet queued)Pending tuning diff, applied value to drafted valueParameterAppliedDraftedneeds.activity_decay.working.satiety02needs.activity_decay.working.energy02needs.activity_decay.working.sociability01needs.activity_decay.working.wellbeing01'\n","page_errors":[],"post_responses":["200 /api/v1/simulation/reset"],"server_tick":"0 v1"}
```

The assertion was replaced by a row lookup and cell comparison (steps only; no existing
assertion touched). GREEN, all three runs:

```
{"status":"PASS","scenario":"laboratory-fde15","map":{"width":24,"height":24,"facilities":3},"journey_arrived_once":true,"created_contract":2,"dispatched_contract":1,"delayed_delivery_tick":5,"conserved_power":3000,"conserved_wage":8000,"rejected_commands":1,"autonomous_decisions":62,"post_resupply_production":true,"final_tick":16,"map_navigation_mutations":0,"history_gets":2,"page_errors":[]}
```
(identical output in all three `smoke:connected` runs.)

## 3. Verification

### 3.1 Baseline, before any change

`cargo test -p fde-runtime -p fde-server`:

```
passed=292 failed=0 ignored=1 binaries=40
```
(the 40 includes the two doc-test binaries; full log `/tmp/opencode/fde-baseline-rust.log`.)

`npm test` in `lab/replay`:

```
 Test Files  52 passed (52)
      Tests  708 passed (708)
```
(matches the brief's expected 708).

### 3.2 After the change

- `cargo test -p fde-runtime -p fde-server`: `passed=301 failed=0 ignored=1 binaries=40` (`/tmp/opencode/fde-post-rust.log`). After the full run only a module doc comment was added; the final `cargo test -p fde-runtime --lib` re-ran on the committed tree: `20 passed; 0 failed; 0 ignored`.
- `cargo clippy -p fde-runtime -p fde-server --all-targets -- -D warnings`:
  `Finished dev profile [unoptimized + debuginfo] target(s) in 3.78s` (no warning; re-run on the final tree).
- `cargo fmt --check`: clean (no output).
- `npm test`: `Test Files 54 passed (54) / Tests 722 passed (722)`.
- `npm run typecheck`: clean (no output).
- `npm run build`: `✓ built in 1.30s` (only the pre-existing >500 kB chunk warning).
- Smokes, using `FDE_SERVER=$PWD/target/debug/fde-server`,
  `FDE_CLI=$PWD/target/debug/fde-cli` and the pinned Chromium:
  - `smoke:live`: PASS, `tick_after_step:1`, `cli_hash_equal:true`,
    `map_navigation_mutations:0`, no page errors.
  - `smoke:fde15`: PASS, `commands_applied:13`, `final_tick:14`,
    `commander_restored:true`, `deputy_service_ended:true`.
  - `smoke:connected`: 3 of 3 PASS (JSON in §2.4).
  - `smoke:daily-life`: PASS, `tick:24`, `population:30`, `completed:586`,
    `cli_hash_equal:true`, `navigation_mutations:0`.
  - `smoke:shell`: PASS, 7 tabs, `calendar_day_hour:true`, `oldest_returned:191`,
    `navigation_mutations:0`.
  - `smoke:map-inert`: 3 of 3 PASS, `non_get_api_requests:0`, `history_requests:7`,
    `history_cursor_read:"24 records at tick 1"`.
  - `smoke:replay`: PASS, `api_requests:0`, `non_get_requests:0`,
    `horizontal_overflow_390:false`, no page errors.
- Screenshots (12 PNGs, `/tmp/opencode/data-presets-shots/`): for each of
  desktop 1440×900 and phone 390×844, light and dark, a `--picker.png` at the exact
  viewport size with the preset cards (Demanding work selected through the click and
  visibly marked by its teal `data-selected` border) and
  a `--viewport.png` at the exact viewport size showing the pending diff
  (`working.satiety 0 → 2`, `energy 0 → 2`, `sociability 0 → 1`, `wellbeing 0 → 1`),
  plus a `--panel.png` full-panel capture of the picker and diff together. The panel
  capture hides only the global sticky header/tab strip so it does not paint over the
  tall element; no simulation content is hidden.

## 4. Wire contract added

No route was added. The snapshot's existing additive `tuning` object gains a
`presets` member (still `tuning.schema_version: 1`):

```json
{"tuning":{"schema_version":1,"revision":0,
  "parameters":["…"],
  "presets":[
    {"id":"defaults","version":1,"title":"Defaults","origin":"built-in",
     "description":"Every tunable value back to the runtime default.",
     "changes":{"needs.base_decay.satiety":1,"needs.activity_decay.working.satiety":0,"…":"…"}},
    {"id":"demanding-work","version":1,"title":"Demanding work",
     "origin":"laboratory-draft",
     "description":"Working burns satiety and energy faster than the passive baseline, with a smaller cost to sociability and wellbeing. Laboratory draft.",
     "changes":{"needs.activity_decay.working.satiety":2,
                "needs.activity_decay.working.energy":2,"…":"…"}}]}}
```

| Member | Type | Contract |
|---|---|---|
| `id` | string | Unique, non-empty inside the catalogue. |
| `version` | integer | `>= 1`; a changed meaning is a new version, never an in-place rewrite. |
| `title` | string | Non-empty display name. |
| `description` | string | The preset's stated intent. |
| `origin` | `"built-in"` \| `"laboratory-draft"` | A draft is for operator review, not a validated scenario. |
| `changes` | object (ordered map) | Advertised parameter name → integer inside that parameter's inclusive `min..=max`. Keys are emitted in deterministic name order. |

Shipped catalogue:

| id | origin | Intent | Changes |
|---|---|---|---|
| `defaults` | built-in | Revert every tunable value to the runtime default. | all 42 advertised parameters at their `default` |
| `slow-needs` | laboratory-draft | Remove passive decay so needs move only through recorded activity effects. | `needs.base_decay.* = 0` (six) |
| `demanding-work` | laboratory-draft | Work consumes satiety/energy faster, with a smaller social/wellbeing cost. | `working.satiety=2`, `working.energy=2`, `working.sociability=1`, `working.wellbeing=1` |
| `fast-needs` | laboratory-draft | Double passive decay so shortages surface within one simulated day. | `needs.base_decay.* = 2` (six) |

Semantics:

- Reading the snapshot is the only way to obtain presets; there is no preset route.
- The member is presentation metadata: excluded from `state_hash`, the event log and
  canonical state. Two reads are byte-identical; 24 HTTP ticks match a bare canonical
  runtime's hash and event window.
- An absent `presets` member means the snapshot records no catalogue (older server),
  never “zero presets”. The grid and the audited revision keep working.
- Application uses the existing `POST /simulation/tuning` envelope
  (`revision = tuning.revision + 1`, only the values that differ). Existing errors
  apply unchanged: `422 TUNING_REVISION_CONFLICT`, `422 TUNING_UNKNOWN_PARAMETER`,
  `422 TUNING_OUT_OF_RANGE`, `409 REQUEST_ID_CONFLICT`, `400 INVALID_CONTROL`/
  `INVALID_JSON`, `413 BODY_TOO_LARGE`. No new error code.
- Invalid or unknown preset entries are dropped by the browser reader, not repaired;
  the runtime validates the shipped catalogue with `validate_presets` (tests assert
  `Ok(())` and the server test re-deserializes the advertised JSON through it).

## 5. Test and smoke edits

- New Rust tests (no existing assertion changed):
  - `crates/fde-runtime/src/tuning.rs`: 7 tests in `mod tests` (`shipped_presets…`,
    `duplicate_and_empty…`, `a_preset_without_a_version…`,
    `presets_only_name…`, `applying_a_preset…`,
    `the_defaults_preset_covers…`, `presets_are_read_only…`).
  - `crates/fde-server/tests/tuning.rs`: module helper `current_snapshot` plus 2 tests
    (`presets_are_read_only…`, `presets_stay_static…`).
- New vitest files:
  - `src/model/tuningPresets.test.ts` (10 tests).
  - `src/components/TuningTab.presets.test.ts` (4 SSR tests).
- Existing vitest/Rust assertions were not edited or deleted. `tuningGrid.ts` keeps its
  old `readTuningPresets` projection (now a thin adapter over the new reader), so the
  existing `tuningGrid.test.ts` preset assertions pass unchanged.
- Smoke: `scripts/connected-laboratory-smoke.cjs` gained steps only (after the FDE-15
  reset): open Debug → “Scenario tuning”, assert the built-in and laboratory-draft
  chips and the draft's intent, click “Demanding work”, assert the pending diff
  (`Pending revision N`, `working.satiety 0 → 2`) and assert the POST count did not
  change. No existing assertion was weakened.
- Shared one-line edits: **none**. `LiveSimulation.vue`, `live.ts`, `lib.rs`, root
  Cargo files and `AGENTS.md`/`IMPLEMENTATION.md` were not touched.

## 6. Design decisions

1. **`changes` is `BTreeMap<String, u64>`** so JSON key order is deterministic; the
   UI never depends on it (it projects the diff in the metadata's parameter order).
2. **`Defaults` is a complete 42-entry map derived from `NeedConfig::default()`**, not
   an empty delta. Selecting it therefore reverts a previously applied revision, and
   the preset cannot drift from the advertised `default` values.
3. **Selection overlays the preset over the applied values** (`presetDrafts`), so the
   pending diff is exactly “preset values that differ from the current values”. A
   selection replaces unsaved manual drafts deliberately; the queue button remains the
   only confirmation.
4. **Validation reuses `apply_change` and `NeedConfig::validate`**, the same checks the
   audited route uses. Invariants such as `needs.version` are rejected because they do
   not parse as tunable names.
5. **`describe` debug-asserts the shipped catalogue** and the tests plus the server
   test validate it; no read path can silently advertise an invalid preset. Release
   builds keep the catalogue static and cheap.
6. **`TuningMetadata::default()` keeps an empty catalogue** (with empty parameters), so
   a stub backend never advertises presets that reference parameters it does not list.
7. **Two readers, one implementation**: `tuningPresets.ts` is authoritative and also
   accepts the older `label`/`values` fixture shape with `origin: null`, rendered as
   “Origin not recorded”; `tuningGrid.ts` keeps its legacy projection so existing
   assertions stay untouched.
8. **No new mutation path**: the picker only edits drafts; `TuningTab` emits the same
   `submit` event the manual grid uses, and `LiveSimulation` still calls the audited
   tuning revision.

## 7. Value rationales (for operator review)

`defaults` (built-in): all 42 advertised names at their `NeedConfig::default` value —
base decay `1` for each of the six needs; activity decay `0` for each activity/need
because the default stores no activity map and the runtime reads absence as zero. The
map is complete so the preset is a true reset.

`slow-needs` (draft): `base_decay.{satiety,energy,safety,sociability,comfort,wellbeing}
= 0`. Intent: remove passive drift entirely (the only integer step below `1`) to
isolate activity-driven need changes. It is a draft because “needs never passively
decay” is not a validated scenario.

`demanding-work` (draft), on top of the defaults:
- `working.satiety = 2` — physical effort burns food faster than the passive baseline.
- `working.energy = 2` — doc 03 §3 names work as a primary energy sink.
- `working.sociability = 1` — a work shift spends some social time.
- `working.wellbeing = 1` — doc 03 §3 lists accumulated stress under low wellbeing.
- `working.safety` and `working.comfort` stay at the default `0`: the specification
  does not say work itself degrades them, so the draft does not invent it.

`fast-needs` (draft): `base_decay.* = 2` for all six needs — double the passive default
so each need visibly moves within a 24-tick simulated day, useful for stressing
services. It is a draft, not a tuned balance.

All values are inside the advertised inclusive `0..=100`; no invariant is configurable.

## 8. Data gaps

1. **All-zero `needs.activity_decay` defaults are left unchanged.** Doc 03 §3 says
   needs are reduced by “tempo, trabalho, esforço” but gives no numeric per-tick value,
   so no default was invented. The non-zero working values live only in the
   `demanding-work` laboratory draft, explicitly labelled for review.
2. **No spec value for work-driven safety/comfort decay.** The draft leaves them at
   `0` and states that in the rationale rather than guessing.
3. **`slow-needs` is a coarse integer draft.** With an integer range and a default of
   `1`, “lower base decay” can only be `0`; there is no half-step without changing the
   quantity representation.
4. **The snapshot does not carry per-preset validation diagnostics.** Invalid catalogue
   entries are dropped by the browser; the runtime only ships a catalogue its tests
   validate. A future export/diagnostic channel would be a separate contract.

## 9. Commits

```
b3307ed feat(fde-runtime): advertise validated tuning presets
c101e1d test(fde-server): assert tuning presets stay read-only
46a68d3 feat(lab-ui): pick tuning presets as a pending audited revision
5a8c73c feat(lab-ui): mark the picked tuning preset
092d9b9 docs(protocol): document tuning presets
9e25764 test(lab-ui): exercise the preset picker in the connected smoke
```

`WORKER_REPORT.md` is intentionally untracked.

## 10. Known gaps

- `crates/fde-runtime/src/lib.rs` is outside D4 ownership (D3 owns the step path), so
  `TuningPreset`, `TuningPresetOrigin` and `validate_presets` are reachable as
  `fde_runtime::tuning::*` but were not re-exported at the crate root. The coordinator
  can add the one-line `pub use` if desired; nothing depends on it today.
- `lab/replay/src/model/live.ts` is outside D4 ownership, so `TuningMetadata` does not
  declare an optional `presets` field and `parseLiveSnapshot` does not validate it. The
  new reader inspects the additive member structurally and drops malformed entries. The
  coordinator can add `readonly presets?: readonly TuningPreset[]` and shape checks to
  `live.ts` if desired; no behavior depends on it today.
- SSR tests render the picker and its initial “no pending revision” state, but cannot
  click. The click → pending diff → no POST path is covered by `smoke:connected` plus
  the pure `presetDrafts`/`readTuningDiff` tests.
- The first full `npm test` run launched concurrently with the long Rust suite reported
  6 transient failures (all files unrelated to D4); the immediately repeated runs under
  the same load passed 54/54 and 720/720. Recorded here rather than hidden.
- Screenshots are written to `/tmp/opencode/data-presets-shots/`; they are evidence, not
  committed assets.
