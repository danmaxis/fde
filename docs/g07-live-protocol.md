# G07 live laboratory protocol — implementation contract v1

Status (2026-12-17): written as an implementation target; the server in
`crates/fde-server` now implements this API. Dated notes below add to or correct
earlier text. This document is not evidence of gate acceptance. The existing scripted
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

### Calendar (additive to v1)

`scenario.calendar` is a validated, versioned laboratory calendar, and
`scenario.clock` is the day/hour it derives from the snapshot's integer `tick`.
Neither is stored in canonical state: both are presentation metadata, excluded
from the state hash, the event log and the JSON replay document. Reading them
never changes `tick`, `state_version`, `state_hash`, `events` or `world`.

```json
{"scenario":{
  "calendar":{"schema_version":1,"ticks_per_hour":1,"hours_per_day":24,
              "epoch_day":1,"epoch_hour":0},
  "clock":{"day":1,"hour":0,"tick_in_hour":0}}}
```

| Member | Meaning |
|---|---|
| `schema_version` | Calendar description version. Only `1` is accepted. |
| `ticks_per_hour` | Canonical ticks in one simulated hour. Must be `>= 1`; zero is refused. |
| `hours_per_day` | Simulated hours in one day. Must be `>= 1`; zero is refused. |
| `epoch_day` | Day number at tick zero. Must be `>= 1`. |
| `epoch_hour` | Hour of the day at tick zero, in `0..hours_per_day`. |
| `clock.day`, `clock.hour` | Day and hour for the current tick, one-based day. |
| `clock.tick_in_hour` | Integer tick index inside the hour; it is not a minute. |

The MVP values follow doc 07 §1: one tick is one simulated hour, 24 hours per
day, starting at day 1, hour 0. Tick 24 is therefore day 2 hour 0. A `tick`
inside the hour (`ticks_per_hour > 1`) is reported as `tick_in_hour`, never
converted into invented minutes; the hour field keeps the whole-hour time
`HH:00`. The server validates with checked arithmetic and refuses an unsupported
schema, a zero divisor, an out-of-range epoch and any day outside the safe
integer range (`9,007,199,254,740,991`).

An absent `scenario.calendar` means the calendar is not recorded — for example
in a scripted replay document. A client must then show the tick only and say
"calendar not recorded"; it must never assume 24 hours.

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
| `/simulation/reset` | `seed`, optional `population`, optional `kind` | Rebuild the scenario; same-kind reset preserves applied needs tuning as the new epoch baseline; return a new instance ID |
| `/simulation/command` | `payload` | Enqueue one audited host command (see below); applied at the next step |
| `/simulation/speed` | `ticks_per_second` | Validated pacing only |
| `/simulation/profiler` | `enabled` | Toggle collection, not merely panel visibility |
| `/simulation/profiler/reset` | none | Reset diagnostics only |

### Pause and autonomous tick advances

Every control requires the exact current `state_version`, with one exception:
`pause`. A running simulation advances `state_version` on every cadence tick, so
a pause built from the last snapshot is often stale by ticks alone. Pause is
accepted when `expected_state_version` is **at least the revision set by the last
applied control (or reset)** and **at most the current revision**. Only
autonomous ticks may explain the gap; the browser still decides no domain fact,
and pause never advances a tick, so canonical state, events, replay and the state
hash are unaffected.

Everything else stays a conflict: a version older than the last applied control
(another control happened since), a version ahead of the server, a wrong
`expected_instance_id`, request-ID reuse with different content, and any other
control carrying a tick-stale version are still `409 STATE_VERSION_CONFLICT`
(instance and request-ID conflicts keep their own codes). Request-ID
deduplication still runs before the version check, so exact retries return their
cached response.

### Event history

The runtime retains every causal event it has emitted (bounded by
`RuntimeConfig::max_events`); the snapshot's `events` member is only the newest
256-record presentation window, and `scenario.event_window` states how many
records it omitted. These two read-only routes answer from the retained log, so
a tick older than that window is answered with real records instead of "outside
the returned window". Neither route applies a control, advances the tick or the
state version, appends an event, or changes the state hash; both require the
same Host/Origin policy as `GET /simulation/state` and take no body.

`GET /events` returns one page, ascending by event id:

| Parameter | Behavior |
|---|---|
| `from_tick`, `to_tick` | Inclusive tick bounds. Absent means unbounded; an unknown tick is never zero. `from_tick` above `to_tick` is `400`. |
| `actor` | Person id. Only events whose recorded `actor` is that person. |
| `rule` | Exact `rule_id`. 1–200 printable characters (percent-encoded; `+` is a space, so send a literal `+` as `%2B`). |
| `after` | Exclusive event-id cursor: records with `id > after`. |
| `before` | Exclusive event-id cursor: records with `id < before`. With only `before`, the page is the **newest** `limit` records below the boundary, still ascending, so "load older" is adjacent to what is already loaded. |
| `limit` | Integer 1–256, default 100. |

```json
{"schema_version":1,"instance_id":"…","state_version":9,"tick":14,
 "events":[{"id":104,"tick":6,"kind":"needs_advanced","actor":3,"caused_by":[96],
            "rule_id":"people.needs.v1","inputs":{},"effects":[],"reason_code":"applied",
            "message":"Advanced core-managed needs once"}],
 "next_after":104,"total_matching":360}
```

`events` are the runtime's own causal-event records in their existing wire form.
`next_after` is the forward cursor for the next page, or `null` when no retained
event newer than the page matches the filters; it is not supplied for backward
paging, where the caller already has the oldest returned id to bound the next
`before`. `total_matching` counts the retained records that match the tick,
actor and rule filters inside the `after`/`before` bounds, regardless of
`limit`. An empty page is a known empty list (`200`, `events: []`), not an error
and never an invented record.

`GET /events/{id}/causes` returns the recorded causal neighbourhood of one
event, with an optional `depth` (1–32, default 12) bounding how many recorded
links are followed in each direction:

```json
{"schema_version":1,"instance_id":"…","state_version":9,"tick":14,
 "focus":{"id":104,"tick":6,"caused_by":[96],"…":"…"},
 "causes":[96,98],"consequences":[108,121],"events":["…"],"depth":12,
 "truncated":false}
```

`causes` and `consequences` are ascending event-id lists; `events` carries the
focus plus both directions as full records, ascending by id, so a client can
walk the chain without a second request. `causes` follows recorded `caused_by`
links backwards, `consequences` follows the recorded citations forwards; a link
is never inferred from correlation. `truncated` is `true` when a record at the
depth bound has further recorded links that were not followed.

Errors: an invalid, duplicate or unknown query parameter is
`400 INVALID_EVENT_QUERY` (including an out-of-range `limit` or `depth` and a
non-integer id), an id the retained log does not record is
`404 EVENT_NOT_FOUND`, and a backend that retains no queryable log is
`501 EVENT_HISTORY_UNAVAILABLE`. None of them mutates state. History the
runtime no longer holds — it refuses a tick that would exceed `max_events`
rather than evicting — is therefore a known absence of that record, not a
silently complete history.

#### Sealed events and the host archive

With retention (`--seal-every` and `--keep-ticks`) the runtime keeps only a
recent window and hands older events to the host in sealed, digest-chained
segments. The server keeps them in an archive outside canonical state, and both
routes read it together with the runtime's window, so ids and pages are the same
with and without retention while the archive holds everything.

| Flag | Behavior |
|---|---|
| `--archive-dir <directory>` | Segments are appended to part files (`epoch-NNNNNN-part-NNNNNN.jsonl`) and only an index stays in memory. Without it segments stay in memory. Existing files are never written. |
| `--max-archive-bytes <n>` | Byte budget, default 1 GiB, at least 1 MiB. It counts every part file in the directory, earlier epochs and earlier server runs included. |

A part file is one header line followed by one JSON line per segment (the line
format `fde-cli run --archive` writes). The header states the first event the
part holds and the digest it chains from, so `fde-cli verify-archive` checks a
first part from event 0, a later part from its stated anchor, and parts joined
in order as one chain. A reset, reseed or resize starts a new epoch in new
files; the routes answer the current epoch only, and the finished epoch's files
stay for offline reading until the budget reaches them.

Over the budget the oldest are dropped first: files of earlier epochs, then the
oldest parts of the current one. The newest segment and the part being written
are never dropped. Both routes carry an `archive` member:

```json
"archive":{"storage":"disk","max_bytes":1073741824,"held_bytes":52113004,
           "held_from":8120,"degraded":false,
           "no_longer_held":{"events":8120,"through_tick":96,"digest":"…"}}
```

`held_from` is the id of the oldest sealed event still held. `no_longer_held` is
`null` until something of the current epoch is dropped; then every event with an
id below `events` was sealed and is gone, and `digest` is the chain digest the
oldest held segment continues from. Pages simply start at `held_from`.
`GET /events/{id}/causes` for a dropped id is `410 EVENT_NO_LONGER_HELD`, never
`404`: the event existed. A walk that cites a dropped event sets `truncated`.
`degraded` is `true` once a part file could not be written or removed; a segment
the disk refused is kept in memory instead, so nothing sealed is lost to the
failure. `archive` is `null` for a backend that seals nothing. A held segment
that cannot be read back is `422 EVENT_ARCHIVE_ERROR`.

Without `--archive-dir` a reset discards the memory archive. On a reset the
events still in the runtime's window (not yet sealed) are not written to the
finished epoch's files.

### Folded World rows (ADR-0007)

A run started with `--world-archive-dir` also folds its World behind the
retention window: at each sealing tick the rows older than `--keep-ticks` leave
the World (ledger rows, action receipts with each person's intents and finished
activity, service events, production, obligation, issuer, contract and cargo
receipts) and the
World keeps a checked summary in their place. Snapshots, events, changes and
ids are the same as without folding; the state hash is not, because the World
it covers is smaller. An input older than the window can no longer be resent:
it is refused as a conflict instead of answered from its receipt.

