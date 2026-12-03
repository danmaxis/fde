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

A world needs no issuer. Once one is declared for a resource, new units of it enter the
world only through that issuer's receipted acts.

- `World::apply_issuer(IssuerInput { input_id, observed_at, source, proof, by, command })`
  with `declare { account, resource }` (once per resource, `by` an undissolved
  organization that owns the account), `issue { resource, amount, channel }` (one
  `import` source row with cause `issue` on the issuer account) and
  `retire { resource, amount, channel }` (one `consume` sink row from it). `channel`
  (`rule | discretion | reserve | credit`) is recorded, never interpreted: which channels
  exist and their limits are host policy.
- Store `issuer_journal`, empty by default and serialized only when used.
- Invariants: each issue or retirement is exactly one ledger row claimed by one receipt;
  after a declaration, any other `import` of that resource is refused (a host injection
  of an issued resource fails validation); issued units circulate by ordinary transfers.
- Not covered: retirement is the issuer's choice, so other sinks of the resource (case
  costs, consumption) remain as they were.

### Slice 15 — regime phase (runtime)

Phase `runtime.regime.v1`, after prices and before decisions, every `period_ticks`.
Declared in the scenario configuration (pipeline 2), journaled and hashed only when
declared.

- **Configuration** `RegimeConfig { version, period_ticks, employers }`, each
  `Employer { id, account, resource, payroll_per_period, leader: Option<PersonId>,
  measures }`. A regime is nothing but this table; the runtime never branches on a name.
- **Measures**, tried in table order while the employer is in distress (its available
  funds are below `payroll_per_period`); the first that applies ends the period's turn:
  - `rescue { issuer, channel, max_per_period, max_total }`: the issuer account (same
    site as the employer account) issues `min(shortfall, max_per_period, what is left of
    max_total)` and transfers it to the employer.
  - `defer_wages { max_owed, due_after_ticks, interest }`: while the employer's open
    wage debt is below `max_owed`, its wage deferral is declared on these terms; at the
    ceiling the deferral is withdrawn and the next measure is tried.
  - Each measure may carry `leader_gate { trait, at_least | at_most }`: it applies only
    while the employer's leader has that trait in range. An employer without a living
    leader fails every gate.
- **Recovery:** an employer that is not in distress withdraws its deferral and pays its
  open wage debts, oldest first, with what it holds above `payroll_per_period`.
- **Journal:** per employer, the total rescued so far. **Events:** `regime_rescue`,
  `regime_deferral` (declared / withdrawn), `regime_repayment`, `regime_blocked`
  (distress and no measure applied), each with the figures that decided it.
- **15b (after the acceptance run):** `SetRegime` revision command, configuration
  metadata section and server snapshot, so the form can edit the table.
- Later measures (shrinking positions, default and claim through justice, winding up to
  a successor) need employment state and a claimant in justice; they are not in this
  slice.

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

### Slice 17b — sealed event segments (runtime, declared, opt-in)

As built (2026-11-25). Retention is a declared pipeline 2 feature like the planner,
prices and regime: nothing changes for a run that does not declare it, so no third
pipeline version was needed.

- `RuntimeConfig.retention: Option<Retention { seal_every_ticks, keep_ticks }>`.
- At each sealing tick, events with `tick <= now - keep_ticks` leave the retained
  history as one `SealedSegment { first_event, events, through_tick, digest }` returned
  in that tick's `StepResult.sealed`. Canonical state keeps
  `sealed: { events, through_tick, digest }`; `seal_digest(previous, events)` is SHA-256
  over the previous digest and the segment's events in the value-ordered JSON the state
  hash uses. Event ids stay global and dense; `max_events` counts sealed events too.
- The state hash covers the digest and the retained window. A save holds only the
  window; loading replays from tick 0 and regenerates every digest.
- `Runtime::causes` answers within the window and stops at sealed ancestors, which the
  host's archive answers by id.
