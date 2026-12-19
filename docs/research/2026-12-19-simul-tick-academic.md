# Simultaneous-move tick: literature survey

Verification marks: **[V]** = bibliographic record or abstract confirmed online in this session; **[M]** = cited from memory, not re-fetched (all are well-known works, but check details before quoting). I read almost no full texts, so content claims rest on abstracts unless stated.

## 1. Synchronous vs asynchronous updating

- **Update scheme changes outcomes (established).** Huberman & Glance reran Nowak & May's spatial prisoner's dilemma asynchronously: the ever-changing synchronous patterns vanished and defection took over. Nowak, Bonhoeffer & May (1994) disputed how general this is.
  - Huberman & Glance (1993), "Evolutionary games and computer simulations", PNAS 90:7716–7718, https://pmc.ncbi.nlm.nih.gov/articles/PMC47213 **[V]**
  - Nowak & May (1992), Nature 359:826–829 **[M]**
- **Cycles are a synchronous artefact.** Stationary states are the same under both schemes, but basins of attraction can differ vastly, and cyclic dynamics occur only under synchronous updating.
  - Schönfisch & de Roos (1999), "Synchronous and asynchronous updating in cellular automata", BioSystems 51(3):123–143, doi:10.1016/S0303-2647(99)00025-8 **[V, abstract]**
- **Ordered asynchronous is a third regime.** Synchronous, random-asynchronous and ordered-asynchronous updating give strongly different dynamics; fixed order is not a neutral default.
  - Cornforth, Green & Newth (2005), "Ordered asynchronous processes in multi-agent systems", Physica D 204:70–82, doi:10.1016/j.physd.2005.04.005 **[V, abstract]**
- **The same holds for individual-based models**, not only cellular automata.
  - Caron-Lormier, Humphry, Bohan, Hawes & Thorbek (2008), "Asynchronous and synchronous updating in individual-based models", Ecological Modelling 212(3):522–527, doi:10.1016/j.ecolmodel.2007.10.049 **[V, abstract]**
- **Activation regime sometimes matters at the aggregate level, sometimes not.** Axtell found uniform and random activation often indistinguishable, but significantly different in certain cases.
  - Axtell (2000), "Effects of interaction topology and activation regime in several multi-agent systems", MABS 2000, LNCS 1979:33–48, https://www.brookings.edu/articles/effects-of-interaction-topology-and-activation-regime-in-several-multi-agent-systems **[V, abstract]**
- **Survey:** Fatès (2014), "A guided tour of asynchronous cellular automata", J. Cellular Automata, arXiv:1406.0792 **[V]**
- **Framework practice.** Random sequential activation is the de facto default; simultaneous is offered as a two-phase option.
  - NetLogo: `ask` runs agents in a fresh random order every time; fixed order requires an explicit list. https://docs.netlogo.org/dict/ask **[V]**
  - Mesa: `RandomActivation` is described as the common default; `SimultaneousActivation` is two-phase `step`/`advance`. https://mesa.readthedocs.io/en/main/apis/time.html **[V]**
  - Repast, MASON, Swarm: not checked.

## 2. Conflict resolution under synchronous update

- **Conflicts are part of the model, not an artefact.** In the floor-field pedestrian model, a friction parameter μ is the probability that all parties to a conflict are denied. The authors argue conflicts are physically meaningful and drive clogging.
  - Kirchner, Nishinari & Schadschneider (2003), "Friction effects and clogging in a cellular automaton model for pedestrian dynamics", Phys. Rev. E 67:056122, arXiv:cond-mat/0209383 **[V, abstract]**
- **FLAME GPU uses iterated bid/resolve rounds.** Competition for an indivisible resource is implemented as iterative parallel agent functions, demonstrated on Sugarscape (space) and stable marriage. FLAME GPU 2 calls sub-models "essential" for resolving resource competition in parallel. This is the same shape as your design.
  - Richmond (2014), "Resolving conflicts between multiple competing agents in parallel simulations", Euro-Par 2014 Workshops, LNCS 8805, doi:10.1007/978-3-319-14325-5_33 **[V, abstract; author list not confirmed]**
  - Richmond et al. (2023), "FLAME GPU 2", Software: Practice and Experience, https://eprints.whiterose.ac.uk/199416/ **[V, snippet]**
  - Yang et al. (2018), an evaluation of conflict-resolution methods for GPU agent simulation, exists; I could not open it **[unverified]**.
- **Deterministic reservations.** Each round, iterates reserve with a priority and then commit if they hold their reservations. The result is the same on any thread count ("internally deterministic"). This is the closest formal precedent for propose/arbitrate/commit.
  - Blelloch, Fineman, Gibbons & Shun (2012), "Internally deterministic parallel algorithms can be fast", PPoPP, https://jshun.csail.mit.edu/determ.pdf **[V paper; venue M]**
