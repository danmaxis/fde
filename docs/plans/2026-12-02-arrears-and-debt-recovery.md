# Arrears and debt recovery

**Status:** decided 2026-12-03. In progress: A1, A1b (grace, fee, compound), A2, A2b,
A3 (forced sale, not an auction) and A4 are built; see the stage-2 ledger.

**User decisions, 2026-12-03:**

1. Indexation is upward only: prices can raise a debt, never shrink it.
2. Exile and death are built in this phase, and so are the other harmful consequences
   of debt found outside civil law: "when cartels go for family members, life sentence,
   slavery work to pay debts, etc".
3. How arrears work "depends on type of contract. Borrowing money from banks have
   different arrear mechanisms than loan sharks". The arrears terms therefore belong to
   each debt, set by its creditor, not to one global rule.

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

**Rule (decided):** an obligation may declare `indexed: true` at creation. Core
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

### A1b — arrears terms belong to the debt (core)

Each obligation carries its own arrears terms, declared by the creditor when the debt is
made and fixed for its life:

- **grace:** ticks after the due tick before anything but interest happens;
- **interest:** simple (as today) or compound, with its rate and period; a one-time late
  fee; indexed or not (A1);
- **acceleration:** whether one missed instalment makes the whole remaining loan due;
- **collateral:** goods or an asset pledged at creation, which the creditor may take
  first and without a court where the regime allows it;
- **recovery profile:** which ladder the creditor uses, by id, from those the regime
  table declares.

The regime table declares the recovery profiles and, for each, who may use it and
whether it is lawful. Two are enough to show the difference the user named:

| | bank loan | loan shark |
|---|---|---|
| interest | simple, moderate, indexed | compound, high |
| on a missed instalment | grace, late fee, then acceleration | no grace, the debt grows |
| first recourse | collateral, then the lawful ladder through an order | private enforcement by the creditor's own organization |
| lawful | yes | only where the table says so; elsewhere the lender itself can be prosecuted |

Wage debts, tax debts and supply contracts get profiles the same way (A8).

### A2 — garnish (core command, runtime step)

A core command lets the executor of a legal order pay a past-due obligation from the
debtor's account, up to the amount owed and never below a declared protected balance.
(Correction, 2026-12-03: the tax on wages is withheld in the turn it is levied, before
it is due, so it is not a late debt and stays as it is.) The regime table gains
`recovery: Vec<RecoveryStep>`, each with a delay after the due tick; the first step
kind is `garnish { share_ppm, protected }`.

### A2b — lenders (added 2026-12-03)

People only owe late debts once someone lends to them, so the recovery ladder needs
lenders first. The regime table declares `lenders`: an organization account that lends
a fixed sum to each living resident at its site who holds less than a threshold, on the
lender's own terms (due date, interest, arrears terms, index), while it keeps a
reserve. A borrower repays a due loan from what it holds above the threshold. Recovery
steps then apply to the loans left unpaid.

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

### A5 — exile and death

Steps `exile` and `kill`, for tables that declare them. Both need new core state:
exile is a legal status that removes the person from the site's work, trade and
residence; death as a penalty is an executed order linked to its case, unlike today's
unexplained death observation. In both cases the remaining debt is first collected
from what the person leaves at the site (seizure, as A3), and the rest is written off
with the cause.

**Exile, decided by the user on 2026-12-03:** "we could leave the individual to be
released from its current faction. In a way he could join other afterwards or remain
unfactioned". Exile is therefore not a new status: an executed exile order ends the
person's membership of their current organization through the existing departure
(offices go through succession or cover). The person stays in the world, so the debt
stays owed and collectable; it is not written off. Death is built as first described.
Joining another organization afterwards needs a plain "join" command that core does
not have yet.

### A5b — harms outside civil law

Further recovery steps, available only to profiles whose table declares them. Each is a
recorded act by a named organization against a named person, for a named debt; none
creates or destroys money or goods.

- **Debt bondage:** the debtor is bound to work for the creditor. The work is real work
  with real output; the wage is credited against the debt at a declared rate, which may
  be set below the interest so the debt never ends. The person cannot leave the site or
  choose other work while bound.
- **Kin liability:** the debt, or a declared share, is extended to the debtor's
  household or kin, who become debtors on the record. It also passes to them when the
  debtor dies, flees or is exiled.
- **Harm to kin:** a relative is taken hostage (detained by the creditor's
  organization, not by a court), injured or killed to force payment. Injury lowers the
  victim's capacity to work; it never reduces the debt.
- **Life custody:** custody with no term, by court order or by the creditor.
- **Violence against the debtor:** injury as a warning, before killing.
- **Stripping:** everything the debtor holds is taken, with no protected balance, and
  kept by the creditor instead of being auctioned.
- **Flight:** not a step but a response. A debtor facing these steps may leave the
  site; the debt stays open against them and, with kin liability, falls on who remains.

**Decided by the user on 2026-12-04:**

- Injury: "No physical work, then heals". An injured person cannot do physical work
  for a declared number of ticks, then recovers; critical lasts longer.
- Kin: "Scenario declares households". Each scenario lists households as groups of
  people, validated and versioned; generated worlds assign residents to households
  deterministically from the seed.
- Bondage: "Bound to an employer entry". The bound person fills a position of an
  employer the profile names, before free workers; the wage goes to the creditor
  against the debt at a declared rate; they cannot leave the site or take other work
  until it is cleared.

**Built so far (2026-12-04):** violence against the debtor (`Harm`, step `injure`);
households (`World::declare_households`, carried in the scenario's world) and kin
liability as a taking from a household member's account that pays the debtor's own debt
(`Take.from`, profile flag `kin`). Kin liability creates no second debt, so the
creditor's claim is never counted twice. Generated worlds assign households from the seed when asked
(`LaboratoryOptions.household_size`). Debt bondage (`Bind`, step `bond`): the bound
work only for the named employer, cannot travel, and are offered work first; a garnish
step of the same profile takes the wage, so the "declared rate" is that step's share.
Harm to kin (`Harm.victim`): under a profile with `kin`, a relative is injured when
the borrower cannot be. Killing without an order (`Slay`, private step `slay`): the collector kills a relative
first where the profile reaches the household, then the debtor; the debt stands.
Hostages (`Abduct`, private step `hostage`): a member of the debtor's household is held,
one for a debt; free when the debt is closed, when the creditor is dead or dissolved,
or when the court that tries offences finds the taking guilty and frees them under a
protection order. Not built: life custody, flight, records lost (A10).

**Decided by the user on 2026-12-05 (verbatim answers):**

- Hostages, when the hostage is let go: "paid debts, court frees (if the faction deals
  like this), also there could be a clearance if loan shark or faction who lent the
  money that is dead/extinguished (or if they lose their credit records, a loan shark
  might remember its biggest and most recent loans my memory. A faction that loses its
  credit records, by burn books or datacenter explosion gets compromised on
  recollecting debts, so they might have to fall on human memory that is able to recall
  much less and less reliably)."
  - Read as three releases: the debt is paid; a court frees the hostage, where the
    scenario's court tries offences; the creditor is dead or dissolved.
  - And a new idea, slice A10 below: a creditor can lose its credit records.
