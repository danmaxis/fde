# Live simulation UI: UX round 2 (map inspector and PT-10)

**Status**: requested by the user 2026-11-03. Worktree `ux-map-inspector`, worker opencode
`synthetic/hf:deepseek-ai/DeepSeek-V4.1-Flash`.
**Builds on**: round 1 (`docs/plans/2026-11-03-live-ui-ux.md`, result section; merge
`7ddd99b`).
**Authority**:
- `FDE_Documentacao_v0.2/docs/09_dashboard_mapas_debug_web.md` §4–§6, §10 and §11
  (criteria 2, 3 and 4);
- `FDE_Documentacao_v0.2/docs/17_decisoes_contratos_testes_de_portabilidade.md`, PT-10
  ("UI inerte: abrir mapas, interagir com zoom e filtros não produz comando
  institucional");
- `docs/progress/g17-ledger.md`, the known gap PT-10.

## Scope

### A. Map ↔ inspector (two-way selection)

1. **Map → inspector.**
   - Clicking a person marker in `LabTileMap.vue` selects that person in the shared shell
     selection (the same state the URL hash and the People table use). The inspector
     shows them.
   - Today the component keeps a private `selected` ref and emits nothing.
2. **Tile inspection.** Clicking a tile selects it. The inspector shows the tile's
   recorded facts:
   - coordinates and region;
   - terrain or kind, as recorded in the map document;
   - facilities on the tile;
   - people recorded on that tile or region.

   Unknown stays unknown. Nothing is inferred from colour or adjacency.
3. **Visible selection.**
   - The selected person or tile is highlighted on the map with a ring or outline, and
     never with colour alone.
   - In world view, clicking a region still enters the quadrant, as today; keep that
     behaviour discoverable.
4. **Inspector → map.**
   - Selecting a person elsewhere (People table, inspector selector, event focus) shows
     that person on the map.
   - If their region is known, the map switches to that quadrant and highlights them.
   - If their position is unknown, the inspector says so, and the map does not invent a
     location.
5. **Layout and access.**
   - The map canvas uses the available width; it currently has a fixed 800 px wide area.
   - It keeps a non-pointer alternative: the existing person selector, plus a tile
     coordinate/region control.
   - Escape clears the selection, and the selection persists in the URL hash.
   - Map navigation (mode, region, zoom, pan, selection) stays presentation-only.

### B. PT-10: UI inertness (closes the G17 known gap)

A real-browser smoke, `lab/replay/scripts/map-inert-smoke.cjs` (`npm run smoke:map-inert`),
runs against a real `fde-server`, like the other smokes. It records every network request
the page makes. While the simulation is paused, it performs:
- a switch to world view and to the quadrant, and a region change;
- wheel zoom in and out, and pan if supported;
- a click on a person marker and on a tile, then opening and closing the inspector, and
  Escape;
- a person change through the selector;
- the round-1 filters and views: event timeline filters, the "why" view, People sorting,
  and tab switches.

It then asserts that:
- **no** request other than `GET` was sent to `/api/` while these actions ran;
- `tick`, `state_version` and `state_hash` from `GET /api/v1/simulation/state` are
  byte-identical before and after;
- the page logged no errors.

Name the check so it states that it is PT-10, so the evidence is findable. Add focused
vitest tests for the new selection model (pure functions in `src/model/`). Those tests
also assert that map interactions produce no host/runtime command payloads.

## Invariants

These are the round-1 invariants:
- The browser makes no domain decisions, and nothing in `crates/` changes.
- Unknown is not zero.
- Existing roles and accessible names keep working. Smokes may gain steps but never lose
  or weaken an assertion.
- There are no new runtime dependencies.

## Verification

- `npm test`, `npm run typecheck` and `npm run build`.
- `cargo build -p fde-server`.
- All smokes: `smoke:live`, `smoke:fde15`, `smoke:connected`, `smoke:daily-life`,
  `smoke:shell`, and the new `smoke:map-inert`.
- Run `smoke:map-inert` and `smoke:shell` three times each to show they are not flaky.
- Before and after screenshots of the Map tab at 1440×900 and 390×844, with a person
  selected and with a tile selected.

## Round 2 result (2026-11-03)

Merged `b923731`. Worker report: `docs/handoffs/2026-11-03-worker-ux-map-inspector.md`.
Worker commits are `e4634d7`, `54ea9d2` and `ca6d449`. Unit tests went from 485 to 507,
and the worker fixed two real defects found along the way:
- the event tick filters threw on numeric input;
- Phaser cached the canvas bounds, so clicks after a scroll hit the wrong tile.

Coordinator review fixes:
- `d793883`: the PT-10 smoke ran at tick 0, so its filters and why view acted on an empty
  event list. It now advances the paused laboratory 12 ticks before the recorded window,
  then requires a non-empty timeline and opens the why view on a real event (256 rows).
  Zero non-GET requests and an unchanged tick, version and hash still hold.
- `3a981b7` (need names): the person inspector drew its six need bars in compact mode,
  which hides the visible label, so they read only "47 / 100". Each bar now shows its
  need name. Written test-first: an SSR component test that was RED, then GREEN.

Verification on `g07-integration` after the merge:
- `npm test`: 33 files, 508 passed.
- Build: clean.
- `smoke:live`, `smoke:fde15`, `smoke:connected`, `smoke:daily-life`, `smoke:shell` and
  `smoke:map-inert`: all exit 0.
- In the worktree, `smoke:shell` and `smoke:map-inert` each passed three of three runs.
- `crates/` is unchanged.

**PT-10 is closed.** `smoke:map-inert` drives:
- the world/quadrant switch and a region change;
- wheel zoom;
- marker and tile clicks, Escape, and the person selector;
- the event filters and the why view;
- People sorting, every tab, and a deep-link reload.

It asserts that no non-GET request reaches `/api/` and that tick, `state_version` and
`state_hash` are identical before and after.

Open items:
- no per-tile terrain or local movement coordinates in the map document or snapshot
  (contract requests);
- no pan;
- canvas markers and tiles are not individually keyboard-focusable (the selector and the
  tile field are the alternatives);
- the round-1 open items still stand: pause refused while running, calendar, series,
  presets, tick cursor coverage, Debug tab height and the replay viewer.
