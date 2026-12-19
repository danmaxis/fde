# simul-tick contracts (draft 2)

Status: **draft, not approved.** Nodes K1 to K4 of
[the simul-tick plan](plans/2026-12-19-simul-tick.md). No code of the
simultaneous tick is written before the user approves this document.

It rests on the four inventories in
`docs/handoffs/2026-12-19-inventory-simul-*.md`. Line numbers are of commit
`e864fed`. Draft 1 was reviewed by Codex (GPT-6.3-Astra), verdict rework:
`docs/handoffs/2026-12-19-review-simul-tick-contract-round1.md`. This draft
answers that review; the largest change is K3, where arbitration by rounds was
shown to break its own guarantee and is replaced by one pass in one order.

Questions for the user are marked **Decision** and gathered at the end.

## Words

- **N**: the state published at the end of the last tick.
- **Frame**: the state every rule of this tick reads. One for the whole tick.
- **Rule**: one step of the tick that decides something: an actor's choice of
  action, an employer's turn, a lender's turn about one debt, a case, a
  takeover.
- **Proposal**: what a rule wants to do, computed from the frame alone. It
  has ranked **alternatives**; each alternative lists its effects and the
  claims they need. A rule with one thing to do has one alternative.
- **Claim**: an amount of one scarce thing an alternative needs.
- **Bundle**: all the claims of one alternative. An alternative is admitted
  with its whole bundle or not at all.
- **Order of the tick**: one total order of all proposals of the tick (K3).

## K1. The frame of the tick

### Building the frame

1. The clock moves to the target tick.
2. The ordered inputs and the queues of work due this tick are fixed: pending
   commands, host operations due, justice inputs due, institution inputs due.
3. **Authority** is applied, serially, in this order: status inputs resolved
   by the host; the other immediate commands, in canonical order; then
   operations, justice and institution inputs that are due, each once, each
   with its cause and its refusal if refused.
   - This is as today for commands (`lib.rs:1639-1654`).
   - It is **earlier than today** for due operations, justice and
     institutions, which now run after the decisions (`lib.rs:2074-2081`).
     **Decision 1.**
   - Inputs are ordered by the host and are authoritative. They read each
     other's writes, as today. Nothing else in the tick does.
4. The result is the **frame**. It is fixed until publication. A plan is bound
   to the epoch, the target tick, the hash of N, the ordered inputs, the
   configuration and the revision of the rules. A plan made for another frame
   is refused whole.

The list of who is busy, and the needs every proposal reads, are those of the
frame (ADR-0003: proposals use needs before their update).

### What a tick may not do

- **A receipt of this tick funds nothing in this tick.** Goods landed, wages
  paid, a subsidy, a repayment, a hold released: spendable from the next tick.
- **No rule reads another rule's result of this tick.** A price set this tick
  is used by buyers next tick. An allowance declared this tick admits workers
  next tick; the allowance of the frame is consumed before it is replaced. In
  the first period there is none, and the action's deferred-payout
  alternative applies where one is declared (`actions.rs:706-731`).
- **Holds that exist in the frame stay**, are counted once before any new
  claim, and are consumed only by their owner.
- **Somebody released, escaped or freed this tick, by whatever means, acts
  from the next tick.** (Today they act the same tick, `lib.rs:1815-1839`.)
- **A takeover gives no new authority until publication.**

### An atomic transaction

Some acts have several effects that depend on each other: the court finds
guilt, issues the order and detains (`regime.rs:9457-9520`); a seizure is
sold and remitted (`regime.rs:3992-4108`); a liquidation dissolves
(`regime.rs:3552-3678`); a breakaway leaves and founds
(`allegiance.rs:3340`). Each is **one proposal that is an authorized atomic
transaction**:

- It claims, from the frame, everything it takes from outside itself: the
  seized goods, the buyer's cash and the buyer's consent, every debt a
  liquidation touches, every member a breakaway takes.
- Flows inside it may be used inside it, and only there, earmarked: the
  proceeds of the sale pay the remittance and the change.
- It is applied whole or not at all.
- When part of it must wait for something outside (no guard able to execute,
  resistance), the part that is done stands and the rest is a follow-up:
  verdict and order stand, execution waits (`regime.rs:9457-9504`).

