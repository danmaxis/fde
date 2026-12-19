> Read-only inventory for node I0 of [the simul-tick plan](../plans/2026-12-19-simul-tick.md), by a Claude Sonnet 5.5 reader on 2026-12-19, at commit `e864fed`. Line numbers are of that commit. The reader says what it did not read; nothing here was re-verified line by line by the coordinator.

# I0 inventory: employers, lenders, taxes, debt recovery (`crates/fde-runtime/src/regime.rs`)

I read all of `run` (3191–3450), the hiring queue (2788–2847), `revise` and `is_valid` (2929–3047), `apply_bound`, `repay`, `run_tax`, `run_office` and `run_lender`. I also read `recover_wages`, `liquidate_and_dissolve`, `seize_and_sell` and `standing_order*`, the main body of `recover` (4115–5110), the start of `serve`, and `appoint`, `guards` and `officer_for`. I read the call sites in `lib.rs` and a few lines of core where the wage allowance is used. All of this was read in the code. Anything marked "inferred" was not.

**Not read:** `kill_and_settle`, `prosecute`, `aftermath`, `exile`, `try_flights`, the second half of `serve`, `serve_hostages`, the "slay" and "hostage" loops (4789–4960), and `run_offences`. I also did not read how core pays interest or applies `index`, or the core arrears mechanism. `grep` finds no "reminder" step in the runtime. Reminders, if they exist, are not in this file, and the only arrears input I saw is `arrears.grace_ticks`.

## The order in `run` (3191)

1. 3192–3200: return if there is no regime config, the pipeline is too old, or the tick is not a multiple of `period_ticks`. Everything below runs only on period ticks.
2. 3202–3208: `run_tax`. It returns each employer's subsidy. With no tax, it removes the tax mark.
3. 3209–3428: the employer loop, in `config.employers` order. That list is validated ascending by id (2962). Each turn does these steps:
   - skip the employer if its place is razed (3211);
   - read `available` (3221), the open wage debts (3225) and `owed` (3226–3230);
   - `apply_bound` (3250);
   - if `available >= payroll` (3252): withdraw the deferral as "recovered" (3254), then `repay` (3256), then `continue`;
   - otherwise try each measure in order (3261): `Rescue` (3270) and `DeferWages` (3355);
   - if no measure applied: withdraw a deferral that no longer has a measure behind it (3407), then emit `regime_blocked` (3418).
4. 3429–3431: lenders, ascending by id (2971), each through `run_lender`.
5. 3432: `run_offences`. A handover to the court family.
6. 3435: `allegiance::run`. A handover to the allegiance family.
7. 3438–3448: recovery profiles in ascending profile id (3028). Within each, the employers it names are taken in ascending id (3033), each through `recover_wages`.
8. `lib.rs:1715` then calls `regime::allegiance::tell` right after `run`.

Where `run` sits in the tick (`lib.rs`): planner (1697), then prices (1706), then regime (1714). The decision phase follows. Bound workers are admitted first (1824–1830). Then `admission_order` (1833), `favours::admit` (1834) and `note_hired` (1846).

## Entries

**1. `run_tax` (10240) and `run_office` (10351)**

- **Who acts:** the tax office. Offices run in `rule.offices` order, which is validated ascending (2542). Inside an office, taxpayers are taken in ascending account id (the `owners` map, 10393–10402).
- **Reads:**
  - The ledger rows after the tax mark: payments from employer accounts to person accounts in the tax resource (10252–10280). These are rows from earlier ticks, so N would do.
  - Open tax debts to the office (10380).
  - The taxpayer's live balance (`held`, in the pay loop at ~10440). This must be the balance after any earlier writes this tick. Tax is the first rule, so today that means N plus the commands.
  - Wallets and employers at the office's site (10497–10535).