- Killing for a debtor who is already dead: "No, stop at death".
- A lender's own members borrowing from it: "Yes, but not the collector".
- Which missed contract periods become debts (A8): "All three": a side that lacked
  goods or money, a side that deferred, and a shipment lost on the way (owed by the
  provider who failed to deliver).

Where a table makes a step unlawful, using it is an offence that the justice system can
prosecute, so a civil regime with a loan shark inside it is expressible.

**Decided by the user on 2026-12-03:** core allows force without legal authority,
recorded as an offence ("Allow, as an offence"). This overrides the "Authority" line
under "Fixed whatever the regime": an act without a standing order from a competent
organization is possible, conserves money and goods, and leaves an offence on the
record naming who did what to whom.

### A6 — organizations as debtors

The same ladder for an organization ends differently: after garnish and seizure of
stock, the last step dissolves it. Its remaining holdings pay its creditors in order of
due date, the rest of its debts are written off, and its accounts pass to the declared
successor. The flexible employer of the circulation phase is the first test case.

**Decided by the user on 2026-12-03:** dissolution is court-ordered: a court's
dissolution order replaces the indebted organization's own consent, the receiving
organization still consents, and only organizations a scenario marks as dissolvable can
be dissolved ("Court-ordered, respect the mark").

### A7 — deterrence (decision scoring)

A declared `DebtRule` beside the wealth rule: while a person has a debt past due, paid
work is weighted up and optional spending down, in proportion to the delay and to the
severity the table declares for its next recovery step. Nobody chooses to default
today, so deterrence acts through earning and spending, not through a "pay or not"
choice.

**Built 2026-12-04:** `DebtRule { full_after_ticks, earning_boost_percent,
spending_penalty_percent }` in the decision weights. The pressure is the delay of the
person's latest open debt, linear up to `full_after_ticks`. It does not yet read the
severity of the next recovery step (that lives in the runtime table), and no scenario
declares the rule.

### A8 — contract arrears by contract type

Supply contracts get their own arrears terms, like any other debt. An active contract keeps its catch-up count, which works and is
mirrored in the replay. What changes is the end of a contract: when it is cancelled or
fails with periods outstanding, each outstanding period becomes an obligation of the
side that fell short (goods owed by the provider, pay owed by the customer), and the
count is cleared. That requires recording, per period in arrears, which side was short.
From there the debts follow the ladder like any other.

#### A8 — how it is built (2026-12-07)

Two slices.

**A8a — who fell short, and debts at the end.** Each time periods go into arrears the
contract records how many, which side fell short and why:

| Why | Side recorded |
|---|---|
| shortage at settlement | whichever side lacked what the periods needed: provider (goods), customer (pay), or both |
| deferral (`DeferPeriod`) | the side that deferred |
| lost shipment | the provider |
| the uncovered periods a cancellation or suspension sweeps up | nobody: the reason is the ending, not a shortfall |

Catching up clears the record with the count. When a contract is cancelled or fails,
each recorded shortfall becomes a debt in the same transaction: the provider owes the
customer the goods of those periods, the customer owes the provider the pay of those
periods, due at once, kind `supply`. Periods where both fell short, and periods with no
side on record (older snapshots, swept-up periods), make no debt and stay in the count:
unknown is not treated as somebody's fault. The attributed periods leave the count.

Decisions of mine, not confirmed: "both short" makes no debt; a debt for goods is owed
in the goods themselves, not in money; the debts carry no interest until A8b.

Consequence to confirm with the user: a debt for a missed period is one-sided, as the
plan says. A provider who later hands over the missed goods is not paid for them, and
a customer who pays for a missed period receives nothing for it.

**A8b — late terms and recovery.** A contract declares the late terms its debts are
born with (interest, grace, fee, compounding, indexation), and supply debts follow a
regime recovery profile like wage and tax debts; the replay shows them.

### A11 — lawful servitude, voluntary and forced (user request, 2026-12-05)

The user asked (verbatim): "Is there a scenario where the faction supports voluntary
and forced slavery (they are kinda different) to end loan debts. When the governing
faction does support, it might send police faction to deal with this. Choose how this
could reflect on an unpaid debt."

There is none today: bondage exists only as a loan shark's unlawful act. The choice
was left to me; this is what I chose, to be corrected by the user.

A regime table may declare servitude lawful. Then three things differ by kind:

| | Voluntary | Forced, by court order | Unlawful (exists) |
|---|---|---|---|
| Who starts it | the debtor, before or during the ladder | the court, as a ladder step | the creditor's collector |
| Who enforces it | nobody; the debtor may leave | the police: the profile's executor, an organization other than the court | the collector |
| The debt while it lasts | frozen: no more interest or fees | frozen at the sum the order names | keeps growing |
| What pays it | a declared share of the wage; the debtor keeps the rest | the whole wage above a protected balance | whatever a garnish step takes |
| Other steps meanwhile | none | none | all of them |
| How it ends | paid, or a declared maximum term, then the rest is written off | the same | only when paid |
| Leaving early | allowed: the freeze ends and the ladder resumes where it was | an offence by the debtor, tried by the court | impossible while bound |
| On the record | a contract, not an offence | a legal order and its execution | an offence by the collector |

So lawful servitude ends a debt in bounded time, which is the point of supporting it,
and a loan shark's bondage never does. A person in any of the three works only for the
named employer and cannot travel.

**Built 2026-12-05.** Core: a debt carries its servitude; `Indenture`, `Leave`,
`Sentence` (under a new `Servitude` court order) and `Discharge`; interest and the late
fee stand still while it lasts. Regime: step `servitude` for a lawful profile, carried
out by the profile's executor, and `indenture` (the offer of voluntary servitude, with
a share of holdings paid each turn and a number of `places`). Kind
`daily_life_lending_servitude`: the court orders, the Generator Directorate executes.

Differences from the table above, all mine:

- voluntary entry is limited to a declared number of places at a time; without it
  every debtor volunteered and nobody was ever sentenced;
- the order names the debtor, not a sum; the debt stands still on its own record;
- indexation to a price level still moves the principal during servitude;
- nobody leaves yet: core lets a voluntary servant leave, but no rule or host command
  does it, and escaping a sentence is refused rather than tried as an offence;
- a police that refuses is not built, only a police without authority.

**User, 2026-12-05:** "Go ahead, build servitude first then hostages. Also add to the
roadmap where hostages kept for long could be converted to slaves (not just forced, we
could have an option where the hostage offers itself to pay the debt)".

### A12 — hostages into servitude (roadmap, user request 2026-12-05)

After hostages (A5b) and servitude (A11) exist: a hostage held longer than a declared
time may end up working off the debt in the debtor's place. Two ways, as with
servitude itself:

- **forced:** the holder puts the hostage to work for a named employer; lawful only
  where the table makes servitude lawful and a court orders it, otherwise one more
  offence by the holder;
- **offered:** the hostage offers themself to pay the debt. It is their decision,
  under a declared rule, and it frees them from being held.

