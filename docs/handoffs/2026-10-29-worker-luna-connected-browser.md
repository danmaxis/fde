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
  server + Chromium smoke; PASS evidence below, with the earlier PENDING and
  unsafe-snapshot RED preserved.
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

## Connected-laboratory smoke (NEW, real-listener proof)

`npm run smoke:connected` starts an ephemeral loopback `fde-server` with
`--laboratory-kind fde15`, uses `FDE_SERVER`, `FDE_STATIC_ROOT` and
`FDE_CHROMIUM_EXECUTABLE` overrides, and drives Chromium through the actual UI.
If no static root is supplied it builds the current UI into a scratch directory.

### First integration attempt against the F2 binary — real RED

The F2 `target/debug/fde-server` existed, but the real UI refused its snapshot:

```
{"browser_failure":"Error: Timed out: controls ready; last=undefined",
 "alerts":["Expected safe integer JSON snapshotControls disabled on connection/protocol error. ..."],
 "page_errors":[],"post_responses":[],"server_tick":"0 v0"}
```

The snapshot contains `u64::MAX` (`18446744073709551615`) at
`world.movement.routes/*.expires_at`, `world.movement.route_inputs/*.expires_at`
and `world.contract_journal.receipts[0].input.command.evidence.expires_at`.
JavaScript parses that as unsafe `18446744073709552000`, and the existing live
client correctly refuses unsafe numeric JSON. This is a real integration RED,
not a smoke assertion.

Coordinator decision: F2 replaces the fixture sentinel with an explicit finite,
safe observation/evidence expiry. Safe-integer JSON parsing is **not** weakened
and no rounded `u64::MAX` sentinel is accepted in `live.ts`. That Rust change is
outside this worker's ownership; this browser failure is preserved as evidence.
F2 delivered `FDE15_ROUTE_EXPIRY = 100_000`; the rebuilt snapshot has zero unsafe
numbers and the PASS below was captured against it.


Intended assertions:

1. Reset through the UI to spatial FDE-15; three facilities and real cast IDs.
2. Map quadrant/region/world navigation emits zero POSTs and leaves the hash
   unchanged.
3. A host refresh of the fixture's real `fde15:corridor:market-generator`
   route (2 -> generator 1), then `start_travel` for person 3; exactly one
   `journey_arrived` and a confirmed position at the destination.
4. `create_remote` using the fixture's own accounts, escrow account, resources,
   route summary and claims; quantities bounded by the current available
   balances, never invented. The fixture contract 1 remains the authoritative
   supply record that is dispatched.
5. An intentionally early `dispatch_period` against the just-created contract is
   accepted then **rejected** by the runtime, creating no shipment and never
   being retried automatically.
6. A valid dispatch of fixture contract 1 at the next period boundary produces a
   delayed, in-transit shipment; the scheduled arrival is conserved (3000 power
   to the market, 8000 credits to the directorate, escrow hold consumed once)
   and the arrival cites the applied dispatch causally. The Economy panel shows
   the delivery/payment ledger rows.
7. Preserved scarcity, custody/cover, case, innocence, restoration and resupply
   story, even though the current connected fixture is host-driven.
8. After fuel/parts resupply, a later `production_completed` is observed (the
   generator remains maintenance-denied until its next period).
9. The restored autonomous cast records real scoped `decision` events (actor
   named); the smoke no longer passes on a host-driven fixture with no
   decisions.
10. Request count equals displayed command count; no page errors.

### Real-listener PASS (F2 rebuilt server)

F2 rebuilt `target/debug/fde-server` with `FDE15_ROUTE_EXPIRY = 100_000` and the
restored automated cast. A direct snapshot check found **zero** unsafe numbers
and route expiry `100000`.

Exact browser command:

```sh
cd lab/replay
FDE_SERVER=/home/ai-debian/orca/workspaces/fde/luna-connected-laboratory/target/debug/fde-server \
FDE_STATIC_ROOT=/tmp/opencode/fde-connected-ui \
FDE_CHROMIUM_EXECUTABLE=/home/ai-debian/.cache/ms-playwright/chromium-1223/chrome-linux64/chrome \
node scripts/connected-laboratory-smoke.cjs
```

Three consecutive PASS runs, same output shape:

```json
{"status":"PASS","scenario":"laboratory-fde15","map":{"width":24,"height":24,"facilities":3},
 "journey_arrived_once":true,"created_contract":2,"dispatched_contract":1,
 "delayed_delivery_tick":5,"conserved_power":3000,"conserved_wage":8000,
 "rejected_commands":1,"autonomous_decisions":59,
 "post_resupply_production":true,"final_tick":16,
 "map_navigation_mutations":0,"page_errors":[]}
```