The rule: **effects of one transaction may depend on each other; proposals
may not depend on each other.** Others found: the planner's funding with its
order (`planner.rs:1048-1085`), a rescue's issue with its transfer
(`regime.rs:3299-3346`), a workshop wage with the debt payment it makes
(`regime.rs:9262-9306`), a gang's take with its distribution
(`gain.rs:338-366`), a deposition with its successor.

### Invalidation

Every alternative declares what it requires besides its claims: the people
who must take part and be free, alive and present; the authority it acts
under (an office, a mandate, an order); its object (a victim, a recruit, a
hostage, a case, a seat); that the organizations involved still exist.

An admitted proposal may make another's requirement false: somebody detained,
killed, taken, an organization dissolved or merged, a mandate revoked. Then:

- Because arbitration is one pass in one order (K3), a proposal reached later
  in the order is checked against what was admitted before it. An alternative
  whose requirement is now false is skipped, with the reason.
- Only admitted proposals invalidate. A proposal that lost invalidates
  nothing.
- What is suppressed is acting: starting an action, progressing physical
  work, serving as staff, recruiting, attacking. Property and debts are not
  touched.
- Two proposals that would each invalidate the other (two attacks) are
  decided by the order of the tick: the one earlier in the order happens, and
  the other is skipped if its actor can no longer act. **Decision 2.**
- No utility is computed again. A consequence that needs a new result waits
  for the next tick.

Suspension keeps the titular assignment and names an active co-holder or an
eligible temporary holder; guilt removes; proven innocence restores and ends
temporary service; history is kept (`cases.rs:2324-2382`). These are effects
of the court's transaction and are not changed by this contract.

### Order of the tick under `simul`

1. Clock; inputs and due queues fixed; authority applied; the frame.
2. Every rule proposes, in any order, on any thread, from the frame.
3. Arbitration: one pass in the order of the tick (K3), with invalidation.
4. Commit: one writer applies admitted proposals in the order of the tick.
   New numbers (shipment, contract, obligation, order, organization, group,
   account, event) are given here, never while proposing. A proposal refers
   to what it will create by a local handle, resolved at commit; an input id
   that today contains a new number is built at commit (`regime.rs:9572-9586`,
   `4500`, `4633`, `10438-10460`; `inner.rs:103-130`; `founding.rs:387`).
5. Needs advance, and benefits of actions settle, together.
6. Prior activities and journeys progress; an arrival rebinds the wallet for
   the next tick, as today (`lib.rs:2057-2063`). An action resumed this tick
   does not also progress this tick.
7. Validation, hash, publication of N+1.

A draw keyed today by a number given in creation order (route loss by
shipment number, `lib.rs:230`) is keyed by the proposal's stable key, which is
saved with the shipment.

### Follow-ups

The regime runs when `tick % period_ticks == 0` (`regime.rs:3198`), and inside
one run its rules feed each other. Under `simul` a rule that needs another's
result runs as a **follow-up on the next tick**, not the next period.

A follow-up is saved, and is part of the hash: the event it comes from, the
period, the tick it is due, its stage, its subjects, the amounts and facts it
carries (a conviction, a subsidy), the rules revision, and a key that makes it
unique. It is consumed once. If its premise is gone when due (the employer
dissolved, the debt paid), it is cancelled and the cancellation is recorded.
A follow-up may create only follow-ups of a later stage of the same origin,
never of its own or an earlier stage; a family is never run again inside one
period. Two of the same key merge.

The chain of the tax, on a period tick P: levy and collection on P; subsidy
paid on P+1; the employer's turn that counts it on P+2; the allowance that
turn declares admits workers from P+3. **Decision 3** asks whether these
delays are accepted.

### Chains found, and what happens to each