**Built 2026-12-05, the offer only.** A private profile with a hostage step may
declare `hostage_work {after_ticks, employer, terms}`: a hostage held that long offers
to work the debt off, on `voluntary`, `harsh` or `bondage` terms. Not built: the holder
forcing a hostage to work (a second offence, or lawful by court order where the
holder's faction makes servitude lawful); choosing the terms by who the debtor is to
the holder.

Either way the debt is the debtor's; what the hostage's work pays is credited to it,
and the servitude ends as A11 says (paid, or the term). To design: whether an offered
hostage gets the voluntary terms (a share of the wage, freedom to leave) when the
alternative was captivity; whether the debtor then owes the hostage; and what a court
does on finding a hostage working for a debt that is not theirs.

**Decided by the user on 2026-12-05 (verbatim answers), for A11 and A12:**

- Which terms a hostage who offers themself gets (a volunteer's, harsher than a
  volunteer's, or the loan shark's bondage with no terms): "These three modes might
  depend on how the loan shark personality is or how the faction usually handles (it
  could be easier on ex-allies and cheaters and harsher on enemies, or even the
  opposite)".
  - Read as: all three exist, and which applies is declared by the holder's profile.
    Choosing by who the debtor is to the holder (ally, former ally, cheater, enemy)
    needs relations between factions and people that the world does not record yet;
    not built, to design.
- The holder forcing a hostage to work with no court order: "A second offence and
  lawful servitude, depending upon factions or individual (if someone is being kept
  hostage by a loner)".
  - Read as: lawful by court order where the holder's faction makes servitude lawful;
    a second offence otherwise, and always for a holder who is a person alone.
- Does the debtor owe the hostage what they worked off: "No".
- The cap on voluntary places: "Keep the cap".

#### A12b — built 2026-12-05: who puts the hostage to work, and terms by who the debtor is

- **Who** (`hostage_work.by`): `offer` (the hostage, no offence), `force` (the
  holder's collector, no order: the bondage of the hostage as a second offence, each
  taking from them one more, the debt keeps growing; bondage terms only), `court`
  (the court of the holder's faction orders the hostage into servitude, an executor
  carries it out and takes what they hold; harsh terms only). A holder who is a
  person alone has no court and forces, whatever is declared.
- **Terms by relationship** (`hostage_work.relations`, first match wins, default
  `terms`): own faction, former member, robber of the holder (the "cheater", read
  from the robbery record), ally and enemy (from the holder organization's recorded
  trust and hostility toward the debtor's organization), a named faction, a named
  person, unaffiliated. Easier or harsher is whatever the table declares.
- **The hostage's own decision**: `unless_debtor_can_pay` — the hostage offers only
  while the debtor holds less than the debt.
- A court that frees a hostage ends their servitude or bond as well.

### Decisions of 2026-12-07 (user, verbatim) on the open items

Build order: "Tests, then contract arrears (Recommended)" — the untested relationship
kinds and other test weak spots, then A8, then A10, then the smaller items.

- **Lost credit records (A10):** "Biggest and most recent (Recommended)" — each
  person who remembers recalls a small declared number of debts, picked by size and
  recency; a loan shark their own, a faction whichever members handled the loans;
  the rest is uncollectable until proven some other way. Amounts are not misremembered.
- **Police refusing an order:** "Yes, by declared stance and also by relationship" —
  the executing faction has a declared stance per kind of order, and may also refuse
  by who the order is against.
- **After a refusal:** "Appoint another executor (Recommended)" — another faction
  with the authority to execute, if one exists; otherwise the order stands
  unexecuted and is recorded as refused.
- **Flight:** "Offence plus pursuit (Recommended)" — leaving a court-ordered
  servitude is an offence the court can try, the debt resumes growing and the time
  away does not count; a debtor who leaves the district is out of reach until they
  return or the lender has someone there.
- **Indexation during servitude:** "Declared per profile".
- **Life custody:** "Yes, a court could do this but if they are some faction with
  little democracy or regard for opposite parties and humano condition". My reading,
  not confirmed: a lawful last step available only where the ordering faction's
  recorded character allows it; how that character is read from the world is to be
  settled against what the institutions record when the slice is built.
- **Leaving voluntary servitude:** "When they can pay it off (Recommended)" — plus a
  host command to make a person leave.

### Decisions of 2026-12-08 (user, verbatim) on what the 2026-12-07 slices left open

- **Catching up on a missed contract period:** "Catching up revives the exchange
  (Recommended)" — when the provider delivers the missed goods the customer owes the
  price for them; when the customer pays late the provider owes the goods.
- **Shortage on a local contract:** "Arrears, then fail after a limit (Recommended)" —
  a shortage creates a debt for the missed goods; the contract fails only after a
  declared number of missed periods in a row.
- **Lost shipments:** "Yes, from declared route risk (Recommended)" — a scenario
  declares a loss rate per route, drawn from the world's seed; a route with no
  declared risk loses nothing.
- **When a volunteer can pay the debt off:** "Declared per profile" — each recovery
  profile states whether any money held counts or only money above what the person
  keeps to live on.
- **Price rises held back by a price-fixing servitude that ends early:** "Forgive
  them (Recommended)" — time served under fixed prices stays fixed; only rises after
  the servitude ends count.
- **Custody for life:** "Government form plus a declared stance (Recommended)" — the
  faction must be ruled by one office or one leader and also declare that it
  disregards the human condition.
- **Servants fleeing on their own:** "It should depend on profile. Some people just
  wont accept any enprisonment and some will give up hope and comply." My reading,
  not confirmed: "profile" is the person's own character, so a table declares which
  recorded trait of the servant decides, and a servant on the unwilling side of it
  flees while one on the other side serves the term out.
- **Custody that every executor refuses:** "Try in absence, sentence waits
  (Recommended)" — the case is opened and decided; the sentence is recorded as
  unexecuted and carried out if an executor later accepts.

### Decisions of 2026-12-12 (user, verbatim) on what the 2026-12-08 slices left open

- **Behaviour in custody:** "About flight, enprisonment should be expanded to have
  such behaviours such as flight, resistance or bad behaviours". Built as three
  behaviours a table declares for the people its court holds, each decided by the
  prisoner's own recorded trait: resisting being taken (taken later, held longer),
  misconduct inside (each incident lengthens the custody, up to a declared count),
  and escape (out after a declared wait, the time away does not count, each escape
  lengthens the custody, a declared number of attempts, brought back only where the
  table has somebody go after them).
- **Contract penalties:** "contracts detailed enough should allow some penalties on
  faulty doings or not fulfullings". Built as penalties a contract declares in its
  late terms, in its pay: per period missed for a shortage, per period put off, per
  period lost on the way, and once for the side whose shortage failed the contract.
- **A sentence that waits:** "waiting sentence, if the process still exists
  somewhere, in a document or persons still remember it, it is valid. But if a whole
  city is vanished where the judge is located, and the records are gone, the
  sentence disappears too". Built: a host command makes a court lose its records. A
  sentence passed before that and not yet carried out stays valid while the
  creditor's books (or a living keeper of them) show the debt, or a living member
  of the court was there; with none of these it lapses.
- **Where a faction's stance lives:** "stance: whatever is more diverse and close to
  real world dealings". My choice: each faction declares its own disregard and for
  whom (everybody, or kinds of people read from its own record of members, friends
  and enemies, or named factions and persons). Its court holds those people for
  life and anybody else for a term. The declaration stays in the versioned regime
  table, so a faction changing its stance is a recorded revision.
- **Reviving the exchange:** the user asked for a plain explanation; nothing to
  build.

### Decisions of 2026-12-12, second round (user, verbatim answers)

The user asked: "Clear those gaps. Make interactive questions things you might think
I should pick".

- **When a contract penalty falls due:** "Declared per contract" — each contract
  states whether a penalty is owed at the moment of the fault or only at the end for
  periods never made good.
- **What an escape from prison costs:** "Declared per table" — each table states
  whether an escape is tried as its own offence or only lengthens the custody.
- **Good behaviour:** "Yes, declared per table (Recommended)" — a table may declare
  a trait and bounds for well-behaved prisoners and a share of the term they are let
  off; never for custody for life.
- **One command that destroys a place:** "Yes, one command per location
  (Recommended)" — naming a location kills everybody residing there and destroys
  the records of every court and lender whose members all lived there.
- **Trials under way when a court's records are lost:** "They lapse too, by the same
  rule (Recommended)".
- **Prisoners already held:** "Held until the jailer is gone too" — they stay held
  only while the executing faction has a living member.
- **Which shipped world declares the new options:** "Add them to the servitude
  world".
- **The replay:** "Everything in the debts panel (Recommended)" — cases with their
  acts, fugitives, penalties, lost shipments, and a control for a court losing its
  records.

### Decisions of 2026-12-13 (user, verbatim answers) on what the second round left open

Asked: "Clear those gaps too, ask me what I should pick".

1. Where penalties and lost shipments are shown: "Add to servitude world (Recommended)"
   — a supply contract over a route that loses some shipments, penalties declared.
2. Disregard shown in a world: "Yes, in the servitude world (Recommended)" — a last
   step of life custody only for those the court's faction disregards.
3. A destroyed place: "Stock and routes go too (Recommended)" — goods there are
   destroyed, recorded as a loss, and routes to and from it close.
4. Travellers and residents away: "All spared, as now (Recommended)".
5. A lapsed trial: "Closed as lapsed (Recommended)" — a distinct core outcome, closed
   without a verdict, neither guilty nor innocent, history kept.
6. Escape cost: "Only one applies (Recommended)" — a table declares the flat extra
   time or the trial, not both.
7. Repeat escapes: "Yes, up to the table's limit (Recommended)" — each tried as its
   own case.
8. Character numbers: "Keep, tunable in replay, but we can keep in kind that this
   will depend also on NPC personality and perceived chance and risks. 300 people
   inprisoned by one guard might just flee or submit the guard."

Direction noted from answer 8, not built in this round: whether somebody held flees,
resists or submits should come to depend on their personality together with the chance
and the risk they perceive, including how many are held against how many hold them; a
large number held by one guard may flee or overpower the guard. Today the rule is a
trait within declared bounds and nothing else.

### Decisions of 2026-12-13, second round (user, verbatim answers)

Asked again: "Clear those gaps too, ask me what I should pick".

1. Who owns the supplying store in the servitude world: "New supplier firm
   (Recommended)" — the generator store goes to a separate supplier organization,
   which owes a penalty when a shipment is lost or late.
2. What else dies with a destroyed place: "Everything there (Recommended)" — reserved
   and in-transit goods are destroyed, businesses seated there stop, supply lanes
   touching it close; debts owed to or by those businesses stay on the books.
3. The debt of somebody held for life: "Stop collecting (Recommended)" — the debt
   stays open, no garnishment runs while the person is held for life.
4. An office holder suspended over a case that lapses: "Returns to office
   (Recommended)" — the holder returns, the temporary holder ends service, history
   records a lapse and not proven innocence.
5. Escapes from an offences sentence: "Yes, same rules (Recommended)".
6. What the Configuration tab may change: "Thresholds only (Recommended)" — nothing
   to build.
7. Recordings: "Yes, save it (Recommended)" — the custody state per saved frame;
   older files keep working from events.
8. Behaviour by numbers and risk: "Numbers and perceived risk" — escape and
   resistance become likelier as those held per guard rise, with a declared ratio
   past which the held break out together or overpower the guard; and each person
   weighs their own estimate of success against the punishment, by their risk
   aversion.
9. Who the court disregards: "Repeat escapers too" — Person 5 stays, and anyone who
   has used up the table's escape limit is disregarded as well.
10. Servitude for the disregarded: "May not volunteer only" — they cannot volunteer,
    but the court may still sentence them to work before the life step is reached.
11. A forgotten appeal: "No, finding stands (Recommended)" — as built.

### Decisions of 2026-12-13, third round (user, verbatim answers)

1. Reckoning: "Seeded draw (Recommended)" — the perceived chance decides who
   tries; whether the attempt succeeds is a draw from the run's seed at the real
   chance; a failed attempt is punished.
2. Breakout, what happens to the guards (offered: hurt, killed, taken hostage,
   left alone): "All there are possible, it will depend on several factores but
   the urge to escape may prevail. If the guard and the prisioner had some severe
   bad relation, this is the moment the escapee has to settle things."
3. The supplier firm's people: "Generator residents (Recommended)".
4. A lender at a destroyed place: "Runs its course (Recommended)" — as built.
5. Custody for life in the servitude world: "After a failed term (Recommended)" —
   somebody disregarded whose servitude ended, or who fled it, with the debt
   still unpaid is then tried and held for life.
6. Recorded-replay viewer: "Add debts panel (Recommended)".
7. Leftovers of a destroyed place: "Arrives, contract fails (Recommended)" — goods
   already on the road arrive; any contract with an end at the place is failed by
   the host, whoever is left.
8. Goods owed on a remote contract: "Ship them (Recommended)" — each planner
   period the supplier ships what it owes when it has the stock and the road is
   open; arrival settles the debt, a loss on the way leaves it owed.

### Decisions of 2026-12-13, fourth round (user, verbatim answers)

Request: "Clear those gaps. Try fill some prison behaviour and rules From prison
architect 1 and 2 or escapists 2." The rules below are generic mechanics of the
genre, declared per table; nothing of any game's names, content or look is copied.

1. Inside life, to build: "Contraband and searches, Solitary as punishment, Prison
   work pays the debt, Unrest and riots".
2. Getting out, to build: "Tunnels, Security classes, Parole hearings, Gangs
   inside".
3. A guard taken hostage (offered: freed on recapture, freed after a set time,
   exchanged for a price, fate by grudge): "All four possibilities could happen".
4. Where a personal grudge comes from (offered: recorded acts, a relation score
   per pair, both): "Both" — the score exists, recorded acts feed it, a grudge is
   hostility past a declared level.
5. An attack on a guard: "Tried as its own case (Recommended)" — an injury adds a
   declared term; a killing or a hostage-taking means custody for life where the
   table has that step.
6. Resistance: "Draw, may get away (Recommended)" — a draw from the seed at a
   declared chance, lower with more officers; success: not taken this time, tried
   again later; failure: taken at once, longer term, may be injured.
7. Write-off: "No write-off for the disregarded (Recommended)" — they serve the
   term and still owe the rest, then are tried and held for life; everybody else
   keeps the write-off.
8. Recorded file: "Save events per frame (Recommended)".

#### Fourth round — built 2026-12-13

Everything below is declared per table and off where the table says nothing.

- **Write-off.** Core has `ObligationCommand::Expire`: the creditor ends a served
  term with the debt still owed; the time served stays without interest. Where the
  table has a life-custody step, somebody the court disregards serves the term,
  still owes, and is then tried and held for life. Everybody else is written off
  as before.
- **Regard between two people.** A person holds trust and hostility (0 to 100)
  toward another, kept in the world. The table says how much each act of an
  officer adds (taken in, brought back, punished, attacked) and how much fades
  each period; a grudge is hostility from a declared level on, or an earlier
  attack on record.
- **Resistance as a draw.** At a declared chance, lower for each officer fit to
  take them, a declared number of times: got away (tried again after the delay,
  the time away not counted as served) or taken at once, with the longer term and
  a declared injury.
- **Attack on a guard tried.** Each attack is its own case once the attacker is
  held again: a declared term for an injury, custody for life for a killing or a
  hostage where the table has that step.
- **Guard hostage.** Who takes one in a breakout is a bound of character. The
  guard guards nobody meanwhile and slows the pursuit by declared ticks. All four
  ends: freed on the captor's capture; let go after a declared time; let go for a
  ransom asked of the guard's organization within a declared time, hurt if unpaid;
  killed by a captor with a grudge.
- **Inside.** Tools got with time and lost to searches on declared ticks, each
  find adding time; solitary for misconduct, a failed escape or a find, with
  nothing done while there; work for a wage paid by a declared account with a
  share going to the debt, refused by a bound of character; unrest per jail,
  rising with crowding, hunger and punishments and falling each period, a riot at
  a declared level hurting the officers and letting everybody out who may still
  escape; a tunnel dug with a tool, taking a declared number of others along
  unless a search finds it; classes of security (high for an escape, an attempt,
  an attack or life; normal for anything else on the record; low otherwise)
  saying who works, who is heard for parole and how many somebody counts among
  the crowd; a parole hearing at a declared share of the term, freeing whoever
  has nothing on the record, revoked for the rest of the term by a new case or
  offence; members of one organization making each other's escape likelier and
  going together, members of organizations hostile to each other fighting.
- **Recorded file.** The export saves, for each frame, the events since the
  previous one that the debts view reads, and what the regime keeps about jails,
  hostages and paroles. The recorded view shows court acts up to the frame.

Not built: see the ledger entry of this round.

### Decisions of 2026-12-14 (user, verbatim answers) on what the fourth round left open

Request: "Clear those gaps too, ask me what I should pick".

1. Contraband: "Real goods, smuggled (Recommended)" — a real resource, brought in
   by somebody outside from their own account, taken to the jail's account when
   found; declared kinds (a digging tool, a weapon, a means of bribing).
2. Places inside: "Blocks and a day routine (Recommended)" — blocks, a yard, a
   workshop and a solitary block, and a routine of the day by tick; searches block
   by block, fights and gang contact only where people are together, digging only
   when locked in, solitary a place with its own capacity.
3. Prison work: "Real production (Recommended)" — a declared recipe at the jail's
   workshop; inputs used up, goods into the jail's account, the wage paid from
   that; no inputs or no workshop, no work.
4. What a riot damages: "The jail's goods, The jail's capacity, Court records,
   People inside".
5. Joining gangs: "New gangs can form" — joining for protection by character,
   membership real and lasting after release, and a new organization may be
   founded inside by enough unaffiliated people of like character held together.
6. The hostage's own character: "May escape, May fight back, Holds a grudge after,
   May refuse to return,  Could be abducted to work for criminals inside the
   guard/police and some kind of fifth column".
7. Recorded run: "Add a second file (Recommended)" — the current file untouched, a
   second recorded run of the servitude world selectable in the viewer.
8. Tuning: "Tune until each shows (Recommended)" — one run of the servitude world
   within 240 ticks shows each rule at least once, with a test that says so.

### Decisions of 2026-12-14, second round (user, verbatim): people of several organizations

Raised by the user while the hostage slice was being built: "I think we didnt
thought of multi faction characters beforehand. Can you make some questions to
detail this?"

1. Belonging to several: "One main, several others (Recommended)" — one main
   membership that existing rules read, and further memberships each with its own
   start and end.
2. Secrecy: "Secret, known per observer" — a further membership is open or secret,
   and the world records who knows of each secret one.
3. Conflict between a person's organizations: "We could fuse 1 and 3 in a way that
   classifies percieved loyalty per observer. Like a suspicious guard might have
   its loyalty under scrutiny by closest pals but two steps above leadership seems
   his like any ordinary officer."
4. Limits: "Forbidden pairs are declared, Offices need main membership, Hostile
   organizations expel" and: "Forbidden pairs are mostly scenarios dependant in a
   way that is both robust and obvious. Like Fallout s Brotherhood of Steel and
   Mutants. But an Railroad insider agent could join BoS to meet its objectives.
   There could be some awesome way like you kill someone that find out you are
   undercover and you keep your secret identity. Also main faction could be
   something more meta, most people will have this faction they work. But like a
   cop, they could go full bandit if they choose and become main in a criminal
   faction."

My reading, to be confirmed (the examples name a game's factions only as an
illustration; nothing of it is copied):

- Each membership carries a true loyalty (0 to 100). A person sides with the
  higher one; character says who acts on it.
- Each observer holds their own view of how loyal somebody is to the main
  organization. Suspicious acts lower it among fellow members without an office
  (the "closest pals"), not among office holders.
- A secret membership is known to named people. The organization knows only once
  a living member who knows has had time to report. Killing that person first
  keeps the secret.
- Which organizations may not share an open member is declared by the scenario.
  An agent gets around it only with a secret membership.
- A main membership can change: somebody whose loyalty to another of their
  organizations passes that to the main one by a declared margin leaves and makes
  the other their main, and so does somebody expelled.
- The guard "turned" while a hostage is this: a secret membership in the captor's
  organization.

Added by the user while this was being built (verbatim): "Also this could allow
that a bigger faction is secretly being controlled by an smaller inner faction,
like stonemasons or secret bizarre cult." My reading: an organization is
controlled from inside when those who hold its offices secretly belong to another
organization and are more loyal to it than to their own; the world can be asked
who controls an organization, and rules that ask what an organization wants may
read that.

### A11 — breakaways and takeovers (user idea and answers, 2026-12-14, verbatim)

Request: "A thing I just thought, in worlds where new factions are spawned and
where it doesnt, perceived allegiance/loyalty could be used to spawn new factions
or takeover existing ones. Can we discuss this with some interactive questions so
we do this addendum that behaves like real and create some cool emergent
behaviour?"

1. What makes a group break away and found a faction: "Shared low loyalty, Purged
   or suspected together, A figure to follow, A grievance on record,  When a group
   spends a considerate amount of time without contact and physically away from
   original group leadership. They could merge together again if no major
   grievances occur and they come into terms (a good leader convinces merging)."
2. How a smaller inner faction takes over a bigger one: "Quiet capture of offices,
   Coup, Recruiting from within, Open merger at the end".
3. What a secretly controlled organization does differently: "Its relations follow
   the controller, Its money and goods leak, Its justice is bent, Its appointments
   are theirs" and "Secretly favor contracts, hires and goods, influence judge
   sentences and police forces (relief some minor crimes and help hiding, holding
   or destroying evidence or records)".
4. Where new factions cannot be founded: "Inner groups and takeover
   (Recommended)" — the disloyal form an inner group inside their organization
   that works toward taking it over, or defect together to an existing
   organization that will have them; the scenario declares which is allowed.

My reading, to be confirmed:

- The four causes of a breakaway are each a declared rule that can be on or off,
  and a fifth is distance: members who live away from where their office holders
  are, for a declared time, drift (their loyalty falls each period).
- A breakaway that left without a major grievance on record may merge back when
  a leader within declared bounds of character holds office on either side.
- Whether a world lets new factions be founded is declared by the scenario; where
  it does not, the same pressure makes an inner group or a defection.
- Takeover runs in this order where each is declared: recruiting from within,
  quiet capture of offices, a coup where capture fails, an open merger once in
  control.
- A controlled organization's bent justice, leaked goods, favoured contracts and
  hires, and held or destroyed records are real acts on the world's record, so a
  suspicious member can find them.

Not built yet. It follows the slices of the 2026-12-14 first round still open.

### A12 — what the allegiance rules left open (user answers, 2026-12-14, verbatim)

Request: "Can we deal with these gaps too?", pasting the six gaps reported for
people of two gangs: only the main gang reacts; no gang-style punishment; fights
go by the main gang only; with expulsion off, exposure has no consequence; others'
views are not reset when the person changes sides; a prisoner cannot end up in two
gangs.

1. What the other (secret) gang does once its member is found out: "All these
   options could happen, depending on faction terms for secret operatives if there
   is any special policy declared. Otherwise they take the member openly. An
   \"evil\" or crime organization could have the default to punish." The options
   shown were: takes them in openly; drops a burned agent; retaliates for them;
   tries to silence them.
2. Gang-style punishment by the old gang: "Beating by members (Recommended),
   Marked for death, A price to pay, Their kin too".
3. How the person behaves between the two while still secret: "Leave the choice to
   the agent, usually avoiding to not blow covers or raise grudges with true
   loyalty members."
4. How somebody comes to belong to two: "Recruited inside by a rival, Sent in as a
   plant, Host command, Joining while a member" and "The multifaction member could
   face scrutiny from members out of pure loyalty, it should be harder for a person
   join multiple faction openly."

My reading, to be confirmed:

- Each organization may carry declared terms for its secret operatives (take in,
  drop, retaliate, silence); with none declared it takes the member in openly.
- The four punishments are each a declared rule of the organization that expels.
- "Leave the choice to the agent": the person decides by their own character and
  loyalties, and by default stays out of fights between their two organizations;
  staying out is what fellow members may notice.
- An open second membership is allowed but costs: fellow members of each think
  less of the person's loyalty from the start, and joining openly is refused more
  readily than joining in secret.
- Changing sides resets what others think of them (asked as a gap; no option
  needed).

### A13 — closing the gaps of A12 and of the jail (user answers, 2026-12-14, verbatim)

Asked: "Lets close these gaps, ask me what you think I might have to choose".

1. An organization without declared terms, when one of its people is exposed
   or betrays it: **"Kind first, leader decides within"** (the kind sets
   what is allowed — a crime organization may punish and silence; the
   leader's character decides which of the allowed answers is used).
2. The price a betrayed organization demands: **"A real debt, gang-collected
   (Recommended)"** (an obligation on the ledger owed to the organization,
   with interest and inflation like any debt, collected by the
   organization's own members — pressure, beating, mark for death — never by
   the court).
3. After retaliation, and after a reported approach: **"Retaliation raises
   hostility, Reported recruiter is punished, Reporting raises loyalty seen,
   Hostility can cool down"**.
4. A smuggled weapon: **"Worse harm in fights, Helps break out, Found means a
   harder term, Can be taken or passed on"**.
5. The servitude world and the allegiance rules: **"Declare and tune to show
   (Recommended)"** (declares all of them, tuned so one 240-tick run shows
   each at least once, with a test; the second recorded file regenerated).
6. Allegiance events in recorded files and the viewer: **"Save and show,
   with a who-knows-what view"** (the exporter keeps allegiance events; an
   allegiance list with wording per act; a per-observer view: pick a person
   and see what they believe about others' memberships and loyalty at that
   frame).
