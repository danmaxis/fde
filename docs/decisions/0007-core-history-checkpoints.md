# ADR-0007 — Core history checkpoints

Status: approved by the user on 2026-11-30 (option A, with the answers recorded under
"Decisions" below). Proposed on 2026-11-25.

## Problem

Every core command is a transaction: clone the World, apply, validate the whole
candidate, publish. Validation re-derives each store's facts from its first row, so the
cost of one command grows with everything the World has ever recorded.

Measured on `daily_life_regional`, population 30, seed 1517 (release build):

| | value |
|---|---|
| mean tick near tick 240 | about 258 ms |
| 240 ticks | 40.7 s (32.0 s with event retention, slice 17b) |
| 1,000 ticks | about 915 s, so the average tick is 3.5 times the tick at 240 |
| World in the 240-tick save | 5.5 MB: receipts 2.2 MB, economy (ledger) 1.4 MB, people 0.8 MB, service store 0.7 MB |

Event retention (slice 17b) bounds the runtime's event history. What still grows is
inside the World: the ledger, action and settlement receipts, service usage, and the
journals of production, contracts, logistics, obligations and the issuer.

## Constraints

- ADR-0003: v1 saves and input logs replay unchanged, forever.
- ADR-0006: hash views, payloads and versions change only through an explicit versioned
  contract or migration.
- Doc 07: domain history is never discarded.
- `Runtime::load_json` replays from tick 0 and uses the saved state only as an oracle.
- AGENTS.md: invariants are never configurable; unknown, stale and zero stay distinct.

## Options

**A. Checked summaries (recommended).** At a declared checkpoint each store folds its
rows older than the boundary into a small summary that is itself validated state, and
the folded rows leave the World as an archived segment with a digest chained like the
event segments. Per store the summary holds exactly what later validation needs from
the past:

- ledger: per account and resource the available and reserved balances at the boundary,
  the last ledger id, and the ownership sequence in force;
- receipts and journals: the last sequence, the set of input ids still inside the
  retry window, and the open items (pending actions, open obligations, undelivered
  shipments, unsettled contract periods);
- issuer: the declared issuers and totals issued and retired.

Validation then proves: the summary is internally consistent, every row after the
boundary follows from it, and the stored digest matches the archive when one is
supplied. It no longer re-proves the rows before the boundary on every command; that
proof was made when the checkpoint was taken and is repeated by any full replay.

Consequences: World schema 13, opt-in by declared configuration, pipelines and saves
without it byte-identical. A retried input older than the retry window is refused as
`ConflictingInput` instead of answered from the stored receipt; the window is a
declared, validated bound. The existing per-store import boundaries (`*Bootstrap`) are
the starting point but today still require the old rows to be present.

**B. Share and scope, no schema change.** Make the append-only histories structurally
shared so a clone is cheap, and validate per command only the stores it touched, with
the full validation kept once per tick. Faster to build and changes no bytes, but a
command's own publication would no longer be backed by a full proof, and cost still
grows with history once per tick. Earlier measurement put the gain at 70 ms per tick
or less at tick 240.

**C. Leave as is.** Runs stay bounded by `max_ticks` and by patience: about 15 minutes
per 1,000 ticks at population 30, growing quadratically.

## Recommendation

Option A, one store at a time behind one declared `checkpoint` configuration, in this
order: ledger, action and settlement receipts, service usage, then the journals. Each
store ships with an equivalence test (a checkpointed run and a plain run publish the
same Worlds outside the folded rows and the same events) and a forgery test of its
summary.

## Decisions (user, 2026-11-30)

1. **Approach:** option A, checked summaries.
2. **Retry window:** the same window as event retention. A resent input older than it
   is refused as a conflict instead of answered from its receipt.
3. **Archive on load:** optional, and checked against the stored digests when supplied.
   Loading replays the input log from tick 0 and regenerates everything.

## Implementation finding (coordinator, 2026-11-30)

The recommended order "ledger first, then one store at a time" cannot be built as
written. Eighteen core modules prove their own receipts by replaying ledger rows
(contracts, logistics, production, offers, finance, cases, obligations, issuer, actions
and others), so folding the ledger alone would leave every one of them unable to
validate, and folding a journal alone would leave ledger rows nothing explains.

