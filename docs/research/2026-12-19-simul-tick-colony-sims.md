# How colony sims handle ticks, claims, determinism and threads — and what it means for a simultaneous-move tick

None of the games I could document uses propose-then-arbitrate; where the claim path was visible it is sequential claim-then-act, first come, first served. The strongest support for your design comes from Factorio (read-only phases parallelise cleanly) and the RimWorld Multiplayer mod (stateless seeding, ID tie-breaks, hash-based divergence tracing).

Source classes: **P** = primary (developer text, official changelog, mod source), **D** = community decompile of game code, **S** = secondary (wiki), **C** = community inference.

Three limits on the evidence:
- rimworldwiki.com blocked automated access, so RimWorld internals rest on a B19/1.0-era decompile (repo last pushed 2018). Version 1.6 may differ.
- I could not reach the Bay 12 forum thread by Putnam on Dwarf Fortress threading; that part comes from release notes and quotes relayed in search summaries.
- I found no usable technical material for Songs of Syx, Prison Architect or Caves of Qud. The Oxygen Not Included and Sims material comes from search summaries only; I did not open the pages.

## 1. Tick structure

**RimWorld**
- `TickManager.DoSingleTick` runs a fixed order: map pre-tick, the normal, rare and long tick lists, world, storyteller, map post-tick, then history and autosave. [D] https://github.com/josh-m/RW-Decompile/blob/master/Verse/TickManager.cs
- Rare and long ticks are 250 and 2,000 ticks. [S] https://rimworldwiki.com/wiki/Time (search summary only)
- `TickList` spreads things over buckets by `GetHashCode() % interval` and runs one bucket per tick. The normal list is a single bucket iterated in list order, with registrations deferred to the next tick. [D] https://github.com/josh-m/RW-Decompile/blob/master/Verse/TickList.cs
- Per-thing staggering is `IsHashIntervalTick`: `(TicksGame + HashCombine(thingIDNumber, const)) % interval == 0`. [D] https://github.com/josh-m/RW-Decompile/blob/master/Verse/Gen.cs
- Version 1.6 added a "variable tick rate": systems "run less often depending on their state", for example off camera. [P] https://docs.google.com/document/d/e/2PACX-1vRCjqVtPQDFGu4POiKTUd_8o3U2Asdhx99SOvcgU66ABdYtk3Cgndd53yJ6BC4tZX530pp_m6lf4Z9P/pub

**Dwarf Fortress**
- Fluids, creature AI, projectiles, buildings and temperature update every tick.
- Seasons and plot checks run every 10 ticks; stockpiles and taverns every 50, staggered.
- Job assignment runs every 100 ticks, with dwarf job applications "staggered from the job check". [S] https://dwarffortresswiki.org/index.php/Time
- The page gives no per-unit action timers and no strict within-tick order. I found no primary source for either.

## 2. Job and resource claiming

**RimWorld**
- `ReservationManager.Reserve` is first come, first served: if `CanReserve` passes, the reservation is appended, otherwise it logs "Could not reserve" and returns false.
- A `playerForced` job overrides this: it takes the reservation and ends the other claimant's job with `InterruptForced`.
- Reservations support `maxPawns`, partial `stackCount` and layers; hostile factions do not respect each other's reservations. [D] https://github.com/josh-m/RW-Decompile/blob/master/Verse.AI/ReservationManager.cs
- `JobGiver_Work` walks work givers in priority order and takes the closest reachable thing passing `HasJobOnThing`, or the best by `GetPriority` for prioritised scanners. [D] https://github.com/josh-m/RW-Decompile/blob/master/RimWorld/JobGiver_Work.cs
- A started job calls `TryMakePreToilReservations`; failure right after start logs "This should have been checked before". [D] https://github.com/josh-m/RW-Decompile/blob/master/Verse.AI/Pawn_JobTracker.cs
- Inference: pawns tick sequentially, so a later pawn sees the reservations of earlier pawns in the same tick. Any order bias is therefore tick-list order, softened because pawns rarely decide on the same tick. I found no developer statement on this bias.
- The 1.6 changelog still lists reservation fixes ("Double reservation on bed", "Bill permanently reserved after canceling job"), so claim leaks are a recurring bug class. [P] changelog above.

