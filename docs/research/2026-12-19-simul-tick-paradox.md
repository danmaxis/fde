# How Paradox games handle ticks, determinism, threading and contention

**Access caveat:** the Paradox forum and wikis block automated fetches. Where marked *(snippet)* I only saw search-engine excerpts of the page, not the full text. The ACCU 2023 slides are image-only and I could not read them.

## 1. Tick structure

- **Victoria 3 (primary, DD #76):** a tick is six hours, with yearly, monthly, weekly, daily and per-tick "tick tasks". Each task has a frequency and dependencies, and a weekly tick also runs all daily and per-tick tasks. The most expensive are employment, pop-need cache and modifier updates. https://www.paradoxinteractive.com/games/victoria-3/news/dev-diary-76-performance
- **EU4 / HoI4 (ex-Paradox tech lead Mathieu Ropert's blog; near-primary):** a sequential `World::Tick()` runs countries, provinces, armies, navies, then AI, each split into a parallel pass and a serial pass. https://mropert.github.io/2025/07/15/making_games_tick_part6
- **Old/new separation, same source:**
  - EU4 used `UpdatePrivateOnly()` (read anything, write only private fields), then `UpdateSelfDontReadOthers()` (publish, no sibling reads), then a serial pass.
  - CK3 generalised this to a parallel `PreUpdate()` that does not mutate visible state, followed by `Update()` to apply.
- **Project Alice (Victoria 2 reimplementation source; secondary):** its tick comments say "calculate complex changes in parallel where we can, but don't actually apply the results… applied only after all triggers have been evaluated", and that changes which may add pops "must be applied sequentially". Monthly work is "spread out over the month". https://github.com/schombert/Project-Alice/blob/main/src/gamestate/system_state.cpp
- **EU5 (secondary press plus *(snippet)* of Tinto Talks 123/132):** it shipped with 12 sub-steps per day and moved to one daily tick in 1.4, worth about 10% speed. The developers say the change was made for legibility, and an opt-in rule later restored finer steps. https://www.pcgamesn.com/europa-universalis-5/time-steps-daily-ticks-controversy

## 2. Determinism

- **Model (primary, *(snippet)*; CK3 "Anatomy of a Game: Changing the Gamestate"):** only commands cross the network, and each client simulates everything else itself. The UI is read-only by enforcement. https://forum.paradoxplaza.com/forum/threads/anatomy-of-a-game-changing-the-gamestate.1483669/
- **Out-of-sync detection:**
  - A HoI4 desync log shows the checksum dump comparing `RANDOM_COUNT` and `RANDOM_SEED` between host and client (community log on Steam). This implies a global seeded generator with a draw counter.
  - HoI4's "Tech bugaloo II" diary (primary, *(snippet)*) says a desync starts in a small, rarely checked datum and cascades, so the first divergence is nearly unrecoverable by detection time. Their fix was sampling more systems more often. https://forum.paradoxplaza.com/forum/developer-diary/hoi4-dev-diary-tech-bugaloo-ii-dragonslaying.1188942/
- **Project Alice random numbers (source, verified):** it uses stateless Philox4x32, with key `{game_seed, const}` and counter `{current_date, caller_value}`. There is no mutable generator state, so draws are independent of call order and thread. https://github.com/schombert/Project-Alice/blob/main/src/common_types/prng.cpp
- **Fixed-point:** I found no primary evidence. A save-format write-up notes decimals at thousandths or ten-thousandths precision, which is consistent with fixed-point but not proof. https://pdx.tools/blog/a-tour-of-pds-clausewitz-syntax/

## 3. Multithreading

- **Stellaris DD #181 (primary, read via a mirror):** it names two problems.
  - *Sequencing:* two pops read a stockpile of 100 and add 12 and 3, and one write is lost. The fix is that each pop stores its own output and totals are combined afterwards.
  - *Ordering:* combat actions processed in a different order on server and client cause an out-of-sync. The fix is to record damage first and apply effects in a separate phase.
  - It also states that retrofitting threading is far harder than designing for it.
  - https://devtrackers.gg/stellaris/p/25864744-stellaris-dev-diary-181-threading-and-loading-times
- **Victoria 3 DD #76 (primary):** the employment update is a parallel pre-step, then a sorting step, then a serial part.
  - The sort exists "to avoid issues with parallel execution order causing out of syncs".
  - The serial part exists because creating or destroying pops and running script are global operations.
  - Modifier nodes are recalculated in batches where "each batch only depends on previous batches".
  - Country sizes differ by more than 100×, so tasks carry a cost heuristic for load balancing.
- **CK3 (primary, *(snippet)*; DD #36 and Anatomy):** the AI may not change gamestate and only emits commands; this evaluation/execution split is called "a cornerstone of CK3's threading". Anything needing locks runs last. https://forum.paradoxplaza.com/forum/developer-diary/ck3-dev-diary-36-gotta-go-fast.1408620/
- **Pitfall (Ropert, part 7):** Victoria 3's task graph declared logical dependencies, not data access, and proved "unreliable for data races". The game fell back to parallel loops inside one task at a time. He proposes declared read/write sets per task. https://mropert.github.io/2025/10/06/making_games_tick_part7
- **Pitfall (Ropert, part 5):** lazy mutable caches force synchronisation, so he prefers explicit recompute tasks over a frozen state. https://mropert.github.io/2025/06/17/making_games_tick_part5

## 4. Contention and markets

- **Victoria 2:** purchasing runs "for each nation in order of their rank (rank 1 goes first)", domestic supply first, then sphere leader, then world.
  - Factories are processed in an order that is "constant but otherwise opaque", and pops buy richest strata first.
  - Source: Project Alice rules document (secondary reverse-engineering). https://github.com/schombert/Project-Alice/blob/main/docs/rules.md
  - The Victoria 2 wiki *(snippet)* agrees on rank order. Softpedia and the Game Developer article say "prestige". Treat this as rank, of which prestige is a component (my reading).
- **Acknowledged order bias:** the Game Developer deep dive on Victoria 3 says Victoria 2's ordering caused lock-outs and distribution problems, frequent in the endgame. Victoria 3 DD #9 *(snippet)* calls the buying order "extremely restrictive and technically challenging". https://www.gamedeveloper.com/design/deep-dive-modeling-the-global-economy-in-victoria-3
- **Victoria 3's answer was to remove contention.** There are no stockpiles, and "more quantities of a good can be bought than are actually sold", so "we don't have a distribution problem". Buy and sell orders set the price, and shortage shows up as price and profitability, with output penalties only in severe input shortage. The slate is wiped each tick except money.
- **Stellaris (primary DD #125, *(snippet)*):** a resource cannot run out; each purchase raises the price, and there is a market fee. Again there is no rationing.
- **EU5 (primary Tinto Talks, *(snippet)*):** scarce supply is "distributed by the trade advantage that each country has". Locations far from the market centre go without first, and merchant power orders exports. This is a deterministic, design-visible priority.
- **EU4 trade (community guides):** nodes resolve in a fixed topological order. There is no buyer contention.
- I found no Paradox example of seeded-random arbitration for goods.

## 5. Decision timing

- **Documented:** CK3 AI evaluates in parallel against read-only state and queues commands, which are executed serially.
- **Inference:** actors therefore do not see same-tick decisions, and conflicts are resolved by command execution order. I found no statement of what defines that order.
- I found no evidence on simultaneous diplomatic offers or army arrival ties.

## 6. Performance

- **Victoria 3:** employment cost tracks the number of pop objects, not population. Late-game "tiny pops" were the cause, and the fix was more aggressive merging, alongside dirty-flag modifier recalculation and cached values refreshed on a schedule.
- **Stellaris DD #149/#170 *(snippet)*:** pops and jobs dominate CPU. They reworked how often pops check ethics and factions, with an estimated 15–30% late-game gain.
- **EU5 1.4 *(snippet)*:** about 400 commits aimed at ticks 40–50% faster, including a parallel daily pop recalculation.

## 7. Explainability and tooling

- **Victoria 3:** a `TickTask.Graph` console command, Optick captures, and nightly tick-timing runs (primary). A performance dashboard for slow events is mentioned in DD #142 *(snippet)*.
- **Out-of-sync tooling:** per-system checksum dumps, `oos` folder reports from host and client (Stellaris *(snippet)*), and `oos_dump`, `force_oos` and `print_randomlog` in EU5 (unverified third-party list).
- I found no player-facing or developer tool that explains why a buyer lost an allocation. Victoria 3 avoids the question, and Victoria 2's answer is simply rank.

## Implications for the design described above

**Adopt**

1. **Propose, sort, then single-writer commit** is exactly Victoria 3's employment shape and CK3's PreUpdate/Update. Sort proposals by a canonical key before arbitration, and never rely on collection order from the parallel phase.
2. **Counter-based random numbers** keyed by (seed, tick, entity ID, purpose), as in Project Alice. This gives thread-count invariance for free and beats Paradox's global seed-plus-counter.
3. **Per-subsystem state hashes every tick**, plus a deterministic random-draw log, so the first divergence is localised. This is HoI4's lesson.
4. **Declared read/write sets per phase**, enforced by the type system; Rust's borrow rules over a frozen snapshot do this.
5. **Structural changes in the serial phase only**: creating, destroying or merging entities.
6. **Explicit scheduled recompute of derived values**, with dirty-flag batches ordered by dependency.
7. **A recorded arbitration ledger** (claim, rule applied, rank or share, admitted amount). Paradox lacks this, so it is a gap you can fill.

**Avoid**

1. **Fixed prestige or ID priority as the default.** Victoria 2 shows it produces systematic lock-out that the developers later designed away.
2. **Logical-only task dependencies and lazy mutable caches.**
3. **Load-balancing heuristics that can influence results.** They may only affect scheduling.
4. **Retrofitting threading later.**

**Tensions with the proposal**

1. Paradox's modern answer to scarcity is mostly to not arbitrate: prices absorb the imbalance in Victoria 3 and Stellaris. That is incompatible with your "features are not stocks / known zero" stock discipline, so you genuinely need arbitration. Expect it to be the costly, bug-prone part.
2. Where they do ration (Victoria 2, EU5), they use a deterministic, world-meaningful priority, not seeded randomness. This supports keeping host-supplied priority as the primary rule, with pro-rata for ties, and seeded order as a last resort because it is harder to explain.
3. I found no precedent for a bounded fallback round. My inference is that each fallback round must itself be simultaneous against the committed residual; otherwise ID-order bias returns.