- **Writes:**
  - The tax mark `~tax` (10282).
  - A new Tax obligation per taxpayer (`Impose`, 10414).
  - `Pay` against it, and against older tax debts, taking the taxpayer's whole balance, up to 16 debts each (10451).
  - A transfer from the office to employers or residents (10541).
  - The `subsidies` map handed back to `run` (10549).
  - A `regime_tax` event.
- **Contention:**
  - A taxpayer's money: debts are paid oldest first from everything held, with no protected floor (10444–10451). Which office gets it follows from the site, because an account sits at one site. I inferred that part.
  - The subsidy budget: the employers at a site share it pro rata by payroll, rounded down (10497–10518). There is no priority by id. Rounding dust stays with the office.
  - `subsidies.insert` (10549) overwrites an earlier value for the same employer. That matters only if two offices serve one employer. Inferred.
  - Residents: an equal split, one wallet per person, the first account by ascending account id (10533).
- **Same-tick chain:** the full chain is levy (`Impose`), then collection (`Pay`), then subsidy transfer, then the employer's `available` (3221), then the allowance and repayment. If the later rules saw only N, the subsidy would not be in `available` at 3221. The distress test (3252) and `Rescue` could then misfire and issue new money for a shortfall the subsidy would have covered. `apply_bound` receives the subsidy as a number (3246), so its revenue figure would still be right.
- **Atomic with:** each `Impose` and its `Pay` are two separate commands, not one unit. A collection and the transfer paying it out are linked only by the `collected` total. The mark and the `Impose` rows must be applied together or wages would be counted twice. That is inferred.
- **Next tick:** subsidy spending could move to N+1 if the employers' `available` is read from N. Collecting from a debtor while that debtor's own decisions still see N would need arbitration. The tax mark has to be the highest ledger id of N, not of rows written during the tick. That last point is inferred.

**2. Employer turn: `apply_bound` (9975)**

- **Who acts:** each employer with a `work_bound`, by id.
- **Reads:**
  - The ledger rows since its own mark (employer id → ledger id, 9985–10010). Person-to-employer rows count; the office's subsidy row does not, because it is not from a person. The subsidy is added as a number instead.
  - `available` and `owed` as read at 3221–3230.
  - The active deferral.
  - The `subsidy` from the tax rule, which must be this tick's.
- **Writes:**
  - `set_wage_allowance` (10039), with an amount and a number of positions.
  - The mark (`c.regime_marks`).
  - A deferral declared or withdrawn (10094 onward).
  - Events.
- **Contention:** none between employers. Each has its own allowance. The allowance itself is the scarce thing for workers (see entry 5).
- **Same-tick chain:** tax and subsidy feed `apply_bound`, which declares the allowance. The decision phase consumes it the same tick (`core/world/actions.rs:709–720`, `1288–1300`, `1565`). If admission saw only N, it would read last period's allowance. The allowance is therefore a one-period-late input, or it must be published before admission.
- **Atomic with:** the allowance and the mark. If the allowance is refused, the mark does not advance (10050).
- **Next tick:** the deferral flip could wait. The allowance cannot wait without leaving admission with a stale one.

**3. Employer turn: repay, "recovered" withdrawal, measures (3252–3427)**

- **Reads:** `available` and the `debts` list. Both are read before anything else in the turn. No step before `repay` moves money, so they are still true at 3256. Today that is N plus this tick's earlier rules.
- **Writes:**
  - `withdraw`: a deferral record plus an event (3161). It reports `owed` as read before repayment.
  - `repay` (10135): `Pay` on wage debts, oldest first, from `available - payroll`, up to 16 debts (10143). It stops at the first refusal or non-paid outcome.
  - `Rescue`: `apply_issuer` Issue plus a transfer into the employer. It also writes `c.regime[employer]`, the total rescued (3325).
  - `DeferWages`: a deferral record.
  - Events.