The stores therefore fold together at one common boundary (a tick and the last ledger id
at that tick): each store keeps a summary of what it needs from before the boundary and
all validators start from it. The decisions above are unchanged. The work is still
delivered store by store, but behind one switch that only turns on once every store that
reads the ledger has its summary; until then the checkpoint cannot be declared.

## As built (2026-12-01)

Core (`crates/fde-core/src/world/checkpoint.rs`): `World::checkpoint(through)` folds
every row at or before one past tick out of the ledger, the action receipts (with each
person's committed intents and finished activity history), the service events and the
production, obligation and issuer receipts, and returns the rows as a `HistorySegment`.
A World that took a checkpoint is schema 13; one that never did serializes as before.

Differences from the text above, each a refinement and none a change of decision:

- **The switch is the state, not a list.** "Only turns on once every store has its
  summary" is enforced per World: the checkpoint is refused (`ConfigurationLocked`,
  nothing changed) while a store without a summary holds history. Those stores are
  offers, capacity, funding and budgets, case costs, splits, the
  lifecycle journal, operation and travel receipts that name ledger rows, and a
  shipment whose tariff is proven by a ledger row. Of the laboratory kinds only `fde15`
  holds such history; it runs unfolded. A World that folded and later gains such
  history stays valid and stops folding.
- **The digest is the runtime's.** Core does no hashing. The runtime chains
  `fold_digest` over the segments, keeps the chain's end in canonical state
  (`canonical.folded`) and covers it with the state hash, as it does for sealed events.
- **What each summary holds.** Ledger: per account and resource the total and available
  balance, the last ledger id and tick, and the row count. Actions: the receipt count,
  the last transaction and each actor's last settlement. People: the folded counts.
  Services: the stays in progress at the boundary. Production: where the replay
  resumes and every recipe known at the boundary. Obligations: where the replay
  resumes, the debts still owed as they stood at the boundary, and the wage-allowance
  use whose receipts were folded. Issuers: who issues what.
- **Input ids are not kept.** A resend observed at or before the boundary is refused as
  `ConflictingInput` by its tick, so no set of ids is stored (production, obligations,
  issuers).
- **Not folded:** `service_store.tick_use` (it is not append-only), `institutions.history`
  (production markers index into it), the obligation records and the wage allowance and
  deferral records. They still grow, slowly.
- **Published paths.** A folded store is an array that lost its oldest rows; event
  effects and tick changes still name a row by its position in the whole history, so a
  folding run publishes exactly what an unfolded run publishes.
- **Opt-in.** `Retention.fold_world` in the runtime, declared by `fde-cli run
  --world-archive <file>` and `fde-server --world-archive-dir <directory>`: folding is
  declared by naming where the folded rows go. The retry window is `keep_ticks`.
- **Archive on load.** Loading replays the input log and regenerates every fold.
  `fde-cli verify-archive --world-archive <file> [--snapshot <save>]` checks a file of
  folded segments against its own chain and, when given, the snapshot's digest.

- **Contracts and cargo (slice 17d, 2026-12-01).** The contract journal and the
  logistics store need no new summary type: their validators already start from an
  imported baseline. A checkpoint replays the receipts at or before the boundary (both
  stores in the one walk that validates them), makes the state reached the new
  baseline — contracts and their holds, the contract-event position, shipments, trust,
  exposures, the last shipment event — and takes the receipts out. Each store keeps a
  folded count so sequences stay dense, and the logistics store the history position of
  the last folded phase marker. The segment carries the receipts and the baselines they
  were replayed from, so putting it back restores the World that never folded. A
  baseline is state, as the imported one always was: what is checked is that it and the
  kept receipts give exactly the present economy. Contract events, shipment events and
  shipments themselves are not folded. A World holding a shipment with a paid tariff
  still refuses, as does one whose baseline would hold a reservation no contract
  answers for.

Measured on `daily_life_regional`, population 30, seed 1517, release build, event
retention 8/16 in both runs: see the ledger entry for slice 17c.
