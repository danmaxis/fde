# simul-tick contracts (draft)

Status: **draft, not approved.** Nodes K1 to K4 of
[the simul-tick plan](plans/2026-12-19-simul-tick.md). No code of the
simultaneous tick is written before the user approves this document. It rests
on the four inventories in `docs/handoffs/2026-12-19-inventory-simul-*.md`;
line numbers are of commit `e864fed`.

Questions for the user are marked **Decision** and gathered at the end.

## Words

- **N**: the state published at the end of the last tick.
- **Frame**: the state every rule of this tick reads. One for the whole tick.
- **Rule**: one step of the tick that decides something: an actor's choice of
  action, an employer's turn, a lender's turn, a case, a takeover.
- **Proposal**: what a rule wants to do, computed from the frame alone. It
  lists its effects and the claims they need.
- **Claim**: an amount of one scarce thing a proposal needs.
- **Bundle**: all the claims of one proposal. A proposal is admitted with its
  whole bundle or not at all.
- **Tier**: a class of claims that is served before another on the same thing.

## K1. The frame of the tick

### What the frame is

1. The clock moves to the target tick.
2. **Inputs** are applied in canonical order, as today: status inputs resolved
   by the host first, then the others. Deaths and custody the host declares
   take effect here. This is the only serial step that reads its own writes,
   because inputs are already ordered and authoritative.
3. The result is the **frame**. It is fixed until publication. It is
   identified by the epoch, the target tick and the hash of N; a plan made
   for another frame is refused whole.

Everything after reads the frame only: balances, stocks, holds, needs,
beliefs, positions, offices, memberships, cases, prices, allowances.

### What a tick may not do

- **A receipt of this tick funds nothing in this tick.** Goods landed, wages
  paid, a subsidy, a repayment, a released hold: all are spendable from the
  next tick. Today arrivals feed production and sales in the same tick
  (`lib.rs:1676-1685`), the subsidy feeds the payroll (`regime.rs:3221`), and
  a borrower who repays can borrow again at once (`regime.rs:9900`). Under
  `simul` each of these waits one tick.
- **No rule reads another rule's result of this tick.** A price set this tick
  is used by buyers next tick. An allowance declared this tick admits workers
  next tick.
- **Holds that exist in the frame stay.** They are counted once, before any
  new claim.

### One proposal may have several effects

The court finds somebody guilty, issues the order and detains them in one
call (`regime.rs:9457-9520`). That is one actor acting on one case: one
proposal with ordered effects, applied together or not at all. It is not
contention and it does not wait a tick. The same holds for a seizure with its
sale and remittance (`regime.rs:4005`), a liquidation with its dissolution
(`regime.rs:3552`), a deposition with its successor, a breakaway with its
departures and founding (`allegiance.rs:3340`).

The rule: **effects of one proposal may depend on each other; proposals may
not depend on each other.**

### Invalidation

Some effects make other proposals impossible: a person detained, killed or
held this tick cannot also start work. These are resolved before arbitration:

1. Proposals that detain, kill, take captive or release are arbitrated first
   among themselves (they are in the tiers below).
2. Proposals of a person who is detained, dead or captive as a result are
   withdrawn, with a reason. Their claims return to the budget.
3. A person released this tick acts from the next tick. (Today they act the
   same tick, `lib.rs:1815-1839`.)

No utility is computed again. A cascade that would need new results waits for
the next tick.

### Order of the tick under `simul`

1. Clock, inputs, frame.
2. Every rule proposes, in any order, from the frame.
3. Invalidation.
4. Arbitration (K3), by tier (K2).
5. Commit: one writer applies admitted proposals in canonical order: tier,
   then the proposal's stable key (rule kind, then the actor, employer,
   lender, case, lane or organization it is about). New numbers (shipment,
   contract, obligation, order, organization, group, account, event) are
   given here, in this order, never while proposing.
6. Needs advance, and benefits of actions settle, together.
7. Prior activities and journeys progress.
8. Validation, hash, publication of N+1, as today.

A draw that today is keyed by a number given in creation order (route loss by
shipment number, `lib.rs:230`) is keyed under `simul` by the stable key of the
proposal.

### Rules that run on period ticks