- **Contention:** each employer's own wage debts are paid oldest first, with no sharing. Rescue draws on the issuer account's channel. Two employers sharing an issuer would be served in id order. That is inferred, because I did not read the core channel limits.
- **Atomic with:** `Rescue`. It takes a world snapshot (3299) and restores it if either step fails (3346).
- **Same-tick chain:** subsidy, then `available`, then repay. With N only, repayment would use the pre-subsidy balance and the debt would wait a period.
- **Next tick:** repayment, deferral changes and the "recovered" withdrawal could wait. Rescue could too, but a worker admitted in between would go unpaid.

**4. `run_lender` (9752)**

- **Who acts:**
  - Lenders, ascending id.
  - Within one lender, borrowers ascending by wallet (9793).
  - Lending goes to residents ascending by person id (9874). `wallets()` picks the first account by ascending account id (3469).
- **Reads:**
  - Open loans from the lender, filtered by `on_record` (2360). That depends on `c.lost_records`, a host command.
  - The borrower's live balance (9806), against `lender.below`.
  - The lender's live balance (9895).
  - `still_open`, a live recount of obligations (9877–9890).
- **Writes:**
  - `Pay` on due loans.
  - New loans: `Create` plus a transfer to the borrower (9906–9930).
  - Collector state through `recover`.
  - A `regime_loan` event.
- **Contention:**
  - A debtor's money wanted by several creditors. Order is fixed by code. Tax goes first (step 2 of `run`), then lenders in id order, then each lender's recovery.
  - Each repayment takes `has - lender.below` live. The first lender in id order wins.
  - There is a cap of 64 repayments per lender (9798) and 64 loans (9875). Both truncate by ascending id.
  - The lender's cash is a shared budget over borrowers. The first by person id gets loans and later ones are cut off with `break` (9895–9902).
- **Same-tick chain:** repay, then lend. A borrower who repays this tick can fall below `below` and be lent to again in the same tick (9900 reads the live balance). The `still_open` recount also sees repayments made this tick. If lending saw only N, repayment would not free a slot or a balance until N+1.
- **Atomic with:** the loan record and the transfer. Both are rolled back on failure (9906, 9945). A repayment is one `Pay` that either goes through or breaks the loop.
- **Next tick:** new loans could wait. Repayments and the garnishments in entry 6 compete for the same cash, so they cannot wait without a fixed order.

**5. Hiring queue: `admission_order` (2820), `note_hired` (2837), `queue_of` (2803)**

- **Who acts:** the eligible workers, already in ascending id. It runs in the decision phase (`lib.rs:1833`, `1846`), not inside `regime::run`.
- **Reads:**
  - `c.regime_queue`, the last hired per queued employer.
  - Each worker's first binding with a payout to a queued employer's account (2803–2815).
- **Writes:** `c.regime_queue[employer] = last hired`. It is hashed into the snapshot (`lib.rs:3972`) and pruned for employers that no longer declare a queue (2841).
- **Contention:**
  - Vacancies. They are the allowance's `payouts` and `amount`, decremented as each worker is admitted (core `actions.rs:1565`).
  - The order is two ascending-id groups. The first group is workers with no queue, no last-hired, or an id above the last hired. The second group is those with an id at or below it (2830–2834). This is a rotation by id, not by waiting time, despite the `LongestWaiting` name.
  - Bound workers are admitted before either group (`lib.rs:1824`).
- **Same-tick chain:** allowance, then admission order, then who is hired, then the new rotation point. With N only, the rotation point must be frozen at N and the winners picked from it.
- **Atomic with:** the allowance decrement and the hiring.
- **Next tick:** the rotation point could be written at publication. The "last hired" value is the last in asked order, not the highest id (`note_hired` inserts in loop order, so a worker from the second group can become the new point). That is inferred.

**6. Debt recovery for lenders: `recover` (4115)**

