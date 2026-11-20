# Stage 2 travel — Wave 2 runtime policy contract

Status: started 2026-11-19. Base `0ef4ff4` on `g07-integration`.

## User decisions (2026-11-19)

1. **Opt-in pipeline v2 before the freeze.** Wave 2 adds runtime pipeline version 2 next
   to an untouched v1. ADR-0006 stays proposed. A scenario without a travel policy runs
   pipeline v1 and keeps its exact saves, replays and hashes, so freezing a v1 baseline
   later stays possible. Only a scenario that declares a travel policy runs v2.
2. **Emergency threshold 10 approved** as the profile default. Emergency bypasses only the
   runtime's destination cooldown, never a core invariant or host movement authority.

## Versions (coordinator reservation)

- `PIPELINE_VERSION = 1` keeps its meaning: the v1 pipeline.
- `TRAVEL_PIPELINE_VERSION = 2` is reserved for v1 plus the travel phases below. The
  canonical `pipeline_version` is 2 exactly when the scenario's `RuntimeConfig.travel` is
  present, fixed at construction and checked at load. A run never switches pipeline.
- `TravelPolicy.version = 1`. Runtime `SCHEMA_VERSION`, `RuntimeConfig.version` and the
  World schema are unchanged: every new field is optional and omitted when absent.

## Slice 5a — travel policy as audited configuration (done `e61fbb0`)

`RuntimeConfig.travel: Option<TravelPolicy>`, omitted when `None`.

```text
TravelPolicy { version: 1, urgency_threshold: 30, recovery_target: 60,
               destination_cooldown_ticks: 4, emergency_threshold: 10,
               emergency_override: true }
```

Validation (invariant of the type, not tunable): `version == 1`,
`0 < emergency_threshold < urgency_threshold < recovery_target <= 100`,
`1 <= destination_cooldown_ticks <= 64`. An invalid policy makes the scenario
`InvalidConfig`.

`CommandPayload::SetTravelPolicy { revision, policy }` mirrors `SetNeeds`: it applies in
the command phase, requires `revision == travel_revision + 1`, a valid policy, and a v2
run. Otherwise it is an audited rejection (`InvalidInput`) with no mutation. The canonical
`travel_revision` is omitted from saves and hashes while zero. The UI is a consumer only.

## Later slices (contracts to be fixed before each starts)

- **5b — destination selection phase (done `8229564`; exact contract in the ledger).**
  v2 inserts one travel-policy phase after decisions and before prior activities. An idle,
  free, living automated actor at a known site whose lowest need is below
  `urgency_threshold` (below `emergency_threshold` ignores the cooldown) and who has no admissible local action for that need gets a
  `DestinationDecision` for the best destination among the actor's *current recorded*
  opportunities. Ranked by relief (the packet's "expected recovery"), then route duration
  (its cost proxy; route costs are in different resources and are checked by funding
  instead), then `(site, route_id)` ascending. Unreachable, unfunded, cooldown-locked, custody-blocked and
  route-blocked are distinct recorded reasons.
- **5c — arrival and return (done `ba36ada`; exact contract in the ledger).** After arrival the
  runtime rebinds the actor to the explicitly declared `travel_wallets` entry for that site
  (`rebind_actor_account`), and when the trip's need reaches `recovery_target` on an idle
  tick, it decides the return leg home (`DestinationReason::Return`), rebinding the home
  wallet on arrival. The home wallet never moves.
- **5d — cadence and replay acceptance** (packet test 12), then Wave 3 host/CLI/server input
  wiring and the 30-actor feasible fixture.
