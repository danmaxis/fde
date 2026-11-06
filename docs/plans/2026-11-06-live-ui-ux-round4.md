# UI UX round 4 (readable themes, short Debug tab, cursor filter, replay on the shell)

**Status**: the user asked to continue on 2026-11-06. There are two parallel worktrees,
each with its own opencode worker on `synthetic/hf:deepseek-ai/DeepSeek-V4.1-Flash`:
- A: `ux-theme-debug`;
- B: `ux-replay-shell`.

**Builds on**: rounds 1–3 (`docs/plans/2026-11-03-live-ui-ux.md`,
`2026-11-03-live-ui-ux-round2.md` and `2026-11-04-live-ui-ux-round3.md`, each with its
result section).

**Authority**: `FDE_Documentacao_v0.2/docs/09_dashboard_mapas_debug_web.md` §3
(navigation), §8 (debug), §10 (accessibility) and §11.

## Problem

1. **Unreadable panels in the light theme.** Older panels hard-code dark backgrounds, for
   example `rgba(4, 10, 18, 0.45)` and `rgba(16, 28, 45, 0.7)`, while their text uses theme
   tokens. In the light theme the Economy ledger therefore draws grey text on a dark
   wash. About 80 hard-coded colours remain across 20 components.
2. **The Debug tab is about 13 000 px tall** because of raw dumps.
3. **The cursor marks but does not filter.** An "at cursor" row can sit on a later page.
4. **The replay viewer** (default mode, `App.vue`) still uses the old single long page.

## A. `ux-theme-debug` (live panels and shared styles)

1. **Theme tokens only.**
   - Replace every hard-coded colour in the owned components with tokens from
     `src/styles.css`. Add surface tokens such as `--surface-sunken` and
     `--surface-overlay` where needed, defined for both the dark and the light theme.
   - Add a vitest guard: no `<style>` block in `src/components/*.vue` may contain a raw
     `rgba(`, `rgb(`, `hsl(` or hex colour.
   - B's files are excluded by an explicit, named list in the test. The coordinator
     removes that list once both merge.
2. **Contrast test.** For both themes, a vitest parses the tokens in `styles.css` and
   asserts a WCAG AA contrast of at least 4.5:1:
   - between `--ink`, `--ink-soft` and `--ink-muted` and every surface token;
   - between the state-chip text and its background.

   Fix tokens that fail. Do not lower the threshold.
3. **Short Debug tab.**
   - Each raw dump becomes a collapsed `<details>` whose summary gives its name, size
     (records and bytes) and a Copy button.
   - Identity values (instance, hash, version, seed, schema) stay visible.
   - Target: the Debug tab at tick 12 and 1440 px is no taller than 2 500 px with every
     group collapsed.
   - No data is removed. Everything remains reachable by expanding.
4. **"Only records at cursor" filter.**
   - Economy, Institutions and Events get a toggle, active only while a cursor is set.
   - It filters to records at the cursor tick **before** pagination, and its state lives
     in the URL hash.
   - Unknown-tick records are hidden while it is on, and the tab says how many were
     hidden ("3 records with unknown tick hidden").
   - Clearing the cursor turns the toggle off.
   - Pure functions in `src/model/tickCursor.ts`, tested first.

**Owned files**:
- `src/styles.css` and every `src/components/*.vue` except B's list;
- `src/model/**`, except files B creates;
- `scripts/ux3-shots.cjs`, or a new `scripts/ux4-shots.cjs`;
- the live smokes, which may gain steps.

## B. `ux-replay-shell` (replay viewer)

1. **Tab shell for replay.**
   - The replay viewer gets the same top bar and tab layout as live mode, using tabs
     that show recorded data only: Overview · Accounts · Inspector · Scheduled work ·
     Evidence.
   - The active tab and frame live in the URL hash, and the `1`–`5` shortcuts apply.
   - Reuse `LiveTabs.vue`, `Bar.vue` and `StateChip.vue` read-only. If they need a prop,
     B adds it in a new component instead of editing them.
   - The viewer stays read-only: it makes no request other than `GET replay.json` and
     static assets.
2. **Sticky timeline.** The frame slider and the play/step controls sit in the sticky top
   bar. The frame number and tick are always visible.
3. **Tokens.** Replace the hard-coded colours in B's files with `styles.css` tokens, and
   use them only. B does not edit `styles.css`. A missing token is requested from the
   coordinator and noted in the report.
