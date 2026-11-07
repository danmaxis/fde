# Live UI UX round 6: per-group cursor lines say unknown, not none

Status: approved by the coordinator on 2026-11-06. This is the leftover small UI item
from round 5 and comes before data wave 3. There is one worker task,
`ux-group-cursor`.

## Problem

When the tick filter is active and the cursor is older than the oldest record the
snapshot returned, the tab-level note already says "Tick T is older than the returned
event window (oldest W)". The per-group lines inside the panels still say "No
membership record at tick T; the filter hides the other ticks."

That line claims the group has no records at T, but the snapshot cannot know that,
because older records were not returned. This breaks the AGENTS.md rule that unknown and
known zero are distinct. `EventsTab.vue` already words this correctly.

## Scope

1. In `lab/replay/src/model/tickCursor.ts`, add one pure helper. The suggested name is
   `cursorGroupEmptyText(subject, cursor, notice)`. It returns the per-group empty line:
   - **When `notice` is null:** the current known-none wording, unchanged in meaning,
     for example "No membership record at tick T; the filter hides the other ticks."
   - **When `notice` is set:** a line that says the group is unknown at T, not empty.
     For example: "Membership records at tick T are not known: the tick is older than
     the returned window, so an empty list here is unknown, not none."
2. Use the helper in every per-group "No … at tick {{ cursorTick }}; the filter hides
   the other ticks" line in:
   - `InstitutionsPanel.vue`
   - `EconomyPanel.vue`
   - `ScheduledWorkPanel.vue`

   Each panel already receives `cursorNotice`. When the notice is set, the class goes
   from `row__line muted` or `muted` to `unknown-note`.
3. Keep the tab-level `filter-note` text unchanged.

## Owned files

- `lab/replay/src/model/tickCursor.ts` and `tickCursor.test.ts`
- `lab/replay/src/components/InstitutionsPanel.vue`
- `lab/replay/src/components/EconomyPanel.vue`
- `lab/replay/src/components/ScheduledWorkPanel.vue`
- New SSR test files `lab/replay/src/components/*.groupCursor.test.ts`
- `lab/replay/scripts/live-shell-smoke.cjs`, for added steps only

## Invariants

- No crate, protocol or `package.json` change.
- No new request; reads stay GET-only.
- Inside the window, the wording keeps its meaning, and existing assertions stay as
  they are.
- Raw colours stay out of component styles, which `theme.test.ts` enforces.

## Verification

- `npm test`, typecheck and build.
- All seven smokes pass. Run `smoke:shell` three times.
- In `smoke:shell`, under the existing forced history-read failure, add a step that
  asserts one per-group line says "unknown, not none" and none says "No … record at
  tick".

## Result (2026-11-06)

The `ux-group-cursor` work is merged.
- **Helper:** a new `cursorGroupEmptyText` in `tickCursor.ts`.
- **Panels:** 15 per-group lines now use it: 10 in Institutions, 3 in Economy and 2 in
  Scheduled work.
  - Outside the window they read "… is unknown, not none" with the `unknown-note`
    class.
  - Inside the window they keep the known-none meaning.
- **Tests:** two helper tests and three SSR panel tests. The `smoke:shell` step runs
  under the forced history-read failure and asserts no "No … at tick" line remains.
- **No changes to:** existing assertions, `crates/`, or the protocol.
- **Worker run:** `npm test` gave 57 files, 730 passed. Typecheck, build and all seven
  smokes pass, with `smoke:shell` run 3×.
- **Report:** `docs/handoffs/2026-11-06-worker-ux-group-cursor.md`.
- **Known gap:** under the failed read, only the Economy line is exercised live. The
  other panels are covered by SSR tests.
