# Recorded replay file: regime state and events per frame

Written 2026-12-14. `lab/replay` has no README, so this note holds the
additions to the recorded replay file (`/replay.json`, `schema_version: 1`).
It describes what the committed code does at this revision:

- exporter: `crates/fde-server/tests/lab_replay_export.rs`
- parser: `lab/replay/src/model/replay.ts` (`parseReplayDocument`)
- recorded Debts view: `lab/replay/src/components/ReplayDebts.vue`

It does not restate the rest of the file format; the parser module is the
contract for that.

## Frame additions

Each entry of `frames` may carry two optional members besides `id`, `title`,
`description`, `tick`, `world`, `assessment` and `evidence`. `schema_version`
stays 1.

| Member | Shape | Content |
|---|---|---|
| `regime_state` | object | What the regime kept beside the World at this frame's tick. The exporter copies the live snapshot's `scenario.regime_state` unchanged (keys `captives`, `custody`, `court_records_lost`, `escapers`, `jails`, `paroles`, `razed`; see `docs/g07-live-protocol.md`). |
| `events` | array | The runtime events recorded since the previous frame, in the runtime's event wire form, oldest first. |

### What the exporter writes

- The exporter advances one tick at a time between frames and collects the
  events that are new at each step, because the snapshot only carries a recent
  window of events.
- Only three event kinds are kept: `regime_recovery`, `regime_offences` and
  `contract_shipment_lost`. Other kinds, including `regime_allegiance`, are
  not saved in the file.
- Every exported frame has both members. `events` is `[]` for a frame with no
  such event since the previous one.

### What the parser accepts

- `regime_state`: absent or `null` is accepted and the parsed frame then has no
  `regimeState`. Any other non-object value (including an array) rejects the
  frame with `regime_state must be an object when present`. The object is kept
  as opaque JSON; its keys are not checked.
- `events`: absent or `null` is accepted and the parsed frame then has no
  `events`. A non-array value rejects the frame with
  `events must be a list when present`. The entries are kept as opaque JSON.
- A rejected frame makes the whole document fail to load; the parser never
  repairs a document.

## Absent is unknown, empty is known nothing

| In the file | Meaning |
|---|---|
| member absent or `null` | The file saved none for this frame: **unknown**. An older file without these members still loads. |
| `"events": []` | Known: none of the saved event kinds happened since the previous frame. |
| `"regime_state": {…}` with empty maps/lists | Known: the regime kept nothing of that kind at this tick. |

A viewer must not show an absent value as empty or as zero.

## How the recorded Debts view uses the frames

`ReplayDebts.vue` shows the same read-only recovery panel as the live view for
the selected frame, fed by:

- **World**: the selected frame's `world` only.
- **Regime state**: the selected frame's `regime_state` only. It is not carried
  over from an earlier frame.
- **Events**: the concatenation of `events` of every frame from the first one
  up to and including the selected one, in file order. A frame without `events`
  contributes nothing. Events of later frames are never used. Where the
  component is given no frame list, or the selected frame is not in it, only
  the selected frame's own events are used.

Notices shown for unknown values:

| Condition | Notice |
|---|---|
| The selected frame has no `events` | The file saved no runtime event window for this frame, so what only events tell (court acts, lost shipments) is not shown. |
| The selected frame has `events` but an earlier frame has none | An earlier frame saved no events: what happened before it is not known. |
| The selected frame has no `regime_state` | The file saved no regime state for this frame: who escaped from custody is not known. |

## Addition (2026-12-14, later): a second recorded run

- `lab/replay/public/replay-servitude.json` is a second recorded file: the
  world where servitude for a debt is lawful, seed 42, 16 people, households
  of 3, frames at ticks 0, 120 and 240. The viewer loads it with
  `?replay=servitude` (`lab/replay/src/model/replaySource.ts`); `?replay=lab`
  and the default are unchanged.
- It is written by the ignored test `export_servitude_replay` and compared
  byte for byte by `shipped_servitude_replay_matches_the_server_export`, both
  in `crates/fde-server/tests/lab_replay_export.rs`. It is compact JSON, about
  5.9 MB, under a budget of 8 MiB of its own. The exporter steps four ticks at
  a time for this run and raises the server's export limits, because the
  server keeps a bounded history of control requests.
- The same test asserts that the file shows each group of rules of the jail
  at least once, **a tunnel excepted**: through the server, with its map and
  travel, this run shows no tunnel by tick 240, though the runtime's own run
  of the same seed does.
- `regime_state` in every frame of both files now has nine keys: `expelled`
  and `death_marks` were added. `replay-lab.json` was regenerated for that:
  the same run, two more keys per frame, both empty.
