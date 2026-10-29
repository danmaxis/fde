# G07 connected-laboratory browser consumer + real-listener smoke

## Summary

Extended the existing audited Host controls with the approved HTTP `/simulation/command`
subset for the connected laboratory:

- `Route { observation: core RouteObservation }`
- `StartTravel { actor, route_id }`
- `Contract { input: core ContractInput }` only for `create_remote` and `dispatch_period`

`accepted`, `applied` and `rejected` remain distinct audit states; the browser only
requests and reads back server/runtime records. No movement, stock, authority or
outcome is inferred. Existing resupply, status, justice, tuning, reset and map
controls are preserved.

The worktree already contained uncommitted partial drafts in the three owned files
(`hostCommands.ts`, `hostCommands.test.ts`, `HostControls.test.ts`). They were
preserved and completed rather than discarded. `liveClient.ts`, `live.test.ts`, all
Rust, docs and manifests were not edited. No commits, pushes, installs or credentials.

## Changed files

- `lab/replay/src/model/hostCommands.ts` — typed route/travel/contract payloads,
  builders, strict local parsers and summaries. Quantities are canonical scaled
  integers; floats are refused anywhere in the parsed object.
- `lab/replay/src/model/hostCommands.test.ts` — real core serde shapes
  (`RouteObservation`, `RouteSummary`, `RouteEvidence`, `create_remote`,
  `dispatch_period`), malformed/unsupported refusal, builders, summaries and
  audit resolution.
- `lab/replay/src/components/HostControls.vue` — three expert sections: route
  observation JSON, actor/route travel, remote contract JSON; a local-only
  "Use observed route ID" button; disabled-state and audit list preserved.
- `lab/replay/src/components/HostControls.test.ts` — rendered labels, help text,
  disabled submit controls and accepted-vs-applied separation.
- `lab/replay/package.json` — `smoke:connected` script only.
- `lab/replay/scripts/connected-laboratory-smoke.cjs` — NEW real loopback
  server + Chromium smoke (pending on the F2 binary, see below).
- `WORKER_REPORT.md` — this report.

`node_modules` was copied from the integration checkout; no install was run.

## RED evidence (tests written/observed before implementation)

Command:

```sh
cd lab/replay
npx vitest run src/components/HostControls.test.ts src/model/hostCommands.test.ts
```

Result before adding the component sections:

```
FAIL src/components/HostControls.test.ts > HostControls > offers resupply, custody/release/death and a raw justice box
AssertionError: expected '<section aria-labelledby="host-title"…' to contain 'Route observation (JSON)'

FAIL src/components/HostControls.test.ts > HostControls > disables every submit control while controls are unavailable
AssertionError: expected 5 to be 9

FAIL src/components/HostControls.test.ts > HostControls > keeps expert route and contract inputs clearly separated from accepted runtime outcomes
AssertionError: expected '<section aria-labelledby="host-title"…' to contain 'Route geometry, authority, costs, and evidence come from the host observer.'

Test Files  1 failed | 1 passed (2)
Tests       3 failed | 17 passed (20)
```

The pre-seeded model draft already passed its own shallow model tests; those tests
used a non-core `evidence.route {id,from,to,cost}` shape. They were replaced with
the real `RouteSummary`/`RouteEvidence` shapes before the final GREEN run, so the
final model coverage is stricter, not weaker. The component RED above is the
behavioral test-first evidence for the new consumer surface.

## GREEN evidence

```sh
cd lab/replay
npm test
# Test Files  16 passed (16)
# Tests       312 passed (312)

npm run typecheck
# exit 0

npx vite build --outDir /tmp/opencode/fde-connected-ui --emptyOutDir
# exit 0 (scratch output only; tracked dist/ untouched)

node --check scripts/connected-laboratory-smoke.cjs
# exit 0
```

Logs:

- `/tmp/opencode/fde-connected-tests.log`
- `/tmp/opencode/fde-connected-typecheck.log`
- `/tmp/opencode/fde-connected-build.log`

Existing-story regression against the integration test binary, using the rebuilt
UI (not a new-subset claim):

```sh
FDE_SERVER=/home/ai-debian/projects/fde/target/debug/fde-server \
FDE_STATIC_ROOT=/tmp/opencode/fde-connected-ui \
FDE_CHROMIUM_EXECUTABLE=/home/ai-debian/.cache/ms-playwright/chromium-1223/chrome-linux64/chrome \
node scripts/fde15-story-smoke.cjs
# {"status":"PASS","scenario":"laboratory-fde15","commands_applied":13,
#  "final_tick":14,"commander_restored":true,"deputy_service_ended":true,
#  "resupply_ledger_rows_visible":2,"page_errors":[]}
```

This confirms the new fieldsets did not break the preserved scarcity/custody/
cover/innocence/restoration story. It passed twice on this build; two intervening
runs hit the already documented background-resnapshot/network flake in that
pre-existing smoke (no page errors, server still advancing) and were rerun.

## UI contract

### Wire payloads

```json
{"kind":"route","observation":{
  "input_id":"…","route_id":"…","from":2,"to":1,"path":[2,1],"duration":1,
  "costs":[{"resource":3,"amount":5000}],
  "fees":[{"payer_resource":1,"amount":100,"recipient":2}],
  "status":"open","schema_version":1,"observed_at":3,"expires_at":12,
  "source":"…","proof":"…"}}

{"kind":"start_travel","actor":3,"route_id":"…"}

{"kind":"contract","input":{
  "input_id":"…","observed_at":3,"source":"…","proof":"…",
  "command":{"kind":"create_remote",
    "customer_by":{"kind":"organization","id":2},
    "provider_by":{"kind":"organization","id":1},
    "customer":2,"provider":1,"escrow":12,
    "resource":5,"payment_resource":1,
    "quantity_per_period":1000,"wage_per_period":4000,"period_ticks":4,
    "evidence":{"route":{"locations":[1,2],"duration":1,"capacity":3000,
                            "risk":0,"maximum_accepted_risk":0},
                "claims":[],"availability":"open","expires_at":27}}}}
```