| Flag | Behavior |
|---|---|
| `--world-archive-dir <directory>` | Declares folding (requires retention) and writes each folded segment to its own file, `world-EEEEEE-SSSSSSSS.json` (epoch, segment sequence). Existing files are never written or removed. |
| `--max-world-archive-bytes <n>` | Byte budget of the current epoch's folded rows, default 1 GiB, at least 1 MiB; requires the directory. Over it the oldest segments are dropped first; the newest always stays. |

Each file is one `{"segment": …, "digest": …}` object; the digest chains over the
previous segment's. The files of one epoch, one per line in sequence order, are
the format `fde-cli run --world-archive` writes and `fde-cli verify-archive
--world-archive` checks (with `--snapshot`, against the snapshot's
`canonical.folded`). A reset, reseed or resize starts a new epoch in new files.

No route reads folded rows and no route reports the archive yet. A world whose
other stores hold history that cannot be folded yet (offers, capacity, budgets,
case costs, splits, lifecycle, a shipment with a paid tariff) is left whole: the
run goes on unfolded and nothing is written.

### Metric series (D3)

The runtime keeps one presentation-only sample per committed tick in the host's
bounded ring (`MAX_METRIC_SAMPLES = 4,096`, oldest dropped first). A sample is
computed from the canonical `World` after the tick commits, by a read-only
observer that cannot mutate, and it is never part of canonical state, the state
hash, the event log or a JSON replay document. Sampling adds no tick, no event
and no state version change; reading the ring changes nothing. An atomic step
batch that rolls back hands the ring no sample, and a reset clears it.

`GET /metrics` returns one window, ascending by tick:

```json
{"schema_version":1,"instance_id":"…","state_version":9,"tick":14,
 "retained":{"from_tick":1,"to_tick":14},
 "samples":[{"tick":1,"population":30,"independents":4,"active_crises":0,
             "leaderless_institutions":2,
             "stocks":{"1":{"available":5250,"total":6250}},
             "needs":{"satiety":{"sum":2100,"count":30}}}]}
```

| Parameter | Behavior |
|---|---|
| `from_tick`, `to_tick` | Inclusive tick bounds. Absent means unbounded on that side; an unknown tick is never zero. `from_tick` above `to_tick` is `400`. |
| `series` | Optional comma-separated list of aggregate members: `population`, `independents`, `active_crises`, `leaderless_institutions`, `stocks`, `needs`, or one resource id as `stock.<id>`. Absent means every member; an unknown, empty or repeated member is `400`. A requested resource the `World` records no balance for simply has no entry. |

Each sample carries `tick` and only the requested members, so an absent member
means "not requested or not recorded", never a recorded zero. The aggregates are
integers computed only from canonical `World` records:

| Member | Meaning |
|---|---|
| `population` | Recorded people. |
| `independents` | Recorded people with no recorded organization membership. |
| `active_crises` | Recorded legal cases whose stage is not the finished stage `archived` or `finalized`. |
| `leaderless_institutions` | Live organizations with offices and no titular or acting assignment still in force. A suspended holder still holds. |
| `stocks` | Per recorded resource, `available` and `total` (available + reserved + in transit + inaccessible) summed over every account, in canonical scaled units. |
| `needs` | Per recorded need, the integer `sum` of the recorded values and `count` of people recording it. The client divides; no float is recorded. |

`retained` is the range the ring holds at this moment, regardless of the
request: `from_tick` is its oldest retained tick and `to_tick` its newest, and
both are `null` when nothing is retained. A request outside retention is `200`
with an empty `samples` list and that explicit range — never a back-filled zero.
The series therefore starts at the first tick committed after startup or reset;
tick zero itself is not sampled.

Errors: an invalid, duplicate or unknown query parameter is
`400 INVALID_METRIC_QUERY`; a backend that retains no series is
`501 METRICS_UNAVAILABLE`. Neither mutates state. A record the `World` does not
hold is omitted; an aggregate that cannot be represented as a safe integer is
`null`.

### Local maps (D5a)

`GET /lab/regions/{id}/local` derives one region's local tile grid on demand.
The grid is a presentation projection of the validated world map: it is never
inlined into `scenario.map` (about 590k tiles in total), never enters canonical
state, the state hash, the event log or a JSON replay document, and reading it
applies no control, advances no tick and appends no event. A client may cache the
answer per `(instance_id, epoch, region)`; the derivation itself is pure.

```json
{"schema_version":1,"instance_id":"…","epoch":0,"region":1,
 "local_map":{"schema_version":1,"region":1,"width":32,"height":32,
  "source":"generated-local.v1",
  "terrain_source":"generated",
  "legend":["plain","forest","mountain","river","rural","urban"],
  "tiles":[0,0,1,"…"],"walkable":[true,true,false,"…"],
  "traversal_cost":[1,1,2,"…"],
  "places":[{"id":"market","kind":"market","x":16,"y":16}],
  "gathering":{"x":16,"y":16},
  "cost_table_version":1}}
```

| Member | Meaning |
|---|---|
| `region` | The region the grid belongs to, 1-based as the world map records it. |
| `width`, `height` | Equal to the world map's `quadrant_size`; geometry is `quadrant_size`². |
| `source` | `generated-local.v1` for the seeded generator. `uniform.v1` is reserved and not emitted. |
| `terrain_source` | `generated` for the seeded derivation; `authored` when the grid is the map's own `local:<region>` layer. Older servers omit it and readers treat it as `generated`. |
| `legend` | Every accepted terrain, in a stable index order. `tiles` indexes it. |
| `tiles` | One `legend` index per tile, row-major, `width * height` entries. |
| `walkable` | One boolean per tile, same order. |
| `traversal_cost` | One cost per tile; `0` only where `walkable` is false. |
| `places` | The facilities the world map declares in this region, sorted by id. |
| `gathering` | The region's social gathering spot as `{x, y}`, or `null` when the region has no walkable tile. |
| `cost_table_version` | Version of the accepted cost table below. |

The accepted cost table is versioned with local schema 1:

| Terrain | Walkable | Traversal cost |
|---|---|---|
| plain, rural, urban | yes | 1 |
| forest | yes | 2 |
| mountain | yes | 4 |
| river water | no | not applicable (`0`) |
| river ford or bridge | yes | 3 |

These costs drive local presentation routing only. Canonical trip durations keep
coming from the runtime's own route inputs and never depend on how often a client
opens the local map.

The derivation is a pure function of the map seed, the region id, the region
terrain, the terrains of its world-grid neighbours and the region's declared
facilities. Integer math and a splitmix-style hash are used; there is no `rand`
dependency and no wall time. A region is mostly its recorded terrain, and its
outer ring blends toward the recorded neighbour terrains, so quadrant borders
agree with the world view. A river region records a continuous water band with
at least one ford or bridge; neighbouring water contributes only its bank, so
stray water never crosses a region boundary. For a generated grid, every
declared facility is a place on a walkable tile, and a deterministic corridor
connects all places.

A Tiled map (`seed: null`) has no generator seed, so it uses a fixed documented
seed derived from the region id: `splitmix64(0x74696c65642d7631, region, 0)`.
The same map and seed therefore rebuild the same grid on every call and in every
replay.

A Tiled map may also author a region's terrain with a tile layer named
`local:<region>`. The region is a positive integer within the world map, the
layer is exactly `quadrant_size` by `quadrant_size`, and its gids map to
terrains through the same `fde.terrain` tile property as the `terrain` layer. A
duplicate region, a wrong size, an unknown gid and an out-of-range region are
import errors. Each layer must fit `MAX_LOCAL_TILES` and the running total of
authored tiles must fit `MAX_AUTHORED_LOCAL_TILES` (1 048 576); both limits are
checked before the layer is allocated. An authored grid is used verbatim: it is
not blended toward its neighbours, so it need not agree at the quadrant border,
and no river band or ford/bridge is invented. Authored river water is
impassable; a crossing is a non-river tile the author leaves in the band. A
facility placed on an unwalkable authored tile, or facilities the authored grid
leaves disconnected, makes the import fail — a place is never moved or made
walkable silently. Such a grid answers `terrain_source: "authored"`; every
region without an authored layer keeps the seeded derivation and answers
`generated`.

The state snapshot's `scenario.map` never inlines authored tiles. It lists the
authored regions as `authored_local_regions: [region…]`, ascending, and omits the
field when no region is authored, so a map without local layers keeps its exact
earlier snapshot form. Read the tiles per region from `…/local`.

The `gathering` spot is generated from the same inputs: the walkable tile
nearest the integer centroid `(Σx / n, Σy / n)` of the region's `places`, or the
region centre `(width / 2, height / 2)` when it declares none, ties broken by
`(y, x)`. It is `null` only when the region has no walkable tile. Social
activities anchor there (see "Local positions").

The server keeps a non-canonical per-region cache of derived grids for the local
route and for position sampling. It is safe because generation is a pure
function: a cache hit is identical to a regeneration, and the cache is cleared
whenever the metric and position rings are cleared (reset, map import, or an
authored world replacing the previous geometry). The cache never enters
canonical state, the state hash, a snapshot or a replay document, and it changes
no answer, only how often the same grid is derived.

Errors: a non-numeric, zero, negative, fractional or oversized id is
`400 INVALID_REGION_ID`; an id outside the world map is `404 REGION_NOT_FOUND`;
a backend that exposes no local geometry (no laboratory map), or a map whose
declared quadrant exceeds 65536 tiles (`MAX_LOCAL_TILES`), is
`501 LOCAL_MAP_UNAVAILABLE`. None mutates state. The snapshot and the map tab
keep the uniform region paint while the read is loading, when it fails, or when
there is no server (a scripted replay), and show an explicit "local terrain not
loaded" / "local terrain not recorded in this replay" note instead of a silent
fallback.

### Local positions (D5b)