- Invariant, tested: a run with retention and a run without have identical Worlds and
  publish identical events; archive plus window is the whole history.
- Measured (regional, population 30, 240 ticks, seal every 8, keep 16): 40.7 s to
  32.0 s; save 22.1 MB to 6.3 MB; 1,456 events retained, 20,384 archived.
- Hosts (2026-11-30): the CLI and the server declare retention and keep an archive
  (worker round, ledger). The server archive is bounded by slice 17d.

### Slice 17d — bounded host archive (user decision, 2026-11-30)

The server's archive of sealed segments grew without limit in memory (about 78 KB per
tick at population 30). User decision: spill to disk with an in-memory index, a byte
budget that drops the oldest first, and one set of files per epoch.

- `--archive-dir`: part files `epoch-NNNNNN-part-NNNNNN.jsonl`, each one header line
  (first event, digest it chains from) and then the CLI's segment lines. Memory holds an
  index only. Existing files are never written; a restart continues at the next epoch.
- `--max-archive-bytes` (default 1 GiB): counts every part file in the directory. Over
  it, earlier epochs go first, then the oldest parts of the current one. The archive
  records what it dropped (`events`, `through_tick`, chain digest).
- Routes: pages start at the oldest held event; a dropped id answers
  `410 EVENT_NO_LONGER_HELD`, distinct from `404`; a walk citing a dropped event is
  `truncated`; both answers carry an `archive` member.
- `fde-cli verify-archive` reads part files: a first part from event 0, a later part
  from its stated anchor, joined parts as one chain.
