# UI UX round 5 (map pan and keyboard, full-range cursor, replay cursor)

**Status**: requested by the user 2026-11-06 ("do the smaller UI items first then the
data"). There are two parallel worktrees, each with its own opencode worker on
`synthetic/hf:deepseek-ai/DeepSeek-V4.1-Flash`:
- A: `ux-map-keyboard`;
- B: `ux-cursor-replay`.

The data contracts come next, in a separate plan.

**Builds on**: rounds 1–4 (`docs/plans/2026-11-0*-live-ui-ux*.md`, each with its result
section).

**Authority**: `FDE_Documentacao_v0.2/docs/09_dashboard_mapas_debug_web.md` §4–§5
(maps), §10 (accessibility) and §11; doc 17 PT-10.

## A. `ux-map-keyboard` (map)

1. **Pan.**
   - Drag on the canvas, and arrow keys while the map has focus, pan the camera within
     the map bounds.
   - A "Recentre" button resets the camera.
   - A drag that moves more than a few pixels is a pan, not a click, so it never
     selects.
   - Pan is presentation-only: it is not in the URL hash and sends no request.
2. **Keyboard focus on the map.**
   - The map canvas region is focusable, with a visible focus ring.
   - With focus inside it, arrow keys (in a mode chosen by a visible toggle or by
     Shift) move a **tile focus cursor**. Enter or Space selects the focused tile, and
     the inspector opens it, as a click does.
   - `n` and `p` move focus to the next and previous person marker in the current view,
     in stable ID order. Enter selects that person.
   - The focused tile or person is announced through an `aria-live` region, using the
     same recorded facts the inspector shows. Unknown stays unknown.
   - Escape clears the focus cursor first, then the selection, as today.
   - The camera follows the focus cursor.
3. **Pure functions.** Pan clamping, the drag-versus-click threshold, focus movement,
   marker order and the announcement text live in `src/model/mapSelection.ts` (or a new
   `src/model/mapKeyboard.ts`), and are tested first.
4. **PT-10.** `smoke:map-inert` gains drag pan, arrow pan, keyboard tile focus with
   Enter, and `n`/`p` with Enter. It still asserts zero non-GET requests and an
   unchanged tick, version and hash.

**Owned files**:
- `src/components/LabTileMap.vue`, `MapTab.vue` and `TileInspector.vue`;
- `src/model/mapSelection*.ts`, `src/model/tileWorld*.ts` and a new `src/model/mapKeyboard*.ts`;
- `scripts/map-inert-smoke.cjs`, `scripts/live-map-smoke.cjs` and `scripts/map-shots.cjs`.

## B. `ux-cursor-replay` (cursor range and replay)

1. **Full-range live cursor.**
   - `[` and `]` keep jumping between ticks that have recorded events.
   - **Shift+`[` and Shift+`]`** step the cursor by exactly one tick, anywhere in
     `0..current tick`.
   - When the cursor is older than the oldest event in the returned window, every
     cursor count and the person inspector say "tick T is older than the returned event
     window (oldest O)" instead of "0 records". The snapshot has no older records, so
     the UI must not show them as zero.
   - The top bar chip shows the same notice.
   - Fetching older events is a data contract for the next round.
2. **Replay cursor and shortcuts.**
   - The replay viewer gets space (play/pause recorded playback), `.` (next frame) and
     `,` (previous frame).
   - `[` and `]` move between frames whose ticks differ. The selected frame's tick is
     the cursor.
   - Shortcuts are ignored while focus is in a field or a modifier key is held, reusing
     `liveView.resolveShortcut` or a replay variant.
   - The shortcuts hint and the top bar list the keys.
   - The hash keeps `frame`, and nothing new is fetched.
3. **Pure functions.** Tick stepping and clamping, the window-boundary notice, and replay
   key resolution are tested first, in `src/model/tickCursor*.ts`, `src/model/liveView*.ts`
   and `src/model/replayShell*.ts`.
4. **Smokes.**
   - `smoke:shell` gains a Shift+`[` step past the window start and asserts the
     notice.
   - `smoke:replay` gains space, `.`, `,`, `[` and `]` and asserts frame changes and
     zero non-GET requests.

**Owned files**:
- `src/components/LiveSimulation.vue`, `LiveTopBar.vue`, `CursorFilterToggle.vue`,
  `PersonInspector.vue`, `App.vue`, `ReplayTopBar.vue`, `ReplayTabs.vue` and
  `ReplayTimeline.vue`;
- `src/model/tickCursor*.ts`, `liveView*.ts`, `liveChrome.ts` and `replayShell*.ts`;
- `scripts/live-shell-smoke.cjs` and `scripts/replay-shell-smoke.cjs`.

B may need a count or notice in Economy, Institutions or Events. Those components take
cursor props from `LiveSimulation.vue`, so B passes the new notice down as a prop and edits
only the line in each component that renders it. Each such edit is listed in the report.

## Invariants (both)

- The browser makes no domain decisions, and nothing in `crates/` changes.
- Unknown is not zero.
- Existing roles and accessible names keep working.
- Tests and smokes may gain steps but never lose or weaken an assertion.
- The theme guard (`theme.test.ts`) and contrast tests keep passing, with tokens only.
- No new runtime dependency. PT-10 still passes.

## Verification (both)

- `npm test`, `npm run typecheck` and `npm run build`.
- No `cargo build` (crates are unchanged). Use
  `FDE_SERVER=/home/ai-debian/projects/fde/target/debug/fde-server` for the smokes.
- Smokes: `smoke:live`, `smoke:fde15`, `smoke:connected`, `smoke:daily-life`,
  `smoke:shell`, `smoke:map-inert` and `smoke:replay`.
  - A runs `smoke:map-inert` three times.
  - B runs `smoke:shell` and `smoke:replay` three times each.
- Screenshots at 1440×900 and 390×844, in light and dark:
  - A: the map with the tile focus cursor and with a focused marker;
  - B: the top bar notice and the replay top bar.

## Round 5 result (2026-11-06)

Both parts merged into `g07-integration`.

**A, `ux-map-keyboard`.** Merged with worker commits `a3e8b33`, `310a5c2` and `c83f2fa`.
Report: `docs/handoffs/2026-11-06-worker-ux-map-keyboard.md`.
- Drag and arrow pan, clamped inside the map bounds, with a 4 px drag-versus-click
  threshold and a Recentre button.
- A focusable canvas with an arrow-mode toggle and Shift+Arrow, a tile focus cursor with
  Enter/Space, `n`/`p` for markers, `aria-live` announcements, and Escape that clears the
  cursor first.
- `src/model/mapKeyboard.ts` with 19 tests.
- PT-10 `smoke:map-inert` gained pan and keyboard steps; it passed 3 of 3 worker runs
  and 2 of 2 coordinator runs.

**B, `ux-cursor-replay`.** Merged `7a640b1`, with worker commits `89f15c3`, `54e92ab` and
`2d27c07`. Report: `docs/handoffs/2026-11-06-worker-ux-cursor-replay.md`.
- Shift+`[` and Shift+`]` step the cursor one tick across `0..tick`.
- The notice "Tick T is older than the returned event window (oldest O)" replaces
  "0 records" in the tab counts, the chip, the filter hint and the person inspector.
- The replay viewer gets space, `.`, `,`, `[` and `]`, with the frame tick as the cursor.

**Coordinator review.**
- `e0c0686`: part A reported that the person inspector read `legal_status` only as a
  string, so a recorded detention showed as "not recorded". The inspector now uses the
  institutions reader.
  - Written test-first: the new `personInspector.test.ts` case was RED, then GREEN.
  - A's `mapKeyboard.test.ts` announcement expectation had encoded the defect. It now
    expects the recorded "In custody since tick 3". That is a correction, not a weaker
    test.
- The removed lines in B's smokes are console-output reformatting and a screenshot path.

Verification on `g07-integration` at `7a640b1`:
- `npm test`: 44 files, 645 passed.
- Typecheck and build: clean.
- All seven smokes exit 0, with `smoke:map-inert` run twice.
- `crates/` is unchanged.

Open items:
- About 15 per-group "No … record at tick T" lines inside the panels keep their old
  wording below the tab-level window notice.
- The data contracts remain:
  - event history beyond the window;
  - a calendar;
  - metric series;
  - tuning presets;
  - per-tile terrain;
  - local coordinates;
  - per-person history.
