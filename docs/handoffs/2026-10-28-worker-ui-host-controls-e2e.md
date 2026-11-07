# WORKER_REPORT — ui-host-controls-e2e (base 0da9f52, uncommitted)

## Changed files
- `lab/replay/src/model/hostCommands.ts` (new): typed `inject` / `status` / `justice` payload builders, shape validation, `parseJusticeInput`, `resolveHostCommands` (accepted / applied / rejected joined from audit events).
- `lab/replay/src/model/liveClient.ts`: `reset` accepts optional `kind` (validated); new `command(payload)`; the POST path is now shared (`send`) so the envelope, request ID, no-retry and 409 resnapshot are unchanged; a non-JSON error body (e.g. 413) now yields `Control HTTP <status>` instead of a JSON parse failure; `commands` records accepted requests (cleared on reset).
- `lab/replay/src/model/quantity.ts`: `parseWholeUnits` (exact decimal-to-scaled, no floats).
- `lab/replay/src/components/HostControls.vue` (new) and `LiveSimulation.vue`: Host panel (resupply, custody/release/death, raw justice JSON, accepted-commands list) and a "Reset laboratory kind" selector.
- Tests (new): `src/model/hostCommands.test.ts` (12), `src/components/HostControls.test.ts` (5).
- `lab/replay/scripts/fde15-story-smoke.cjs` (new), `package.json` (`smoke:fde15` script only), `docs/laboratory-tiles.md` (one paragraph).

## RED, then GREEN
RED (before implementation):
- `FAIL src/model/hostCommands.test.ts` — `Error: Cannot find module './hostCommands'`
- `FAIL src/components/HostControls.test.ts` — `Error: Cannot find module './HostControls.vue'`
- After the model/client landed, one test failed on my own assertion: `409 shows the server code…` — `expected {…} to be {…} // Object.is equality … serializes to the same string` (a 409 correctly resnapshots to an equal object). I fixed the test (`toEqual` for 409, `toBe` otherwise); the product code was not changed for it.

GREEN: `npm test` → `Test Files 14 passed (14) / Tests 289 passed (289)` (was 272 before; no existing test touched). `npm run typecheck` clean. `npm run build -- --outDir /tmp/ui-host-controls-e2e-dist` succeeds (only the existing chunk-size warning).

## Real smoke output
`npm run smoke:fde15` (real `fde-server --laboratory-kind fde15`, Chromium 1223), 5 consecutive PASS runs after the final script, last three after the ledger assertion was tightened:
```
{"status":"PASS","scenario":"laboratory-fde15","commands_applied":13,"final_tick":14,"commander_restored":true,"deputy_service_ended":true,"resupply_ledger_rows_visible":2,"page_errors":[]}
```
`npm run smoke:live` still passes:
```
{"status":"PASS","canvas":true,"map_navigation_mutations":0,"tick_after_step":1,"reset_population":101,"reset_identity_rotated":true,"cli_hash_equal":true,"map_source":"generated.v1","page_errors":[]}
```
What the story smoke drives and asserts (all commands are UI clicks/fills; the snapshot is read only for IDs and the current tick):
- reset through the kind selector (request body asserted `…"kind":"fde15"`), 8 ticks (production_blocked seen);
- custody order: shown `accepted — awaiting runtime audit`, tick unchanged, not "Applied"; after the step `Applied by runtime`; Institutions shows no custody yet;
- custody execution, step: commander chip detained / "In custody since tick", "suspended, still titular", deputy "Acting … temporary service", never "guilt established";
- case in one tick (7 justice inputs), innocent finding, release + 2 resupplies (all `accepted` until the step), step: no suspended titular, no custody chip, "guilt not established", the deputy's assignment shown ended (`temporary: yes`) in the record with no current cover, and exactly one visible Economy ledger row each for `host fuel resupply` (5.000, Source) and `host parts resupply` (10.000, Source); 13/13 commands applied, none rejected; no page errors; server always killed; the temp UI build is removed.

## Decisions
- Refusals use the existing flow (`client.error = "CODE: message"`, alert, controls disabled until resnapshot; 409 resnapshots). The panel also shows the same text via `HostControls`'s `error` prop. No mutation retry anywhere.
- Accepted vs applied is derived only from audit events (`command_accepted` by `inputs.command_id`, then `command_applied` / `command_rejected` citing it in `caused_by`). If the acceptance has left the server's event window the command stays "accepted", never "applied".
- The justice box takes the runtime's justice *input* object (`input_id`, `observed_at`, `command{kind}`, …); client-side check is shape only: JSON object whose `command.kind` is a string. The protocol's `kind` lives on the payload, so the client adds `{"kind":"justice","input":…}`.
- Status commands use `observed_at = tick + 1`, `input_id = ui-<change>-<person>-t<tick>`, `proof = confirmed:<input_id>`, `source = host`.
- The smoke builds the current UI into a temp dir (or uses `FDE_STATIC_ROOT`) because no `lab/replay/dist` exists in this worktree.

## Requested changes / notes for the coordinator
- None to Rust. `lab/replay/dist` is neither tracked nor ignored here, so `live-map-smoke.cjs` (hard-wired to `../dist`) fails with "Static root is unavailable" until built. I built it temporarily for the `smoke:live` run and removed it. It also needs `target/debug/fde-cli` (I built `fde-cli` for that; it is under ignored `target/`).

## Known gaps
- **UI race (pre-existing, found by the smoke):** the client disables every control during any background resnapshot (2 s poll, SSE). A click can land on a just-disabled control and be dropped, and a `fill` can be lost. Early smoke runs failed intermittently because of this. The script now confirms a field value stuck and re-clicks only while no request has been issued (a request that left the browser is never repeated), and asserts the POST body matches the intended input. A UI-side fix (not blocking the whole control area on background refreshes) would be better; I did not change that behaviour.
- Rejection is covered by unit/SSR tests with recorded-shape events, not by a live rejected command in the browser smoke.
- Post-resupply production recovery (`production_completed` after 8 more ticks, as in the Rust test) is not asserted in the browser.
- Component tests are SSR markup only (the environment has no DOM); click behaviour is covered by the real-browser smoke.
- Agent completion is not coordinator acceptance; nothing is committed.