| Chain today | Under `simul` |
|---|---|
| Goods land (contract arrivals, the planner's landings), then are used or sold | Land on T, usable on T+1 |
| Maintenance done, then production's availability | One transaction of the place: one maintenance job may cover several schedules, is charged once, and each production may still fail alone (`maintenance.rs:49-128`) |
| Price and wage set, then used | Published together; used from T+1 |
| Tax: levy, collection, subsidy, employer's cash, allowance, repayment | Levy and collection one transaction of the office; a levy stands when collection fails; ledger marks advance through N only. The rest by follow-ups |
| Repay a lender, then borrow again | Borrow from T+1 |
| A debt partly repaid, enforced, and later judged | One proposal of the lender about that obligation: the repayment and the one step reached. What stays unpaid stays owed. The verdict about the debt reads the frame |
| Verdict, order, detention | One transaction of the court; execution may be a follow-up |
| Detention, then no decision | Invalidation, this tick |
| Release or escape, then acts | From T+1 |
| A conviction read by the gang's answer the same tick (`gain.rs:228`) | A follow-up carrying the conviction |
| The jail's reckoning by the first inmate processed (`regime.rs:982-1048`) | One reckoning of the jail from the frame; responses to a riot are follow-ups |
| A gang founded, then joined; a way out opened, then followed | From T+1, if the opening has not expired and the person is still eligible |
| Planting and loyalty moving, then takeover | Takeover reads the frame; the rest from T+1 |
| Capture of a vacant seat, the coup's skip, filling seats | K2, seats |
| Control, then merger and leak; extraction and inquiry, then exposure and credit | Later stages are follow-ups |
| Takeover, then favoured hires; a failed coup, then defection | From T+1 |

## K2. Claims

### What can be claimed

| Thing | Identity | Divides | Held in the frame by |
|---|---|---|---|
| Balance of a resource in an account | (account, resource) | By the unit, or by the lot the resource declares | Reservations (`actions.rs:740-788`, `contracts.rs:1039-1059`) |
| What remains owed on an obligation | (obligation) | By the unit | |
| A payer's wage allowance | (payer, resource): amount and count | Whole payouts | Declared each period (`actions.rs:706-727`) |
| A named person's time | (person, interval) | No | An action, a journey, a case they are on, custody |
| A service's quota a tick | (provider, service, tick) | Whole uses | Uses admitted (`services.rs:640-665`) |
| Anonymous legal staff of a court | (court): a count shared by its stages | Whole people | Cases in those stages (`cases.rs:2188-2206`) |
| An asset in a role | (asset, role, interval) | No | Its present use (`operations.rs:247-320`) |
| A seat of an office | (organization, office): its number of places | Whole places | Titular and acting holders; a suspended titular holder fills it |
| A transition of a contract or a shipment | (contract or shipment, stage) | No | |
| A person's main membership; one personal action a tick | (person) | No | |
| A place in solitary; one way out | (jail), (opening) | Whole places | Occupants; each opening by itself |
| A person as the object of one act | (person, kind of act) | No | One case an offender (`regime.rs:7224`) |
| The planner's order caps | (run), (organization) | Whole orders | |

Blocks of a jail are balanced by occupancy and have no hard limit
(`regime.rs:8205-8226`): they are not claimed; the block is assigned at commit
in the order of the tick. `capacity.rs:98-123` only registers pools.

Two claims of one alternative on one thing are summed. A thing with an
interval is claimed for the whole interval and refused whole if any tick of
it is full.

### The order of the tick

One total order, built from three parts in turn.

**First, the phase.** The phases of today, in today's order. This contract
adds no precedence between phases that the code does not already have; it
only stops a later phase from spending an earlier one's receipts.

1. Deliveries: contract arrivals, then the planner's landings
2. Maintenance and production
3. Contract periods due
4. The planner: remittances, settlements, making good, then orders
5. Tax
6. Employers: allowance, repayment of wages owed, measures
7. Lenders: repayment, lending, then recovery
8. Offences and the court
9. Loyalty, in its order of today (`allegiance.rs:3849-3885`): marks,
   recovery, plants, moves, breakaway, recruit, capture, coup, merger, seats,
   control, inquiry and extraction, subjects, gain, credit
10. Recovery of wages
11. People's actions: the bound; the favoured; the hiring queue's first
    group; its second group (K4)
12. Travel of the idle

This keeps today's precedence for a debtor's money (tax; then the employer's
own repayment; then lenders and their recovery; then enforcement of wages)
and for a seat (capture; then the coup; then filling). Floors stay: the
payroll floor before repayment, the borrower's floor (`regime.rs:9803-9813`,
`10141-10151`).

**Second, inside a phase, the key of the rule.** Where today the code has a
precedence that means something, it stays: oldest debt first; urgent cases
(a hostage held) first (`regime.rs:7188-7229`); the planner's agenda (tier,
owner rotation, favoured); standing in loyalty (loyalty, then longest
membership); the fastest free investigator (`court.rs:52-85`).

**Third, where today the ID decides, the draw.** `fde_core::draw` with the
domain `ARBITRATION`, the tick, the phase as the alternative, and the
proposal's stable subject as the entity. Round 0. The subject's ID breaks a
collision of draws.