- **Parallel discrete-event simulation.** The conservative (Chandy–Misra–Bryant) and optimistic (Time Warp) approaches solve causality across logical processes, not same-timestamp arbitration. Simultaneous events need an explicit deterministic tie-break rule. Not checked for Repast HPC, D-MASON, Pandora or OpenABL.
  - Chandy & Misra (1979), IEEE TSE 5(5); Jefferson (1985), "Virtual Time", TOPLAS 7(3); Fujimoto (2000), *Parallel and Distributed Simulation Systems*, Wiley **[M]**

## 3. Deterministic parallel randomness

- **Counter-based generators** compute output as a function of (key, counter), need no shared state, and pass BigCrush. They are designed for exactly the per-entity, per-step use you describe.
  - Salmon, Moraes, Dror & Shaw (2011), "Parallel random numbers: as easy as 1, 2, 3", SC11, doi:10.1145/2063384.2063405 **[V]**
- **SplitMix has known weaknesses**, mostly in splitting and gammas rather than the 64-bit finalizer.
  - Steele, Lea & Flood (2014), "Fast splittable pseudorandom number generators", OOPSLA, doi:10.1145/2660193.2660195 **[V venue; DOI not confirmed at publisher]**
  - Steele & Vigna (2021), "LXM: better splittable pseudorandom number generators (and almost as fast)", OOPSLA, https://vigna.di.unimi.it/ftp/papers/LXM.pdf **[V]**: the generate arithmetic has detectable weaknesses and the period is only 2^64.
  - O'Neill (2017), "Bugs in SplitMix(es)", https://pcg-random.org/posts/bugs-in-splitmix.html **[V; blog, not peer-reviewed]**: weak gammas, including gamma = 1 after `split`, and a failed 64-bit birthday test.
- **Hash-based splitting** is the principled route for keyed derivation.
  - Claessen & Pałka (2013), "Splittable pseudorandom number generators using cryptographic hashing", Haskell Symposium, pp. 47–58, doi:10.1145/2503778.2503784 **[V]**

## 4. Rationing and allocation rules

- **Agent-based macro models mostly use shuffled sequential matching.** In the Caiani et al. family, the order of agents on each side of a market is reshuffled every period, and each agent then samples a random subset of partners.
  - Extended abstract by Caiani et al. (2014): https://ddd.uab.cat/pub/poncom/2014/128581/ssc14_a2014a107iENG.pdf **[V, snippet]**
  - Caiani et al. (2016), JEDC 69:375–408; Riccetti, Russo & Gallegati (2015), JEIC 10:305–332 **[V bibliographic]**
  - Lengnick (2013), JEBO 86:102–120; Seppecher (2012), Macroeconomic Dynamics 16(S2):284–297; Dosi, Fagiolo & Roventini (2010), JEDC 34(9):1748–1767 **[V bibliographic; their buyer-ordering protocols not checked]**
  - Dawid & Delli Gatti (2018), "Agent-Based Macroeconomics", Handbook of Computational Economics vol. 4, compares protocols across model families **[V existence only]**
  - Delli Gatti et al. (2011), *Macroeconomics from the Bottom-up*, Springer, and Bénassy (1982), *The Economics of Market Disequilibrium* (proportional vs queue rationing; short side rules) **[M]**
- **Apportionment.** Largest-remainder (Hamilton) respects quota but suffers the Alabama and population paradoxes. Divisor methods avoid the paradoxes but can violate quota. No method does both.
  - Balinski & Young (1982), *Fair Representation*, Yale UP **[M]**
- **Indivisibles.**
  - Abdulkadiroğlu & Sönmez (1998), Econometrica 66(3):689–701 **[M]**: random serial dictatorship.
  - Bogomolnaia & Moulin (2001), JET 100:295–328 **[M]**: random priority is strategy-proof but not ordinally efficient ex ante.
  - Gale & Shapley (1962), Amer. Math. Monthly 69:9–15 **[M]**: deferred acceptance gives a stable matching.
  - Abdulkadiroğlu & Sönmez (2003), AER 93(3):729–747 **[M]**: immediate acceptance (the "Boston" mechanism) is neither stable nor strategy-proof.
  - Haeringer & Klijn (2009), "Constrained school choice", JET 144(5):1921–1947 **[V]**: truncated preference lists.
- **Claims problems.** Proportional, constrained equal awards, constrained equal losses and the Talmud rule each have axiomatic characterisations.
  - O'Neill (1982), Math. Social Sciences 2:345–371; Aumann & Maschler (1985), JET 36:195–213; Thomson (2003) survey, Math. Social Sciences 45:249–297 **[M]**

## 5. Determinism engineering