7. A11 in this round: **"Yes, all of it, after the gaps (Recommended)"**.
8. Leftovers: **"Rioters keep what they take, Tunnel in the recorded run,
   More than one seed,  Ask for a general project review from Codex with
   Astra 6.2. Tell the plan so he doesnt mistake planned steps with
   reviewed-needed ones."**

Order of building: 3 and 2 (aftermath, the price as a debt), 1 (terms by
kind), 4 (weapon), rioters keep what they take, 5 with the tunnel and more
seeds, 6, then A11. None of A13 is built when this section is written.

**Status, 2026-12-15:** answers 1 to 6 and the three additions of answer 8 are
built and committed (ledger entries of 2026-12-14, the last one "A13, answer 5").
The review of answer 8 was done and its findings fixed. Open: the price as a
debt shows in no run of the servitude world (only its own test shows it), and
A11 (answer 7) is not started.

### A10 — lost credit records (user idea, 2026-12-05)

A creditor's records can be destroyed ("burn books or datacenter explosion"). After
that it collects only what people remember: "its biggest and most recent loans", "much
less and less reliably". Not designed yet. Points to settle: what destroys records (a
host command, like the robbery, and later an act in the world); what "remembered"
means in rules (a declared number of debts, ordered by amount and recency, and a
declared chance of misremembering drawn from the seed); what happens to a debt nobody
remembers (it stays on the world's record as owed but no step is taken for it, which
is distinct from written off); and whether a debtor can exploit it. Hostages held for
a forgotten debt are released.

