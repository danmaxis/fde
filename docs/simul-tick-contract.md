# simul-tick contracts

Status: **approved by the user on 2026-12-19** (validation V1), as draft 4
with the ten answers recorded at the end. Nodes K1 to K4 of
[the simul-tick plan](plans/2026-12-19-simul-tick.md). Where a passage says
"proposed" or "Decision n", the answer at the end settles it.

It rests on the four inventories in
`docs/handoffs/2026-12-19-inventory-simul-*.md`. Line numbers are of commit
`e864fed`. Draft 1 was reviewed by Codex (GPT-6.3-Astra), verdict rework:
`docs/handoffs/2026-12-19-review-simul-tick-contract-round1.md`. Draft 2
replaced arbitration by rounds, shown to break its own guarantee, with one
pass in one order; its review, also rework, is
`docs/handoffs/2026-12-19-review-simul-tick-contract-round2.md`. It accepted
the single pass and asked for a strict order, a defined group allocation, an
explicit budget for authority, and the constraints of dispatch. Draft 3
answered it; its review,
`docs/handoffs/2026-12-19-review-simul-tick-contract-round3.md`, found the
guarantee and the arithmetic of shares sound and the document ready after
listed changes. This draft makes them.

Questions for the user are marked **Decision** and gathered at the end, with
the answers.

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

The budget of the tick is kept beside the frame, for every account and
resource. It is not the frame's balance read again.

- It starts as what is available in N: balance less existing holds, each
  counted once (`actions.rs:699-706` already excludes reservations).
- Authority is processed in order. The budget **rises only by an accepted
  injection** by the host (**Decision 9**). `Inject` and `Transfer` are
  distinct inputs (`lib.rs:2873-2890`): a transfer debits the giver's budget
  and does not raise the receiver's.
- Every accepted debit to somebody else, and every new hold, is deducted
  once.
- Settling against a hold its owner already had consumes that hold and does
  not charge the budget again.
- Every other credit and every release, of money, goods or capacity, is set
  apart until publication. This holds between inputs too.
- After the frame nothing raises the budget.
- Commit replays the sum of all deductions and all invalidations against
  this budget, atomically.

The budget, the host's ranks and the host's limits are part of what a plan is
bound to.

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

Where the two would do the same thing, there is one. A delayed stage of an
origin replaces that origin's ordinary stage. Each window of revenue is
processed once. Declarations of an allowance for one payer and resource that
fall on one tick are one record, for the next tick; what is used this tick is
charged to the allowance of the frame only (today a new allowance counts the
same tick's wages, `obligations.rs:2167-2227`, and the two declarations would
carry one id, `regime.rs:3109-3111`, `10039-10055`). A production that missed
its tick and is tried again, and one newly due on the same schedule, are two
units told apart by their due tick.

The chain of the tax, on a period tick P: levy and collection on P; subsidy
paid on P+1; the employer's turn that counts it on P+2; the allowance that
turn declares admits workers from P+3. Until a first allowance is declared
there is no limit, as today. **Decision 3** asks whether these delays are
accepted.

### Chains found, and what happens to each