- **Who acts:** each lender with a profile. The steps run in this fixed order inside the profile:
  1. a private collector's withholding check (4155–4225), which may dismiss the collector (writes `c.collectors`, 4223);
  2. the strain advance (4227);
  3. `serve` (4294), servitude first;
  4. the main loop over wallets ascending (4305): garnish, seize-and-sell or kill, one reached step per debt, capped at 64 total (4311);
  5. kin garnish (4515);
  6. `prosecute` (4649), `aftermath` (4658) and `exile` (4666);
  7. injure (4682), slay (4789), hostage (4887) and bond (4989).
  Private and public profiles differ. A private one uses `Take` with no order (4361, 4407–4417); a public one uses `Garnish` under a standing order (4343).
- **Reads:**
  - The `open` list was built before the borrowers loop in `run_lender` and is stale by then. Each step re-reads status, balance and `obligation_owed` live (4318–4325).
  - The late-days computation is `tick - (due_at + grace)`. The strain advance shifts `due_at` back if the lender's cash is below a threshold.
  - `guards` and `captives` for who can execute.
  - `appoint`, which picks the executor and falls through to substitutes in order (1777).
  - `officer_for`, a pure hash of `person + tick` over the guard list (1320).
- **Writes:**
  - Obligations (garnish, seize, remit, write-off, indenture and so on), balances and goods.
  - Standing legal orders (`standing_order*`, 3899–3965).
  - Offence records. The code reads the last one back immediately (`offences().last().filter(receipt == ...)`, 4504, 4620).
  - Injury, hostage and bond state.
  - `c.collectors`.
  - A `regime_recovery` event.
- **Contention:**
  - The debtor's cash: one garnish per debt, borrowers by wallet id, debts oldest first.
  - A debt can only reach one step, the latest reached (`rfind`, 4328).
  - The debtor's cash is shared with step 4's own earlier repayment and with tax.
  - Kin: a relative's wallet may be garnished for a debt even if they are also a debtor earlier in the same lender's loop. Inferred.
  - The 64-entry caps (4311, 4538) cut off later wallets by ascending id.
  - Servitude removes a debt from every later step (`unserved`, 4290–4302).
- **Same-tick chain:** repay, then garnish, then kin, then violence. Each reads balances and statuses as left by the one before. With N only, a debt paid at step 4 would still look open to the injure and bond steps, so a debt could be both paid and punished. The code relies on live status to avoid that (4328, 4727, 5030).
- **Atomic with:** `seize_and_sell`. Its snapshot (4005) covers seize, offer, accept, remit and the return of the change. Servitude sentence and indenture run through `allegiance::obligation`.
- **Next tick:** the escalation steps are tick-counted already, so late days could be computed from N. Money-taking steps cannot be deferred without a rule for who gets the cash first.

**7. Wage recovery: `recover_wages` (3688), `liquidate_and_dissolve` (3544)**

- **Who acts:** profiles, then the employers they name, both by id. Debts are taken oldest first.
- **Reads:**
  - The open wage debts of the employer account and its held balance, live.
  - `guards` for an officer (3741). A missing officer sets `blocked` and breaks.
  - `justice().orders` for a standing order.
- **Writes:**
  - `Garnish`, or `seize_and_sell`, or `liquidate_and_dissolve`.
  - Liquidation garnishes late debts from the employer's whole balance, forgives the rest by `WriteOff` as the creditor, then dissolves the organization under a new order (3566, 3609, 3644, 3661).
  - An event.
- **Contention:**
  - Workers' claims on one employer account. Oldest debt first, no share (3715). The cap is 64 (3716).
  - The employer's cash is already taken by `repay` earlier in the same tick.
- **Atomic with:** the whole liquidation and dissolution. It takes one snapshot and restores it if any step is refused (3552, 3678).
- **Next tick:** any step could wait one tick, except that a dissolution leaves the debts unpaid unless the garnishment happens in the same unit.

**8. `revise` (2929)**

