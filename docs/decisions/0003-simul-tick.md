# ADR-0003: simul-tick — simultaneous-move tick pipeline (pipeline-v2)

Status: proposed. Build after Gate 17 is accepted. Not part of G07/G17 acceptance.

Note (2026-12-19): building started under
[the plan of 2026-12-19](../plans/2026-12-19-simul-tick.md), which holds the
user's answers of that day. Where this ADR disagrees with them, they win: the
pipeline is a named field apart from `pipeline_version`; nothing is frozen,
and sequential output is protected byte for byte instead; arbitration is by
kind of resource by default; fallback is an exact resolver with a ceiling;
a drawn-order mode is added; the regime is in scope.

## Context

Pipeline-v1 (`fde-runtime` `Runtime::step`) evaluates actors one at a time in
stable ID order: actor A decides, admits and reserves, then actor B decides
against the updated World. Consequences:

- **Order bias.** Low-ID actors always reach shared stocks first (the
  laboratory scenario shares one finite shop and employer). Priority is an
  artifact of ID assignment, not a domain rule.
- **No intra-tick parallelism.** Each decision reads the previous actor's
  writes, so actor decisions cannot be computed concurrently without changing
  results (GPT-6.1 Sol parallelism review, 2026-10-28).
- **Measured cost** (engine profiler, 30 people, 40 ticks, release):
  whole_tick 34–36 s; `decisions_and_admissions` 70%, needs 13%,
  validation/hash/diff 9.5%; per-tick cost grows from ~0.6 s to ~1.4 s.
  Most of that cost is algorithmic (repeated full validation, speculative World
  clones, history scans), which are tracked as pipeline-v1 G07 fixes and are a
  **prerequisite** of this ADR, not replaced by it.

FDE-07 §8 sets a single-writer core. FDE-17 ADR-003 allows revisiting serial
execution "only if benchmarks demand concurrency and determinism can be
maintained". simul-tick keeps full determinism and a single writer. It changes
the decision **rule**, not the determinism guarantee.

## Decision

Add a second, versioned tick pipeline, `v2-simul-tick`, beside the unchanged
`v1-sequential`.

### Selection and versioning

- The pipeline is validated, versioned scenario configuration. It is recorded
  in saves, input logs and the canonical hash view. Default remains
  `v1-sequential`. v1 saves and input logs replay unchanged, forever.
- The pipeline is fixed per epoch. Changing it requires `reset` or a new epoch
  and is an audited input. It is never switched mid-epoch, and it is never a UI
  slider. Its parameters (arbitration rule, fallback rounds) are bounded,
  validated, versioned configuration.
- Saves declare their pipeline. A loader rejects a pipeline/version it does not
  support with a typed error; it never replays v1 history under v2 or the
  reverse.

### Tick phases (v2)

1. **Commands**: unchanged from v1. Host-resolved status first, then other
   inputs, applied sequentially in canonical order.
2. **Frozen read state**: freeze tick-N state and ordered inputs. Needs updates
   and proposals read this same immutable state; proposals use pre-update needs.
   Writes are staged for N+1.
3. **Proposals**: every eligible actor computes a `Proposal` against the same
   immutable tick-N snapshot. A proposal contains the selected
   intent, its full ranked candidates/rejections, and explicit **claims**
   (account reservations, provision quantities, counterparty capacity,
   employment slots). Proposals never read another actor's same-tick proposal.
4. **Arbitration**: core resolves conflicting claims with a deterministic,
   versioned rule over the complete proposal set. The result does not depend on
   proposal computation order.
5. **Commit**: admitted proposals are applied with the existing checked,
   atomic World operations in canonical actor order. Rejected-by-arbitration
   actors receive a typed `ContendedLost` reason. An optional bounded fallback
   (default one, maximum two rounds) tries originally ranked fallback candidates,
   without reevaluating against committed same-tick state. Same-tick receipts,
   production and released resources cannot fund another proposal. Authoritative
   invalidations take effect before commit.
6. **Prior activities** and **validation/hash**: unchanged.

### Arbitration rules (core-owned, versioned enum)

- `SeededPriority`: a permutation derived from seed, tick and stable actor ID
  through a documented canonical function. Same inputs give the same
  permutation on any platform.