The regime runs when `tick % period_ticks == 0` (`regime.rs:3198`). Inside one
run its rules feed each other. Under `simul` a rule whose input is another
rule's result waits. Waiting a whole period would change the worlds deeply.
So: **a follow-up runs on the next tick, not the next period.** The tax is
levied on tick P; the subsidy it funds is paid on P+1; the payroll that uses
it is decided on P+2. Each follow-up is recorded as pending in saved state,
with the tick it is due.

**Decision 1** asks whether this is accepted, or whether some chains are to
be kept within one tick by making them one proposal of one actor.

### Chains found, and what happens to each

| Chain today | Under `simul` |
|---|---|
| Goods land, then are produced with or sold (frame, planner, prices) | Land on T, usable on T+1 |
| Maintenance done, then production's availability | One proposal of the schedule's owner: maintenance and production of one place together |
| Price set, then used by buyers | Buyers use the price of the frame |
| Tax levied, collected, subsidy paid, employer's cash, allowance, repayment (`regime.rs:3202-3256`) | Levy and collection: one proposal of the office. Subsidy: T+1. Allowance and repayment: from the employer's frame cash |
| Allowance declared, then workers admitted (`actions.rs:709`) | Workers are admitted against the allowance of the frame |
| Repay a lender, then borrow again (`regime.rs:9900`) | Borrow from T+1 |
| A debt repaid, then not punished (`regime.rs:4328`) | Recovery steps on a debt and its repayment are one proposal of the lender about that debt: the latest step reached, or the repayment, never both |
| Verdict, order, detention | One proposal of the court about the case |
| Detention, then no decision | Invalidation, this tick |
| Release or escape, then acts | Acts from T+1 |
| Conviction read by the gang's answer the same tick (`gain.rs:216`) | Read on T+1 |
| A gang founded, then joined by a later inmate (`regime.rs:8832`) | Joined from T+1 |
| A way out opened, then followed (`regime.rs:1075`) | Followed from T+1 |
| Capture of a vacant seat, then the coup's skip, then filling seats (`allegiance.rs:3864-3868`) | All claim the seat; tiers decide (K2) |
| Takeover, then favoured hires the same tick | Favoured from T+1 |
| Coup fails, plotters leave, then defect at once | Defect from T+1 |

## K2. Claims

### What can be claimed

| Thing | Identity | Divides | Held in the frame by | Found at |
|---|---|---|---|---|
| Balance of a resource in an account | (account, resource) | By the unit | Existing reservations | `actions.rs:740-788`, `contracts.rs:1039-1059` |
| A payer's wage allowance | (payer, resource): amount and count | Count: no. Amount: by whole payouts | Nothing; declared each period | `actions.rs:706-727` |
| Staff of a service, and its quota a tick | (provider, service, tick) | By whole uses | Uses already admitted | `services.rs:640-680` |
| Units of a capacity pool | (pool, interval) | By whole units | Units in use | `capacity.rs:98-123` |
| A seat of an office | (organization, office) | No | A titular or acting holder; a suspended titular holder still fills it | core appointment |
| A vacancy an employer hires for | Same as the allowance's count | No | | `regime.rs:2820-2847` |
| An investigator; a court slot | (court, person); (court, stage) | No | A case they are on | `court.rs:57-89`, `cases.rs:2171-2201` |
| A place in a block, in solitary, through a way out | (jail, place) | By whole places | Occupants | `regime.rs:8219`, `1290`, `1101` |
| A person as the object of one act | (person, kind of act) | No | | one case per offender, `regime.rs:7224`; one recruit, one victim |
| A planner's order caps | (run), (organization) | By whole orders | | `planner.rs:1031`, `1037` |

A claim names the thing, the amount, and the interval where the thing has one.
A bundle is checked whole: the action's costs, its provisions, its payouts
that are not deferred, the allowance, the service's staff.

**Money alone cannot be shared for an action with a fixed benefit.** A share
applies only where the action declares that it accepts whole lots; then cost,
payment and benefit all scale by the lots granted, and zero lots charge and
grant nothing.

### Tiers

On one thing, a higher tier is served in full before a lower one sees what is
left. Within a tier, the rule of the thing's kind decides.

