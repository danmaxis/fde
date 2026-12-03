# Arrears and debt recovery

**Status:** proposed 2026-12-02. No code yet. Three decisions marked **(user)** are open.

**Order:** on 2026-12-02 the user approved moving contract arrears onto the obligations
ledger and adding a regime-declared recovery ladder for overdue debts, with two
additions (deterrence; organizations as debtors) and one requirement: interest and
inflation must change the amount owed before a debt is closed. It starts after the
circulation exit gate, which passed the same day (stage-2 ledger, slice 23).

**Idea in one line:** what a society does to someone who does not pay is declared by its
regime table; what is owed, who may take what, and conservation are fixed in core.

## What exists today (read 2026-12-02)

- **Obligations** (`crates/fde-core/src/world/obligations.rs`): debtor and creditor
  accounts, a resource, principal, due tick, optional simple late interest, statuses
  open, defaulted, settled, written off. Only the debtor's owner can pay; only the
  creditor's owner can declare default or write off. Wage debts and tax debts already
  live here. Nothing happens to a debt when its debtor dies; it can no longer be paid.
- **Contract arrears** (`crates/fde-core/src/economy.rs`): a count of contract periods
  that did not settle, because the provider lacked the goods or the customer lacked the
  pay. It is not an amount and names no debtor. An active contract catches up by itself
  at the next funded period or dispatch. A cancelled or failed contract keeps its count
  and nothing ever collects it. `world/logistics/contract_replay.rs` re-derives the
  count independently and must match exactly.
- **Justice** (`crates/fde-core/src/justice.rs`, `world/cases.rs`): cases, evidence,
  findings, and orders by competency and jurisdiction. A custody order detains. A
  seizure order is recorded and moves nothing. There is no sentence, no exile, no
  killing as a penalty, no offence for unpaid debt, no auction.
- **Taking without consent:** none in core. The runtime pays a resident's tax debts for
  them from what they hold (`regime.rs`, `run_office`), which is already a garnishment
  in all but name.
- **Prices:** the runtime holds one multiplier per market; core has no price level.
- **Decisions:** people weigh need, earnings, cost, risk and principles. Nothing weighs
  their own debts or the risk of punishment for them.

## Fixed whatever the regime

- Conservation: seized goods and money move; nothing is created or destroyed. Auction
  proceeds are real payments by real buyers.
- Locality: a seizure moves holdings only between accounts at the same site.
- Authority: every taking and every penalty is checked in core against a legal order
  issued and executed by organizations holding the competency, for an obligation that
  is past due. The runtime cannot seize by a plain transfer.
- Record: a debt that ends unpaid ends as written off, with the cause, never silently.
- Idempotency and replay: every step has an input id and replays to the same hash.

## Slices

Each is test-first, with the full verification before its commit.

### A1 — amount owed: indexation beside interest (core)

**Proposed rule (user):** an obligation may declare `indexed: true` at creation. Core
gains a price level per site and resource, an integer percent set by the host as an
ordered, audited input (the runtime sets it from the market multiplier it already
keeps). The obligation records the level at creation. At any tick:

- indexed principal = outstanding principal × current level ÷ level at creation,
  rounded down to the resource's precision, and **never below the outstanding
  principal** (falling prices do not shrink a debt);
- late interest is computed on the indexed principal, simple, as today;
- a payment covers interest first, then the indexation surcharge, then principal.

Without `indexed` a debt behaves as today. A site with no level set is "unknown", not
100: an indexed debt cannot be created there.

### A2 — garnish (core command, runtime step)

A core command lets the executor of a legal order pay a past-due obligation from the
debtor's account, up to the amount owed and never below a declared protected balance.
The runtime's tax collection moves onto it. The regime table gains
`recovery: Vec<RecoveryStep>`, each with a delay after the due tick; the first step
kind is `garnish { share_ppm, protected }`.

### A3 — seize and auction

Step `seize`: the order's executor moves the debtor's goods at the site into a custody
account, and offers them through the existing local trade offers at the market price.
Proceeds pay the debt; what is left after the debt and what is unsold return to the
debtor. Nothing is sold to an account that cannot pay.

### A4 — prosecute

Step `prosecute`: the creditor's regime opens a case with the allegation `unpaid_debt`
through the existing case stages; a guilty finding allows a custody order for a
declared term. A detained debtor's debt stays owed and garnishable; release ends the
custody, not the debt.

### A5 — exile and death (user)

Steps `exile` and `kill`, for tables that declare them. Both need new core state:
exile is a legal status that removes the person from the site's work, trade and
residence; death as a penalty is an executed order linked to its case, unlike today's
unexplained death observation. In both cases the remaining debt is first collected
from what the person leaves at the site (seizure, as A3), and the rest is written off
with the cause.

### A6 — organizations as debtors

The same ladder for an organization ends differently: after garnish and seizure of
stock, the last step dissolves it. Its remaining holdings pay its creditors in order of
due date, the rest of its debts are written off, and its accounts pass to the declared
successor. The flexible employer of the circulation phase is the first test case.

### A7 — deterrence (decision scoring)

A declared `DebtRule` beside the wealth rule: while a person has a debt past due, paid
work is weighted up and optional spending down, in proportion to the delay and to the
severity the table declares for its next recovery step. Nobody chooses to default
today, so deterrence acts through earning and spending, not through a "pay or not"
choice.

### A8 — contract arrears (user)

**Proposed scope:** an active contract keeps its catch-up count, which works and is
mirrored in the replay. What changes is the end of a contract: when it is cancelled or
fails with periods outstanding, each outstanding period becomes an obligation of the
side that fell short (goods owed by the provider, pay owed by the customer), and the
count is cleared. That requires recording, per period in arrears, which side was short.
From there the debts follow the ladder like any other.

## Acceptance for the phase

Two tables on the same shocked world, population 30, three seeds, with one debtor
person and one debtor organization pushed past due:

- **Civil table** (garnish, then seize and auction, then prosecute): the debt is
  recovered or written off on the record; nobody is exiled or killed.
- **Harsh table** (garnish, then seize, then exile or kill): the debt is closed sooner
  and at least one debtor leaves or dies.
- In both: money and goods are conserved at every tick, every taking names its order
  and obligation, no step runs before its declared delay, and each run replays to its
  hash. The two tables differ in recovered amount, time to close and people lost.
- Deterrence: with the debt rule, the share of debts that go past due is lower under
  the harsh table than under the civil one.

## Left out

Inheritance and estates beyond what the debtor holds at the site; secured loans and
collateral; compound interest; courts' fees; a UI for the ladder.