What this proves through the actual UI and real HTTP listener:

- spatial FDE-15 reset, three facilities, real cast/account/route IDs;
- map navigation emitted zero POSTs and left the state hash unchanged;
- one host-refreshed fixture corridor and one exactly-once `journey_arrived`
  (person 3 at location 1);
- `create_remote` of contract 2 through the UI using the fixture accounts,
  escrow, route/claims and safe expiry;
- an intentionally early `dispatch_period` was accepted and then **rejected**
  by the runtime without a shipment and without automatic retry;
- fixture contract 1 dispatched through the UI at its period boundary, delayed
  arrival at tick 5, exactly 3000 power to the market and 8000 credits to the
  directorate, escrow hold consumed once, and the recorded ledger rows visible
  in the Economy panel;
- causal chain acceptance -> applied dispatch -> scheduled
  `contract_shipment_arrived` with nonempty effects;
- the preserved scarcity/custody/cover/case/innocence/restoration resupply story;
- post-resupply `production_completed` at a later tick after the generator's
  maintenance period;
- **59 real autonomous `decision` events**, each naming its actor;
- command request count equals the displayed command count; zero page errors.

### First safe-expiry run — smoke assertion defect fixed

The first run against the rebuilt server reached tick 12 and failed only at the
smoke's brittle count assertion:

```
10 !== 11
at main (.../connected-laboratory-smoke.cjs:503)
```

The command list had correctly kept old commands at `accepted` once their
acceptance events left the returned event window. Counting every historical
`applied` row and adding the new batch was therefore wrong. The assertion now
checks only the just-queued case rows (`slice(-inputs.length)`) and separately
checks that the release and both resupplies were applied. The early rejection is
asserted where it happens (tick 3), not by a later global count after its audit
event has scrolled. No product behavior changed.

### Earlier PENDING evidence (preserved)

Before the F2 binary existed, the smoke was executed against the older
integration binary to prove it refuses to claim a pass:

```sh
FDE_SERVER=/home/ai-debian/projects/fde/target/debug/fde-server \
FDE_STATIC_ROOT=/tmp/opencode/fde-connected-ui \
FDE_CHROMIUM_EXECUTABLE=/home/ai-debian/.cache/ms-playwright/chromium-1223/chrome-linux64/chrome \
node scripts/connected-laboratory-smoke.cjs
# {"status":"PENDING","reason":"server does not publish the connected three-facility FDE-15 geometry", ...}
# exit 3
```


## Decisions / assumptions

- F2 now publishes fixture-declared routes. The smoke uses the actual
  `fde15:corridor:market-generator` (2 -> 1) route ID and refreshes it with a
  host observation using an explicit safe future `expires_at`. Authored
  contract evidence likewise uses a safe finite expiry; `u64::MAX` is never
  produced by the UI.
- Account, escrow, resource and contract IDs are read from the live snapshot,
  not hardcoded. The fixture contract 1 is the authoritative supply record
  dispatched by the smoke; a second `create_remote` call proves the create
  consumer using the fixture's own accounts/escrow/route/claims within current
  available balances.
- The connected FDE-15 fixture keeps the automated cast. A traveler is
  temporarily ineligible while their bound wallet stays at its site, but other
  actors keep deciding. The smoke requires real `decision` events and does not
  assert their absence.
- `Use observed route ID` is a local-only convenience and sends no request.
- Local parsers intentionally do not duplicate domain rules such as account
  ownership, known resources, route precision or schedule timing; the runtime
  remains authoritative.

## Known gaps

- The connected fixture restores autonomous decisions; the exact decision-weight
  policy is still under F2 review, so decision *selection* details may change
  without changing this smoke's real-decision requirement.
- Component tests are server-rendered markup tests; there is no DOM click harness
  in this frontend, so command dispatch is covered by the model tests and the
  browser smoke rather than component clicks.
- The contract parser checks `claims` as an array of safe-integer objects but
  does not reproduce core capacity-claim invariants; the runtime still refuses
  them.
- The smoke uses a host refresh of the fixture corridor with a safe finite
  expiry (24 ticks); it does not exercise a blocked/expired route or an
  interrupted journey.
- No cargo build, Clippy, Rust test or workspace manifest/lock change was made;
  those paths belong to the parallel F2/server owner.