**Dwarf Fortress**
- Contention shows up as cancellations. "Item inaccessible" appears when the path is blocked mid-fetch; "Job item lost or destroyed" when the item is no longer on the tile recorded at assignment. The job is then reissued. [S] https://dwarffortresswiki.org/index.php/Item_inaccessible , https://dwarffortresswiki.org/index.php/Job_item_lost_or_destroyed (search summaries; pages not opened)
- I found no primary evidence on how a job is matched to a dwarf, or on an ID-order bias.

## 3. Decision model

**RimWorld**
- A pawn re-decides when it has no job. A "constant think tree" is polled every 30 ticks, hash-staggered, and can interrupt. Jobs with an `expiryInterval` re-check for overrides. [D] Pawn_JobTracker.cs
- No agent decides against a frozen snapshot; each sees all earlier same-tick writes.

**The Sims**
- Objects advertise the needs they satisfy; the Sim scores the options and, by secondary accounts, picks randomly among the top few. [S/C] search summaries of the Forbus and Wright paper https://qrg.northwestern.edu/papers/Files/Programming_Objects_in_The_Sims.pdf (binary PDF, could not be read here) and of https://arxiv.org/pdf/2008.11258
- Random-among-top spreads contention as a side effect; that reading is mine.

## 4. Determinism

**RimWorld vanilla**
- `Rand` is one global generator: a seed plus an iteration counter, hashed with MurmurHash, with a `PushState`/`PopState` stack.
- The code itself says the initial seed "should always be based on the startup time". Vanilla is not replay-deterministic by design. [D] https://github.com/josh-m/RW-Decompile/blob/master/Verse/Rand.cs

**RimWorld Multiplayer mod** [P] https://github.com/rwmt/Multiplayer/blob/master/Source/Client/Patches/Seeds.cs and https://github.com/rwmt/Multiplayer/blob/master/Source/Client/Patches/Determinism.cs
- It wraps non-simulation code in push/pop so it cannot advance the simulation generator.
- It reseeds from stable identity: `HashCombine(map.uniqueID, worldSeed)`, `HashCombine(thingIDNumber, worldSeed)`, and for one interface-callable check `HashCombine(pawnId, TicksGame)`. The source comment explains the last gives a unique result per pawn per tick that stays consistent if called repeatedly.
- It adds `thingIDNumber` tie-breaks to sorts that returned 0.
- It stops interface code from triggering recaches, shuffles and camera-dependent branches.
- Desync detection compares per-map RNG states and locates the first differing stack-trace hash. [P] https://github.com/rwmt/Multiplayer/blob/master/Source/Client/Desyncs/SyncCoordinator.cs
- Its own wiki says most desyncs come from "unsynchronized interface interactions". [P] https://github.com/rwmt/Multiplayer/wiki/Desyncs

**Factorio**
- Deterministic lockstep: only inputs are sent, and every peer simulates every tick identically. [P] https://factorio.com/blog/post/fff-76
- Deep desyncs came from a serialised table iteration order, and from a cached value that was not saved and was recomputed differently on load. [P] https://factorio.com/blog/post/fff-340
- "Heavy mode" saves and loads every tick to flag hidden state. [S] https://wiki.factorio.com/Desynchronization

**Dwarf Fortress**
- Tarn Adams names his generators (Mersenne Twister, later SplitMix64) and seeded world generation. [P] https://stackoverflow.blog/2021/07/28/700000-lines-of-code-20-years-and-one-developer-how-dwarf-fortress-is-built/
- I found no stated stance on play-time determinism.

## 5. Multithreading

**Dwarf Fortress**
- In 2021: "we don't do any of that, aside from the graphical display itself". [P] Stack Overflow interview above.
- Version 50.09 (June 2023) added an experimental option that threads line-of-sight calculations only. [P, relayed] release notes via https://dwarffortresswiki.org/index.php/Version_history
- How its results are kept stable: no evidence found.

**RimWorld**
- Version 1.6: "Rewrote pathfinder to be entirely multithreaded and batched, using Unity's burst technology", plus a threaded glow grid. [P] changelog above.
- The rest of the simulation stays single-threaded. [C] https://devizomb.github.io/Rimworld-Internals/003-parallel-safe-code-en.html (anonymous analysis with inconsistent coverage figures)
- RimThreaded's changelog shows repeated "Fixed Reservation Bug" entries and many thread-safety patches. [P] https://github.com/cseelhoff/RimThreaded