Where the host supplies an order for a phase (rank, faction, protected
people), it replaces the third part, and the second where the host says so.
It must be complete and without repeats, is recorded as an input, and is
replayable. Core validates it and applies it; core does not invent it.

The four rules of ADR-0003 remain as modes of the third part for the whole
tick: `SeededPriority` (the draw above, the default), `StableIdOrder` (the
ID), `HostPriority`, and `ProRata` (shares, below, wherever a group allows
it). "By kind of resource" is the default mix: the host's order where given;
shares for the groups below; the draw elsewhere.

### Shares

Some rules divide one divisible thing among claimants instead of ranking
them. A **share group** is the proposals of one rule that claim one thing by
share. Today: a subsidy among the employers of a site, by payroll
(`regime.rs:10497-10518`). Proposed, in place of the ID: several creditors of
one kind and the same age on one debtor's balance (**Decision 4**); gangs
taxing a bystander's stock (`gain.rs:248`).

- A member of a share group has one alternative, and the shared thing is its
  only claim on something others claim.
- The thing declares one lot. Every claim on it by share is in whole lots of
  that size. A configuration that mixes lot sizes on one shared thing is
  refused when it is validated. (Draft 1's residual pass could strand supply
  with unequal lots.)
- The group stands in the order of the tick where its phase and key put it.
  When the pass reaches it, what is free of the thing, in lots, is divided:
  each gets the whole part of its exact share, capped at what it asked; the
  lots left go one each by largest remainder, ties by the draw with the
  domain `REMAINDER`. The grants sum to the lesser of what is free and what
  was asked.
- Cost, payment and benefit scale by the lots granted. Zero lots charge and
  grant nothing. An action with a fixed benefit is never in a share group.

The subsidy's dust is rounded down today and stays with the office; under
`simul` it stays with the office too.

### Checks core always makes

Nothing is granted beyond what is free. Arithmetic is checked. A cap never
overrides a balance, a legal state, a staffing or an office invariant.
Unknown, unsupported, unavailable, stale and known zero stay distinct.

### The caps

"At most 64 cases a turn", "64 loans", "16 debts each" (`regime.rs:7229`,
`7286`, `9798`, `9875`, `10145`, `10451`). Today they cut the later IDs.
Under `simul` each is a claim on a count, taken in the order of the tick.
Caps on attempts and caps on successes stay separate, as in the code.
**Decision 5.**

## K3. Arbitration

Draft 1 served each thing by its own priority, in rounds. The review showed
that this can end normally with a proposal having lost a thing to one of
lower priority, that it can deadlock when two bundles each win one of the two
things both need, and that shares had no defined result. Priorities kept per
thing can form a cycle; no procedure can honour them all.

So there is **one order of the tick** (K2) and **one pass**.

### Procedure

Free amounts start as the frame's, less its holds.

For each proposal, in the order of the tick:

1. If it is a share group, divide (K2, shares) and admit each member with its
   lots.
2. Otherwise take its alternatives in its own ranking. Skip an alternative
   whose requirement is false (invalidation) or whose bundle does not fit
   what is free. Admit the first that passes: subtract its bundle from what
   is free.
3. If none passes, the proposal loses. The reason names, for its first
   alternative, the thing that was short, what was free, and the proposals
   earlier in the order that hold it.

### What it guarantees

- **No proposal loses anything to a proposal later in the order.** Whoever
  holds what it lacked came before it. This holds for every alternative on
  its list, by construction, and needs no rounds.
- Each proposal gets the first alternative of its own ranking that is
  possible given those before it.
- The result is a function of the set of proposals and the order of the tick.
  The order in which proposals were computed, and the number of threads, do
  not enter.
- It ends after one visit of each alternative.

What it does not do: it does not find, among all possible assignments, one
that admits more proposals. A proposal early in the order takes its first
choice even where its second would have let two others in.

### The ceiling

With one pass there are no rounds, and a ceiling of rounds has nothing to
bound. The user chose an exact resolver with a ceiling when the procedure had
rounds. **Decision 6** asks to confirm the single pass, which is exact and
needs none. A bound on the work of one tick remains as a limit of the host
(proposals and alternatives a tick), reported like today's limits, not a
change of result.

### Commit

Commit checks each admitted bundle against the frame again without scoring
anything, and applies it. A plan that does not fit, or is of another frame,
fails whole and the tick is not published.