#### A10 — built 2026-12-07

A lender declares its memory: keepers (the person who lends alone, or members of the
lending organization) and how many debts each recalls. A host command makes a lender
lose its records. From then on the lender knows the loans it makes afterwards and, of
the earlier ones, what a living keeper remembers: each keeper in the declared order
takes so many of the lender's known open loans, the biggest owed first and of equal
ones the most recent. What nobody remembers is still owed in the world and no longer
asked for: no repayment is collected, no recovery step runs, and the lender, not
knowing of it, lends to that debtor again. A keeper who dies takes what they
remembered with them.

Not built: proving a forgotten debt some other way (a debtor who admits it, a court
record, a copy held elsewhere); a keeper who misremembers (the user chose amounts are
not misremembered).

### A9 — outside hands (user ideas, 2026-12-03)

The user wants a player to be able to "mess with the simulation, like stealing the money
from all loan sharks", "or even work as collectors for them". Both follow from rules the
plan already fixes, so they are design constraints on the slices above, not new
machinery:

- **Interventions are ordinary audited commands.** A robbery is a host transfer out of
  the lenders' accounts, as the shock of the circulation gate was: recorded in the input
  log, conserving money, replayable. What follows (lenders unable to lend, debts called
  in early, harsher collection, the lender itself in arrears) must come out of the
  rules, with nothing scripted for the occasion.