**Factorio**
- Running trains, the electric network and belts in parallel was slower than serial: "it is caused by cache invalidation". [P] https://factorio.com/blog/post/fff-215
- In 2.0, threading the electric networks gained nothing: threads "were waiting for memory". Networks sharing an entity had to share an update group.
- What did work was read-mostly logic: belt readers "do not interfere with each other", and combinators. A synthetic save ran about 14.9× faster; a real one about 9.5%.
- The selector combinator was excluded because it "could no longer use a global random generator". [P] https://factorio.com/blog/post/fff-421
- One bug made results depend on CPU core count and survived from 2017 to 2024. [P] https://factorio.com/blog/post/fff-415

## 6. Performance at scale

- **Dwarf Fortress pathfinding:** A* plus connected-component numbers, so reachability is a lookup before any search. Hierarchical structures "all failed" at its map sizes. [P] Stack Overflow interview.
- **Dwarf Fortress line of sight:** "the slowest part of the game by a wide margin", O(n²), cut off at 26 tiles. Item stack count drives hauling and stockpile cost. [S] https://dwarffortresswiki.org/index.php/Maximizing_framerate
- **Tarn Adams on scheduling:** "all sorts of things can be skipped, delayed, or otherwise scheduled", with cheap flags such as "might contain items" to skip checks. [P] https://www.gamedeveloper.com/programming/how-tarn-adams-upgraded-and-optimized-dwarf-fortress-for-its-official-steam-release
- **RimWorld:** hash-staggered intervals, a region-first closest-thing search (`LocalRegionsToScanFirst`), and the 1.6 variable tick rate. [D/P] above.

## 7. Explainability

- **Dwarf Fortress** announces each cancellation with a stated reason. [S] https://dwarffortresswiki.org/index.php/Announcement
- **RimWorld** logs "Could not reserve X for pawn for job Y" and keeps a per-pawn record of jobs given per tick, with an error above 10 jobs in one tick. [D] ReservationManager.cs, Pawn_JobTracker.cs
- I could not verify the player-facing "reserved by" text or the inspect-tab behaviour.
- **Multiplayer mod** names the first diverging trace on a desync. [P] SyncCoordinator.cs

## Implications for the design described above

**Adopt**
1. **Stateless, identity-keyed randomness.** Derive each draw from (world seed, tick, actor ID, purpose) with no shared generator state. The Multiplayer mod converged on this, and Factorio's global generator blocked a parallel feature.
2. **A total order on every sort,** with stable ID as the final tie-break. The mod had to retrofit this.
3. **Hash-staggered re-decision.** Only actors whose job ended, or whose interval fires, should propose. This shrinks the arbitration set and matches both games.
4. **Reason codes on every rejected claim** (lost to whom, by which rule), modelled on Dwarf Fortress's cancellation reasons.
5. **Per-phase state hashes** (after propose, arbitrate and commit) to locate the first divergence, as the mod's trace hashes do.
6. **A save-and-reload-every-tick test mode** and a forced thread-count matrix in CI. Factorio's two long-lived bugs were unsaved derived state and core-count dependence.
7. **Cheap admissibility lookups before expensive search,** such as component IDs and "might contain" flags.

**Avoid**
1. **Expecting a speedup from threading the write-heavy or memory-bound phases.** Factorio measured none twice. Your read-only propose phase is the case that did work there.
2. **Derived caches that affect outcomes without being saved** or deterministically rebuilt.
3. **Letting non-simulation code** (UI, inspection, profiling) trigger recaches or consume randomness.
4. **Reservation leaks.** Tie every claim to a job and release on every exit path; RimWorld is still fixing these in 1.6.

**What contradicts or strains the design**
- **No precedent.** RimWorld's code is sequential first-come claiming; for Dwarf Fortress I have only the cancel-and-reissue behaviour, not the matching code. Neither shows a frozen-state proposal step. The evidence does not show propose-then-arbitrate failing, only that it is untested in this genre.
- **Herding (my inference).** With sequential claims, a later agent sees the earlier reservation and picks its second choice at once. Against a frozen snapshot, every actor proposes the same best shop, so most lose and need the fallback. A single bounded fallback may leave actors idle for a tick where the sequential design would not. Mitigations are ranked preference lists resolved inside arbitration, or Sims-style choice among the top few.
- **Ordering may be a smaller problem than it looks.** In RimWorld the bias is diluted because few pawns decide on the same tick. If the real complaint is low-ID priority rather than parallelism, a seeded per-tick permutation of the existing sequential loop removes the bias at far lower cost. It does not give thread-count-invariant parallelism.
- **Player override.** RimWorld needs a forced claim that evicts the holder. Host-supplied priority must be able to express pre-emption of an already committed claim, not only ordering among new proposals.