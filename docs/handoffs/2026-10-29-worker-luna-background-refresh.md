# G07 background refresh control race

## Changes

- `lab/replay/src/model/liveClient.ts`: routine `refresh(false)` reads no longer gate controls when a valid connected snapshot exists. Explicit foreground refreshes still gate controls; an explicit refresh promotes an already-running background read to foreground. A successful mutation invalidates earlier in-flight GET results so they cannot restore an older/retired instance or overwrite connection/error state.
- `lab/replay/src/model/live.test.ts`: added deferred-response regressions for action availability during polling, exactly one POST during a slow GET, foreground gating, mutation/reset ordering, explicit promotion, and disposal safety. Existing validation, pending exclusion, invalid/disconnected handling, strict protocol and no-retry tests remain intact.

No component change was needed: draft inputs and mutation buttons already use `canControl`, while the explicit resnapshot button remains gated by `loading`.

## Concurrency decisions

- Polling/SSE resnapshots remain coalesced to one GET. A background GET is safe to overlap one mutation because the server still validates the exact optimistic instance/version; if stale, the mutation returns its visible conflict and is never retried.
- The POST response remains the accepted canonical result for that mutation. An earlier GET response is still fully parsed and considered: normal version ordering rejects stale same-instance data, retired-instance checks reject data from before a reset, and a genuinely newer canonical snapshot can still be accepted. A late failure from the superseded GET cannot overwrite the successful mutation's connection/error state. The snapshot epoch is separate from disposal generation, preserving disposal checks and allowing a later explicit resnapshot.
- Pending mutations continue to exclude additional controls and refresh dispatch; invalidations during a mutation are queued and scheduled after it settles.
- Reset/rotation relies on normal parsed snapshot validation and retired-instance rejection, plus the epoch guard for any GET begun before the reset response.

## Test-first evidence

Before implementation, with the new tests present, this command failed as expected:

```text
npm test -- --run src/model/live.test.ts
❯ src/model/live.test.ts (61 tests | 3 failed)
× keeps controls and draft actions available during a routine background resnapshot
× dispatches one mutation during a slow background GET and ignores its stale result
× keeps foreground refreshes gated and still permits edits after safe background reads
Tests 3 failed | 58 passed (61)
```

The second failure showed zero POSTs; the other two showed `canControl === false` during a routine read.

## Verification

All commands ran in `lab/replay`; `node_modules` was copied from `/home/ai-debian/projects/fde/lab/replay/node_modules` per the dispatch instructions. No packages were installed.

- `npm test -- --run src/model/live.test.ts` — PASS, 1 file, 64 tests.
- `npm test` — PASS, 16 files, 308 tests.
- `npm run typecheck` — PASS (`vue-tsc --noEmit`, no diagnostics).
- `npm run build -- --outDir /tmp/fde-lab-background-refresh-build` — PASS; Vite transformed 76 modules and emitted the scratch build. Vite printed the large-chunk advisory for Phaser (1,194.43 kB minified).

## Known gaps

- Browser smoke against a real listener remains for the coordinator after integration, as assigned.
- Concurrent mutation behavior is modeled with deferred fetch responses; this worker did not run server/runtime builds or cargo commands, per scope.