4. **Replay smoke.** A new `scripts/replay-shell-smoke.cjs` (`npm run smoke:replay`)
   serves the built `dist` with a static server (no `fde-server`). It asserts:
   - every tab renders;
   - the hash round-trips;
   - the timeline moves frames;
   - no non-GET request is made;
   - there is no horizontal scroll at 390 px;
   - the console shows no errors.

**Owned files**:
- `src/App.vue`;
- `src/components/` `AppHeader.vue`, `LoadError.vue`, `ReplayTimeline.vue`,
  `OverviewPanel.vue`, `AccountsPanel.vue`, `InspectorPanel.vue` and `EvidencePanel.vue`;
- new `src/components/Replay*.vue` files;
- new `src/model/replayShell*.ts` files;
- `scripts/replay-shell-smoke.cjs`;
- the one `smoke:replay` line in `package.json`.

## Invariants (both)

- The browser makes no domain decisions, and nothing in `crates/` changes.
- Unknown is not zero. Existing roles and accessible names keep working.
- Smokes and tests may gain steps but never lose or weaken an assertion.
- No new runtime dependency.
- PT-10 (`smoke:map-inert`) still passes.

## Verification (both)

- `npm test`, `npm run typecheck` and `npm run build`.
- `cargo build -p fde-server`, then `smoke:live`, `smoke:fde15`, `smoke:connected`,
  `smoke:daily-life`, `smoke:shell` and `smoke:map-inert`. B also runs `smoke:replay`
  three times.
- Screenshots at 1440×900 and 390×844 in both colour schemes:
  - A: Economy, Institutions and Debug;
  - B: every replay tab.
- A: the Debug tab height before and after.

## Round 4 result (2026-11-06)

Both parts merged into `g07-integration`:
- **B, `ux-replay-shell`.** Merged `cc6ce91`; worker commits `6e1fec2`, `e4c415c` and
  `001888c`. Report: `docs/handoffs/2026-11-06-worker-ux-replay-shell.md`.
  - The replay viewer has a sticky top bar (tick, frame, slider, Previous, Next and
    Replay) and five tabs.
  - `#tab=<slug>&frame=<n>` lives in the URL hash, with `1`–`5` shortcuts.
  - Theme tokens only. New `ReplayTabs.vue` and `ReplayTopBar.vue`; `LiveTabs` is
    untouched.
  - `smoke:replay` (static server) passed 7 of 7 worker runs.
- **A, `ux-theme-debug`.** Merged `0410989`; worker commit `060f2db`. Report:
  `docs/handoffs/2026-11-06-worker-ux-theme-debug.md`.
  - Six opaque surface tokens, and map colours moved to `--map-*` tokens.
  - A real contrast defect fixed: light `--ink-muted` measured 3.94:1 on sunken
    surfaces and now measures at least 5.39:1, with the threshold unchanged.
  - `theme.test.ts` adds the raw-colour guard and the WCAG AA token checks.
  - Debug dumps collapse into `RawDump.vue` with counts, bytes and Copy. **The Debug
    tab at tick 12 and 1440 px went from 13 069 px to 912 px.**
  - "Only records at cursor" (`onlyAtCursor=1` in the hash) filters before pagination
    on Economy, Institutions and Events, and reports how many unknown-tick records it
    hides.
  - The smokes gained `openGroup('Host commands')` steps and a cursor-filter step;
    nothing was removed.

Coordinator review found no defects. The removed test lines are render-helper
signatures only.

`e4d84d0`: the coordinator removed the part-B exclusion from the theme guard, so it now
covers every component. A planted `rgba()` in `ReplayTabs.vue` made it fail, and it
passed again once the file was restored.

Verification on `g07-integration` at `e4d84d0`:
- `npm test`: 42 files, 595 passed.
- Typecheck and build: clean.
- `smoke:live`, `smoke:fde15`, `smoke:connected`, `smoke:daily-life`, `smoke:shell`
  and `smoke:map-inert`: all exit 0.
- `smoke:replay`: 2 of 2 runs pass.
- `crates/` is unchanged.

Open items:
- the data contracts from rounds 1–3 still stand: calendar, stock series, tuning
  presets, per-tile terrain, local movement coordinates and per-person history;
- map pan, and keyboard focus for individual markers and tiles;
- `[` and `]` move only within the returned event window;
- the replay viewer has no tick cursor or space/period shortcuts.