Validation only. It writes nothing. It is called from the `SetRegime` command (`lib.rs:3428`), which then replaces `config.regime` (3429). It reads the current config and world accounts. It requires the same employer ids, accounts and resources, so the set of employers cannot change. Rescued totals, marks and deferrals carry over (2926–2928). A change takes effect at the employer's next turn.

## Summary list 1: where a fixed order decides who gets something

- 3209: employers in config id order. Rescue, issuer channel and subsidy absorption are by id (inferred for the channel).
- 3429, 3438, 3439: lenders, profiles and profile employers, ascending.
- 3202 then 3429 then 3438: tax, then lenders, then recovery, for a debtor's cash.
- 9793, 9874: borrowers by wallet id and lending by person id. The caps at 9798 and 9875, and the lender-cash `break` (9895), cut later ids first.
- 9806: the first lender in id order takes `has - below`.
- 3469, 10533: the first account at a site is a person's wallet.
- 10287 and 10402: offices and taxpayers ascending. 10451: 16 debts per taxpayer, oldest first.
- 4305, 4311, 4538: recovery wallets ascending, with 64 caps.
- 3715, 3716: wage debts oldest first, 64 caps.
- 10143 (`repay`) and 10133: employer wage debts oldest first, up to 16.
- 2830: the hiring rotation. The vacancy decrement (`actions.rs:1565`) follows admission order.
- 1777: `appoint` falls through to substitutes in listed order.

## Summary list 2: same-tick chains into other families

- **Prices to regime:** `prices::run` runs just before `regime::run` (`lib.rs:1706`, `1714`). I did not verify any read of price output. An obligation `index` (9927) may read a price-derived index through `obligation_owed`. Inferred.
- **Regime to decision and admission:**
  - The wage allowance (10039) and deferral are consumed at admission (`actions.rs:709`, `1288`, `1565`).
  - Garnished and taxed balances are read by the planner the same tick.
  - `regime_queue` feeds `admission_order` (`lib.rs:1833`).
  - Bound workers (`Bind`, 4989) are admitted first (`lib.rs:1824`).
- **Regime to court and prison:**
  - `run_offences` (3432) runs after lenders and sees the offences their `Take`, `Harm` and `Bind` wrote.
  - `recover_wages` runs after it and reads `guards` and `captives` as it left them.
  - `prosecute`, `aftermath`, `exile` and `kill_and_settle` (4375) are called inside `recover`.
  - `held_for_life` (9696) and `life_step` (9686) are read.
- **Regime to allegiance:**
  - `allegiance::obligation` is used for harm, bond and servitude.
  - `allegiance::run` (3435) and `tell` (`lib.rs:1715`) follow.
  - `favours::admit` receives both admission groups (`lib.rs:1834`).
- **Travel:** account `location` (the `beside` and `wallets` filters) comes from earlier movement. Not verified.

## Summary list 3: order dependence other than ID

- **Cursors:**
  - Ledger-row marks per employer and `~tax` (`c.regime_marks`, 9985, 10249).
  - The hiring rotation (`c.regime_queue`, 2837).
  - Both depend on ledger ids and on which rows exist when read.
- **Counters:**
  - `withheld_turns` and the `dismissed` list (4199–4223).
  - `c.regime`, the rescue totals (3325).
  - Caps of 64 and 16 on loops.
- **New ids:** `Impose` and `Create` allocate obligation ids in loop order (10414, 9914). Ledger-row ids and event sequence numbers follow the order of writes. `input_id` strings carry tick and obligation id (for example 10399).
- **Hashes:** `officer_for` is `person + tick` modulo the guard list length (1320), so adding or removing a guard changes who acts.
- **Staleness:** the `open` list built at 9776 is used after repayments. `obligations()` is read as if in ascending id order for "oldest first" (3071, 10379). I did not verify that order in core.
- **Snapshots:** the `world.clone()` rollbacks (3299, 4005, 3552, 9906) restore everything, including counters allocated inside.