1. **Holds of the frame.** Not claims; subtracted first.
2. **Authority.** The effects of inputs are already in the frame. Proposals of
   the court and of whoever executes its orders (custody, seizure under an
   order, garnishment under a standing order, restitution).
3. **Obligations due**, in the order the code fixes today for a debtor's
   money: tax, then loans, then wages owed, then other debts
   (`regime.rs:3202`, `3429`, `3438`). Within one kind: oldest due first; then
   by share of what is owed (**Decision 2**).
4. **Scheduled work**: contract periods due, maintenance, production.
5. **Organizations' choices**: the planner's orders and funding, lending,
   rescue, takeovers.
6. **People's choices**: actions, travel.

**Decision 3** asks to confirm this order, which today is partly the order of
the code's phases and partly policy.

### Rule within a tier, by kind of thing

| Thing | Rule | Why |
|---|---|---|
| A debtor's balance among creditors of one kind | Oldest due first, then shares by amount owed, largest remainders, leftover unit by draw | Decision 2 |
| A provider's stock among orders | Shares by amount asked, whole lots | Divisible, no precedence |
| A funder's cash among lanes it funds | The planner's agenda order, as today, with the draw where lane ID decides | The agenda is a declared policy |
| An allowance's count; a vacancy | Bound workers first; then the hiring queue's rotation; within a group, the draw | K4 |
| A lender's cash among borrowers | The draw | No precedence declared |
| A subsidy among employers | Shares by payroll, as today; the dust by draw | Already a share (`regime.rs:10497`) |
| A service's staff | The draw among those of equal need | |
| A seat | Capture, then the coup, then filling: each a sub-tier; within one, standing (loyalty, longest membership), then the draw in place of ID | The order of today (`allegiance.rs:3864`) |
| An investigator | Fewest cases, then the draw; cases by age | In place of ID |
| A court slot; a cell place; solitary; a way out | Cases and inmates by age of the case, then the draw | In place of first processed |
| A person as recruit or victim | Standing of the claimant, then the draw | |
| Bystanders' stock taxed by gangs | Shares among the gangs present | In place of organization ID (`gain.rs:248`) |
| Anything where the host gives an order | The host's order, complete and without repeats, recorded as an input | World policy belongs to the host |

"The draw" is `fde_core::draw` with the domain `ARBITRATION`, the tick, the
thing's identity as the alternative, and the claimant as the entity. A
leftover unit of a share uses the domain `REMAINDER`.

Core checks, whatever the rule: nothing is granted beyond what is free;
integer arithmetic is checked; a share's grants sum to what is free when lots
allow, and the residue is recorded otherwise.

### Cases with no obvious rule

- **One payer's allowance wanted by workers at several sites.** One
  allowance, one tier, the hiring rule above.
- **A staff member of a service who also proposes an action of their own.**
  Their own action is a person's choice (tier 6); serving is not a claim on
  them unless the service names them. Where it does, serving wins: it was
  promised by the provider.
- **Two holds on one balance for one proposal** (a cost and a provision from
  the same account): summed before the claim is made.
- **A capacity used over several ticks.** Claimed for the whole interval at
  once; refused whole if any tick of it is full.
- **The caps "at most 64 a turn" and "16 debts each"** (`regime.rs:7229`,
  `9798`, `10451`). Today they cut later IDs. Under `simul` a cap is a claim
  on the count, by the rule of its tier. **Decision 4** asks whether the caps
  stay.

## K3. Arbitration of bundles

### Input

All proposals left after invalidation. Each has ranked **alternatives** (the
first is what it wants most); each alternative has a bundle. A rule with one
thing to do has one alternative.

### Procedure

Priority between two claimants on one thing is fixed for the tick: tier, then
the rule of the thing's kind. It does not change between rounds.

1. Every proposal stands on its first alternative.
2. **Round.** For each thing, the claims of the standing alternatives are
   served by priority until the thing is used up. A bundle with every claim
   served is **tentative**. A bundle with any claim unserved is **refused**
   this round, and all its claims are released.
3. Because releases free things, step 2 is repeated with the same standing
   alternatives until no bundle changes state. (A bundle refused for one
   thing may have been holding another that a lower-priority bundle needed.)
4. Each refused proposal moves to its next alternative, if it has one. If any
   moved, go to 2. A tentative bundle can be displaced in a later round by a
   claimant of higher priority that arrives on its thing; it then moves to
   its own next alternative.
