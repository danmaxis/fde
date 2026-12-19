# simul-tick contracts (draft 3)

Status: **draft, not approved.** Nodes K1 to K4 of
[the simul-tick plan](plans/2026-12-19-simul-tick.md). No code of the
simultaneous tick is written before the user approves this document.

It rests on the four inventories in
`docs/handoffs/2026-12-19-inventory-simul-*.md`. Line numbers are of commit
`e864fed`. Draft 1 was reviewed by Codex (GPT-6.3-Astra), verdict rework:
`docs/handoffs/2026-12-19-review-simul-tick-contract-round1.md`. Draft 2
replaced arbitration by rounds, shown to break its own guarantee, with one
pass in one order; its review, also rework, is
`docs/handoffs/2026-12-19-review-simul-tick-contract-round2.md`. It accepted
the single pass and asked for a strict order, a defined group allocation, an
explicit budget for authority, and the constraints of dispatch. This draft
answers it.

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
   - Inputs are ordered by the host and are authoritative. A later input may
     observe the facts an earlier one made, as today.
4. The result is the **frame**. It is fixed until publication. A plan is bound
   to the epoch, the target tick, the hash of N, the ordered inputs, the
   configuration and the revision of the rules. A plan made for another frame
   is refused whole.

The list of who is busy, and the needs every proposal reads, are those of the
frame (ADR-0003: proposals use needs before their update).

### What can be spent in the tick

The budget of the tick, for every account and resource, is what is available
in the frame: its balance less its holds, each hold counted once
(`actions.rs:699-706` already excludes reservations).

- **What the host injects is part of the frame** and can be spent in the tick:
  the host declares the world the tick begins with. An input may spend what
  an earlier input put there (`lib.rs:2873-2890`). This is as today, and it
  is the one exception to the rule below. **Decision 9.** The plan of
  2026-10-28 is stricter: there, commands too are claims on N alone.
- A hold released by an input is not spendable in the tick; releases are
  tracked apart from the budget.
- After the frame, nothing adds to the budget: no credit, no release.
- Commit replays the sum of all deductions and all invalidations against this
  budget, atomically.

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
- A transaction that can stand in part declares its shorter forms beforehand,
  as lower-ranked alternatives of the same proposal: the levy without the
  collection; the verdict and the order without the execution, when no guard
  can execute or there is resistance (`regime.rs:9457-9504`); maintenance
  with the productions that can be done, taken in the order of the
  configuration. The part left is a follow-up.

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
- A requirement is checked against the frame and against what was forbidden
  by admissions so far. Nothing admitted ever makes a new choice possible in
  the tick.
- An act already completed stands. Work and journeys under way that the new
  state forbids are interrupted by the domain's own transitions (custody
  interrupts a journey, `justice.rs`), and their progress of this tick is
  filtered. What an interruption releases is not spendable in the tick.
- The members of a share group are checked the same way before the group
  divides.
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
   to each thing it will create by its own local handle (several shipments of
   one proposal have several), resolved from the receipt at commit; an input id
   that today contains a new number is built at commit (`regime.rs:9572-9586`,
   `4500`, `4633`, `10438-10460`; `inner.rs:103-130`; `founding.rs:387`).
5. Needs advance, and benefits of actions settle, together.
6. Prior activities and journeys progress; an arrival rebinds the wallet for
   the next tick, as today (`lib.rs:2057-2063`). An action resumed this tick
   does not also progress this tick.
   Idle travel is proposed from the frame like everything else; it needs the
   person's one personal action of the tick to be unused, so it stands after
   their action in the order and is skipped when the action was admitted.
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
carries (a conviction, a subsidy), and the rules revision. Its key is (rule,
origin event, stage, subjects). It is consumed once. If its premise is gone
when due (the employer dissolved, the debt paid), it is cancelled and the
cancellation is recorded. Each rule declares its stages as a short fixed
list; a follow-up may create only one of a later stage of the same origin. A
family is never run again inside one period. Two of the same key and the
same content are one; the same key with different content is refused as an
error of the tick. When a follow-up falls due on a period tick, it and the
regular turn of that rule are two units of the order, the follow-up first.

The chain of the tax, on a period tick P: levy and collection on P; subsidy
paid on P+1; the employer's turn that counts it on P+2; the allowance that
turn declares admits workers from P+3. **Decision 3** asks whether these
delays are accepted.

### Chains found, and what happens to each

