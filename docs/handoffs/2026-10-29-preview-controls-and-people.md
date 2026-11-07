# Preview follow-up: version conflicts and readable people

User observed `STATE_VERSION_CONFLICT` followed by permanently disabled
controls during a running simulation/profiler toggle, and asked whether people
were acting and could have meaningful names. No freeze is activated.

## Confirmed behavior and fix

Client already fetched a fresh snapshot after HTTP 409, but retained the action
error forever. A normal optimistic-version race was therefore treated as a
permanent protocol failure. New failing pause/profiler tests reproduced the
exact retained `STATE_VERSION_CONFLICT` after a newer valid snapshot: **2
failed / 65 passed**, `/tmp/fde-version-conflict-red.log`.

Only the typed `STATE_VERSION_CONFLICT` is recoverable automatically, and only
after a validated newer snapshot (or new instance). Stale snapshots cannot
unlock controls. Actual protocol/network/request-ID errors stay gated for
explicit recovery. The refused mutation is never retried: a nonblocking notice
says it was not applied and asks the user to review/resubmit if needed.

## Live behavior audit, tick 104

Read-only inspection of the user's running instance found **30** people and
**2,575** completed settlement receipts, covering all 30 actors (82–104 each):

| Action | Completed |
|---|---:|
| Work | 539 |
| Rest | 827 |
| Socialize | 818 |
| Eat | 60 |
| Purchase food | 331 |

The 539 work receipts correspond to **539 actual ledger transfers**, totaling
**539,000 scaled credit units**. Recent production/maintenance blocks report
`insufficient_resources`. No journeys had occurred; logical action execution
does not itself move map markers. This confirms those recorded economic and
needs actions, not autonomous destination selection or visible walking.
Snapshot evidence: `/tmp/fde-user-preview-audit.json`.

## Names and preview continuity

Stable presentation aliases replace generated `Person N` labels: Ana Silva,
Bruno Costa, Clara Almeida, etc. Explicit/custom recorded names and replay
labels retain precedence; missing names remain missing/fallback, not invented
facts. Names appear in the map person inspector, people/institution/legal
views, economic owner labels, and host subject selectors. Canonical names,
IDs, saves, hashes and existing fixtures stay unchanged. The map explains that
logical activities and confirmed journeys are distinct.

Test-first map regression failed with `Person 1` instead of `Ana Silva`
(`/tmp/fde-person-names-red.log`). Existing presentation assertions were updated
to the new requested names without removing identity/legal/economic assertions.

Final **316 frontend tests pass**, typecheck/build pass. Logs:
`/tmp/fde-live-recovery-{all-tests,types,build}.log`.
Actual Chromium + real HTTP race probe passes: 409, controls recover, profiler
unchanged, **one POST**, readable names, no page errors
(`/tmp/fde-version-conflict-browser-fixed-selector.log`). An initial scratch
probe used an incorrect checkbox selector (the UI has a button); that harness
timeout is preserved separately, not reported as a product failure/pass.
The full connected browser scenario also passes unchanged, including 59
autonomous decisions, one arrival, conserved delivery/payment and production
after resupply (`/tmp/fde-live-recovery-connected.log`).

Updated only the live server's static assets, preserving old assets for open
documents. Verified the same instance remained running across ticks 139→140.
No server restart/reset or mutation of the user's simulation was performed.
Reload `http://100.118.107.55:4173/?mode=live` to load the updated client.

These are frontend-only changes after the earlier complete Rust verification;
no new Rust execution or canonical compatibility claim is implied. The
previous exact baseline record remains historical; any eventual complete v1
freeze must include this corrected frontend revision and still needs approval.