`GET /lab/regions/{id}/positions?tick=T` answers the derived anchors and
presentation A* paths for one region at one retained tick. `tick` is optional
and defaults to the current simulation tick. The answer is a projection of the
canonical `KnownAt`/`InTransit`/`Unknown` position and the region's `LocalMap`:
it never enters canonical state, the state hash, a save, the event log or a
replay document, and reading it applies no control.

```json
{"schema_version":1,"instance_id":"…","epoch":0,"region":1,"tick":24,
 "retained":{"from":1,"to":24},"source":"ring","reason":null,
 "people":[{"person":2,"x":8,"y":8,"anchor":"place:generator",
            "path":[[5,4],[5,5],[6,5],[7,5],[8,5],[8,6],[8,7],[8,8]]}],
 "occupancy":[{"x":8,"y":8,"count":1}],
 "unknown":[7],"in_transit_unknown":[]}
```

| Member | Meaning |
|---|---|
| `tick` | The requested tick, echoed even when it is outside the answerable range. |
| `retained` | First and newest answerable tick, or `{from:null,to:null}` when nothing is retained. |
| `source` | `"ring"` for a tick still in the 64-tick ring, `"history"` for an older tick derived from the compact anchor history, or `null` with a `reason`. |
| `reason` | `null` when the answer has positions; otherwise `"not_retained"` for a tick older than the answerable range (including the oldest history tick, which has no T−1 sample) or `"future_tick"` for a tick newer than the newest committed one. |
| `people` | People whose canonical region is this region at this tick, with their anchor and the path from the previous tick's anchor. `null` when the tick is not answerable. |
| `occupancy` | People per tile after deterministic spreading; `null` with a non-answerable tick. |
| `unknown` | Canonically `Unknown` people, independent of the requested region. `null` when not answerable. |
| `in_transit_unknown` | In-transit people whose journey is not recorded. `null` when not answerable. |

Anchor rule (a pure function of the person's canonical state, the region's
`LocalMap` and the declared spawn):

| Canonical state | Anchor |
|---|---|
| `KnownAt` + `work` | The region's first declared facility by id, `place:<kind>`. |
| `KnownAt` + `eat`/`purchase_food` | The first declared `market`, `place:market`. |
| `KnownAt` + `rest`/`comfort`/`wellbeing`/`seek_safety`/idle, `relations.residence` = this region | `home`: the spawn tile when the person's spawn is in this region, otherwise a stable home tile hashed from the person id over the region's walkable tiles. |
| `KnownAt` + `rest`/`comfort`/`wellbeing`/`seek_safety`/idle, `relations.residence` recorded as another region | A stable `rest` tile hashed from the person id; a visit never claims a home. |
| `KnownAt` + `rest`/`comfort`/`wellbeing`/`seek_safety`/idle, no residence record | The previous rule: `home` on the spawn tile in the person's spawn region, otherwise the hashed `rest` tile. |
| `KnownAt` + `socialize`/`share_information` | The map's `gathering` spot, labelled `gathering`. |
| `InTransit` with a recorded journey | The region the journey path implies at `(duration - remaining) * (path.len() - 1) / duration`; the tile is on the edge facing the next (departure) or previous (arrival) region, labelled `edge`. |
| `InTransit` without a recorded journey | `in_transit_unknown`; no marker. |
| `Unknown` | `unknown`; no marker. |

The caller passes the canonical `relations.residence` in as an explicit input;
the environment addon never reads canonical state itself. The laboratory
fixtures record each person's declared start region as their residence, and a
host-declared space is the authority for that start region.

When several people share a preferred tile, they are spread over the nearest
free walkable tiles in stable person-id order, with BFS rings tied by `(y, x)`.
The per-tick anchor ring retains the newest 64 ticks (about a minute at the
default pacing). A second, compact anchor history retains the newest 4096
committed ticks of the same samples; per person it keeps only the tracked state,
region, final spread tile and anchor name, never a path, and anchor names are
interned once per history rather than materialized per person per tick. Both are
derived from the same per-tick sample and are cleared together on reset and on
map import, and an authored world replacing the geometry clears them too.

The path for tick T is A* over walkable tiles from the T−1 anchor to the T
anchor in the same region, weighted by `traversal_cost` and tied by
`(f, g, y, x)`. A person who changed region gets no path; their end tile is the
edge. A path is presentation only and is never used for a decision. A tick in
the ring is answered from it, with the path recorded when it was committed. For
a tick older than the ring, the page is derived from the two compact history
samples T and T−1: the stored tiles are already final (spreading happened when
the tick was committed) and each path is A* from the T−1 tile to the T tile
under exactly the ring's rule. The oldest history tick has no T−1 sample and is
not answerable, so `retained.from` is that tick's successor once the history is
longer than the ring. The history never replays, resumes, loads a save or steps
the runtime.

Errors: `400 INVALID_REGION_ID` for a malformed id, `404 REGION_NOT_FOUND` for
an unknown region, `501 LOCAL_MAP_UNAVAILABLE` when the backend has no local
geometry, and `400 INVALID_POSITION_QUERY` for a tick that is not exactly one
nonnegative safe integer (including duplicates and unknown query members). A
tick outside the answerable range answers `200` with `people: null`, the
answerable range and its `reason`, never an empty list. The quadrant tweens a
marker along `path` while running and shows the end tile when paused or stepped;
a history page draws exactly like a ring page; a replay keeps the stable spawn
placement and says `local positions not recorded in this replay`. A cursor
outside the answerable range shows `local positions not retained for tick T`.
The inspector shows the local position and anchor, `position unknown`, or
`in transit, local position unknown`.

### Laboratory kind (additive to v1)

`reset` accepts an optional `kind`: `standard`, `fuel_shortage`, `fde15` or
`daily_life`.
Absent keeps the current kind, so existing v1 bodies are unchanged. A different
kind rebuilds that built-in fixture at `population` (default: the current one)
and takes the new fixture's declared tuning. The runtime owns the switch: the
host hands over its space, if any, and the runtime decides whether the kind can
carry it. A combination the runtime cannot build (including FDE-15 below its
minimum population of 5) is `422 RUNTIME_INVALID_SCENARIO` with
no mutation, no new instance ID and no revision change. `fuel_shortage` switches
inside the same space. An unknown `kind`, or `kind` on any other route, is
`400 INVALID_JSON`/`INVALID_CONTROL`. `scenario.id` names the real kind:
`laboratory` and `laboratory-spatial` (unchanged), `laboratory-fuel-shortage`
and `laboratory-fde15`, plus `laboratory-daily-life` for the daily-life profile.
`scenario.epoch` is a read-only diagnostic: the runtime
epoch, which advances once per accepted reset, including a kind switch. It is
not canonical state and is excluded from the state hash. `fde-server
--laboratory-kind` selects the startup kind. The server generates a connected
FDE-15 map with stable generator, market and court sites, declared corridors
and a remote supply contract. `fuel_shortage` accepts `--tiled-map`; an authored
FDE-15 map must match the fixture's logical sites and facility identities,
otherwise startup or reset returns `LAB_MAP_MISMATCH` without changing state.
Since 2026-12-18 the generated map places each person at the site the selected
kind says they live at (`LaboratoryKind::home_site`): the commander and deputy
at the generator's, the judge at the court's, whoever the kind's story puts
elsewhere there, everybody else at the market's. A map that places somebody
elsewhere is refused with `LAB_MAP_MISMATCH`. For kinds whose story moves
nobody this is the placement as it was.
The headless FDE-15 constructor retains its existing nonspatial local contract.

The daily-life profile is opt-in and uses the same three logical faction sites
with local food, work and restorative services. Services declare actual
facilities, local ownership, finite capacity and explicit staffing or self-service
requirements. Supplies are finite and the operating horizon is declared; no
periodic stock injection is implied. Connected FDE-15 receives the same access
repairs while retaining deliberate fuel/parts shortages and host-dispatched
remote supply. Autonomous procurement, travel purses and new construction belong
to the separately gated post-G17 expansion. Profile implementation and acceptance
status are tracked in `docs/progress/daily-life-ledger.md`; documentation alone
does not establish a passing scenario.

> Addition (2026-12-17): `kind` accepts every `LaboratoryKind`, not only the four
> named above. The others are `daily_life_planner`, `daily_life_regional`,
> `daily_life_regional_flexible`, `daily_life_regional_resolute`,
> `daily_life_circulation_flexible`, `daily_life_circulation_resolute`,
> `daily_life_lending_bank`, `daily_life_lending_shark`,
> `daily_life_lending_servitude`, `daily_life_two_voices`,
> `daily_life_one_at_the_table`, `daily_life_for_gain` and `daily_life_factions`.
> The first two of those last four need at least 16 people, `daily_life_for_gain`
> 17 and `daily_life_factions` 27. Each has its own `scenario.id`: `laboratory-` and the kind, with hyphens.

### Host commands: `POST /simulation/command`

`payload` is required and is one of these kinds: `inject`, `status`, `justice`,
`route`, `observe_lane`, `start_travel`, `contract`, and the audited
configuration revisions `set_travel_policy`, `set_planner` and `set_prices`.
`contract.input.command.kind` is limited to `create_remote` and
`dispatch_period`; arrival and local-period settlement remain scheduler-owned.

> Correction (2026-12-14): the list of kinds above is incomplete. At this
> revision `host_payload` in `crates/fde-server/src/lib.rs` also admits
> `set_regime`, `rob`, `collector_stance`, `lose_records`,
> `lose_court_records`, `destroy_location`, `leave_servitude` and
> `flee_servitude`. Their payload shapes are not documented here.

> Addition (2026-12-14, later): `plant_agent` is admitted too. Payload:
> `{"kind":"plant_agent","person":<id>,"organization":<id>,"secret":<bool>,"loyalty":<0..=100>}`.
> From the tick it applies, the person belongs to the organization besides
> their own, in secret or openly. It is audited as `command_applied`, or as
> `command_rejected` for somebody unknown or dead, an unknown or dissolved
> organization, their own organization, or one they already belong to.