- **Every recovery step names who carries it out.** The executor is a person acting for
  the creditor's organization, never the runtime itself. A step can be left to the
  simulation or assigned to an outside-controlled character, who may carry it out,
  delay it or refuse it; each of those is recorded and has consequences with the
  employer (pay withheld, the collector's own debt, dismissal).
- **Measured as an experiment:** one run in which every loan-shark profile loses its
  cash at a declared tick, against the same seed untouched: debts open, amounts
  collected, people harmed, and where the stolen money ends up.

**Built 2026-12-04:** the robbery experiment was measured with a host transfer (see the
ledger): nothing in the rules answered it. Since then robbery is an act in core
(`World::rob`, host command `rob`): a living, free person at the place takes up to an
amount from an account that is not theirs; it is recorded with its victim, and the
offence rule's court tries the robber. Restitution was added the same day: where the offence rule
declares it, the court's executor returns what a convicted robber holds above a
protected balance to the account robbed (`World::restore_robbery`). A lender may declare a
strain rule: while it holds less than a level, its recovery steps are reached earlier
for debts already late. The collector of a private profile
can be played from outside: the host command `collector_stance` makes them carry out,
delay or refuse, and a profile may declare after how many withheld turns the lender
dismisses them. Not built: calling debts in before they are due, the lender itself in
arrears, pay withheld from a collector, the collector's own debt, and a stance per
debtor or per step.

**Exposure, 2026-12-04:** two laboratory kinds ship the phase, selectable in the CLI,
the server and the replay's kind list: `daily_life_lending_bank` and
`daily_life_lending_shark` (the circulation world under the resolute table plus one
lender at the market, its recovery profile, and the court trying offences with
restitution). The replay shows their events as raw events only; no panel yet.

## Acceptance for the phase

Two tables on the same shocked world, population 30, three seeds, with one debtor
person and one debtor organization pushed past due:

- **Civil table** (garnish, then seize and auction, then prosecute): the debt is
  recovered or written off on the record; nobody is exiled or killed.
- **Harsh table** (garnish, then seize, then exile or kill): the debt is closed sooner
  and at least one debtor leaves or dies.
- **Lender comparison:** in one world, the same sum borrowed from a bank profile and
  from a loan-shark profile and then missed. The amounts owed diverge, the bank takes
  its collateral through an order, the shark's organization binds the debtor to work or
  reaches the kin, and under a civil table the shark's acts are recorded as offences.
- In both: money and goods are conserved at every tick, every taking names its order
  and obligation, no step runs before its declared delay, and each run replays to its
  hash. The two tables differ in recovered amount, time to close and people lost.
- Deterrence: with the debt rule, the share of debts that go past due is lower under
  the harsh table than under the civil one.

## Left out

Banks as institutions that take deposits (a lender here is any organization with money
to lend); estates beyond what the debtor holds at the site and what kin liability
covers; courts' fees; a UI for the ladder.

### Extralegal path, first slice (built 2026-12-03)

- Core: `ObligationCommand::Take { taker, obligation, amount, protected }`. Only the
  creditor's owner, only a debt past its grace, no order and no authority. What is taken
  pays the debt; core appends an `OffenceRecord` (offender, victim, obligation, resource,
  amount, receipt) that validation rechecks against the receipt. Offence records are
  never folded.
- Runtime: `RecoveryProfile.private`. Such a profile issues no order and takes with
  `Take`; for now it is limited to lenders and to money (garnish steps).
- Second slice (built 2026-12-03): a taking names its `hand`, the person who does it (the
  creditor in person, or a living, free member of the creditor organization), and the
  offence records them. `RecoveryProfile.collector` names that person for a private
  profile. `RegimeConfig.offences` (`OffenceRule { court, executor, jurisdiction,
  term_ticks }`) has a court try the hand of each offence on the offence record: guilty,
  custody for the term, release. One case per person at a time, in offence order.
- Still to build: force by someone who is not the creditor's own (a hired collector, a
  robber), a penalty other than custody (restitution, a fine, action against the
  lender organization), and the harms of slice A5b under a private profile.

