# Worker report: `data-replay-lab`

Brief: `/tmp/opencode/fde-brief-data-replay-lab.md`, plan
`docs/plans/2026-11-07-gap-round.md` §6.2. All work is in this worktree.

## Changed files

- **new** `crates/fde-server/tests/lab_replay_export.rs`
- **new** `lab/replay/public/replay-lab.json` (generated, 2,805,073 bytes)
- `lab/replay/src/App.vue` (replay loading only)
- **new** `lab/replay/src/model/replaySource.ts`
- **new** `lab/replay/src/model/replaySource.test.ts`
- `lab/replay/scripts/replay-shell-smoke.cjs`
- **new** `WORKER_REPORT.md`

No root `Cargo.toml`/`Cargo.lock`, `AGENTS.md`, `IMPLEMENTATION.md` or
`fde-core` file was edited. `.smoke-bin/` was created for the local run and is
not committed.

## Behavior and RED/GREEN evidence

### 1. Daily-life export through the public router (`lab_replay_export.rs`)

The exporter builds the same server fixture the binary builds for
`--laboratory-kind daily_life` (seed 1517, population 30,
`LabWorld::generate_fde15` + `RuntimeBackend::scenario_for_kind(...,
LaboratoryKind::DailyLife, ...)`), reads tick 0 with
`GET /api/v1/simulation/state`, then reaches each chosen tick with
`POST /api/v1/simulation/step` and reads the state again with GET. Frames are
`[0, 1, 4, 8]`; the document records at most eight frames and stays under 3 MiB.

- `#[ignore]`d `export_lab_replay` writes only to the absolute path in
  `FDE_REPLAY_OUTPUT` and verifies the written file.
- `shipped_lab_replay_matches_the_server_export` regenerates in memory and
  compares byte for byte with `lab/replay/public/replay-lab.json`.

**RED** (before the shipped file existed):

```
test shipped_lab_replay_matches_the_server_export ... FAILED
panicked at crates/fde-server/tests/lab_replay_export.rs:
read the committed replay at .../lab/replay/public/replay-lab.json:
No such file or directory (os error 2); run the ignored `export_lab_replay`
test with FDE_REPLAY_OUTPUT first
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1 filtered out
```

An intermediate RED also proved the size budget is real: eight chosen ticks
(0…24) produced `got 7559156 bytes` and failed the 3 MiB assertion; the frame
set was tightened to four ticks rather than weakening the assertion.

**GREEN** (export, then ordinary run):

```
exported 4 frames, 2805073 bytes, 196 cited ledger rows, 2 cited receipts
test export_lab_replay ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out

test export_lab_replay ... ignored, writes the laboratory replay export; run explicitly with FDE_REPLAY_OUTPUT set
test shipped_lab_replay_matches_the_server_export ... ok
test result: ok. 1 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out
```

The committed document has `schema_version: 1`, `quantity_scale: 1000`,
`source.scenario: "laboratory-daily-life"`, `source.mode: "scripted_replay"`,
labels derived from the snapshot (30 people, 3 organizations, 5 resources),
and a top-level `map` equal to the snapshot's `scenario.map` at every frame.

### 2. Pure URL→file choice (`replaySource.ts`)

`resolveReplaySource(search)` returns `replay.json` when `replay` is absent,
`replay-lab.json` for exactly `?replay=lab`, and an explicit error naming the
`replay` parameter for any other value (including an empty value, a case
variant and conflicting repeated values).

**RED** (test written before the module):

```
FAIL src/model/replaySource.test.ts [ src/model/replaySource.test.ts ]
Error: Cannot find module './replaySource' imported from
  .../lab/replay/src/model/replaySource.test.ts
Test Files  1 failed (1)
     Tests  no tests
```

**GREEN**:

```
✓ src/model/replaySource.test.ts (4 tests) 6ms
Test Files  1 passed (1)
     Tests  4 passed (4)
```

### 3. Viewer loading and the `?replay=lab` smoke pass

`App.vue` resolves the file from `window.location.search` inside `load()`;
an unknown value becomes the visible `LoadError` instead of a silent fallback.
The smoke adds a separate pass over `?replay=lab` on its own static server
(so every existing default-document request-log assertion is untouched): it
opens the Map tab, waits for `data-map-geometry`, asserts the world map is drawn
(with no "no map recorded" notice), switches to Quadrant, asserts
`local.distinct_terrains === 0` and the exact note
`local terrain not recorded in this replay`, and asserts zero non-GET requests.
All pre-existing assertions are retained.