5. When nothing moves, tentative bundles are **admitted**. Proposals with no
   alternative left **lose**, with the reason: the thing, the rule, who holds
   it.

For shares, step 2 computes the shares of the standing claims, turns them
into whole lots, takes for each bundle the smallest count its claims allow,
releases the rest, and makes one further pass over the residue in order of
remainder and draw.

### It ends

A proposal only moves down its list, and lists are finite. Inner repeats
(step 3) only refuse or confirm. So the procedure ends after at most the
total number of alternatives of all proposals.

### The guarantee, and the ceiling

- **Guarantee.** When the procedure ends on its own: no proposal lost a thing
  to a claimant of lower priority on that thing, for any alternative on its
  list.
- **Ceiling.** A declared number of rounds, part of the pipeline's
  configuration, default **64** (**Decision 5**). If reached: the tick records
  an event `arbitration_ceiling` with the round count and the proposals still
  moving; tentative bundles that are jointly feasible are admitted; everything
  else is released, with the reason "rounds exhausted", distinct from "nothing
  left". The guarantee then holds only for alternatives examined.
- A plan is bound to its frame. Commit checks each admitted bundle against
  the frame's budget again without scoring anything; a plan that does not fit
  fails whole and the tick is not published.

### What is recorded

For each contested thing: the claimants, their tier and priority key, the
rule, what each was granted, the residue, the round. For each proposal: the
alternatives it tried and why each failed. These are events with real causes,
not explanations rebuilt by a viewer.

## K4. Tiers of precedence for `shuffled`

`shuffled` keeps the tick as it is today. Only this changes: wherever the
table below says "ID", the order is `drawn_order` for the tick with the
domain `ORDER`.

| Step | Order today | Under `shuffled` |
|---|---|---|
| Bound workers admitted first (`lib.rs:1824-1831`) | Ascending ID | The group stays first; inside it, the draw |
| The hiring queue (`regime.rs:2830-2834`): those after the last hired, then the rest | Ascending ID in each group | The two groups stay; inside each, the draw |
| The rotation point (`regime.rs:2837`) | The last hired in asked order | The last hired in the drawn order of the group; it stays a person, and "after" means after them in the drawn order of the tick it is read in (**Decision 6**) |
| Favoured hires (`favours.rs:128`) | The favoured, ascending, then the rest | The favoured stay first; inside each part, the draw |
| Other actors of the decision phase | Ascending ID | The draw |
| Travel of the idle (`travel.rs:315`) | The actors' order | The draw |
| Everything else (planner, prices, regime, justice) | As today | Unchanged |

Core gains a way to admit a batch in a given order; the present one, which
requires ascending IDs (`actions.rs:184`), stays as it is for `sequential`.

Events are still emitted in ascending ID, so that a reader of the events sees
the same shape; who won is in the admission results.

## Decisions asked of the user

1. **Follow-ups.** A rule that needs another rule's result of this tick runs
   on the next tick (not the next period), and is saved as pending. Accept,
   or keep named chains inside one tick as one actor's proposal?
2. **Several creditors of one kind on one debtor.** Oldest due first and then
   shares by amount owed (proposed), or oldest first and then the draw, or
   the host's order?
3. **The order of tiers:** authority, obligations due (tax, loans, wages,
   others), scheduled work, organizations' choices, people's choices.
4. **The caps** of 64 cases, 64 loans and 16 debts a turn: keep them as
   claims, raise them, or remove them under `simul`?
5. **The ceiling of rounds:** 64 by default.
6. **The hiring rotation under `shuffled`:** as described, or frozen to
   today's rule by ID?
7. **Released the same tick.** Today somebody released or escaped acts in the
   same tick. Proposed: from the next tick.

## Not settled by this document

- The exact wire form of proposals, claims and the arbitration events. It
  follows approval, with nodes P1 to A2.
- Whether the host's precedence may evict a hold of an earlier tick. Proposed
  no; it would be a new rule and is asked before it is built.
- The readers did not read all of core. Clamped additions to loyalty may not
  commute with a set to full (`found_innocent`); if so, loyalty changes of one
  tick are summed and applied once, and a set wins over additions. To be
  checked at G4.