| Chain today | Under `simul` |
|---|---|
| Goods land (contract arrivals; the planner's landings, which today come after local contracts, `lib.rs:1684-1714`, `planner.rs:941-951`), then are used or sold | Land on T, usable on T+1 |
| Maintenance done, then production's availability | One transaction of the place: one maintenance job may cover several schedules, is charged once, and each production may still fail alone (`maintenance.rs:49-128`) |
| Price and wage set, then used | Published together; used from T+1 |
| Tax: levy, collection, subsidy, employer's cash, allowance, repayment | Levy and collection one transaction of the office; a levy stands when collection fails; ledger marks advance through N only. The rest by follow-ups |
| Repay a lender, then borrow again | Borrow from T+1 |
| A debt partly repaid, enforced, and later judged | Repayment (6a) and enforcement (6b) are separate units about one obligation. A payment in full, admitted, makes the enforcement and any finding of an unpaid debt still pending false: they are skipped, and the hearing is held on T+1 on what is then owed. A part payment leaves only the enforcement that was declared beforehand for what remains. What stays unpaid stays owed. This is invalidation; it enables nothing. Today the verdict sees the payment (`regime.rs:6465-6481`), and a finding once made is not undone by a later payment (`regime.rs:8021-8059`, `cases.rs:2324-2382`). **Decision 10** |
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
| A seat of an office | (organization, office): its number of places | Whole places | Titular holders; a suspended titular holder fills it |
| A transition of a contract or a shipment | (contract or shipment, stage) | No | |
| A person's main membership; one personal action a tick | (person) | No | |
| A place in solitary; one way out | (jail), (opening) | Whole places | Occupants; each opening by itself |
| A person as the object of one act | (person, kind of act) | No | One case an offender (`regime.rs:7224`) |
| The planner's order caps | (run), (organization) | Whole orders | |
| Load of a route for a resource | (the route's ordered places, resource) (`economy.rs:4165-4184`) | By the unit | Shipments in transit, blocked or diverted (`economy.rs:1467-1511`) |
| Load of a transport pool | (pool, profile), in normalized units, until released | By the unit | The same shipments (`economy.rs:4180-4212`) |
| The cap of one stage of a court | (court, stage) | Whole cases | Cases in that stage (`cases.rs:2183-2199`), beside the shared staff above |
| Acting cover of a seat | (organization, office, acting) | Whole places | Apart from the titular places |

Blocks of a jail are balanced by occupancy and have no hard limit
(`regime.rs:8205-8226`): they are not claimed; the block is assigned at commit
in the order of the tick. `capacity.rs:98-123` only registers pools.

Two claims of one alternative on one thing are summed. A thing with an
interval is claimed for the whole interval and refused whole if any tick of
it is full. A floor on an account (the payroll floor, a borrower's floor, a
protected amount) holds across all the debits it applies to, together: two
lenders who may each take down to a floor of five from ten leave five
between them, not each. A debit the floor does not apply to is not limited
by it.

### The order of the tick

One strict total order of the **units** of the tick. A unit is a proposal or
a share group. Units are compared by these parts, in turn:

1. **Phase and subphase**, enumerated below.
2. **Class:** a follow-up due before a regular unit.
3. **The rule's own priority**, a typed value, the same type for every unit
   of one subphase and class; empty for most rules.
4. **The host's rank** for the phase where the host gives one; otherwise
   **the draw**: `fde_core::draw`, domain `ARBITRATION`, the tick, the
   subphase as the alternative, round 0, and as the entity a number derived
   from the unit's key.
5. **The unit's key**, which is unique and tagged by its kind: (rule, origin,
   subjects, occurrence). The occurrence comes from the canonical records the
   unit is made from, never from the order of computing. Two units with the
   same key are an error of the tick.

Nothing else decides. The order in which units were computed never does.

Share groups are formed before ranking: the proposals of one rule, in one
subphase and class, with equal priority, on one shared thing, of one cohort
(below). A group's key holds all of these and the sorted keys of its
members, so a follow-up group and a regular one never collide. A host's order
ranks units and cannot split a group.

Phases and subphases follow the code of today, with two regroupings that are
**new policy** and are marked. **Decision 7.**

- Today each lender repays, recovers and lends before the next lender starts
  (`regime.rs:3429-3432`, `9855-9875`); here all repayments come before all
  recoveries, and all lending after.
- Today all maintenance runs, then all production (`maintenance.rs:145-160`);
  here a maintenance job and the productions that depend on it are one
  transaction.

The rows were checked against the code by the reviewer where a line is
given. Each family's rows are checked again, line by line, at its node (G1 to
G4) before its code is written; a row found wrong there is corrected in this
document, and a change of precedence comes back to the user.