### What is recorded

For each proposal: its place in the order and why (phase, key, draw); the
alternatives it tried and why each was skipped; what it was granted. For each
thing that ran short: who holds it, in order. For each share group: the lots
asked, the exact shares, the remainders, the grants. A loser's reason is the
typed `ContendedLost`, caused by its proposal and by the admissions before
it. These are events with real causes.

## K4. The drawn order for `shuffled`

`shuffled` keeps the tick as it is today, reading each other's writes. Only
the order of people in the decision phase and in idle travel changes.

One permutation of all the configured actors is drawn each tick:
`drawn_order` with the domain `ORDER`. Then, as today
(`lib.rs:1811-1846`, `regime.rs:2803-2847`, `favours.rs:128-194`):

| Step | Today | Under `shuffled` |
|---|---|---|
| The bound | Admitted first, ascending | First; inside, the permutation |
| The hiring queue's two parts | By the actor's first queued binding: those with no queue, no last hired, or an ID above the last hired; then the rest. Ascending in each | Those with no queue, no last hired, or **after the last hired in the permutation**; then the rest. The last hired has its place in the permutation even when not eligible this tick |
| The favoured | Taken from both parts, ascending, asked before the rest of the first part | Taken from both parts, in the permutation, before the rest |
| The usual hire, for telling who was passed over | The same admission on a copy, without favour | The same permutation on the copy, without favour |
| The last hired | The last who got work, in the order asked, by the first queued payer of the action chosen | The same, in the order asked under the permutation |
| Idle travel (`travel.rs:315`) | The actors' order | The permutation |
| Everything else | As today | Unchanged |

Core gains one way to admit a batch in a given order without repeats. The
present one, which requires ascending IDs (`actions.rs:180-212`), stays for
`sequential`. Looking up who is of a set stays by sorted set.

Decision events are emitted in the actors' configured order, as today.
Travel emits while it iterates, so its events follow the permutation.

## Decisions asked of the user

1. **Authority first.** Host operations, justice and institution inputs that
   are due apply before the frame, with the commands, where today they apply
   after the decisions.
2. **Two acts that each stop the other** (two attacks): the one earlier in
   the order happens (proposed), or both happen.
3. **Follow-ups on the next tick.** Accept the delays (tax on P, subsidy on
   P+1, employer on P+2, allowance used from P+3), or keep named chains in
   one tick.
4. **Several creditors of one kind on one debtor:** oldest due first, then
   shares by amount owed (proposed); or oldest first, then the draw.
5. **The caps** (64 cases, 64 loans, 16 debts a turn): keep as claims in the
   order of the tick (proposed), raise, or remove under `simul`.
6. **One pass in one order, no ceiling**, in place of rounds with a ceiling.
7. **The phases of today as the order between kinds of rule** (proposed), or
   the order of the plan of 2026-10-28 (inputs, deliveries, production and
   maintenance, contracts and payments, autonomous admissions) with the
   regime's place decided anew.
8. **The seat:** capture first, then the coup, then filling, as today,
   including that a vacancy with capture declared stops a coup even when the
   capture fails (`allegiance.rs:2404-2427`, `2506-2518`).

## Departures from earlier approved text

- ADR-0003 and the plan of 2026-10-28 have losers try their next alternative
  on the residue, in at most two rounds, and never displace. This contract
  has every proposal take its first possible alternative in one pass.
- The plan of 2026-10-28 orders pre-claims as inputs, deliveries, production
  and maintenance, contracts and payments, autonomous admissions. This
  contract uses today's phases, which agree with it and add the regime.
- ADR-0003 names four arbitration rules for the tick. Here they are modes of
  the last part of the order, with shares by group.
- Draws by resource and by remainder, and the refusal to reuse capacity
  released in the tick, apply to `simul` only. `shuffled` uses one
  permutation a tick and reuses as today.

## Not settled by this document

- The wire form of proposals, claims, follow-ups and the arbitration events:
  with nodes P1 to A2. The draw's composite key for a subject that is not a
  single ID is fixed there, with its errors and events.
- Whether the host's order may evict a hold of an earlier tick. Proposed no.
- Whether clamped additions to loyalty commute with a set to full. If not,
  the loyalty changes of one tick are summed and applied once, and a set wins
  over additions. Checked at G4.
- The readers and the reviewer did not read all of core, loyalty arithmetic
  or persistence.