### A11 — answers before building (user, 2026-12-15, verbatim)

1. In a world where new organizations cannot be founded, what an inner group
   is: **"Both, with a bridge"** — the option read: keep core's internal group
   as the visible record and tie it to a hidden organization used for loyalty
   and control.
2. After a coup, who judges: **"Whoever holds the court (Recommended)"** — a
   failed coup is tried by the court it attacked, unless its judges are of the
   plotters, who then bend it as a controlled organization does; a coup that
   wins holds the court and decides: the scenario declares whether it tries
   the deposed, amnesties itself, or both.
3. What moves true loyalty over time: **"Unpaid or late wages, Punished or
   purged, Promotion and office, Distance from leadership"**.
4. Merging back: **"Goods return, old offices only if vacant (Recommended)"** —
   assets, contracts and debts of the breakaway come back whole; somebody gets
   their former office back only if nobody holds it; the breakaway's own
   offices end; both histories are kept.
5. Control from inside: **"Keep it as built (Recommended)"** — more than half
   of those exercising the offices, each office counting the same, secret or
   open membership both counting; a tie controls nobody.
6. The figure to follow: **"Any, the dead too"** — a dead figure can be
   followed as a martyr; the follower with most standing leads, for good.
7. Contact that stops the drift of those away: **"Living at the same place, A
   visit, Being paid, A shipment or message"**.
8. The five readings above under "My reading, to be confirmed": **"Yes, all
   five"**.

Still not asked (addendum § 18): P1 where thresholds are declared, P4 who
works beside whom, P8 order and ties, P11 whether suspicion recovers, P13
whether secret members know each other, P14 protected characters. Where a
slice needs one of them the choice made is written in the ledger as mine.

Order of building: what moves true loyalty; the five causes and the
breakaway (founding, inner group or joint defection by what the world
allows); merging back; takeover (recruiting, capture of offices, coup, open
merger); what a controlled organization does; the servitude world or another
declares them; viewer wording.

### A14 — making the loyalty rules run (user, 2026-12-16, verbatim)

Request, with the list of gaps reported after the servitude world declared
the A11 rules: "I need you already plan tackling these gaps". The answers,
each to the question in front of it:

1. Where the full chain is shown end to end: **"A new world built for it
   (Recommended)"** — a new laboratory kind with late wages, an outpost away
   from leadership and organizations with several offices that can be
   founded and merged; the servitude world keeps the rules declared and is
   not bent to show them.
2. What a gang founded inside has: **"Leader plus lieutenants"**, and how
   many seats: **"One more seat per 3 members (Recommended)"** — a leader at
   founding, the founder with most standing; a lieutenant's seat at 4
   members, another at 7, and so on, filled by the member with most standing;
   the world declares the step; seats stay when members leave.
3. Loyalty when somebody's main organization changes: **"Start fresh, keep
   the old on record (Recommended)"** — what they feel for the new one starts
   at a value the world declares (founders at full; somebody who went over
   at what they already felt for it in secret); what they felt for the old
   one stays on the ended membership.
4. Which pieces recorded as not built are in this plan: **"Favoured
   contracts and hires, Visit and shipment as contact, Police that relieve
   or hide, Inner group with its bridge"**.
5. The court that investigates one case at a time: **"The court capacity
   should also depend on court staff being able to investigate. It takes
   people and their intelligence. Also like option 1, held back allows other
   cases to proceed."** How staff count: **"Investigators by office, speed
   by skill (Recommended)"** — each free, living holder of an investigating
   office takes one case at a time; how long it takes depends on that
   person against a declared base; no investigator, no investigation; a
   held-back case frees its investigator.