- `ProRata`: for divisible quantities, checked-integer largest-remainder
  allocation, with remaining ties broken by stable ID. Partial fills are
  admitted only when the action declares that it accepts explicit integer lots.
- `StableIdOrder`: reproduces v1-style priority for comparison experiments.
- `HostPriority`: world-specific precedence (rank, faction, protected
  characters) is **host policy** (per AGENTS.md). The host supplies an already
  ordered priority input; core validates completeness and uniqueness and
  applies it. Core never invents world-specific precedence.

### Boundary: what goes into core and what does not

| Concern | Location |
|---|---|
| `Proposal`/claim types, pure `propose(&World, actor)`, arbitration algorithms, commit, reason codes, pipeline enum, invariants | **fde-core**: synchronous, single-threaded, no new dependencies |
| Purity guarantee: proposal computation takes `&World`, no interior mutability, no global or ID allocation during proposal | **fde-core**, enforced by tests |
| Executing proposals serially or in parallel (`std::thread::scope`, or Rayon if approved), thread count, chunking | **fde-runtime / host**: noncanonical diagnostic configuration |
| Merging proposals by actor ID before arbitration | **fde-runtime**, using a core-provided canonical ordering |
| Host priority input, external authority | **host** |
| Per-stage profiler phases (`proposals`, `arbitration`, `commit`), thread utilization | **fde-runtime / fde-profiler**: outside canonical state |

Invariants are not configurable: conservation, no overdraft, checked
arithmetic, history preservation, unknown ≠ zero, and features are not stocks.
Thread count must never appear in canonical state, events or hashes.

### Explainability

Each actor emits a `proposal` event (snapshot tick, candidates, claims). Each
contested resource emits an `arbitration` event, caused by all competing
proposals and recording the rule, inputs and outcome. Admission and settlement
events are caused by their proposal and the arbitration event, preserving the
causal-chain guarantees of G07.

## Verification (test-first)

- **Thread-count invariance:** state hash, event order and contents are equal
  for 1, 2 and 8 runtime threads.
- **Evaluation-order invariance:** shuffling proposal computation order gives
  identical results.
- **Arbitration properties:** conservation; no overdraft; pro-rata sums equal
  available stock; determinism across platforms; host priority validation
  (missing or duplicate actors are rejected).
- **v1 regression:** existing v1 golden hashes, replays and CLI two-process
  tests are unchanged.
- **Version safety:** a v1 save loaded as v2, or the reverse, fails with a
  typed error.
- **Scarcity fixtures:** contested shop or employer, multi-round fallback,
  partial fills.
- **Fairness experiment:** across many seeds, `SeededPriority` removes the
  low-ID admission advantage measured under v1.
- **Benchmark:** decision-phase scaling at 30, 300 and 3,000 actors, with
  profiler evidence.

## Consequences

- Actors react to other actors' same-tick choices only in the next tick (or in
  an originally ranked fallback candidate). This is a deliberate semantic change from v1.
- v2 gets new golden hashes and a new set of scenario baselines. Experiments
  must state their pipeline.
- Parallel speedup becomes available without weakening determinism, but is
  meaningful mainly at larger populations once the v1 algorithmic fixes land.
- FDE-07 §8 (single-writer core) still holds: commit has one writer.
  FDE-17 ADR-003 is revisited with this benchmark-backed justification.

## Entry criteria

1. Gate 17 accepted.
2. Pipeline-v1 algorithmic prerequisites merged: read-only admission planning
   replaces speculative clones; no per-actor full validation; indexed
   receipt/binding lookups; no full-history clone per tick.
3. Benchmark evidence that intra-tick concurrency or order-bias removal is
   needed at the target population.

## Approved implementation constraints

All four arbitration rules are required; SeededPriority is the default.
ProRata applies only to explicitly declared integer lots, never an inferred
fraction of an indivisible action. Duration-one settlement writes N+1 and
cannot be reused by another proposal at this boundary. Runtime parallelism
uses Rayon outside core; thread count is diagnostic and noncanonical.
The indexed RNG is SplitMix64-v1 with documented domains and test vectors.
Compatibility is frozen after full G07 acceptance, before v2 implementation.
Proposal/arbitration inspection must expose real candidates, claims, losers
and bounded fallback attempts rather than reconstructing explanations in UI.