| Chain today | Under `simul` |
|---|---|
| Goods land (contract arrivals; the planner's landings, which today come after local contracts, `lib.rs:1684-1714`, `planner.rs:941-951`), then are used or sold | Land on T, usable on T+1 |
| Maintenance done, then production's availability | One transaction of the place: one maintenance job may cover several schedules, is charged once, and each production may still fail alone (`maintenance.rs:49-128`) |
| Price and wage set, then used | Published together; used from T+1 |
| Tax: levy, collection, subsidy, employer's cash, allowance, repayment | Levy and collection one transaction of the office; a levy stands when collection fails; ledger marks advance through N only. The rest by follow-ups |
| Repay a lender, then borrow again | Borrow from T+1 |
| A debt partly repaid, enforced, and later judged | One proposal of the lender about that obligation: the repayment and the one step reached. What stays unpaid stays owed. The verdict about the debt reads the frame: a debt paid in full this tick can still be judged this tick, and is found paid on the next (today the verdict sees the payment, `regime.rs:6465-6481`). **Decision 10** |
| Verdict, order, detention | One transaction of the court; execution may be a follow-up |
| Detention, then no decision | Invalidation, this tick |
| Release or escape, then acts | From T+1, also when the host releases |
| An allowance: none declared, or declared as zero | Kept distinct. None: no limit, as today (`actions.rs:709-731`). Zero: nobody is paid from it |
| A conviction read by the gang's answer the same tick (`gain.rs:228`) | A follow-up carrying the conviction |
| The jail's reckoning by the first inmate processed (`regime.rs:982-1048`) | One reckoning of the jail from the frame; responses to a riot are follow-ups |
| A gang founded, then joined; a way out opened, then followed | From T+1, if the opening has not expired and the person is still eligible |
| Planting and loyalty moving, then takeover | Takeover reads the frame; the rest from T+1 |
| Capture of a vacant seat, the coup's skip, filling seats | Whether a coup is suppressed is read from the frame: a vacancy with capture declared. Then capture, coup, contest, fill, open, in that order (`allegiance.rs:2404-2427`, `seats.rs:195-198`) |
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
| Load of a route for a resource | (route, sequence, resource) | By the unit | Shipments in transit, blocked or diverted (`economy.rs:1467-1511`) |
| Load of a transport pool | (pool, profile), in normalized units, until released | By the unit | The same shipments (`economy.rs:4180-4212`) |
| The cap of one stage of a court | (court, stage) | Whole cases | Cases in that stage (`cases.rs:2183-2199`), beside the shared staff above |
| Acting cover of a seat | (organization, office, acting) | Whole places | Apart from the titular places |

Blocks of a jail are balanced by occupancy and have no hard limit
(`regime.rs:8205-8226`): they are not claimed; the block is assigned at commit
in the order of the tick. `capacity.rs:98-123` only registers pools.

Two claims of one alternative on one thing are summed. A thing with an
interval is claimed for the whole interval and refused whole if any tick of
it is full. A floor on an account (the payroll floor, a borrower's floor, a
protected amount) holds across all claims together: two lenders who may each
take down to a floor of five from ten leave five between them, not each.

### The order of the tick

One strict total order of the **units** of the tick. A unit is a proposal or
a share group. Units are compared by these parts, in turn:

1. **Phase and subphase**, enumerated below.
2. **The rule's own priority**, a typed value the rule declares; empty for
   most rules.
3. **The host's rank** for the phase where the host gives one; otherwise
   **the draw**: `fde_core::draw`, domain `ARBITRATION`, the tick, the
   subphase as the alternative, round 0, and as the entity a number derived
   from the unit's key.
4. **The unit's key**, which is unique: (rule, origin, subjects, occurrence).
   Two units with the same key are an error of the tick.

Nothing else decides. The order in which units were computed never does.

Share groups are formed before ranking: the proposals of one rule, in one
subphase, with equal priority, on one shared thing, of one cohort (below). A
group's key is (rule, the shared thing, the cohort). A host's order ranks
units and cannot split a group.

Phases and subphases follow the code of today, with one regrouping that is
**new policy** and is marked. Today each lender repays, recovers and lends
before the next lender starts (`regime.rs:3429-3432`, `9855-9875`); here all
repayments come before all recoveries, and all lending after.
**Decision 7.**

| Phase | Subphase and unit | Priority of the rule | Key's subjects |
|---|---|---|---|
| 1 Scheduled work | 1a contract arrival | | shipment |
| | 1b maintenance with its productions | | place |
| | 1c production without maintenance | | schedule |
| | 1d local contract period due | | contract |
| 2 Planner | 2a remittance landing; 2b goods landing | | lane, shipment |
| | 2c remittance; 2d settlement; 2e making good | oldest obligation first | lane, obligation |
| | 2f order with its funding | the agenda: tier, owner rotation of the frame, favoured | lane |
| 3 Prices | 3 price and wage of a market (claims nothing) | | market |
| 4 Tax | 4a levy and collection; 4b subsidy (follow-up) | | office, taxpayer; office |
| 5 Employers | 5a allowance; 5b repayment of wages owed; 5c measures | oldest debt first | employer, obligation |
| 6 Lenders | 6a repayment of a loan due | oldest due first | lender, obligation |
| | 6b recovery step on a debt | the step reached | lender, obligation |
| | 6c a new loan (new policy: after all 6a and 6b) | | lender, borrower |
| 7 Court | 7a a case's transaction | a hostage held first; then the case's age | case |
| | 7b freeing hostages; 7c restitution | | case |
| 8 Loyalty | 8a marks; 8b recovery of suspicion; 8c plant; 8d loyalty moves; 8e merge back; 8f breakaway; 8g recruit; 8h capture; 8i coup; 8j merger; 8k contest, fill, open seats; 8l leak, relations; 8m inquiry, extraction; 8n exposure and what follows; 8o gain; 8p credit | standing (loyalty, then longest membership) where the rule ranks people | organization and the people it is about |
| 9 Wage recovery | 9 enforcement step on a wage debt | oldest debt first | profile, employer, obligation |
| 10 Actions | 10a the bound; 10b the favoured; 10c the queue's first part; 10d its second part | | person |
| 11 Idle travel | 11 a journey | | person |
| Any | a follow-up due, before the regular units of its subphase | its stage | its key |

Within a case, choosing the investigator is not ranking units: the fastest
free investigator is chosen for the case (`court.rs:52-85`); the person's
time is the claim. Cases are ranked against each other by the priority in
the row.

Under `simul` the hiring queue (10c, 10d) is split as under `shuffled` (K4),
using the same permutation of the tick, and inside each part the units are
ranked by part 3 above like any other.

The modes of ADR-0003 choose part 3 for the whole tick: `SeededPriority` (the
draw; the default), `StableIdOrder` (the key alone), `HostPriority` (the
host's rank, required for every unit of the phases it names, complete and
without repeats, recorded as an input and replayable; core validates and
applies it and does not invent it). `ProRata` turns on the share groups
below; without it their members are ordinary units. The default, "by kind of
resource", is: the host's rank where given; share groups on; the draw
elsewhere. Protection and rank that belong to a world stay inputs of the
host even where they replace the draw.

### Shares

Some rules divide one divisible thing among claimants instead of ranking
them. A share group is one unit of the order.

**Who may form one.** Proposals of one rule and one subphase that each have a
single alternative, ask for whole lots of one thing that declares one lot
size, and whose other claims are on things no other unit of the tick claims.
A member must need no contested cap or count, must not be a transaction over
several accounts, and must not be able to invalidate another member.
Whatever does not meet this is an ordinary unit of the order. A
configuration that mixes lot sizes on one shared thing is refused when
validated.

**Which groups exist.** One, proposed: creditors of one kind whose debts fell
due on the same tick, on one debtor's balance (**Decision 4**). They are
eligible only where the rule's cap on repayments a turn is not reached by the
cohort; a cohort that would exceed the cap is ranked as ordinary units, so
the cap is never a shared claim.

Not groups: the subsidy among the employers of a site is one transaction of
the office, which divides its own pool by payroll, rounds down and keeps the
dust, as today (`regime.rs:10497-10518`); it is not arbitration. Gangs taxing
bystanders collect over several wallets before they distribute
(`gain.rs:286-366`) and are ordinary units.

**How a group divides**, when the pass reaches it:

1. Members whose requirement is false, or whose own private claims do not
   fit, are left out, with the reason.
2. Demand is each member's lots asked. If there is none, nothing is granted.
3. Supply is the free lots of the thing, respecting its floor. The amount to
   grant is the lesser of supply and total demand.
4. Each member gets the whole part of (amount to grant × its demand ÷ total
   demand), with checked arithmetic. This never exceeds its demand.
5. Lots left go one each to members not yet satisfied, by largest remainder;
   ties by the draw with the domain `REMAINDER`, then by the member's key.
   The grants sum to the amount to grant.
6. The grants and the members' private claims are deducted together, once. A
   member granted zero has no effect and no charge.

Weights other than the amount asked, and caps other than the amount asked,
are not supported; a rule that needs them is not a group.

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

What is free starts as the budget of the tick (K1).

For each unit, in the order of the tick:

1. If it is a share group, divide it (K2).
2. Otherwise take its alternatives in its own ranking. Skip an alternative
   whose requirement is false, or whose bundle does not fit what is free
   (floors included). Admit the first that passes, and subtract its bundle.
3. If none passes, the proposal is not admitted.

### What it guarantees

- Given the frame, the seed, the rules revision and the set of proposals,
  each unit receives the first alternative of its own ranking that is
  feasible against the units before it, or its group's allocation. **A later
  unit cannot change that.**
- The result is a function of those inputs alone. The order in which
  proposals were computed, and the number of threads, do not enter.
- It ends after one visit of each alternative.

It does not promise that whoever holds a thing came earlier in every case
where a proposal went without: a proposal may fail because one of its things
was short from the start, while a later unit takes another thing the first
had also asked for. That is not a loss to a later unit; the first could not
have been admitted whoever came after.

It does not search for the assignment that admits the most proposals. A unit
early in the order takes its first choice even where its second would have
let two others in.

### Reasons for not being admitted

Kept apart, each recorded with its evidence:

- **Short from the start:** the frame's budget never covered the bundle.
- **Contended:** the budget covered it, and earlier units consumed it. The
  typed `ContendedLost`, naming the thing and those units. Only this is
  contention.
- **Requirement false:** who or what was missing, and the admission that
  made it so, if one did.
- **Zero share:** a group member whose share came to nothing.

A tick with more units or alternatives than the host's limit is refused
before publication, like today's limits; nothing is cut short.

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

In this causal order: a proposal event for each unit (the frame's tick, its
alternatives, claims and requirements); then arbitration events (the unit's
place in the order and why: phase, priority, rank or draw, key; the
alternatives tried and why each was skipped; for a group, the lots asked, the
exact shares, the remainders and the grants); then admission and settlement
events, caused by the proposal and by the arbitration. These are events with
real causes, not explanations rebuilt by a viewer.

## K4. The drawn order for `shuffled`

`shuffled` keeps the tick as it is today, reading each other's writes. Only
the order of people in the decision phase and in idle travel changes.

One permutation of all the configured actors is drawn each tick:
`drawn_order` with the domain `ORDER` and round 0. Then, as today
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
   after the decisions. Proposed: yes.
2. **Two acts that each stop the other** (two attacks): the one earlier in
   the order happens (proposed). Both happening would need a rule of its own.
3. **Follow-ups on the next tick.** Accept the delays (tax on P, subsidy on
   P+1, employer on P+2, allowance used from P+3), or keep named chains in
   one tick.
4. **Creditors of one kind and one due date on one debtor:** shares by amount
   owed, where the turn's cap allows (proposed); or ranked by the draw like
   any others. Older debts always come first.
5. **The caps** (64 cases, 64 loans, 16 debts a turn; attempts and successes
   counted apart): keep, taken in the order of the tick (proposed); raise; or
   remove under `simul`.
6. **One pass in one order, no rounds and no ceiling.** This replaces two
   answers of 2026-12-19: the exact resolver with a ceiling, and "nobody of
   higher priority loses to somebody of lower" read thing by thing. What is
   kept: nobody's result can be changed by a unit later in the order.
7. **Order between kinds of rule.** The phases of today (proposed), with the
   lenders regrouped as marked; or the lenders kept one after another as
   today; or the order of the plan of 2026-10-28 with the regime's place
   decided anew.
8. **The seat:** as today, a vacancy with capture declared stops a coup,
   even when the capture fails. Proposed: keep. Asked only to confirm.
9. **What the host injects can be spent in the same tick** (proposed, as
   today), or only from the next, as the plan of 2026-10-28 has it.
10. **A debt paid in full in the tick it is judged:** the court reads the
    frame and may still convict, and the conviction is undone when the
    payment is seen (proposed, the plain reading of the frame); or the
    lender's repayment and the court's case about one debt are made one unit
    so the payment is seen.

## Departures from earlier approved text

- ADR-0003 and the plan of 2026-10-28 have losers try their next alternative
  on the residue, in at most two rounds, and never displace. This contract
  has every proposal take its first possible alternative in one pass.
- The plan of 2026-10-28 orders pre-claims as inputs, deliveries, production
  and maintenance, contracts and payments, autonomous admissions. This
  contract uses today's phases, which agree with it and add the regime.
- ADR-0003 names four arbitration rules for the tick. Here they are modes of
  the last part of the order, with shares by group.
- ADR-0003's `SeededPriority` is one permutation of actors for the tick.
  Here the draw ranks units inside a subphase, and a second draw breaks ties
  of remainders. Both, and the refusal to reuse what is released in the tick,
  apply to `simul` only. `shuffled` uses one permutation of actors a tick and
  reuses as today.
- The plan of 2026-10-28 makes commands claims on N. Here what the host
  injects is in the frame (Decision 9).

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