6. The seed tests: **"Keep exact seeds, add a sweep tool (Recommended)"**.
   Later the same day, when seeds 1 to 1,400 had given only two runs that
   show every line: **"Can we proceed with partial seeds and leave the
   complete seed search to the final step?"** — until the last step of A14
   a seed may be held to exactly what it is known not to show, each line
   still shown by another of the three; the coverage list is not shortened
   and the last step searches again.
   Gang seats while its people are held (asked 2026-12-16 when step 3
   began, because core lets nobody in custody hold an office): **"Leaders
   with high loyalty by its immediate subbordinates (subleaders,
   seargents...) are regarded as leaders even under custody. Otherwise they
   will/can coup with some penalty for those in custody."** Who bears the
   penalty: **"Both"** — a held leader needs more loyalty to stay, and held
   plotters count for less. Whose loyalty, to what: **"Both must hold"** —
   the lieutenants' trust in the leader and their loyalty to the
   organization, each against its own declared level. Scope: **"Founded
   ones only (Recommended)"** — gangs and breakaways; firms, courts and
   police keep the rule that a held office holder is suspended and covered.
7. The six open addendum questions: **"Ask me all six now"**.
8. The search for rules with nobody doing them: **"Audit every act, plus a
   standing check (Recommended)"**.
9. P1, where the loyalty numbers are declared: **"World, kind and single
   organization"**.
10. P4, who works beside somebody: **"Chain of command too"** — fellow
    members at the same place (the same block inside a jail), and an office
    holder also watches whoever answers to their office wherever they are.
11. P8, order and ties: **"Fixed order, then standing, then id
    (Recommended)"** — the rules run in the declared order; among people the
    one with most standing (loyalty to their side, then longest membership)
    goes first; lower id last; versioned with the pipeline.
12. P11, whether suspicion recovers: **"Cleared at once, else slowly
    (Recommended)"** — found innocent, seen as loyal again at once by those
    who know of the finding; otherwise it rises a declared step each period
    with nothing new showing.
13. P13, whether secret members know each other: **"Only through whoever
    brought them in (Recommended)"** — recruiter and recruit, sender and
    planted; a coup makes the plotters known to each other.
14. P14, protected characters: **"Host lists them and what is barred
    (Recommended)"** — a barred act does nothing and records that it was
    barred; nobody is protected unless listed.

Added the same day, while step 3 was being built (user: "can we do some
little adition to cover these scenarios", with a list of what the rules do
not cover): a faction inside a gang with no outside organization behind it;
swaying the leader's decisions; disorder caused by the leader's own choices.
How, mine and open to correction:

- **3b, the leader answers for what he orders.** What a leader ordered is
  on the record with his name. Where it fails, or one of theirs is hurt or
  dies of it, every living member trusts him less by declared amounts (all
  of them, not only the lieutenants, because 3d compares what members
  think); where it succeeds, more. Only a leader who led already when it
  was ordered answers for it. It reaches the lieutenants' "both must hold"
  test of step 3, so a run of bad orders can cost him the seat.
- **3h, getting an agent out** (user, the same day: "just add this order to
  the leader, he can delegate the extraction to a mutually trusted gang
  member"). Built right after 3b. Where somebody he sent is in danger,
  because one of the rival's has found them out and not told yet, the
  leader may order them out. He acts only on what he could know: word of it
  reaches him or it does not, by a declared chance, and the record of who
  knows is never simply handed to him. He gives the job to a free member
  where each trusts the other at least so much, or does it himself where
  there is none. The agent leaves the rival and is openly the sender's
  again. It can fail: leaving may itself expose them, and somebody in
  custody cannot walk out. Got out, the members trust him more (and he
  and whoever did it trust each other more); failed, it costs him as an
  exposure does.
- **3c, the leader's ear.** Where the world declares it, a decision the
  leader's character settles today (answer an exposure, send a plant, mark
  somebody) is settled by the character of the lieutenant he trusts most,
  if he trusts them at least so much. The act names them as `swayed_by`.
  An adviser whose advice fails loses the leader's trust.
- **3d, a clique of their own.** Members who trust one lieutenant more than
  the leader, by a declared margin, back that lieutenant when the leader's
  seat is contested. No outside organization, no new membership: it is read
  from trust each period, and only the attempt is recorded. The hidden
  group with a bridge to another organization stays in step 7.4.

- **3e, a leader who is for gain** (user, the same day: "a leader that
  doesn make direct attack its priority but it is focused on
  resource/monetary gains from the gang and improving the gang dominance
  and money also has improve his trust"). A leader within a declared
  character runs the gang for gain: while he leads it sends no plant,
  strikes nobody back and has nobody marked. It takes protection money each
  period from those around it who belong nowhere, into an account of its
  own, and shares a declared part of it among its members; every transfer is
  real. Its members trust him more for each period it took at least so
  much, and more while it is the strongest of those it is hostile to (more
  living members, then more money). A period with nothing taken costs him.
  Core gains one thing: an account opened for an organization that was
  founded, which has none today.

- **Two special scenarios** (user, the same day: "One inspired by red dead
  2, inner gang factions convincing a leader to take bid their actions; and
  inspired by godfather 1, where a well consolidated leader is seeking who
  in his inner circle is undermining him or something like that"). Original
  worlds: the dynamic is borrowed, never names, people, places or events.
  - **3f, two voices.** An outlaw band on the run whose leader hears two
    lieutenants of opposite character, one for striking and one for gain.
    Whoever he trusts more settles his decisions (3c); how those turn out
    moves his trust in the adviser and the band's trust in him (3b, 3e);
    members gather behind the one they trust (3d). It should be able to
    end either way: the band follows him, or a faction puts him out.
  - **3g, the one at the table.** A settled family whose leader is trusted
    by all, with one of his lieutenants secretly a rival's. New rule, the
    leader's inquiry: when an order fails or the rival is seen to know of
    it, he looks among those who knew of the order, takes each for less
    loyal, and tests one he suspects with an order only they know of. If
    that one is betrayed too, they are found out. He may be wrong: an
    innocent lieutenant accused trusts him less. He knows only what the
    record shows he could know, never the hidden membership itself.

Each is optional in the declaration; a world that does not declare it runs
as before.

Mine, to be confirmed when its slice starts: core has no "intelligence";
people have named skills with levels. Investigation speed is to be read from
a skill the world names, not from a new attribute.

Order of building: (0) commit the servitude declaration, the two fixes
found with it and a committed sweep tool; (1) the audit of who does each act
and a standing check; (2) loyalty belongs to a membership; (3) gangs get
seats, then 3b, 3h, 3e, 3c, 3d, 3f and 3g above; (4) who is beside whom, order and ties,
secret peers; then a world for 3e (user, 2026-12-17: "continue with the
leader for gain once verification passes"), where those who pay may tell the
court; (5) suspicion
recovers, protected people, thresholds by scope; (6) the court's staff
investigate; (7) visit and shipment as contact, favoured contracts and
hires, police that relieve or hide, the inner group with its bridge; (8) the
world that shows the chain, its seeds, its recording and the viewer.