A configuration revision carries `revision` (exactly one past the current
counter) and the full typed configuration. The transport only checks the shape;
the runtime validates the revision when it applies the command and audits it as
`command_applied` or `command_rejected`. The current settings and counters are in
the snapshot at `scenario.configuration`:

```json
{"pipeline_version":2,
 "travel":{"revision":0,"policy":null},
 "planner":{"revision":1,"config":{"version":1,"period_ticks":4,"lanes":[]}},
 "prices":{"revision":0,"config":null,"multipliers":{}}}
```

> Correction (2026-12-14): the snapshot also carries
> `"regime":{"revision":…,"config":…}` in `scenario.configuration`, and a
> `metadata` member (described next), which the example above omits
> (`crates/fde-server/src/runtime_backend.rs`).

`scenario.configuration.metadata` describes what a client may revise, so it
hard-codes no range:

```json
{"schema_version":1,"sections":[
 {"id":"prices","command":"set_prices","body":"config","revision":0,"declared":true,
  "parameters":[
   {"pointer":"/period_ticks","group":"cadence","type":"integer","unit":"ticks",
    "min":1,"max":64,"value":4,"default":4}],
  "rules":["Within a market, bands are ordered by strictly rising below_periods…"]}]}
```

> Correction (2026-12-14) to the next sentence: `describe_configuration`
> (`crates/fde-runtime/src/configuration.rs`) now builds a fourth section,
> `regime` (command `set_regime`, body `config`), after `prices`.

Sections are `travel`, `planner` and `prices`, in that order. `command` and
`body` name the host command and the member that carries the configuration.
`pointer` is a JSON pointer into that section's configuration as shown beside
it; `type` is `integer`, `quantity` (a scaled integer, 1/1000 of a unit),
`boolean` or `choice` (with `choices`). `min` and `max` are inclusive and
absolute: a value outside them is always rejected. `rules` state, in words, the
relations between fields that the runtime also enforces. `default` is the value
in the run's opening scenario. Identities (accounts, resources, actions, ids,
versions, opening lanes) are not parameters and must be sent back unchanged. An
undeclared section has `declared: false` and no parameters.

`null` means the run did not declare that configuration, and a run cannot adopt
one it did not declare. `prices.multipliers` lists, in percent, only the markets
whose price is off its base. `scenario.configuration` is presentation, not
canonical state. Any other kind or contract subcommand (including
relocation, transfer, needs rules and resume) is `400 INVALID_CONTROL` with no
mutation; unknown fields anywhere in the body or
the payload are refused (`400`). Known optional members may be omitted or `null`; an unknown member is refused even when its value is `null`.

```json
{"schema_version":1,"request_id":"r1","expected_instance_id":"…","expected_state_version":7,
 "payload":{"kind":"inject","account":1,"resource":3,"amount":5000,"cause":"host fuel resupply"}}
{"payload":{"kind":"status","observation":{"input_id":"release","subject":1,"observed_at":12,
  "change":"released","source":"host","proof":"confirmed:release"}}}
{"payload":{"kind":"justice","input":{"input_id":"custody-exec","observed_at":10,"source":"host",
  "proof":"confirmed:custody-exec","due":12,"command":{"kind":"execute_order","order_id":1,
  "target":1,"action":"custody","executor":3,"confirmation":"confirmed"}}}}
```

`inject` is a resupply into a real account; `status.change` is `detained`,
`released` or `dead`; `justice.input` is the runtime's justice input (case,
evidence, office association, transition, finding, order issue/execution) with an
optional `due` tick. Immediate judicial inputs run in step 1; scheduled judicial
inputs run in step 8. `route.observation` carries an already host-resolved
`RouteObservation`; `start_travel` carries `actor` and `route_id`. `contract.input`
carries `input_id`, `observed_at`, `source`, `proof` and the admitted typed
contract command, including its host-resolved route evidence. Core validates
these canonical inputs; the host retains observation authority and geometry.
The member types are the runtime's own, so ticks are
integers and quantities are scaled integers. The envelope is exactly the one
above: `request_id` becomes the runtime command ID, exact retries return the
cached response without a second acceptance, a different body or route under the
same ID is `409 REQUEST_ID_CONFLICT`, and a stale `expected_*` is a `409`
conflict. The body limit is the same 64 KiB (`413 BODY_TOO_LARGE`).

Success returns the snapshot after acceptance: the tick and domain world are
unchanged, a `command_accepted` event is appended and the state hash and
`state_version` advance. The command is applied (or refused by the domain) at
the next step or cadence tick with `command_applied` / `command_rejected`, which
cite the acceptance. The server decides no domain outcome; a well-formed command
the domain refuses (an unknown account, an ineligible actor) is still accepted
here and shows as `command_rejected`. Typed runtime refusals at acceptance map to
`422 RUNTIME_*` with nothing enqueued. `observed_at` (and `due`) are host
inputs: the host reads the tick from the snapshot and supplies the next one.

Success returns the current snapshot. Failures return a non-2xx JSON object
with `error.code` and `error.message`; the client displays the error and
resnapshots after a version/instance conflict. No automatic mutation retries.
Exact request retries are deduplicated before optimistic version validation;
changed content under the same request ID conflicts. Only `/command` carries a
domain input; acceptance must not be confused with domain execution.

### Tuning metadata and `POST /simulation/tuning`

The snapshot carries an additive `tuning` member with its own
`schema_version: 1`:

```json
{"tuning":{"schema_version":1,"revision":0,"parameters":[
  {"name":"needs.base_decay.satiety","group":"needs.base_decay","type":"integer",
   "unit":"need points per tick","min":0,"max":100,"value":1,"default":1},
  {"name":"needs.activity_decay.working.satiety","group":"needs.activity_decay",
   "type":"integer","unit":"need points per tick","min":0,"max":100,"value":0,"default":0}]}}
```

`parameters` is derived by the runtime from the same `NeedConfig` validation it
uses for `SetNeeds`; the browser must not hard-code ranges. `min`/`max` are
inclusive and `revision` is the audited needs revision. Invariants and
implementation ceilings (`version`, budgets, population, seed, actors,
schedules) are never listed.

`POST /simulation/tuning` is a separate explicit contract; `/command` keeps its
domain subset above and continues to refuse `set_needs`. The envelope is
the same one above plus:

| Field | Behavior |
|---|---|
| `revision` | Required. Must be the snapshot's `tuning.revision + 1`; a stale or ahead value is `422 TUNING_REVISION_CONFLICT` with no mutation. |
| `changes` | Required non-empty object mapping an advertised parameter name to an integer value. An unknown name is `422 TUNING_UNKNOWN_PARAMETER`; a value outside its advertised inclusive range is `422 TUNING_OUT_OF_RANGE`. |

```json
{"schema_version":1,"request_id":"t1","expected_instance_id":"…","expected_state_version":7,
 "revision":1,"changes":{"needs.base_decay.satiety":2}}
```

The server resolves the names through the runtime's tuning module, validates the
candidate with the runtime's `NeedConfig` rules, and enqueues the runtime's own
`SetNeeds`. The request ID becomes the runtime command ID. Acceptance returns
the snapshot with the tick, world, tuning `value`s and `tuning.revision`
unchanged plus a `command_accepted` event; the change is applied at the next
step/cadence tick as `command_applied` (or refused as `command_rejected`) and
then updates `tuning.revision` and the affected values. The body limit is the
same 64 KiB (`413 BODY_TOO_LARGE`), exact retries are cached, a different body
under the same ID is `409 REQUEST_ID_CONFLICT`, and unknown envelope or
`changes` members (including null) are refused.

### Tuning presets (additive to v1 metadata)

`tuning.presets` is an ordered, read-only catalogue of named edit sets. It is
derived from the runtime's validated `NeedConfig` defaults, not from the applied
values, so an applied revision never rewrites it. It is excluded from the state
hash, the event log and canonical state; reading it never changes the tick,
`state_version`, `state_hash`, `world` or `events`. An absent `presets` member
means the snapshot records no preset catalogue (older server), never "zero
presets"; the grid and audited revision remain usable.

```json
{"tuning":{"schema_version":1,"revision":0,"presets":[
  {"id":"defaults","version":1,"title":"Defaults","origin":"built-in",
   "description":"Every tunable value back to the runtime default.",
   "changes":{"needs.base_decay.satiety":1,"needs.activity_decay.working.satiety":0,"…":"…"}},
  {"id":"demanding-work","version":1,"title":"Demanding work",
   "origin":"laboratory-draft",
   "description":"Working burns satiety and energy faster than the passive baseline.",
   "changes":{"needs.activity_decay.working.satiety":2,
              "needs.activity_decay.working.energy":2,"…":"…"}}]}}
```

| Member | Meaning |
|---|---|
| `id` | Unique, non-empty preset identifier. |
| `version` | Preset version, `>= 1`. A preset's meaning is not rewritten in place. |
| `title` | Short display name. |
| `description` | The preset's stated intent, one or two sentences. |
| `origin` | `built-in` or `laboratory-draft`. A draft is a reviewable experiment, not a validated scenario. |
| `changes` | Ordered object mapping an advertised `tuning.parameters[].name` to an integer inside that parameter's inclusive `min..=max`. |

The runtime validates the catalogue before advertising it: ids are unique and
versioned, every change names a tunable parameter, every value is inside the
advertised range, and applying the changes to the `NeedConfig` defaults yields a
config `NeedConfig::validate` accepts. Invariants and implementation ceilings
(`version`, budgets, population, seed, actors, schedules) are never preset
changes. The shipped catalogue contains one `built-in` **Defaults** preset — a
complete map back to every advertised default — and two or three
`laboratory-draft` variants. Draft values, including non-zero
`needs.activity_decay.*`, are explicitly for operator review.

