# ADR-0004: unsealed-mode — non-canonical exploratory execution

Status: proposed. Build after the end of the current roadmap (FDE-17 §4 M8,
alpha publication). Depends on ADR-0003 (simul-tick).

## Context

Some uses do not need reproducibility: quick what-if exploration, stress and
throughput experiments, very large populations, and rough parameter scans where
only aggregate trends matter. For these, deterministic ordering costs
throughput.

Determinism cannot be a configuration switch. AGENTS.md requires a synchronous,
deterministic core and forbids configurable invariants. Saves are validated by
replay, causal chains are audited, and tuning changes must be replayable. A
nondeterministic run therefore has to be a clearly separate, **non-canonical**
execution path whose output can never be mistaken for canonical evidence.

## Decision

Provide `unsealed-mode` as a separate runner outside core, for example a
`fde-unsealed` crate or an explicitly named `fde-runtime` module behind a
feature that is off by default.

### How nondeterminism arises (and how it does not)

- The runner reuses the pure simul-tick API: `propose(&World, actor)`, on
  immutable snapshots, computed on many threads.
- Instead of core arbitration, proposals are committed in **arrival
  (completion) order**. Each commit goes through core's existing public, checked,
  atomic World operations. A commit that has become infeasible is rejected with
  core's ordinary typed reason.
- The only nondeterministic element is therefore **which proposal wins**, and in
  what order. Every invariant still holds on every commit: conservation, no
  overdraft, checked arithmetic, typed unknown/unsupported/zero, and history
  preservation.
- Optional runner-only conveniences: wall-clock pacing and bounded or lossy
  diagnostic event retention. These are labeled as such.

### Boundary: what goes into core and what does not

| Concern | Location |
|---|---|
| Any change | **None in fde-core.** Core gains no flag, mode, thread, clock or unsealed concept |
| Pure proposal API and checked commit operations | **fde-core**, already provided by simul-tick and unchanged |
| Threads, completion-order commit, pacing, lossy retention | **unsealed runner** (outside core) |
| Provenance labeling, refusal to load or replay, UI banner | **runtime / CLI / server / UI** |

Core boundary audits (core-only build, dependency audit) must show that
fde-core neither depends on nor references the unsealed runner.

### Sealing and provenance

- Every unsealed artifact carries `provenance: "unsealed"` and a run manifest
  (runner version, thread count, wall-clock window). It has no canonical
  `state_hash`. A diagnostic digest, if shown, is labeled non-canonical.
- The canonical loader, replay, CLI `resume`/`replay` and the server **reject**
  unsealed saves and logs with a typed error. They can never be used as gate
  acceptance evidence, golden tests or tuning baselines.
- **Forbidden in unsealed mode:** projecting effects into real game adapters,
  and producing justice or legal evidence. External effects must come from
  sealed, auditable runs.
- **Promotion is not allowed initially:** an unsealed end state cannot be used
  as the genesis of a sealed epoch. Reconsider only through a later ADR with a
  validated "new epoch from snapshot" provenance record.

### UI and diagnostics

- The server snapshot exposes `determinism: "unsealed"`.
- The lab shows a persistent, distinct banner and disables save/replay
  controls that imply canonicity.
- The profiler adds thread utilization and commit-conflict and rejection rates.
  These remain diagnostics.

## Verification (test-first)

- **Invariant stress:** many concurrent runs with property checks for
  conservation, no overdraft, checked overflow and history integrity after
  every tick.
- **Provenance:** the loader, replay, CLI and server reject unsealed artifacts
  (typed errors).
- **Isolation:** sealed v1/v2 hashes and golden tests are identical whether
  the unsealed runner is compiled or not; the core-only build and boundary
  audit pass.
- **Projection guard:** an adapter projection request from an unsealed run is
  refused.
- **Benchmark:** throughput versus simul-tick at 1, 2 and 8 threads, reported
  with the profiler.

## Consequences

- Fast exploratory runs become available without weakening any canonical
  guarantee.
- Results are not reproducible run to run. Conclusions must be stated as
  aggregates over repeated runs, never as single-trajectory evidence.
- An extra runner adds maintenance. Its value must be confirmed by the
  benchmark against simul-tick before it becomes a supported feature.

## Entry criteria

1. Current roadmap complete through FDE-17 §4 M8 (alpha publication).
2. ADR-0003 simul-tick accepted and implemented (provides the pure proposal
   API).
3. A concrete exploratory use case, with simul-tick benchmarks showing a
   throughput gap worth the separate runner.

## Open questions

- Separate crate or feature-gated runtime module.
- Whether any lossy event retention is acceptable even for diagnostics.
- Future promotion path for unsealed snapshots into sealed epochs.