- Doc 07 §7 ("domain events are never discarded; a bounded event history on the server
  with export") is kept in this sense: the canonical state keeps the chain digest, and
  a replay from the input log regenerates every event. What the budget drops is the
  host's copy. A host that must keep every copy sets a budget above the run's size or
  copies finished parts elsewhere; there is no hook for that yet.
- Not built: pinning a range against the budget; compression; writing the unsealed
  window to the finished epoch's files on a reset; the UI does not read the `archive`
  member (it shows the server's error text for a dropped event).

### Slice 17c — core history checkpoints (ADR-0007, approved 2026-11-30)

`docs/decisions/0007-core-history-checkpoints.md` is the contract: checked per-store
summaries with a digest-chained archive, opt-in, World schema 13; retry window equal to
the event window; archive optional on load and checked when supplied. Built one store at
a time (ledger, action and settlement receipts, service usage, journals), each with an
equivalence test and a summary forgery test.

Finding 2026-11-30 (recorded in the ADR): eighteen core modules replay ledger rows to
prove their receipts, so the stores fold together at one common boundary.

Built 2026-12-01 (ADR-0007 "As built"; ledger, slice 17c):

- **Core:** `World::checkpoint(through)` folds the ledger, action receipts with each
  person's intents and finished activity, service events, and production, obligation
  and issuer receipts at one tick boundary, and returns the rows. Each store keeps a
  checked summary its validator resumes from. World schema 13 from the first checkpoint
  on; a World that never took one is byte-identical to before.
- **Refusals:** a checkpoint at or after the present, or not later than the last one;
  a World holding history of a store without a summary (`ConfigurationLocked`, nothing
  changed); a resend observed at or before the boundary (`ConflictingInput`).
- **Runtime:** `Retention.fold_world` folds at the sealing cadence through
  `tick - keep_ticks`, returns `StepResult.folded` with a chained digest, and keeps the
  chain's end in canonical state under the state hash. Published events and changes are
  those of an unfolded run. Ledger rows a bounded employer has not yet counted stay
  until its next turn. A World that cannot fold is left whole and the run goes on.
- **Hosts:** `fde-cli run --world-archive <file>` and `fde-cli verify-archive
  --world-archive <file> [--snapshot <save>]`; `fde-server --world-archive-dir
  <directory>` with `--max-world-archive-bytes`. Folding is declared by naming where the
  folded rows go.
- **Slice 17d (2026-12-01):** contracts and cargo fold too. Their baselines move to the
  boundary and the segment carries the receipts with the baselines they started from.
  Regional runs no longer stop folding when the planner signs its first contracts.
- **Not built:** summaries for offers, capacity, budgets, case costs, splits and
  lifecycle (a World with that history, such as `fde15`, runs unfolded); folding with a
  paid shipment tariff; folding contract events, shipment events and shipments; folding `service_store.tick_use`, `institutions.history`, the obligation
  records and the allowance and deferral records; a `resume` that continues a world
  archive (it is refused); a server route or UI for the world archive; joining an
  archive back into a World for a full offline audit.

## Part C — circulation (decision 17)

Built and measured (ledger, slices 18 and 19): a declared wealth rule in decision
scoring and a fee on facility services. Both work; neither restores circulation,
because an employer buys all the work people choose to do while it has funds.

### Slice 20 — employer work bound (user decisions, 2026-11-30)

- **Bound: positions and revenue.** Per employer and period, a declared number of paid
  positions is the ceiling, and a wage budget of the previous period's revenue plus a
  declared reserve draw decides how many of them are paid.
- **Over the limit: the regime table decides.** Each employer's bound declares whether
  work beyond it is refused (no vacancy this period) or done with the wage deferred as
  a debt.
- **Who sets it: the regime table, revisable.** Declared per employer in the regime
  table and changed only by an audited, replayable revision command (which also
  delivers slice 15b).
- **Core:** a receipted wage allowance per payer account (an amount and a number of
  payouts the account may still commit). Core enforces that paid work started after the
  declaration stays within it; how the allowance is computed is host policy.

Built 2026-11-30 (ledger, slices 20a and 20b). Measured over 1,000 ticks: wage debts
are repaid for the first time (flexible table) and the residents' share of the money
levels off (refusing table), but work contracts through the run because wages follow
sales and sales follow wages. Open question for the user: what should hold activity up
(a wage floor from reserves, authority spending, or the tax and deposit flows below).

### Slice 21 — tax on wages (user decisions, 2026-12-01)

- **Base: wages received.** Each regime period a resident owes a declared share of the
  cash the table's employers paid them since the last turn.
- **Spending: the regime table decides.** The table declares one rule from a fixed
  menu: `hold`, `wage_subsidy` (to the table's employers by payroll need; a bounded
  employer counts it as revenue of the period) or `resident_transfer` (equal parts to
  the living residents). Revisable only by the audited regime revision command.
- **Unpaid: debt with interest.** What a resident cannot pay stays a tax debt in the
  obligations ledger on the declared terms and is paid first, oldest first.
- **Deposits: after the tax is measured.**

Built 2026-12-01 (ledger, slice 21):

- **Core:** `ObligationCommand::Impose { by, terms }` — the extension reserved in
  slice 12. The creditor binds the debtor, only to a `tax`, and only when `by` owns
  both the creditor account and the declared issuer account of the resource. After
  that it is an ordinary debt (interest, payment, default, write-off, checkpoint).
- **Sites.** Accounts at different sites cannot pay each other, so the authority
  collects and spends site by site. The creditor is the issuer account or another
  account of the same owner; the tax rule names these accounts as `offices`, one per
  site. Wages paid at a site without an office are not taxed.
- **Runtime:** `RegimeConfig.tax` (`TaxRule { resource, offices, rate_ppm,
  due_after_ticks, interest, spending }`), run at each regime period before the
  employers' turns. One `regime_tax` event per turn with the totals and a line per
  office. A newly declared tax reads the wages of its own period only.
- **Not built:** a laboratory kind or UI control that declares a tax (it is declared in
  the scenario's table or by a regime revision); an office at the generator site of
  the circulation worlds; default, legal recovery or write-off of tax debts by policy;
  taxing anything but cash wages from the table's employers.

### Slice 22 — hiring queue and the exit gate (user order, 2026-12-01)

The user asked for an outside plan to close the phase (GPT Astra through codex,
read-only; answer in `docs/handoffs/2026-12-01-astra-phase-exit-consultation.md`) and
then ordered it followed. Its sequence: trace before policy, change one demonstrated
constraint, gate the candidate, stop at the first failed gate.

- **Trace (no source change).** Per regime turn of the market employer: the allowance
  and its use, the wage and food price, who was paid, and why the others were not. Cash
  work is counted from settlement receipts, so a repaid wage debt is not a wage.
- **Finding.** The allowance amount is exhausted at every turn (never the positions) and
  work is admitted in ascending person id, so the same workers are hired each period.
  Food is never unavailable, only unaffordable.
- **Mechanism: a declared hiring order.** `WorkBound.vacancies`: `stable_order`
  (default, omitted from saves) or `longest_waiting`. With the latter the runtime asks
  the employer's workers after the one it hired last first, then the rest; each part is
  still admitted by core in ascending id against the earlier actors' real writes. The
  place in the queue is canonical state (`regime_queue`, omitted while empty). Core is
  unchanged; no schema or pipeline version changes.
- **Exit gate** (proposed by the consultation, adopted): population 30, seeds 1517,
  1518 and 1519, 2,000 ticks. *Held-up activity:* in the unshocked run and both shocked
  runs, each of the last four 250-tick windows has at least 80% of the market cash jobs
  of the same seed's unchanged run in ticks 251-500; the last window has at least 90% of
  the fifth's cash jobs and food purchases; the share of resident-ticks at zero satiety
  does not rise; the input log replays to the same hash. *Recovered shock:* the market
  employer loses all its cash at tick 100 under both tables; distress is observed; after
  tick 1,000 it is never rescued or blocked, never holds less than its declared payroll
  at a regime turn, and has no wage debt past due; debt incurred was repaid in part.
- **Result:** ledger, slice 22. The activity gate passes on all three seeds and the
  resolute table recovers; the flexible table fails three recovery conditions.

### Slice 23 — retained earnings (user decision, 2026-12-02)

The flexible table failed the recovery gate because a bounded employer pays out all its
revenue as the next period's wages and so never holds its payroll again. The user chose
to let it keep part of its revenue and to rerun the gate.

- **Mechanism: a declared retained share.** `WorkBound.retained_share_ppm` (0 to
  1,000,000; default 0, omitted from saves). At a regime turn, while the employer holds
  less than its payroll and its open wage debt together, that share of the period's
  revenue (rounded down to what the resource can express) is left out of the wage
  allowance. The money stays in the employer's account; nothing is created or moved. The
  existing repayment rule then pays wage debts, oldest first, from what is held above
  the payroll. The allowance event reports `retained` when a share is declared.
- **Probe (flexible table alone, seed 1517, 25% kept): refuted on its own.** The debt
  was recreated as fast as it was repaid: the deferral was declared again 47 times, the
  open debt stayed between 109 and 184 credits, the payroll was not held and cash jobs
  fell to about 550 per window. A bound that owes work beyond its limit takes on new
  debt whenever it is under its ceiling, whatever it holds.
- **Second rule: a reserve-backed deferral.** `OverLimit::Defer.above_floor_only`
  (default false, omitted from saves). When set, the bound's deferral stands only while
  the employer holds at least its `reserve_floor`; below it the work beyond the bound is
  refused, as under `refuse`, and the withdrawal is reported with the reason
  `below_reserve_floor`. Debts already owed stay owed and are repaid as before.
- **Runtime only.** Core, the schema version and the pipeline version are unchanged. A
  table that declares neither runs and hashes as before.
- **Gate.** The gate's own tables declare the queue, a retained share of 25% and, on the
  flexible table, the reserve-backed deferral; the conditions are those of slice 22,
  unchanged.
- **Result:** ledger, slice 23. With both rules the gate passes on seeds 1517, 1518 and
  1519.

### Later

Deposits; arrears as obligations (review pending).