Selecting a preset is a client-side projection: the UI lays the preset's
`changes` over the applied values, shows the pending diff and names the next
audited revision (`tuning.revision + 1`). Nothing is applied on selection. The
operator confirms by submitting `POST /simulation/tuning` with exactly the
values that differ from the current ones; there is no new mutation path and no
automatic apply.

Transport state versions increase monotonically, including across reset. A
reset changes the instance identity before returning tick zero; a fresh request
carrying the older identity is rejected. Exact cached retries retain their
original response and do not perform another reset, even across later epochs.

### Regime state and regime events (added 2026-12-14)

This section describes what the committed code produces at this revision
(`crates/fde-server/src/runtime_backend.rs`, `crates/fde-runtime/src/regime.rs`,
`crates/fde-runtime/src/regime/allegiance.rs`, `crates/fde-runtime/src/prison.rs`).
It is additive to v1.

#### `scenario.regime_state`

The snapshot's `scenario.regime_state` is always present and always has these
seven keys. It is what the regime keeps beside the World. An empty map or list
is a known nothing.

| Key | JSON shape | Meaning |
|---|---|---|
| `captives` | object, guard person id → record | Guards held by people who broke out. Record: `by` (captor), `since`, `jailer` (organization), `case` (the custody case the captor broke out of), `rule` and `hurt` (the terms and injury in force when the guard was taken), optional `grudge`, `grudge_at`, and the flags `asked` (ransom asked), `harmed` (ransom unpaid, guard harmed), `fought` (the guard fought and lost), each written only when true. |
| `custody` | object, case id → record | What each custody under way has been through. Kept while the case is open; removed when the case is `closed` or `lapsed`. Every member is optional and omitted at zero/false/none: `escaped_at` (at large since this tick), `escapes`, `order` (latest custody order of this case), `returning` (an order to bring them back is out), `incidents`, `last_incident`, `failed`, `last_attempt`, `evasions`, `evading_until`, `away`, `tool`, `tool_since`, `finds`, `dug`, `solitary_until`, `solitary`, `fights`, `last_fight`, `worked`, `refused_work`, `parole_heard`, `harder`. |
| `court_records_lost` | object, court organization id → tick | Courts whose records were lost, with the tick of the latest loss. |
| `escapers` | array of person ids, ascending | Everybody who has escaped custody as often as a table allowed. |
| `jails` | object, jailer organization id → record | What each jail has been through: `unrest`, `reckoned_at`, `riot_at`, `riots`, `openings` (ways out others may still follow: `tick`, `by`, optional `places`, optional `organization`). Members are omitted at zero/none/empty. |
| `paroles` | object, case id of the custody they were let go from → record | Who is out on parole: `person`, `granted`, `until` (when the term would have ended), `court`, `jurisdiction`, optional `rest` (revoked with so many ticks of the term left). |
| `razed` | array of location ids, ascending | The places a host destroyed. |

> Addition (2026-12-14, later): `regime_state` has two more keys, nine in
> all. `expelled`: object, person id → record of somebody expelled for
> another allegiance and awaiting trial. `death_marks`: object, person id →
> record of a score an organization has with somebody: `by` (organization),
> `since`, optional `due` (a price may be paid until this tick), `death`
> (marked for death).

> Addition (2026-12-14, A13): a tenth key. `feuds`: object, organization id →
> object, organization id → record of what the first holds against the second
> that was raised by a feud and may cool: `raised` (how much of it is left)
> and `last` (the tick it last moved). A jail's record in `jails` has one more
> member, `loot`: object, person id → object, resource id → scaled quantity,
> what each of the held carried off in a riot and still has.

> Addition (2026-12-15, A11): five more keys, fifteen in all, each an object
> that is empty when the regime kept nothing of that kind. This replaces the
> notes below that say these are not in `regime_state` yet.
> `breakaways`: founded organization id → `origin`, `tick`, `leader`,
> `causes`, optional `merged`. `breakaway_denials`: organization id → the
> tick it last denied a founding out of it. `coups`: organization id → the
> plot under way there. `holds`: organization id → who controls it from
> inside: `by`, `since`, optional `merged` and `denied`. `bent`: case id →
> how a court's controller bent it: `by`, `for`, optional `term`, `held`,
> `destroyed`.

> Addition (2026-12-16, A14 step 3g): a sixteenth key. `loyalty_tests`:
> object, organization id → the trial under way there: `of` (who is tried),
> `by` (the leader who tries them), `since`.

The runtime also keeps lenders' lost credit records
(`Runtime::lost_records()`) and collector states; these are not in
`regime_state` at this revision.

#### Event `regime_recovery`

Emitted by the regime turn with `rule_id` `runtime.regime.v1`, no `actor` and
no `caused_by`; the data is in `inputs`. There are three shapes, told apart by
their keys. An event is emitted only on a turn where something happened or was
blocked.

1. **Late wages of an employer**: `employer`, `organization`, `profile`,
   `issuer`, `executor`, `garnished`, `seized`, `dissolved`, `blocked`.
2. **A private collector withholds the steps due**: `lender`, `private: true`,
   `profile`, `withheld` (`collector`, `stance` = `carry_out`/`delay`/`refuse`,
   `debts`, `turns`, `no_successor` where discipline applies), and `dismissed`
   (`collector`, `replaced_by`) when the collector was replaced.
3. **Late loans of a lender**: `lender`, `private`, `profile`, `issuer`,
   `executor`, `blocked` and the lists below.

`blocked` is a count of steps that could not be applied. In shape 3 the lists
`garnished`, `seized`, `prosecuted`, `killed`, `exiled`, `injured` and `bonded`
are always present (possibly empty). `advance_ticks` is present only when the
lender was under strain. The other lists are present only on the turns they
are non-empty: for these an absent list means nothing of that kind happened on
this turn.

| List | One row tells | Row fields |
|---|---|---|
| `garnished` | Money taken from a debtor's wallet | Loans: `obligation`, `wallet`, `debtor`, `held`, `taken`, `tick`; `offence` on a private profile; `kin` where a relative's wallet was taken from. Wages (shape 1): `obligation`, `creditor`, `order`, `held`, `taken`, `tick`. |
| `seized` | Goods seized and sold | `obligation`, `wallet`, `order`, `good`, `units`, `buyer`, `proceeds`, `paid`, `returned`, `tick` |
| `dissolved` (shape 1) | An organization dissolved over its debts | `organization`, `successor`, `receiver`, `order`, `debts`, `collected`, `written_off`, `tick` |
| `prosecuted` | Court and custody acts; see the act table | rows with `act` |
| `killed` | A debtor killed under a death order and the debt settled | `obligation`, `wallet`, `debtor`, `death_order`, `owed`, `held`, `collected`, `written_off`, `tick` |
| `exiled` | A debtor expelled from their organization | `obligation`, `wallet`, `debtor`, `organization`, `order`, `tick` |
| `injured` | A debtor or relative injured by the profile's collector | `obligation`, `debtor`, `kin`, `offence`, `severity`, `heals_at`, `tick` |
| `bonded` | A debtor bound to an employer by the profile's collector | `obligation`, `debtor`, `employer`, `offence`, `tick` |
| `slain` | A debtor or relative killed without an order | `obligation`, `debtor`, `kin`, `offence`, … |
| `abducted` | A relative taken hostage | `obligation`, `debtor`, `hostage`, `offence`, … |
| `offered` | A hostage offers to work off the debt | `obligation`, `debtor`, `hostage`, `employer`, `terms`, `debtor_holds`, `owed`, `tick` |
| `pressed` | A hostage put to work by the holder | `obligation`, `debtor`, `hostage`, `employer`, `offence`, … |
| `sentenced` | Servitude under a court order | `obligation`, `debtor`, `employer`, `order`, `owed`, `until`, `tick`; `servant` where a hostage serves |
| `indentured` | The debtor entered voluntary servitude | `obligation`, `debtor`, `employer`, `late`, `owed`, `until`, `tick` |
| `served` | A payment taken from whoever serves | `obligation`, `debtor` or `servant`, `forced`, `held`, `taken`, `tick`; `offence` where a pressed hostage paid |
| `discharged` | Term served, the rest written off | `obligation`, `debtor` or `servant`, `forced`, `written_off`, `tick` |
| `expired` | Term served, the debt still owed (core `Expire`) | `obligation`, `debtor`, `forced`, `owed`, `tick` |
| `left` | A voluntary servant paid everything and left | `obligation`, `debtor`, `paid`, `tick` |
| `fled` | A servant under a court order walked out (core `Flee`) | `obligation`, `debtor`, `served`, `tick`, plus one member named after the servant trait that decided it (`risk_aversion`, `altruism`, `discipline` or `opportunism`) with its value |
| `recaptured` | A fugitive from servitude brought back (core `Recapture`) | `obligation`, `debtor`, `executor`, `fled`, `away`, `until`, `tick` |
| `flight` | Court and custody acts of the trial for flight from servitude | rows with `act`; base fields `obligation`, `debtor`, `fled` |
| `refused` | An executor refused an order | `obligation`, `debtor`, `order` (`garnish`, `seize`, `servitude`, `custody`, `exile`, `death`), `refused_by` (list), `executor` (who acts instead, or null), `tick` |

Rows marked "…" have further members that were not read field by field for
this section.

#### Event `regime_offences`

Same envelope. `inputs` has `court`, `executor`, `prosecuted` (rows with `act`,
base fields `offence`, `offender`, `kind`), `restored` (rows `robbery`,
`robber`, `from`, `returned`, `order`), `blocked`, and `freed` only on the
turns somebody was freed (rows `offence`, `hostage`, `obligation`, `order`,
`tick`).

#### Act rows

Every row in `prosecuted` and `flight` has `act`, `tick` and `case`, plus the
base fields of the charge that produced it:

| Charge (allegation) | Case id | Base fields |
|---|---|---|
| `unpaid_debt` | not read for this section | `obligation`, `debtor` |
| `escape_from_custody` (lender tables) | not read | `obligation`, `debtor` |
| `flight_from_servitude` | `flight:<obligation>:<fled tick>` | `obligation`, `debtor`, `fled` |
| `served_another_organization` | not read | `debtor` |
| `parole_broken` | `parole:<case let go from>` | `debtor` |
| `assault_on_a_guard` | not read | `debtor`, `guard`, `attack` |
| offences (`regime_offences`), including `escape_from_custody` trials `escape:<case>:<n>` | — | `offence`, `offender`, `kind` |

Acts, as found in `crates/fde-runtime/src/regime.rs` at this revision:

| `act` | Meaning | Extra fields |
|---|---|---|
| `opened` | The case was opened | — |
| `hearing` | The case reached its hearing | — |
| `convicted` | Found guilty | — |
| `acquitted` | Found innocent | — |
| `resisted` | The convict resists: the custody order is issued later and/or longer | — |
| `unexecuted` | No executor will carry the sentence out; it waits | — |
| `detained` | The custody order was executed | — |
| `recaptured` | Brought back to custody after an escape | — |
| `got_away` | Resisted being taken and got away, by a draw | — |
| `hurt_resisting` | Hurt by an officer while resisting being taken | `officer`, `severity` |
| `released` | Released: term served | — |
| `walked_free` | Released because the records are gone and nobody is left who knows why they are held | — |
| `closed` | The case was finalized | — |
| `lapsed` | Closed with no verdict, or the sentence dropped: the records are gone and nobody is left who knows of it | — |
| `riot` | A riot began in the jail | — |
| `treated_harder` | A guard with a grudge treats them harder | `guard` |
| `solitary` | Put in solitary | — |
| `contraband` | Got hold of a tool | — |
| `contraband_found` | A search found their tool | — |
| `tunnel_found` | A search found their tunnel | — |
| `escape_failed` | Tried to escape and failed | — |
| `tunnelled` | Got out through a tunnel of their own | — |
| `followed` | Followed somebody else out | — |
| `escaped` | Escaped from custody | — |
| `guard_seized` | Took a guard along in a breakout | `guard`, `by` |
| `guard_killed` | Killed a guard in a breakout | `guard`, `by` |
| `guard_injured` | Injured a guard in a breakout | `guard`, `by`, `severity` |
| `misconduct` | Misconduct in custody | — |
| `joined_gang` | Somebody who belonged nowhere joined an organization held with them | `organization` |
| `gang_formed` | People who belonged nowhere founded an organization inside | `organization`, `founders` |
| `fight` | Fought a member of a hostile organization | `against` |
| `work_refused` | Refused to work inside | — |
| `worked` | Worked a regime period inside | `wage`, `paid` |
| `parole_denied` | The parole hearing denied release | — |
| `paroled` | Released on parole | — |

These rows are not produced by a charge; they have their own fields and appear
in `prosecuted` of a lender's `regime_recovery`:

| `act` | Meaning | Fields |
|---|---|---|
| `parole_ended` | Parole ended (term over, or the person died) | `tick`, `debtor`, `case` |
| `parole_revoked` | Parole revoked | `why` (`new_case`, `robbery`, `assault`), `tick`, `debtor`, `case`, `rest` |
| `guard_left` | A guard who came free from being held hostage left the jailer's organization for good | `tick`, `guard`, `by`, `debtor`, `case` |
| `hostage_turned` | A guard held hostage became a secret member of the captor's organization (core `affiliate`) and is no longer held | `why` = `turned`, `tick`, `guard`, `by`, `debtor`, `case`, `organization` |
| `hostage_escaped` | A guard held hostage escaped | `why` = `escaped`, + the same six |
| `hostage_fought` | A guard held hostage fought the captor | `why` = `won`/`lost`, `won`, + the same six |
| `ransom_asked` | A ransom was asked for a guard | `why` = `ransom`, `organization`, `amount`, + the same six |
| `hostage_freed` | A guard held hostage was let go | `why` = `captor_dead`, `recaptured`, `let_go` or `ransomed` (then `amount`), + the same six |
| `hostage_harmed` | A guard held hostage was injured | `why` = `grudge` or `unpaid`, + the same six |
| `hostage_killed` | A guard held hostage was killed by a captor with a grudge | `why` = `grudge`, + the same six |

In these rows `debtor` repeats `by` (the captor). Every act named above was
traced to the code at this revision; none is untraced. The one-line meanings of
`hostage_turned`, `guard_left`, `joined_gang` and `fight` are read from the
surrounding code comments and field names, not from a test.

#### Event `regime_allegiance`