- `regime_allegiance` events are still not saved.

## Addition (2026-12-14, A13): allegiance events, feuds, a new seed

This replaces what the sections above say on these points.

- **Four event kinds are kept now:** `regime_allegiance` is saved besides
  `regime_recovery`, `regime_offences` and `contract_shipment_lost`. The
  viewer lists its acts in words and shows "Who knows what" for a person
  picked (`lab/replay/src/model/allegiance.ts`, `AllegiancePanel.vue`).
- **`regime_state` has ten keys:** `feuds` was added, the hostility between
  two organizations that acts of the regime raised and that has not cooled.
  `replay-lab.json` was regenerated for that; compared with the file before,
  the only difference is `feuds` (empty) in each of its four frames.
- **`replay-servitude.json` is seed 246 now** (16 people, households of 3,
  frames at ticks 0, 120 and 240), about 6.1 MB, under the same 8 MiB
  budget. `shipped_servitude_replay_matches_the_server_export` asserts that
  it shows every one of the 26 groups of rules of the servitude world, the
  tunnel included: the jail, the weapon, the loot, second memberships,
  recruiting and reporting, being found out, the answers by kind of
  organization, punishments, the divided, the planted and hostility cooling.
- **How the seed was chosen.** The ignored probes `tune_the_servitude_kind`
  (runtime) and `tune_the_servitude_export` (through the server) print, for
  each seed in `FDE_TUNE_SEEDS`, which groups a 240-tick run does not show.
  With the numbers the world declares now, 4 of 768 seeds showed everything
  in the runtime (246, 397, 658, 735; the runtime tests use the first three)
  and 5 of 128 tried through the server (22, 118, 246, 397, 735). Most runs
  do **not** show every rule: the rarest are those that need two gangs held
  together at once, and work inside, which needs the debt still owed.
- `lab/replay/src/model/replayServitude.test.ts` checks that the viewer has
  words for every allegiance act in the file and that somebody at the last
  frame is of a further organization.

## Addition (2026-12-15, A11): fifteen keys of regime state

- **`regime_state` has fifteen keys:** `breakaways`, `breakaway_denials`,
  `coups`, `holds` and `bent` were added (see `docs/g07-live-protocol.md`).
  Both files were regenerated for that. Compared with the files before, the
  only difference is these five keys, all empty, in each frame: neither
  recorded kind declares the rules of allegiance that would fill them.
- **The viewer reads them:** "People of several organizations" lists what
  stands at the selected frame. A frame without `regime_state`, or one
  without some of the five keys, says which part is not known.

## Addition (2026-12-16, A14 step 0): the servitude run is seed 22

This replaces what the sections above say on these points.

- **`replay-servitude.json` is seed 22 now**, about 5.5 MB, same people,
  households and frames. The servitude kind declares the loyalty rules of
  A11, which changes its runs, and the coverage list has one more line,
  `loyalty_moved`.
- Of seeds 1 to 1,400 eight show every line in the runtime (658, 821, 1017,
  1132, 1149, 1184, 1209, 1335; the runtime tests use the first three); none
  of the eight does through the server. Seed 22 was the first complete one
  among 88 tried there.
- Seeds are proposed by `scripts/sweep-seeds.sh` (see its header).
- In this file `breakaways`, `coups`, `holds` and `bent` are empty in every
  frame: the rules are declared and do not start in this world.


## Addition (2026-12-16, A14 step 1): the servitude run is seed 928, one line owed

This replaces what the sections above say on these points.

- **`replay-servitude.json` is seed 928 now**, about 5.6 MB, same people,
  households and frames. Nothing is done by nobody any more (an order, a
  jail's act and an organization's act each need a living, free, unhurt
  person and name them), which changes the runs.
- **It does not show one line of the coverage list:** `tunnelled` /
  `tunnel_found`. Of 32 seeds tried through the server none shows every
  line; five miss one. By the user's decision of 2026-12-16 the complete
  search waits for the last step of A14; until then the test holds the file
  to exactly that one line missing (`SERVITUDE_OWED`).
- In the runtime, of seeds 1 to 1,400 two show every line (1149, 1184); the
  tests use those and 1017, which is held to its one missing line
  (`recruited` / `approach_reported`).
- Rows carry who did it: `officer` on what a jail or an executor does,
  `by` on what an organization does, `nobody_at` on an order passed over.

## Addition (2026-12-16, A14 step 3f): worlds told around one dynamic