| Phase | Subphase and unit | Priority of the rule | Key's subjects |
|---|---|---|---|
| 1 Scheduled work | 1a contract arrival | | shipment |
| | 1b a maintenance job with the productions it covers (new policy) | | maintenance schedule |
| | 1c production with no job due, covered by an earlier job or needing none | | schedule, due tick |
| | 1d local contract period due | | contract |
| 2 Planner | 2a remittance landing; 2b goods landing | | lane, shipment |
| | 2c remittance (`planner.rs:1221-1254`) | | lane |
| | 2d settlement; 2e making good | oldest obligation first | lane, obligation |
| | 2f order with its funding | the agenda: tier, owner rotation of the frame, favoured | lane |
| 3 Prices | 3 price and wage of a market (claims nothing) | | market |
| 4 Tax | 4a levy and collection; 4b subsidy and transfers to residents (follow-up; `regime.rs:10496-10520`) | | office, taxpayer; office |
| 5 Employers | 5a allowance; 5b repayment of wages owed; 5c measures | oldest debt first | employer, obligation |
| 6 Lenders | 6a repayment of a loan due | oldest due first | lender, obligation |
| | 6b recovery step on a debt | the step reached | lender, obligation |
| | 6c a new loan (new policy: after all 6a and 6b) | | lender, borrower |
| 7 Court | 7a prosecution of a debt, its aftermath, exile (`regime.rs:4649-4666`) | | case |
| | 7b the jail's reckoning (`regime.rs:8145`) | | jail |
| | 7c a case already open | the case's age | case |
| | 7d a case waiting to open | a hostage held first; then age | case |
| | 7e trial of an escape | | case |
| | 7f restitution; 7g freeing hostages (`regime.rs:7177-7206`, `7285-7315`) | | case |
| 8 Loyalty | 8a marks; 8b cooling; 8c recovery of suspicion; 8d plant; 8e loyalty moves; 8f merge back; 8g breakaway; 8h recruit; 8i capture; 8j coup; 8k merger; 8l contest for a seat; 8m filling a seat; 8n opening a seat; 8o leak, relations; 8p disclosure by inquiry; 8q extraction; 8r testing; 8s exposure and what follows; 8t gain; 8u suspicion after gain; 8v credit (`allegiance.rs:3853-3885`, `4259-4268`) | standing (loyalty, then longest membership) where the rule ranks people | organization and the people it is about |
| 9 Wage recovery | 9 enforcement step on a wage debt | oldest debt first | profile, employer, obligation |
| 10 Actions | 10a the bound; 10b the favoured; 10c the queue's first part; 10d its second part | | person |
| 11 Idle travel | 11 a journey | | person |
| Any | a follow-up due, before the regular units of its subphase (part 2) | that subphase's priority | its key |

Within a case, choosing the investigator is not ranking units: the fastest
free investigator is chosen for the case (`court.rs:52-85`); the person's
time is the claim. Cases are ranked against each other by the priority in
the row.

Under `simul` the hiring queue (10c, 10d) is split as under `shuffled` (K4),
using the same permutation of the tick, and inside each part the units are
ranked by part 3 above like any other.

The modes of ADR-0003 choose part 4 for the whole tick:

- `SeededPriority`: the draw everywhere; no share groups.
- `StableIdOrder`: no draw; the key decides, its subjects' IDs compared
  before its origin.
- `HostPriority`: the host's rank, required for every unit of the phases it
  names, complete and without repeats, recorded as an input and replayable;
  core validates and applies it and does not invent it. The draw elsewhere.
- `ProRata`: share groups on; a set of proposals that may not form a group
  is ranked by the draw.
- The default, "by kind of resource", is the mix the user chose: the host's
  rank where given; share groups on; the draw elsewhere.

Protection and rank that belong to a world stay inputs of the
host even where they replace the draw.

### Shares

Some rules divide one divisible thing among claimants instead of ranking
them. A share group is one unit of the order.

**Who may form one.** Proposals of one rule, subphase and class that each
have a single alternative and ask for whole lots of one thing that declares
one lot size. Each debits that one balance and credits its own destination.
All have the same floor and the same priority, and their other requirements
do not touch each other. No member may be able to invalidate another, and no
other unit may hold a competing enforcement claim on a member's obligation.
Whatever does not meet this is an ordinary unit of the order. A
configuration that mixes lot sizes on one shared thing is refused when
validated.

**Caps.** Before ranking, each cap that applies must be shown to cover every
unit that could draw on it in its scope, with equality counting as covered.
If one does not, every unit of that scope is an ordinary unit; groups are
never formed after looking at what is left.

**Which groups exist.** One, proposed: creditors of one kind whose debts fell
due on the same tick, on one debtor's balance (**Decision 4**).

Not groups: the subsidy among the employers of a site is one transaction of
the office, which divides its own pool by payroll, rounds down and keeps the
dust, as today (`regime.rs:10497-10518`); it is not arbitration. Gangs taxing
bystanders collect over several wallets before they distribute
(`gain.rs:286-366`) and are ordinary units.

**How a group divides**, when the pass reaches it:

1. Members whose requirement is false, or whose own private claims do not
   fit, are left out, with the reason.
2. Demand is, for each member, the whole of what it is owed, in lots, not
   clipped to what the debtor has. With debts of 100 and 10 and ten to give,
   the grants are 9 and 1 (`regime.rs:9805-9814`). If there is no demand,
   nothing is granted.
3. Supply is the free lots of the thing, respecting its floor. The amount to
   grant is the lesser of supply and total demand.