Same envelope. `inputs` is `{"acts": [...]}`; the event is emitted only when
there is at least one act. Every row has `act`, `tick`, `person`,
`organization` (the further organization concerned) and `main` (the person's
main organization at the start of the row's turn, or null).

| `act` | Meaning | Extra fields |
|---|---|---|
| `silenced` | The person killed somebody who knew of their secret membership before they told | `victim` |
| `reported` | A member who knew told the organization; the secret membership is now open | `by` |
| `found_out` | A fellow member looked closer and found the secret membership out | `by` |
| `expelled` | The main organization expelled a member openly belonging to one it may not share members with | — |
| `defected` | The person left the main organization (if any) and made the other one their main | — |

> Addition (2026-12-14, A12 and A13): further acts of `regime_allegiance`.
> In `cooled` there is no `person` or `main`; in the others the fields are as
> above.
>
> | `act` | Meaning | Extra fields |
> |---|---|---|
> | `distrusted` | Found out where nobody is expelled for it: fellow members think less of them | — |
> | `dropped` | The other organization ended the membership of its agent found out | — |
> | `retaliated` | One of the other organization attacked whoever beat its agent | `by`, `victim` |
> | `silenced_by_own` | One of the other organization killed its agent before they talked | `by` |
> | `beaten` | A member of the organization that expelled them injured them, or one of their household | `by`, optional `for` (whose act the kin is beaten for) |
> | `marked` | The organization marked them for death | — |
> | `mark_killed` | A member of the organization that marked them killed them | `by` |
> | `price_part` | They paid part of the price the organization asks; it is a debt on the ledger | `to` (account), `amount`, `obligation` |
> | `price_paid` | They paid the rest; the debt is settled | `to`, `amount`, `obligation` |
> | `price_unpaid` | The time to pay ran out; the debt stays and the punishment follows | — |
> | `planted` | A leader sent them into a hostile organization; `organization` is where they went, `main` who sent them | — |
> | `quit` | They left the organization | — |
> | `cooled` | `organization` holds `by` less against `against` | `against`, `by` |
>
> Further acts among the rows of `regime_recovery` (lists `prosecuted` and
> `flight`): `contraband` has `kind` (`tool` or `weapon`) and `from`; `fight`
> has `killed: true` where a weapon killed; `weapon_found`; `weapon_taken`
> (`against`: whom it was taken from); `weapon_passed` (`to`); `work_unpaid`;
> `recruiter_beaten` (`by`, `against`: whom they approached);
> `recruiter_isolated` (`against`, `until`); `loot_found` (`resource`,
> `amount`). `riot_looted` (`resource`, `amount`), `riot_hurt` and
> `riot_killed` are rows of the person's own: `debtor` is that person, `case`
> the case they are held under, `jail` the jailer, and `told_with` the case of
> the turn that told the riot. `records_burned` has `courts`: the courts whose
> records burned.

> Addition (2026-12-15, A11, first slices): the allegiance table has three
> further optional members, and `regime_allegiance` further acts. None of
> the laboratory kinds declares them yet. The regime also keeps the
> organizations founded by a breakaway (`breakaways` in the saved runtime:
> founded id → `origin`, `tick`, `leader`, `causes`, optional `merged`);
> that is **not** in `regime_state` yet.
>
> | Member | Shape | Meaning |
> |---|---|---|
> | `moves` | `{unpaid, punished, purged, away?: {after_ticks, by, same_place, paid, visit?, delivery?}}` | What a member feels for their main organization falls each period: by `unpaid` while it owes them a wage past due; by `punished` while suspended from an office of it; by `purged` once when it expels somebody they worked beside; by `away.by` while they have had no word from it for `away.after_ticks` (word is, where on: living where an office holder of it lives; something moved to them from an account of it; `visit`, having been in one place with an office holder of it, whoever came to whom; `delivery`, a shipment from an account of it that arrived, to them or to a store of its own where they live). `visit` and `delivery` are false, and not written, where left out. Each 0 to 100; `after_ticks` at least 1. |
> | `breakaway` | `{at_least, low?, away?, grievance, suspected?, purged?, figure?: {who, trust}, rival, founds, defects?, inner?: {loyalty, unless_seen?}, remerge?: {who, after_ticks, purged_bars}}` | Members with a cause leave together: by where they live (`low`, `away`, `grievance`, `suspected`), following one person (`figure`), or after being expelled (`purged`, a window in ticks). `founds`: they found an organization `rival` hostile to the one left; else `defects`: they join the organization most hostile to it, at least so hostile. `remerge`: one founded comes back. At least one cause; `at_least` 2 or more. `inner` (2026-12-17): out of an organization that is `internal_only`, those with cause stay its members and form an internal group in it, which gets a hidden organization (core `bridge_internal_group`) they are of besides, in secret, `loyalty` loyal to it. Whoever decides for the organization allows it: under a hierarchy whoever exercises the governing office; otherwise its free members, more for than against, and by its own rule. Those of the group are for it; anybody else is against who takes its leader to be `unless_seen` loyal or less. Whoever is of such a group forms no other and does not leave. |
> | `takeover` | `{recruit?: {who, below, accepts, loyalty}, capture?: {who}, coup?: {who, at_least, support, tried?, tries_deposed?, amnesty}, merger?: {after_ticks, rest_loyalty}}` | `recruit`: an insider more loyal to another organization wins over those beside them who feel `below` or less for their own. `capture` (2026-12-15): each period one seat nobody holds goes to an insider within `who` whom no office holder knows for what they are (2026-12-17: a holder who is the same other organization's and more loyal to it does not count); the one most loyal to the other organization first. `moves` may also carry `promoted` and `passed_over` (0 to 100): what the one seated gains, and what each member with no office who was there as long loses. |
> | `controlled` | `{leak?: {resource, share_ppm}, justice?: {minor: [allegation], relief_ppm, holds?, destroys: [allegation]}, relations?: {step}, favours?: {hires, contracts}, police?: {relieves: [allegation], hides}}` | What an organization controlled from inside does for its controller (2026-12-15). Each act is that of one person: under a hierarchy whoever exercises the governing office, otherwise the first who exercises any office; free, and more loyal to the controller. With no such person nothing happens. Each act lowers how loyal those beside that person take them to be, by `suspicion`. `leak`: each period `share_ppm` (1 to 1 000 000) of what each of its accounts has available of `resource` goes to an account of the controller at the same place. `justice`: in a controlled court trying somebody who is the controller's, decided once as the case opens and kept in `bent`: for an allegation in `destroys` the evidence is entered as one that cannot be used and the case lapses; otherwise the evidence is held back `holds` ticks, and for an allegation in `minor` the term is shorter by `relief_ppm`. Allegations: `unpaid_debt`, `flight_from_servitude`, `escape_from_custody`, `assault_on_a_guard`, `parole_broken`, `served_another_organization`, each list ascending. `relations`: each period its hostility toward every other organization moves up to `step` (1 to 100) toward the controller's. `favours` (2026-12-17; at least one of the two true): `hires`: where an employer of it has a `work_bound`, the controller's people (members, or of it besides) are asked for work before everybody else but the bound; `contracts`: a planner lane whose provider is the controller's, or one of its people's, is planned before the others of its tier for the same customer account and resource, and while its contract runs the others get no new order (`skipped`: `passed_over`). `police` (2026-12-17; a fault named or `hides` true): where the organization that carries out a court's orders is controlled and the person is the controller's and not held, a fault among `relieves` (the allegations above, and `assault` and `extortion`, ascending) is not brought to the court, so no case opens while that lasts; with `hides`, the case is tried but nobody takes whoever is found guilty or goes after whoever got out. Kept by case in the saved `shields`: `by`, `for`, and the tick of `relieved` and of `hidden`. |
>
> **Who is beside whom, and who goes first (2026-12-16).** Beside somebody
> are the living members of their organization who live at the same place, or
> in a jail are kept in the same block, and whoever holds the office they
> answer to, wherever that one is. An office may name the one it answers to
> (`offices[].answers_to`, absent where it answers to whichever governs).
> Among people the one with most standing goes first: how much they feel for
> the side in question, then how long they have been of it, the lower id last.
> Who beats, hunts, retaliates or silences is somebody at the same place as
> the victim; with nobody there it does not happen. A world that declares
> `allegiance` runs under `pipeline_version` 3, and a save made by one under
> version 2 is refused.
>
> | `act` | Meaning | Fields |
> |---|---|---|
> | `loyalty_moved` | What `person` feels for `organization` (their main) moved | `cause` (`unpaid`, `punished`, `purged`, `away`), `by` (signed), `loyalty` (after), `over` (who was expelled, for `purged`) |
> | `broke_away` | `people` left `origin` and founded `organization` | `leader`, `causes` (person id → list), `place` or `figure` |
> | `defected_together` | `people` left `origin` and joined `organization` | as `broke_away` |
> | `breakaway_denied` | `people` of `origin` had cause and number to found one, and `origin` is not `dynamic` (FDE-04 § 7). Told once for each `origin`; the saved runtime keeps `breakaway_denials` (organization → tick). Where `defects` is declared they defect instead. | `mode` (`fixed`, `internal_only`), `leader`, `causes` |
> | `inner_group_formed`, `inner_group_denied` (2026-12-17) | `people` of `origin`, led by `leader`, formed internal group `group`, allowed by `allowed_by`, and are in secret of `organization`, its hidden side; or `by` did not allow it. A refusal is told once for each `origin`, in `breakaway_denials`, where a denied founding is kept too. | `origin`, `leader`, `people`, `causes`; `group`, `organization`, `allowed_by`; `by` |
> | `merged_back` | `people` of `organization` are of `origin` again | `by` (who convinced) |
> | `recruited` | `person` of `main` joined `organization` in secret | `by` |
> | `approach_refused` | `person` refused and knows what `by` is | `by`, `main` |
> | `recognized` | `by` tried to win over `person`, who was of `organization` in secret already: each knows it of the other from then on (2026-12-16) | `by`, `main` |
> | `coup_attempted` | Those of `organization` who are `for`'s tried to take it. `coup` (2026-12-15): once for each organization, where no seat is free (or no capture is declared), `at_least` free members more loyal to another organization, with one within `who` to lead. They win where they are `support` percent or more of its free members. The saved runtime keeps `coups` (organization → `organization` it was for, `tick`, `leader`, `people`, `won`). | `for`, `leader`, `people`, `of` (free members), `support` |
> | `coup_succeeded` | Every holder not theirs was deposed and one of them seated; what they are is no secret any more. Core keeps each deposition (`deposition_journal`). | `for`, `deposed`, `seated` |
> | `coup_failed` | `people` were put out of `organization` | `for` |
> | `coup_tried` | `person` awaits trial by `court` (the first recovery table's, which sits only where a lender uses that table), `as` `plotter` or `deposed`. A court that is theirs tries the deposed for `tries_deposed` ticks; one that is not tries the plotters for `tried` ticks, unless they won and `amnesty`. | `as`, `court`, `for` |
> | `coup_trial_bent` | `person` plotted, failed, and is not tried because `court` is theirs | `court`, `for` |
> | `merged_openly` | `organization`, controlled from inside by `into` since tick `since`, was merged into it by core's merger. `merger` (2026-12-15): after `after_ticks` of unbroken control, once; both must be `dynamic` and each side authorizes by its own governance (in the one taken an office holder who is the other's asks, and where it votes each free member votes yes only if more loyal to the other; in the other its leader asks and its members vote yes). Side memberships in `into` become open and end; those who had one feel for `into` what they felt, the rest `rest_loyalty` (0 to 100). The regime keeps `holds`. | `into`, `since`, `people`, `by` |
> | `merger_denied` | core refused that merger; said once for each unbroken hold | `into`, `since`, `reason` |
> | `leaked` | `by` moved `amount` of `resource` from `from_account` of `organization` to `to_account` of `for`, which controls it; a real transfer | `for`, `by`, `resource`, `amount`, `from_account`, `to_account` |
> | `favoured` | `by`, for `organization`, preferred what is `for`'s, which controls it. `what` `hire`: `people` are paid at once for work from `account` this tick and `passed_over` are not, who in the ordinary order would have been. `what` `contract`: no new order went to lane `instead_of`, which was due one, because `lane` supplies the same `resource`; quantities and prices are each offer's for one period | `what`, `for`, `by`, then `account`, `people`, `passed_over`; or `lane`, `instead_of`, `resource`, `quantity`, `price`, `other_quantity`, `other_price` |
> | `relation_bent` | `by` moved the hostility of `organization` toward `toward` from `was` to `now`, after `for`'s | `toward`, `for`, `by`, `was`, `now` |
> | `sentence_bent`, `record_held`, `record_destroyed` (among the acts of the case, in `regime_recovery` and the other events that carry case acts) | `by`, who decides in `court` and is of `for`, bent the case of `person`: a term of `term` in place of `of`; the evidence held `ticks`; or the evidence entered as unusable. A case that ends for it says `lapsed_unproven`, not `lapsed`. | `case`, `person`, `court`, `for`, `by`, `term`, `of`, `ticks` |
> | `relieved`, `hidden` (among the acts of the case, like those above; 2026-12-17) | `by`, who decides in `police` and is of `for`, did not bring the fault of `person` to `court`, or did not take them once found guilty. Once for a case each. A sentence nobody carries out also says `unexecuted`. | `case`, `person`, `court`, `police`, `for`, `by` |
> | `office_captured` | `person` of `organization` holds its `office` from this tick, and is secretly of `for` (an organization). Core keeps the appointment (`appointment_journal` in the saved world). | `office`, `for` |
> | `loyalty_moved` with `cause` `promoted` or `passed_over` | as above | `over` (who was seated) |

> **Addition of 2026-12-16 (A14, step 1): who did it.** Rows that had no
> actor carry one now. In `regime_allegiance`: `expelled`, `dropped` and
> `office_captured` have `by` (a person id: who put them out, who dropped
> them, who filled the seat). In `prosecuted`: `detained`,
> `contraband_found`, `weapon_found`, `tunnel_found` and `loot_found` have
> `officer`; `recaptured` has it where an officer is fit to serve. Older
> recordings lack these fields; a reader treats an absent one as not
> recorded. `merger_denied` is no longer written for a merger nobody could
> ask for or answer: only what core refuses is on record.
>
> **Addition of 2026-12-16 (A14, step 1, second part): orders.** An
> executor carries out an order through one of its members who is alive,
> free and unhurt. In `regime_recovery`, rows of `garnished`, `seized`,
> `killed`, `exiled` and `recaptured` (the servitude one), and `dissolved`,
> carry `officer` (a person id) where a lawful table did it; a private
> table's rows do not, and the event carries `collector` (the person acting
> for a private table, `null` for a lawful one). A row of `refused` may
> carry `nobody_at`: the executors passed over because nobody of them could
> act, in the order asked. `refused_by` may then be empty. With `executor`
> `null` the order stands unexecuted, as for a refusal. A wage recovery
> whose executor has nobody counts one `blocked` and does nothing. In
> `prosecuted`, `solitary` and `recruiter_isolated` carry `officer`; in
> `regime_allegiance`, `planted` carries `by` (the sender's leader).
>
> Loyalty belongs to a membership (2026-12-16, A14 step 2). In the world's
> organizations a `members` row may carry `felt`, 0 to 100: what the person
> felt for it when that main membership ended by a departure; absent while
> it runs and on rows ended before this. Whoever leaves is at 100 with
> nothing in `seen` while they belong nowhere. A joining receipt's `input`
> may carry `loyalty`, 0 to 100, what the membership began at; absent, 100.
> The regime passes: the `cover` of a plant; what somebody going over felt
> for the organization as a further member; and for a gang joined inside,
> the `loyalty` its `joins` rule declares (optional, 0 to 100, absent 100).
> A split, a merger and a succession carry what was felt as before.
>
> Seats of a founded organization (2026-12-16, A14 step 3). The allegiance
> table may carry `seats`: `{every, begins, trust, loyalty, held_more?,
> held_weight, support}`, each but `every` 0 to 100 (`support` 1 or more).
> An organization founded during a run, or before it by a founding, has an
> office `leader` and `lieutenant 1`, `lieutenant 2`, … one for every
> `every` members past the first. An office may carry
> `held_in_custody: true` (absent: false): its holder keeps it in custody
> and is neither suspended nor covered. A founding receipt may carry
> `offices` and `seats_phase`. New acts in `regime_allegiance`:
> `seat_opened` (`organization`, `office`, `name`); `seated` (`person`,
> `organization`, `office`, `by` the leader, null for the leader's own
> seat); `leader_deposed` (`person` put out, `by` who leads now,
> `organization`, `people` who did it, `of` all lieutenants, `held` whether
> the one put out was in custody, `weight` and `support`).
>
> A leader answers for his orders (2026-12-16, A14 step 3b). The allegiance
> table may carry `credit`: `{exposed?, hurt?, killed?, succeeded?}`, each 0
> to 100 (absent: 0), one at least above 0. New act in `regime_allegiance`:
> `leader_answers` (`person` the leader, `organization`, `cause` one of
> those four, `change` signed, what the trust of each of `people` in the
> leader moves by, `over` whom the order was about). Trust stays within its
> bounds, so it may move by less than `change`. `mark_killed` carries
> `since`, the tick they were marked.
>
> Getting an agent out (2026-12-16, A14 step 3h). The allegiance table may
> carry `extract`: `{word, trust, slips, bond?}`, each 0 to 100 (`word` 1 or
> more, `bond` absent: 0). New acts in `regime_allegiance`: `extracted` and
> `extraction_failed` (`person` the one sent, `organization` the sender,
> `main` the one they were sent into, `by` who went, `leader` who ordered
> it; the two are the same where he went himself). After `extracted` the
> person is an open member of the sender again; after `extraction_failed`
> their membership of it is open knowledge. For `credit` the first counts
> as `succeeded`, the second as `exposed`.
>
> Run for gain (2026-12-16, A14 step 3e). The allegiance table may carry
> `gain`: `{who, resource, take, leave, share?, enough, earned?, nothing?,
> dominant?}`: `who` a leader gate, `take`, `leave` and `enough` scaled
> quantities (`take` and `enough` above 0), the rest 0 to 100. It holds for
> organizations that were founded. New acts in `regime_allegiance`:
> `protection_taken` (`organization`, `by` who asked, `leader`, `resource`,
> `amount` in all, `account` it went to, `people` who paid) and
> `gain_shared` (`amount` to each of `people`). `leader_answers` has three
> more causes: `earned`, `nothing`, `dominant`, with `over` null. The
> organization's account is opened the first time, with ownership cause
> `founded_account`.
>
> The leader's ear and a clique (2026-12-16, A14 steps 3c and 3d). The
> allegiance table may carry `ear`: `{trust, right?, wrong?}`, each 0 to
> 100, and, only with `seats`, `clique`: `{margin, at_least, support}`
> (`margin` 0 to 100, `at_least` 1 or more, `support` 1 to 100). `planted`,
> `marked`, `mark_killed`, `retaliated`, `silenced_by_own`, `dropped` and
> `protection_taken` carry `swayed_by`, the lieutenant whose character
> settled it; absent where the leader's own did. A death mark in the regime
> state may carry it too. New act `adviser_answers` (`person` the adviser,
> `leader`, `organization`, `cause`, `change` signed, what the leader's
> trust in them moved by). `leader_deposed` carries `backed_by`, the
> members behind the lieutenant, where a clique decided it.
>
> The leader's inquiry (2026-12-16, A14 step 3g). The allegiance table may
> carry `inquiry`: `{tells, suspicion, test_at, within_ticks, leaks?,
> wronged?, doubted?}` (`tells` and `suspicion` 1 to 100, `test_at` 0 to 99,
> `within_ticks` 1 or more, the rest 0 to 100), and `plant` may carry
> `once: true` (absent: false): somebody put out of an organization is not
> sent into it again. New acts in `regime_allegiance`: `order_betrayed`
> (`person` the one sent, `organization` the sender, `main` the one they
> were sent into, `by` who told, `to` whom); `suspected` (`organization`,
> `by` its leader, `over` the one sent, `people` who knew, `change` signed,
> how loyal he takes each to be); `tested` (`person`, `organization`, `by`,
> `seen` how loyal he took them to be); `cleared` (`person`, `organization`,
> `by`); `accused` (the same, with `proven` and `rival`, the organization
> they are secretly of, null where nothing could be shown: that does not say
> they are innocent). `order_betrayed` is what happened, not what the leader
> knows. `extraction_failed` also follows where whoever went is secretly of
> the organization the agent is in.
>
> Attacks over loyalty and protection money in court (2026-12-17). The
> `offences` table may carry `assaults` (absent: false): whoever beat or
> killed somebody over loyalty (expelled, hunted, avenged or silenced) is
> tried too, as case `assault:<n>`, allegation and `kind` `assault`, `<n>`
> the number of the attack on record. Attacks in custody are not among them.
> `gain` may carry `told` and `convicted`, 0 to 100 (absent: 0). Each of
> those who paid tells the court with a chance of `told` in a hundred, until
> one has: new act `protection_reported` in `regime_allegiance` (`by` who
> told, `person` who asked, `organization`). Whoever asked is tried as case
> `extortion:<n>`, allegation and `kind` `extortion`, `<n>` counting what was
> told from 1. `leader_answers` has one more cause, `convicted`, with `over`
> whoever was found guilty. In both the rows of `regime_offences` name
> `offence` `<n>` and `offender`.
>
> Suspicion that fades, numbers by organization, protected people
> (2026-12-17, A14 step 5). The allegiance table has three further optional
> members. None of the laboratory kinds declares them yet.
>
> | Member | Shape | Meaning |
> |---|---|---|
> | `recovers` | `{every, by, cleared?}` | After `every` ticks (1 or more) with nothing new showing of somebody to one who takes them for less loyal, that one takes them to be `by` (1 to 100) more loyal, and again each `every` ticks. With `cleared: true` (absent: false) a court's finding of innocence, whatever the charge, ends it at once for those beside them and whoever exercises an office of the court |
> | `own` | list of `[organization, numbers]`, ascending, at most 32 | What one organization goes by. `numbers` is `{moves?, breakaway?, takeover?, controlled?}`, not empty, each shaped like the table's member of that name. `kinds.of_crime` and `kinds.of_others` may carry the same as `numbers`. Each of the four is looked up by itself and taken whole: the organization's own, or else its kind's, or else the table's. One declared with nothing in it turns that rule off there |
> | `protected` | list of `{person, barred}`, ascending, at most 64 | `barred` is an ascending, non-empty list out of `arrest` (custody, seized as a guard, hostage, bondage, forced servitude), `kill`, `hurt`, `affiliation` (what they belong to) and `office` (put out of one by others). An act barred is not done: a court's order stands unexecuted |
>
> New acts in `regime_allegiance`: `suspicion_faded` (`person`,
> `organization` their main one or null, `people` who think better of them,
> `by`); `barred` (`person`, `what` from the list above, `why` the rule that
> tried it, `by` who would have done it or null). `barred` is told the first
> time for each person, `what` and `why`; the saved runtime counts the rest
> in `bars` (`since`, `last`, `times`). New act among the rows of
> `regime_recovery` and `regime_offences`: `trusted_again`, after
> `acquitted`, with `people`. The saved runtime also keeps `doubts` (person
> → observer → tick something last showed). Neither `bars` nor `doubts` is in
> `regime_state`.

> **Addition of 2026-12-17 (A14, step 6): the court's staff investigate.** The
> regime table has one further optional member, `investigators`: a list, one row
> for each court, ascending by `court`, at most 16. None of the laboratory
> kinds declares it yet.
>
> | Member | Meaning |
> |---|---|
> | `court`, `office` | The organization, and which of its offices investigates |
> | `skill` | The skill read of each holder. Somebody with none of it cannot investigate |
> | `base_level`, `base_ticks` | Somebody of level `base_level` (1 or more) needs `base_ticks` (1 to 10000) for a case; another level needs `base_ticks × base_level / level`, rounded up |
>
> Each living, free holder of the office takes one case at a time, never
> their own; of several, the quickest first, then the lower id. With nobody
> able the case waits, reported. If whoever is on a case is lost, the next one
> free takes over and starts their own time. New acts among the rows of
> `regime_recovery` and `regime_offences`: `investigating` (`by`, `until`),
> once for each person who takes the case, and `investigated` (`by`).
>
> `record_held` (with or without `investigators`): the case now waits
> *reported* for `ticks`, and nobody takes it up meanwhile. Before, it waited
> under investigation and kept a place of the court's staff. In
> `regime_state.bent` a case held back gains `asked`, the tick it last came up
> for somebody to investigate it after its hold; a case that comes up later in
> that turn gives way to it.
>
> The justice input has one more command, `assign_investigator`, with `input`
> `{case_id, authority, office, person, until}`.

#### Not covered here

The regime also emits `regime_deferral`, `regime_blocked`, `regime_rescue`,
`regime_loan`, `regime_allowance`, `regime_repayment` and `regime_tax`. Their
payloads are not described in this section.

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
