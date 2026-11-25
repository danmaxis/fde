# Insolvency shock, history checkpoints, circulation

Authoritative plan for the work the user ordered on 2026-11-25: "Go with option 3, and
do the history checkpoints. Then go for circulation". It continues
`2026-11-24-stage2-regional-prices-settlement.md` (decisions 16–23 there are the user's
answers this plan implements) and respects
`docs/adendo-financiamento-instituicoes-regimes.md` (budget is authorization, not a
wallet; a shortfall never dissolves by itself; a change of ruler forgives no debt;
regimes are compositions of permissions, not magic labels).

Order: Part A (one vertical shock), Part B (history checkpoints), Part C (circulation).
Every slice is test-first, ends with `bash scripts/verify.sh`, a ledger entry in
`docs/progress/stage2-ledger.md` and a Conventional Commit.

## What exists today (measured or read, 2026-11-25)

- No debt, interest, issuance, tax, bankruptcy, regime profile or hire/fire exists in
  code. The closest things: `SupplyContract.arrears` (a period counter), funding
  `Dotation` with a `Deferred` outcome, budget lines.
- Paid work: a `Work` template has payouts; the wage is reserved on the payer at start
  and transferred at completion. A payer that cannot cover the wage makes the action
  infeasible (`over_budget`); nothing is owed.
- The regional money loop is closed: 3,316 credits at population 30. Wallets earn from
  Work and spend on PurchaseFood at the same site account. People work about twice as
  often as they buy, so wallets end with 2,297 credits and the market account with 3:
  the market employer is permanently insolvent. This is the shock Part A is built on.
- Credits are created only by `initialization`, `import` and `production` ledger rows
  and destroyed by `consume`, `settlement`, `loss`. Legal case costs are destroyed, not
  paid to anyone. Justice cases have one subject and no claimant.
- Decision scoring uses the wallet only as a feasibility gate.

## Part A — one vertical shock (option 3)

Acceptance of the whole part (the user's success test): the same market-employer
insolvency, run under two regime tables, gives measurably different, audited outcomes
(who is owed what, who was rescued, employment and satiety over time) and each run
reaches a stable state without manual intervention. Both runs replay to the same hash.

### Slice 12 — obligations ledger (core)

A general, receipted record of who owes whom. It never creates or moves a balance by
itself; only a payment does, as a real ledger transfer.

- **Store:** `obligation_journal` in `World`, empty by default and serialized only when
  used (the pattern of the knowledge and destination stores), so the World schema stays
  12 and every existing save and hash is byte-identical. Module
  `crates/fde-core/src/world/obligations.rs`.
- **Record:** `Obligation { id, terms, debtor_owner, creditor_owner, created_at, status,
  principal_outstanding, interest_outstanding, periods_accrued }` with
  `ObligationTerms { kind, debtor: AccountId, creditor: AccountId, resource, principal,
  due_at, interest: Option<InterestRule>, cause }`. `ObligationKind` =
  `wage | loan | tax | supply | other`: a label for policy and reporting; core treats
  every kind identically.
- **Interest:** `InterestRule { rate_ppm, period_ticks }`, simple (never compounded),
  on outstanding principal, for each whole period elapsed after `due_at`, rounded down
  to the resource's precision, checked arithmetic. Interest is added to the record when
  a command touches it; the read-only view `obligation_owed(id, tick)` shows what is
  owed at any tick. There is no accrual command.
- **Commands** (`ObligationInput { input_id, observed_at, source, proof, command }`,
  retry-safe by `input_id`, each answered by an `ObligationReceipt`). As with
  production, `by` names the acting owner and core checks it owns the account and is
  present (a living person, an undissolved organization); whether that owner's
  governance agreed is host authority, carried in `source` and `proof`:
  - `create { by, terms }`: `by` owns the debtor account. Titles imposed on a debtor by
    an authority (tax, judgment) are a later, versioned extension.
  - `pay { by, obligation, amount }`: `by` owns the debtor account. Transfers
    `min(amount, owed)` to the creditor account, interest before principal. Too little
    available: outcome `short { available }`, nothing moves.
  - `default { by, obligation }`: `by` owns the creditor account; only after `due_at`
    with something owed. The debt stays owed, accruing and payable.
  - `write_off { by, obligation }`: `by` owns the creditor account; what is owed is
    forgiven and the record closes.
- **Status:** `open → settled` (owed reaches zero), `open → defaulted → settled`,
  `open|defaulted → written_off`.
- **Invariants (never configurable):** creating, defaulting or writing off writes no
  ledger row; a payment row is a real transfer claimed by exactly one receipt; owed is
  never negative; `settled` iff nothing is owed; no command acts on a closed record;
  debtor and creditor are different owners; the obligation follows its accounts through
  merger and dissolution (no forgiveness by succession); validation re-derives every
  stored figure from terms and receipts.

### Slice 13 — deferred wage payout (core)

Deferral is declared per payer account, not per template, so it is an employer's
standing position and the action machinery's intents and proofs keep their bytes.

- `World::set_wage_deferral(WageDeferralInput { input_id, observed_at, source, proof, by,
  account, terms: Option<WageDeferral { due_after_ticks, interest }> })`: `by` owns the
  account; `None` withdraws. Records are append-only in the obligation journal.
- When work starts and the payer account cannot cover a payout, a declared deferral
  makes the work feasible anyway: nothing is reserved for that payout and the pending
  action carries `deferred: [{ payout, policy }]`. A payer that can cover the payout
  always pays in cash. Work in progress keeps the terms it started under.
- At settlement each deferred payout moves nothing and creates a `wage` obligation from
  the payer account to the worker's wallet (principal = the payout, due
  `due_after_ticks` later, the declared interest), linked from the settlement receipt
  (`deferred: [{ payout, policy, obligation }]`). Its input id (`action:…`) and source
  (`core.action`) are reserved: a host cannot author one.
