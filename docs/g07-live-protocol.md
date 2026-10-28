# G07 live laboratory protocol — implementation contract v1

Status: implementation target, not verified functionality. The existing scripted
replay remains a distinct read-only mode. All URLs below are under `/api/v1`.

## Snapshot

`GET /simulation/state` returns:

```json
{
  "schema_version": 1,
  "instance_id": "server-epoch-identifier",
  "state_version": 0,
  "tick": 0,
  "state_hash": "canonical-sha256",
  "seed": 42011,
  "running": false,
  "speed_ticks_per_second": 1,
  "scenario": {"id": "laboratory", "title": "FDE Simulation Lab"},
  "world": {},
  "events": [],
  "profiler": {},
  "transport_profiler": {}
}
```

`world` is a serialized validated World, not a mutable UI model. Events use the
runtime's causal event representation. `profiler` is the diagnostic
`fde-profiler::ProfileSnapshot`, explicitly excluded from canonical hashes.
Client counters must be safe integers; unsupported shapes fail visibly.
`transport_profiler` is a separate diagnostic snapshot with the same profiler
schema. It measures snapshot creation/encoding outside engine phase timings;
its sample work count is serialized bytes. Each response includes the retained
window preceding its own encoding, so it never claims to measure itself before
it has completed. Older snapshots without this field mean unavailable, not zero.

## Controls

Every POST body includes `schema_version: 1`, `request_id`,
`expected_instance_id` and `expected_state_version`. JSON content type and
`X-FDE-Lab: 1` are required. The server validates Host and Origin; it does not
grant wildcard CORS or bind a LAN/public wildcard by default.

| Route | Additional fields | Behavior |
|---|---|---|
| `/simulation/start` | none | Resume automatic cadence |
| `/simulation/pause` | none | Pause without advancing a tick |
| `/simulation/step` | `ticks` | Bounded explicit advance, only while paused |
| `/simulation/reset` | `seed` | Reset from immutable original scenario; return a new instance ID |
| `/simulation/speed` | `ticks_per_second` | Validated pacing only |
| `/simulation/profiler` | `enabled` | Toggle collection, not merely panel visibility |
| `/simulation/profiler/reset` | none | Reset diagnostics only |

Success returns the current snapshot. Failures return a non-2xx JSON object
with `error.code` and `error.message`; the client displays the error and
resnapshots after a version/instance conflict. No automatic mutation retries.
Exact request retries are deduplicated before optimistic version validation;
changed content under the same request ID conflicts. Controls are not domain
commands, and acceptance must not be confused with domain execution.

Transport state versions increase monotonically, including across reset. A
reset changes the instance identity before returning tick zero; a fresh request
carrying the older identity is rejected. Exact cached retries retain their
original response and do not perform another reset, even across later epochs.

## Stream and reconnection

`GET /stream` sends SSE `state` notifications with JSON
`{schema_version, instance_id, state_version}` and an increasing delivery ID.
Notifications are invalidations, not authoritative deltas. Clients fetch a
fresh snapshot on notification, reconnection, version gaps or changed server
instance. Polling fallback may also fetch the same endpoint. Lost presentation
notifications never discard canonical runtime inputs/events or alter ticks.

## Profiling display

Phase samples use inclusive wall nanoseconds; do not sum nested phase totals
as exclusive CPU usage. Process `cpu_ticks` are cumulative OS ticks, not a
percentage or seconds. `rss_bytes` is whole-process resident memory, not
per-subsystem allocation. `Unsupported`, `Unavailable` and known zero remain
distinct. Browser fetch/decode/render timings are a separate bounded local
diagnostic window, not engine metrics and never canonical simulation inputs.
The profiler toggle and reset apply to both engine and transport collection;
browser diagnostics follow the accepted engine toggle. Process counters are
sampled only by the engine profiler, not duplicated as transport attribution.