- **Bulk synchronous supersteps** are your tick structure: compute on frozen state, exchange, barrier.
  - Valiant (1990), "A bridging model for parallel computation", CACM 33(8):103–111 **[M]**
- **Pregel** reads messages from superstep S−1 and requires combiners to be commutative and associative, because grouping and order are not guaranteed.
  - Malewicz et al. (2010), SIGMOD, https://research.google/pubs/pregel-a-system-for-large-scale-graph-processing-2/ **[V via secondary summaries]**
- **CRDTs** give the same merge-algebra argument: Shapiro et al. (2011), SSS **[M]**.
- **Games lockstep (not peer-reviewed):** Bettner & Terrano (2001), "1500 Archers on a 28.8"; Fiedler (2014), "Deterministic Lockstep", gafferongames.com **[M]**. The practical lessons are no floats, no iteration over unordered containers, and periodic state hashes to detect desync.

## 6. Provenance

Sources are thin for per-decision explanations.

- Ruscheinski & Uhrmacher (2017), "Provenance in modeling and simulation studies – bridging gaps", WSC, pp. 872–883, https://www.informs-sim.org/wsc17papers/includes/files/065.pdf **[V]**: study-level provenance using W3C PROV.
- Grimm et al. (2006; 2020), the ODD protocol **[M]**: requires the scheduling and update regime to be documented.
- I found no peer-reviewed standard for per-decision arbitration traces.

## What the literature implies for this design

**Established**

1. Fixed ID order is a known bias, and the standard remedy is per-step random order (NetLogo, Mesa, the Caiani family of macro models). Seeded random priority is therefore mainstream. What is not mainstream is combining it with a frozen-state proposal phase: most macro models stay sequential, so later buyers see residual stock.
2. Fully synchronous update produces artefacts of its own, chiefly spurious cycles (Schönfisch & de Roos) and qualitatively different attractors (Huberman & Glance). Expect aggregate results to shift against the current sequential engine; that is a model change, not a refactor.
3. Propose/arbitrate/commit with deterministic priorities is thread-count invariant if arbitration depends only on the proposal set and priorities (Blelloch et al.; Pregel's combiner rule).
4. Largest-remainder is not resource-monotone: one extra unit of stock can lower one claimant's award (the Alabama paradox).

**My inference**

1. **Test for herding and overshoot.** All agents see the same frozen state, so all pick the same cheapest shop or best employer. This gives period-2 flip-flop between targets, and unsold stock coexisting with unmet demand in the same tick. Sequential models avoid this because later agents see residuals. Bounded fallback is your only damper; measure the unmatched-both-sides rate against rounds.
2. **Bounded fallback is immediate acceptance, not deferred acceptance.** Committing round-1 winners before losers retry is the Boston mechanism. What is lost is stability: a loser can find its second choice already held by a lower-priority agent who ranked it first. That priority inversion is hard to explain to a user. Strategy-proofness is irrelevant unless agents learn. Three options:
   - Hold round-1 admissions tentatively and run deferred acceptance to convergence or a cap.
   - With one global priority order, compute the serial-dictatorship outcome via deterministic-reservation rounds, which equals sequential processing in priority order.
   - Accept the inversion and document it.
3. **Match the rule to the resource.**
   - Indivisible single slots (a job, a dwelling): random priority, or host order where the world defines precedence.
   - Divisible homogeneous lots (staples): pro-rata capped at the claim. Largest-remainder keeps every award within one unit of the exact share, at the cost of the monotonicity paradox above. Break remainder ties by the seeded priority, not by ID, or the ID bias returns in the last unit.
   - Subsistence goods: consider constrained equal awards, since proportional rationing favours large claimants.
   - Stable ID order: keep only as a debugging or legacy mode.
4. **RNG construction.** Do not combine (seed, tick, agent, domain) by XOR or addition before one SplitMix finalizer; structured inputs collide (seed ^ tick ^ id is symmetric). Either absorb fields one at a time with a mix between each, or use Philox/Threefry with key = (seed, domain) and counter = (tick, entity, round). Sort on (random key, ID) so key collisions stay deterministic. Include the fallback round and resource ID in the derivation so priorities are not reused across markets. Avoid SplitMix `split` and gammas entirely.
5. **Arguments against the design.**
   - If the only goal is removing ID bias, a seeded shuffled sequential pass is simpler and is what the literature mostly does. The simultaneous design is justified by parallelism and by order-independence as a modelling claim.
   - Simultaneity is itself an assumption. Kirchner et al. and Fatès both treat the update scheme as part of the model, to be documented (ODD) and sensitivity-tested.
6. **Explainability.** Log a trace per arbitration: resource, claimants, rule, priority keys, awards, remainder tie-breaks, round. The literature offers no standard; PROV vocabulary is the nearest.

No files were written or changed.