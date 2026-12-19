# Review of the simul-tick contracts, round 3 (Codex, GPT-6.3-Astra, 2026-12-19)

Read-only review of draft 3 of [`docs/simul-tick-contract.md`](../simul-tick-contract.md) at commit `ad2f0de`. Verdict: ready after listed changes. The reviewer's text follows unchanged. Draft 4 makes the changes.

---

# V1 round three — ad2f0de

I compared draft 3 with the round-two report and checked the cited source paths. R means runtime/src/regime.rs, A means regime/allegiance.rs and C means fde-core/src. The examples, proofs and replacement language below are design analysis. No builds or tests ran. I did not exhaustively check all recovery branches, persistence, loyalty arithmetic or performance.

## Blockers before approval

### 1. Authority budget partly resolved (42–75, 79–87, 525–526)

A starts with five available, B with zero. Transfer five from A to B by command, then buy from B. Line 62 permits it, lines 69 and 79 forbid it if injection alone is exceptional. Inject and Transfer are distinct (lib.rs:2873–2890). Likewise releasing a five-unit hold makes frame availability five even though 71 prohibits spending it. Tracking releases separately must change the actual formula, including between commands.

**Replace 62–75.** “Start from N available, net of existing holds. Process authority in order. Increase spendable amounts only for accepted Inject under Decision 9. Deduct accepted external debits and new holds once. Settlement against an owned prior hold consumes that hold without charging availability again. Quarantine all other credits and releases through publication, including released capacity. Carry this residual budget alongside the frame.” If transfers or scheduled credits may chain, name them separately in Decision 9. Bind budget, host ranks and limits to frame identity.

### 2. Group arithmetic resolved, eligibility and caps partly resolved (257–261, 338–375, 385–388, 405–411)

For eligible positive demand D and grant G ≤ D, floors never exceed requests. The remainder count equals the sum of fractional parts, strictly less than the number of positive fractions when nonzero. Each such member can take another lot. Thus exact fill holds after exclusions. Subsidy and gang exceptions are clear.

But 342 literally excludes ordinary debtor-to-creditor payments. With a 16-attempt wage cap, 15 older debts and two tied younger debts, the younger cohort alone fits yet two grants exceed the cap. “Not reached” and “would exceed” also disagree at equality. Grouping after observing actual remaining slots changes already ranked units. A failed attempt currently deducts nothing under 410, so a seventeenth attempt can run (R:10145,10447–10451 versus success counting at 9798,9833).

**Replace 338–351 and amend 410.** “One debited balance is allowed, with private credit destinations. Group only equal-floor, equal-priority claims with disjoint private requirements. Before ranking, prove each applicable cap covers all potential consumers in its scope, equality included. Otherwise use ordinary units throughout that scope. Debit attempts on examination even on refusal, successes only on admission. Charge positive payments against obligation remainder by granted lots, never by requested lots.” Define zero-share attempt accounting. State that a competing enforcement claim on the same obligation disqualifies sharing. Use full owed lots as demand if Decision 4 means amount owed. With debts 100 and 10 and ten available, clipping both asks to ten gives 5:5 instead of 9:1 (R:9805–9814).

### 3. Debt lifecycle and follow-ups partly resolved (107–112, 190–216, 303–306, 527–531)

Line 216 puts repayment and enforcement in one proposal. Rows 6a and 6b separate them. Decision 10 promises automatic reversal. R:6465–6480,8021–8059 tests guilt at hearing, then handles a convicted person through custody and finalization. A later payment does not itself reverse the recorded finding or restore offices (C/world/cases.rs:2324–2382).

**Replace 216 and Decision 10.** “Keep repayment in 6a and enforcement in 6b. Full satisfaction invalidates enforcement and any adverse unpaid-debt finding still pending. Defer that hearing to T+1 for a fresh determination. Partial payment permits only predeclared enforcement that fits the remaining debt.” This uses negative invalidation without granting new eligibility. Offer frame-based conviction only with an explicit subsequent review, custody, succession and history policy. A combined unit must address payment by other sources and loss of sharing.

At period one, follow-up and regular employer turns can both declare an allowance from the same ledger window. Current IDs coincide (R:3109–3111,10039–10055), conflicting payloads fail, and a new allowance counts same-tick wages (C/world/obligations.rs:2167–2227). **Add** “A delayed employer stage replaces that origin’s ordinary stage. Process each revenue window once. Coalesce overlapping declarations per payer/resource into one next-tick record, charge this tick’s use only to the frame allowance.” State treatment of missed production retries versus newly due schedules.

## Other fixes before approval

### 4. Comparator and phases partly resolved (265–331, 519–522)

No two accepted units with distinct totally ordered final keys compare equal, even on draw collisions. But a regular and a follow-up group sharing rule, balance and cohort can receive the same group key (282). Duplicate rejection then loses a valid tick. Follow-up priority also conflicts with ordinary debt ordering.

**Add** “Compare subphase, follow-up before regular, then a common typed priority per class, rank/draw and tagged full key. Include subphase, class, priority, cohort and sorted member keys in group identity. Occurrence derives from canonical source records.” State that StableIdOrder uses IDs before origin if intended. Specify default mixed mode separately from explicit SeededPriority and ProRata, including the latter’s ordinary fallback.

Verified scheduler, planner and prices order (lib.rs:1676–1715, planner.rs:941–957). Correct the table as follows.

- 1b interleaves production with maintenance, unlike maintenance.rs:145–160. Label this new. Include production covered by a prior job when no job is due. Key maintenance by schedule. 2c remits by lane without an obligation (planner.rs:1221–1254).
- Add resident transfers to 4b (R:10496–10520). Assign debt prosecution, aftermath and exile explicitly (R:4649–4666). Place jail reckoning independently (R:8145). Existing cases precede urgent waiting cases, escape trials follow, then restitution before hostage release (R:7177–7206,7285–7315). Correct 7 or disclose changes.
- Add cooling, distinguish inquiry disclosure, extraction and testing, then suspicion after gain (A:3853–3858,3873–3883,4259–4268). Split 8k into ordered contest/fill/open. A draw within one subphase cannot guarantee 225. Label all regroupings in Decision 7.

## Resolved and implementation details

**Resolved** invalidation (123–157), shorter forms and idle travel (107–112,175–177), absence versus zero (220), K4 (475–497), causal events and ADR distinctions (465–471,535–549). **Constraints mostly resolved** (242–261). Remove acting holders from titular consumption at 242. Use ordered route locations plus resource alone (C/economy.rs:4165–4184). Scope cumulative floors to applicable debits.

**Guarantee resolved** (403–446) for fixed units and budget by induction over the prefix. Specify admission remains fixed even if later interrupted. At P1–A2 settle canonical alternative ties, reason ordering, member event order, checked overflow errors, draw encoding and shipment draw identity including the local handle (164–182). Align proposal versus unit limit counting (445,454).

## Ten decisions

Approve 1 and 2 with the budget clarification. Recommend 3 after overlap semantics, 4 after eligibility fixes, 5 with separate counters, and 6 as explicit replacement of December’s guarantee. Revise 7 to expose all precedence changes. Keep 8 as confirmation. Limit 9 to explicit injection. Replace 10 as above. Include delayed host release in 1 and unrestricted first-period allowance in 3.

**Verdict — ready after listed changes.**