`dispatch_period` is identical except `command: {kind, contract, evidence}`.
Requests still use the existing `LiveClient.command()` envelope, request ID,
optimistic version and no-retry behavior; `liveClient.ts` was not edited.

### Local validation (shape only)

- Every numeric field must be a safe integer; no float is converted or rounded.
  Scaled quantities stay integers.
- Route: required nonempty IDs/source/proof, `schema_version: 1`, distinct
  from/to, non-repeating path with matching endpoints, positive duration,
  positive cost/fee amounts, known route status, `expires_at >= observed_at`.
- `create_remote`: owner objects, account/resource IDs, positive period quantity
  and wage, positive `period_ticks`, full route evidence, and route capacity at
  least the per-period quantity.
- `dispatch_period`: contract ID and full route evidence.
- All other contract kinds (`create_local`, `settle_local_period`, `arrive`,
  `cancel`, `send`, etc.) are refused locally with an explicit message.
- Extra unknown fields are not silently normalized locally; the server's strict
  typed echo remains the authority and refuses them.

### Tick semantics

An accepted command is applied at the next step, so status, route and contract
`observed_at` values must be the apply tick (`current tick + 1`). The component
states this in the route/status help text. Travel has no observation field.

### Audit states

Unchanged: `command_accepted` is `accepted`, and only a
`command_applied`/`command_rejected` event citing that acceptance changes the
display. A missing acceptance in the returned event window stays `accepted`.

## Connected-laboratory smoke (NEW, explicitly pending)

`npm run smoke:connected` starts an ephemeral loopback `fde-server` with
`--laboratory-kind fde15`, uses `FDE_SERVER`, `FDE_STATIC_ROOT` and
`FDE_CHROMIUM_EXECUTABLE` overrides, and drives Chromium through the actual UI.
If no static root is supplied it builds the current UI into a scratch directory.

Intended assertions:

1. Reset through the UI to spatial FDE-15; three facilities and real cast IDs.
2. Map quadrant/region/world navigation emits zero POSTs and leaves the hash
   unchanged.
3. A host-declared route between the fixture's real places (market 2 -> generator
   1), then `start_travel` for person 3; exactly one `journey_arrived` and a
   confirmed position at the destination.
4. `create_remote` using the fixture's own accounts, escrow account, resources,
   route summary and claims; quantities bounded by the current available
   balances, never invented.
5. An intentionally early `dispatch_period` is accepted then **rejected** by the
   runtime, creating no shipment and never being retried automatically.
6. A valid dispatch at the next period boundary produces a delayed, in-transit
   shipment; the scheduled arrival is conserved (power to customer, wage to
   provider, escrow hold consumed once) and the arrival cites the applied
   dispatch causally. The Economy panel shows the delivery/payment ledger rows.
7. Preserved scarcity, custody/cover, case, innocence, restoration and resupply
   story.
8. After fuel/parts resupply, a later `production_completed` is observed (the
   generator remains maintenance-denied until its next period).
9. Request count equals displayed command count; no page errors.

Current status: **PENDING**. There is no F2 server binary yet in either worktree.
The smoke was executed against the older integration binary to prove it refuses
to claim a pass:

```sh
FDE_SERVER=/home/ai-debian/projects/fde/target/debug/fde-server \
FDE_STATIC_ROOT=/tmp/opencode/fde-connected-ui \
FDE_CHROMIUM_EXECUTABLE=/home/ai-debian/.cache/ms-playwright/chromium-1223/chrome-linux64/chrome \
node scripts/connected-laboratory-smoke.cjs
# {"status":"PENDING","reason":"server does not publish the connected three-facility FDE-15 geometry", ...}
# exit 3
```

No browser pass is claimed against the old server, which lacks the connected
spatial fixture and the route/contract HTTP subset.

## Decisions / assumptions

- F2's design declares routes as host observations; it exports no fixture route
  constant today. The smoke therefore declares one route between the fixture's
  real locations and uses the fixture's recorded contract route/claims/accounts
  for evidence. Account, escrow, resource and contract IDs are read from the
  live snapshot, not hardcoded.
- The smoke does not use the FDE-15 cast's `Person 3` as a market actor beyond
  travel; the fixture still owns all stock and authority.
- `Use observed route ID` is a local-only convenience and sends no request.
- Local parsers intentionally do not duplicate domain rules such as account
  ownership, known resources, route precision or schedule timing; the runtime
  remains authoritative.

## Known gaps

- The real F2 server implementation is still in progress. `smoke:connected` has
  not produced a PASS; only the explicit PENDING refusal is evidenced.
- If F2 publishes a canonical route ID or differs in account/escrow layout, the
  smoke's snapshot-derived lookup should absorb it; a canonical fixture route ID
  may justify replacing the host-declared ID.
- Component tests are server-rendered markup tests; there is no DOM click harness
  in this frontend, so command dispatch is covered by the model tests and the
  browser smoke rather than component clicks.
- The contract parser checks `claims` as an array of safe-integer objects but
  does not reproduce core capacity-claim invariants; the runtime still refuses
  them.
- No cargo build, Clippy, Rust test or workspace manifest/lock change was made;
  those paths belong to the parallel F2/server owner.