- `lab/replay/public/replay-two-voices.json`, about 3.2 MB, loaded with
  `?replay=two-voices`: the kind `daily_life_two_voices`, seed 22, 20 people,
  no households, frames at ticks 0, 48 and 96. Its leader hears both his
  lieutenants and is put out at tick 80 by one of them with two members
  behind them.
- Written by the ignored test `export_two_voices_replay` and compared byte
  for byte by `shipped_two_voices_replay_matches_the_server_export`.

## Addition (2026-12-16, A14 step 3g): the family, and sixteen keys

- `lab/replay/public/replay-one-at-the-table.json`, about 3.2 MB, loaded with
  `?replay=one-at-the-table`: the kind `daily_life_one_at_the_table`, seed
  35, 20 people, no households, frames at ticks 0, 48 and 96. The leader
  accuses an innocent at tick 24 and the one who betrays him at tick 52; that
  one is killed at tick 56, and he still leads.
- **`regime_state` has sixteen keys:** `loyalty_tests` was added. The other
  recorded files were regenerated; compared with the files before, the only
  difference is that key, empty, in each frame.

## Addition (2026-12-17, A14 step 4): new seeds, pipeline version 3

This replaces what the sections above say on these points.

- **`replay-servitude.json` is seed 397 now**, about 6.0 MB. It does not show
  two lines of the coverage list: `dropped` / `retaliated` /
  `silenced_by_own`, and `loyalty_moved`. It was the best of 16 seeds tried
  through the server. The runtime tests use 328, 164 and 352, each held to
  the two lines it misses; between them they show every line.
- **`replay-two-voices.json` is seed 3 now.** The leader is put out at tick
  16 by the lieutenant for gain, with two members behind him.
- `replay-one-at-the-table.json` is still seed 35, with the same accusations
  at ticks 24 and 52.
- The worlds recorded in these three files run under `pipeline_version` 3.

## Addition (2026-12-17): the crew run for gain, and a court that works

- **`lab/replay/public/replay-for-gain.json`**, loaded with
  `?replay=for-gain`: the kind `daily_life_for_gain`, seed 13, 20 people, no
  households, frames at ticks 0, 48 and 96. Money comes in, some of those who
  paid tell, the court holds whoever asked, and the leader is put out at
  tick 36.
- `replay-two-voices.json` and `replay-one-at-the-table.json` keep their
  seeds and were regenerated: whoever gives a beating there is now tried and
  held, as their assumptions already said.
- Written by `export_for_gain_replay` and compared byte for byte by
  `shipped_for_gain_replay_matches_the_server_export`.

## Addition (2026-12-17): the factions

- **`lab/replay/public/replay-factions.json`**, loaded with
  `?replay=factions`: the kind `daily_life_factions`, seed 11, 27 people, no
  households, frames at ticks 0, 62 and 124, about 5.2 MB.
- **What it shows:** the ring puts its own into an empty seat of the market,
  the court and a firm, wins others over, and takes the rest of the seats by
  force. What it holds leaks to it, follows its relations, gives its work to
  the ring's first, bends a case and does not take the ring's convict. The
  firm is merged into the ring. An outpost of the market breaks away. The
  generator's crew, who may found nothing, form a group within it at tick 24,
  win over the third and take the generator; later the deposed form a group
  of their own.
- **The outpost comes back** (since 2026-12-18). Before, the server's map
  placed the outpost's people at the market, so they left late and did not
  return within the recording. The map now places everybody where the world
  says they live, and the recording is the run the runtime's tests read.
- **Why 124 ticks, two a step:** four ticks of this world can hold more than
  the 256 events one snapshot shows (three reach 258), and one instance may
  ask for 63 steps.
- In its last frame `holds`, `coups`, `breakaways` and `bent` are not empty.
- Written by `export_factions_replay` and compared byte for byte by
  `shipped_factions_replay_matches_the_server_export`.

## Addition (2026-12-18): the map follows the world, and new seeds

This replaces what the sections above say on these points.

- **The server's generated map places each person where the world says they
  live.** Before, it placed everybody but the commander, the deputy and the
  judge at the market, whatever the world's story said. A recording is now
  the run the runtime's tests read for the same seed.
- **`replay-servitude.json` is seed 679 now**, about 6.0 MB. It does not show
  one line of the coverage list: a second membership of a gang.
- **`replay-factions.json`** keeps seed 11 and was regenerated. It shows the
  outpost coming back.
- **No seed shows every line of the servitude world.** Seeds 1 to 3200 were
  searched. The runtime tests use 2523, 679, 352, 328 and 2741, each held to
  the one or two lines it misses. Any two lines show together in one of
  them (user, 2026-12-18).
- The other recordings are unchanged, byte for byte.