**RED** (extended smoke run against the pre-change `App.vue`, then rebuilt):

```
AssertionError [ERR_ASSERTION]: the laboratory replay names its exported
scenario: Exported scenario world_production_wages_scenario · mode
scripted_replay · schema v1 · scale 1/1000
SMOKE_EXIT=1
```

**GREEN** (new `App.vue` restored and rebuilt):

```json
{"status":"PASS","check":"replay shell", ... "lab_replay":{"file":"replay-lab.json",
 "frames":4,"map_drawn":true,"local_terrain_note":true,"non_get_requests":0,
 "requests":5},"screenshots":28}
SMOKE_EXIT=0
```

## Verification summary lines

All commands ran with `CARGO_TARGET_DIR=/home/ai-debian/projects/fde/target/gap2-workers`.

- `cargo test --workspace` → `EXIT=0`; 150 `test result: ok.` lines, no failures.
  - `test shipped_lab_replay_matches_the_server_export ... ok`
  - `test export_lab_replay ... ignored, ...`
- `cargo clippy --workspace --all-targets -- -D warnings` → `EXIT=0`
  (`Finished \`dev\` profile ... in 15.18s`).
- `cargo fmt --all --check` → `EXIT=0`.
- `npm test` (in `lab/replay`) → `Test Files 63 passed (63)`, `Tests 803 passed (803)`, `TEST_EXIT=0`.
- `npm run typecheck` → `TYPECHECK_EXIT=0`.
- `npm run build` → `BUILD_EXIT=0`.
- `npm run smoke:replay` with
  `FDE_CHROMIUM_EXECUTABLE=$(ls ~/.cache/ms-playwright/chromium_headless_shell-1223/*/chrome-headless-shell)`,
  `FDE_SERVER`/`FDE_CLI` pointing at a local `.smoke-bin/` copy of the freshly
  built binaries → `SMOKE_EXIT=0` (summary above).

## Decisions

- **Four frames, not eight.** A canonical daily-life World snapshot is already
  ~460 KiB at tick 0 and grows with every settlement (~1.39 MiB at tick 24),
  so eight frames cannot fit the 3 MiB budget. `[0, 1, 4, 8]` keeps the opening,
  early settlements and a later state under budget, and the budget assertion
  stays strict.
- **Assessment is zero-with-reason.** The daily-life scenario declares
  facilities but no `operations.templates`, so there is no patrol/operation
  potential to assess. The exporter asserts the template list is empty and
  writes `potential: 0, binding: []`; a future template fails the test instead
  of silently exporting an invented assessment.
- **Evidence is snapshot-derived.** `ledger_ids` are the ledger rows new since
  the previous frame (append-only check), and `receipts` are the new
  `production`/`contract`/`operation` journal rows only — the stores the replay
  contract names. Settlement receipts (`world.receipts`) are counted in the
  frame description but never cited under a store they do not belong to.
- **Labels are snapshot facts.** Resources come from the catalogue, people and
  organizations from their snapshot names. `labels.accounts` is empty because
  account display names are not canonical state; the viewer keeps its
  `Account N` fallback rather than receiving an invented name.
- **Map is untouched.** The top-level `map` is the first snapshot's
  `scenario.map`, and the test asserts the map is identical at every frame.
- **Smoke isolation.** The `?replay=lab` pass uses a second static server so the
  existing default-page request assertions (including the exact allowed-request
  list and the `replay.json`-only contract) are not weakened or rewritten.

## Environment note

At the start of the run the shared build disk was 100% full and the linker
failed with a bus error. I removed only regenerable build output:
`/home/ai-debian/projects/fde/target/debug/incremental` (~41 GiB), and later an
accidental worktree-local `./target` (~18 GiB) created by an interrupted run
after a harness restart. No source, dependency cache or other worker's target
directory was removed. Builds then used the required `CARGO_TARGET_DIR`
explicitly with `CARGO_INCREMENTAL=0`.

## Known gaps

- `lab/replay/src/components/LoadError.vue` still hard-codes `/replay.json` in
  its explanatory prose when the error is about `?replay=lab` or an unknown
  `replay` value. That file is outside the assigned list; the dynamic error
  list does name the `replay` parameter correctly.
- The laboratory replay records no local terrain or local positions by design;
  the quadrant shows the honest note and no invented geometry.
- Account labels remain empty (see Decisions); the viewer falls back to
  `Account N`.
- Nothing was pushed, per the brief.