- Validation: a deferred payout must cite a deferral declared for its payer when the
  work started; the obligation must be exactly the one those terms produce; every
  action-sourced obligation belongs to exactly one receipt.
- Known limit: validation does not re-prove that the payer was short when the work
  started (a consistent rewrite from cash to debt is not detected by replay of the
  World alone; the runtime's input replay does detect it).

### Slice 14 — issuer (core)

Total credits change only through a receipted act of a declared issuer.

- `World::declare_issuer { organization, account, resource }` (at most one per
  resource; core does not require one).
- `issue { amount, to }` and `retire { amount, from }` as new ledger operations
  (`issue` = Source, `retire` = Sink), each claimed by one `IssuerReceipt` carrying the
  issuer's governance authorization and a declared channel label
  (`rule | discretion | reserve | credit`). Channels and their limits are host policy;
  core checks only authorization, the claim and the arithmetic.

### Slice 15 — regime phase (runtime)

Phase `runtime.regime.v1`, declared and revisable like prices (`SetRegime`), journaled,
hashed, described in configuration metadata.

- **Policy table** (configuration): per employer, ordered measures with limits:
  `shrink_wage { floor_percent }`, `defer_wages { max_owed, due_after_ticks, interest }`,
  `rescue { issuer_channel, max_per_period, max_total }`, `default_and_claim`,
  `wind_up { successor }`. A regime profile is a named table; nothing in the runtime
  branches on the name.
- **Trigger:** each period, an employer whose available funds are below its declared
  payroll need is in distress; the phase applies the first allowed measure whose limits
  hold. A leader trait weight (the office holder's `discipline` / `altruism` /
  `opportunism`, fixed-point) may reorder measures inside a declared band; ties resolve
  by table order. Every choice is an event with the inputs that decided it.
- Each measure is an existing or new receipted core act: `reprice_action`, switching the
  work binding's deferral, `issue` + transfer, obligation `default`, organization
  dissolution to a successor.

### Slice 16 — two regimes, one shock

Laboratory kinds (or one kind with a regime option) differing only in the policy table:
a flexible table (shrink, then defer with interest, then default and claim) and a
resolute one (rescue through the issuer, then shrink). 1,000-tick characterizations of
both, archived, compared on declared measures. UI: the configuration form reads the new
section from metadata; no new browser logic.

## Part B — history checkpoints

Binding constraints found in the inventory (2026-11-25):

- `docs/decisions/0006-v1-freeze-policy.md`: event bytes, hash views and versions are
  frozen; a change needs an explicit versioned contract or migration.
- `docs/decisions/0003-simul-tick.md`: "v1 saves and input logs replay unchanged,
  forever."
- Doc 07 §7: domain events are never discarded; a bounded event history on the server
  with export, and checkpoints on disk, are expected.
- `Runtime::load_json` re-executes from tick 0 and uses the saved state only as an
  oracle, so a checkpoint never becomes a trusted starting state: replay regenerates it.

Therefore a checkpoint **seals and archives** history, it never drops it, and it exists
only under a new, opt-in pipeline version. Pipelines 1 and 2 are untouched.

### Slice 17a — exact per-tick savings (no contract change; done first)

Publishing a tick copied every retained event (`History::as_slice`), and the needs
phase scanned every retained event once per person. Both now read only the tick's own
tail. Regression: runtime cost counter `history_events_copied` is zero in steady state.

### Slice 17b — sealed event segments (runtime, pipeline 3, opt-in)

- `RuntimeConfig.retention: Option<Retention { seal_every_ticks, keep_ticks }>`.
  Declaring it selects pipeline 3.
- At each sealing tick, events older than `keep_ticks` leave the live history as one
  segment. Canonical state keeps `sealed: { events, through_tick, digest }`, where
  `digest = sha256(previous digest ‖ segment bytes)` over the same value-ordered event
  JSON the hash uses today. Event ids stay global and dense.
- The state hash of pipeline 3 covers the digest and the live tail, so hashing is
  bounded by the window. Pipelines 1 and 2 hash exactly as before.
- Sealed segments are handed to the host in the step result (`sealed_segment`) and are
  included in a save's optional `archive`; `replay` regenerates and checks every digest.
  The server keeps the archive beside its event API so paging and cause walks by id
  keep working; a cause older than the window is resolved from the archive.
- Invariants: sealing changes no domain outcome (a pipeline-3 run and a pipeline-2 run
  of the same inputs have identical Worlds and identical event sequences); nothing is
  sealed that a pending cause map still needs to cite without the archive being able
  to answer it; a save whose archive does not match its digest is refused.

### Slice 17c — core history checkpoints (needs its own decision record)

Validation, world clones and the world view grow with the core histories (ledger,
receipts, journals, rule snapshots). Every validator re-derives its facts from row 1,
and the stores already have per-store import boundaries (`*Bootstrap`) that still
require the old rows to be present. Folding those rows into a checked summary changes
what `World::validate` proves and the World schema, so it is written as a decision
record (`docs/decisions/`) with the per-store summary state before any code, after 17b
is measured.

## Part C — circulation (decision 17)

After A and B, in this order, each a separate slice with its own characterization:
wealth-sensitive spending in decision scoring; more priced goods and services; a tax or
fee as an authority-imposed obligation (the extension reserved in slice 12); deposits.
Contracts are written when Part A's measurements are in.
