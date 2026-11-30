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