4. Each member gets the whole part of (amount to grant × its demand ÷ total
   demand), with checked arithmetic. This never exceeds its demand.
5. Lots left go one each to members not yet satisfied, by largest remainder;
   ties by the draw with the domain `REMAINDER`, then by the member's key.
   The grants sum to the amount to grant.
6. The grants and the members' private claims are deducted together, once. A
   payment reduces what remains owed by the lots granted, never by the lots
   asked. A member granted zero has no effect and no charge, and still
   counts as one attempt.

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
Caps on attempts and caps on successes stay separate, as in the code
(`regime.rs:10145`, `10447-10451` count attempts; `9798`, `9833` successes):
an attempt is counted when a unit is examined, admitted or not; a success
only when it is admitted.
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
- An admission stands as admitted even when work it started is interrupted by
  a later admission (K1, invalidation); the interruption is its own event.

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

A tick with more proposals or alternatives than the host's limit is refused
before publication, like today's limits; nothing is cut short. The limit
counts proposals, so a group counts as its members.

### The ceiling

With one pass there are no rounds, and a ceiling of rounds has nothing to
bound. The user chose an exact resolver with a ceiling when the procedure had
rounds. **Decision 6** asks to confirm the single pass, which is exact and
needs none. A bound on the work of one tick remains as the host's limit
above, which refuses the tick and never changes a result.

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
   after the decisions. Somebody the host releases acts from the next tick,
   like anybody released. Proposed: yes.
2. **Two acts that each stop the other** (two attacks): the one earlier in
   the order happens (proposed). Both happening would need a rule of its own.
3. **Follow-ups on the next tick.** Accept the delays (tax on P, subsidy on
   P+1, employer on P+2, allowance used from P+3; no limit on wages until a
   first allowance exists, as today), or keep named chains in one tick.
4. **Creditors of one kind and one due date on one debtor:** shares by amount
   owed, only where the conditions for a group hold (proposed); or ranked by
   the draw like any others. Older debts always come first.
5. **The caps** (64 cases, 64 loans, 16 debts a turn; attempts and successes
   counted apart): keep, taken in the order of the tick (proposed); raise; or
   remove under `simul`.
6. **One pass in one order, no rounds and no ceiling.** This replaces two
   answers of 2026-12-19: the exact resolver with a ceiling, and "nobody of
   higher priority loses to somebody of lower" read thing by thing. What is
   kept: nobody's result can be changed by a unit later in the order.
7. **Order between kinds of rule.** The phases of today with two changes
   (proposed): lenders regrouped (all repayments, then all recoveries, then
   all lending) and maintenance joined to the productions it covers. Or
   today's order kept in those two places as well. Or the order of the plan
   of 2026-10-28, with the regime's place decided anew.
8. **The seat:** as today, a vacancy with capture declared stops a coup,
   even when the capture fails. Proposed: keep. Asked only to confirm.
9. **What the host injects can be spent in the same tick** (proposed, as
   today; injection only, not transfers or other credits), or only from the
   next, as the plan of 2026-10-28 has it.
10. **A debt paid in full in the tick it would be judged:** the payment stops
    the enforcement and the finding, and the hearing is held on the next tick
    on what is then owed (proposed). Or the court judges on the frame and may
    convict a debt just paid, which needs a rule for review, custody,
    succession and history afterwards.

### The user's answers (2026-12-19)

Asked as interactive questions; the option chosen, word for word.

| Decision | Answer |
|---|---|
| 1 Authority | "Autoridade antes (Recomendado)" |
| 2 Acts that each stop the other | "Vale o primeiro na ordem (Recomendado)" |
| 3 Follow-ups | "Aceito os atrasos (Recomendado)" |
| 4 Creditors of one date | "Rateio pelo valor devido (Recomendado)" |
| 5 Caps | "Manter, pela ordem do tick (Recomendado)" |
| 6 Arbitration | "Passada única (Recomendado)" |
| 7 Order between kinds of rule | "Fases de hoje + 2 mudanças (Recomendado)" |
| 8 The seat | "Manter como hoje (Recomendado)" |
| 9 Injection | "Injeção gasta no mesmo tick (Recomendado)" |
| 10 A debt paid when it would be judged | "Pagamento suspende o julgamento (Recomendado)" |
| Approval | "Aprovar e fazer push (Recomendado)" |

Decision 6 replaces the answer of the same day in the plan, "Exato com teto
de segurança".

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
