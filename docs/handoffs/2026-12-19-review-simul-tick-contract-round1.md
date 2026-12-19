# Review of the simul-tick contracts, round 1 (Codex, GPT-6.3-Astra, 2026-12-19)

Read-only review of draft 1 of [`docs/simul-tick-contract.md`](../simul-tick-contract.md) at commit `f887d5a` (validation V1). Verdict: rework. The reviewer's text follows unchanged. The coordinator accepts its two counterexamples to arbitration by rounds (two bundles each winning one of two things both need; unequal lots stranding supply) and rewrote the contract as draft 2.

---

# V1 independent review of f887d5a

Paths below use runtime/src by default, C for fde-core/src/world, R for regime.rs, A for regime/allegiance.rs and S for regime/allegiance/. Line references document verified code. Counterexamples, consequences and proposed replacement language are my analysis.

## Blockers

### 1. K3 can finish normally and violate priority (235–275)

Unit supplies x,y,z. Alternatives in preference order are B=(x+y), A=x, D=z, C=z then y, E=z then y then x. Priorities are B>A>E on x, C>B>E on y, D>C>E on z. Round one admits provisionally B and D. A exhausts its list. Round two C takes y from B and E loses y. Round three E gets x. A lost x to lower E although A could replace E outright. If exhausted A stays live instead, say exactly when it reenters and prove termination anew.

Even two identical x+y bundles with opposite winners on x and y defeat independent awards. Repeating unchanged refuses both forever or stops empty with no holder to cite. Removing refused bundles in traversal order can pick either winner. Awarding either violates literal per-thing priority. Shares supply no fixed pairwise ordering either.

For mixed rules, give A and B one request each for two divisible units plus the same exclusive slot. Equal shares give each one unit. A wins the slot. State whether A grows to two on B's release, and whether a later higher-ranked slot winner forces both shares to be recomputed. A frozen ranking alone determines neither. Evaluation-order and thread-count independence are therefore unproven.

**Replace the guarantee and procedure together, with user agreement.** Define a blocking alternative, including which incumbents it may displace, how shares compare and what happens when priorities cycle. Require a deterministic exact search over finite whole assignments, including no admission and declared lot counts, with one choice per proposal, checking all preferred alternatives against final holders. Specify canonical search order, tie selection among valid solutions and explicit no-solution behavior. If literal priority remains mandatory, reject incompatible policy sets or fail the tick visibly when unsatisfiable. Never silently substitute a global draw. Monotone descent alone cannot certify this.

### 2. K3 shares and stopping lack a result function

Supply six units. A requests twelve in lots of four and B requests six in lots of three. Quotas 4 and 2 lock in one A lot, leaving two unusable despite the feasible allocation B=6. A residual pass that only adds lots cannot repair this.

**Replace 254–275.** Require exact fill where jointly representable subject to agreed priorities. Search alternative lot vectors when greedy residuals strand supply. Specify checked rounding, demand caps, minimum across claims, canonical remainder vector by resource, displacement and quota recomputation. Count every search expansion including inner work. At the ceiling select one complete feasible incumbent by the same canonical objective, never a union of tentative grants. Certify priority over examined alternatives or explicitly report failure if uncertifiable. Define whether finishing on expansion 64 counts. Record witnesses, residue and pending frontier.

### 3. K1 needs separate authority and budget rules

lib.rs:1637–51,2852–90,3433–75 includes immediate travel, injection, transfer, resumption and scheduling. Due operations, justice and institutions fire later (2070–81, operations.rs:178–205, justice.rs:313–344, institutions.rs:321–355). Contract arrivals and planner landings are separate (lib.rs:1656–85, planner.rs:941–951).

**Replace 28–52.** Freeze ordered inputs and due queues once. Apply status first, other immediate commands next, then due host operations, justice and institutions in declared order, once with causes and refusals. This moves late authority earlier. Expose authoritative facts, reserve accepted debits against N net of existing holds, isolate credits and releases even between commands, and consume each prior hold only by its owner. Stage both arrival streams as delivery preclaims before scheduled work, usable T+1. Bind plans to epoch, target, N hash, ordered inputs, configuration and rules revision. Validate aggregate grants and effects atomically. Freeze busy and needs inputs, exclude resumed actions from progress, stage journey arrival/rebinding and rank idle travel last (lib.rs:1719–66,1895–1903,1946–59,2057–63, travel.rs:315–339).

### 4. Invalidation must cover whole bundles

**Replace 67–80.** Declare required participants, legal authority, targets, offices and organizational lifecycle per alternative. Resolve mutually incompatible invalidators together with their full costs and higher claims, including mutual attacks and paid release. Only committed outcomes can invalidate. Suppress incompatible active roles, physical progress, staff, recruitment, hostage and victim transitions, preserving passive property and debts. Recheck dissolved/merged principals and revoked mandates. A takeover grants no new authority until publication. Release never creates same-tick eligibility, including host release. Preserve suspension, active co-holder or eligible temporary service, removal on guilt and restoration ending temporary service with history (C/cases.rs:2324–2382). Define simultaneous attack versus precedence explicitly.

## Fix before approval

### 5. Replace K1 chain rows and pending semantics

* Keep landing, paired price/wage publication, allowance use, reborrowing, release, gang joining, opening use, favours and defection delays. Check opening expiry and affiliation eligibility again (prices.rs:363–373, R:1075–1110,9875–9902, A:4206–4231). Consume old allowance before replacement. Define first-period absence and deferred payout alternatives (C/actions.rs:706–731).
* Replace “one actor” with “authorized atomic transaction”. Permit only earmarked internal flows. Claim seized goods, buyer cash and authorization, then sell/remit/return change (R:3992–4108). Include planner funding/order, rescue, workshop wage/debt and gang distribution (planner.rs:1048–1085, R:3299–3346,9262–9306, S/gain.rs:338–366). Liquidation claims all affected debts. Breakaways claim every departing member (R:3552–3678, A:3355–3378).
* One maintenance job can cover several schedules. Charge once and preserve independent production failures (maintenance.rs:49–65,100–128). Levy survives failed collection. Advance ledger marks through N only. Separate partial repayment, enforcement and later debt verdict by obligation, preserving unpaid residue (R:10409–10462,4319–4346,6465–6481). Keep verdict and order when execution waits for guards or resistance (R:9457–9504,9565–9586).
* Add one jail reckoning before later riot responses, planting/moves before later takeover, control before later merger/leak, extraction/inquiry before later exposure and credit (R:982–1048, A:2181–2192,3860–3885,4260–4267). Save/hash origin event, period, due tick, stage, subjects, amounts, revision and deduplication key. Consume once, record stale cancellation, merge periodic duplicates, allow only forward edges per origin. Never rerun the family. Carry conviction facts because S/gain.rs:228 tests exact tick. Specify tax P, subsidy P+1, employer P+2, new allowance usable P+3.

### 6. Amend K2 identities and precedence

Add global named staff/person intervals separate from service quotas, anonymous legal personnel shared across stages and operations, occupied assets by role, obligation remainder, contract/shipment transitions, membership and personal action exclusivity (C/services.rs:487–516,640–665, C/investigation.rs:69–77, C/cases.rs:2188–2206, C/operations.rs:247–320, C/contracts.rs:1030–1070). Key openings individually. Blocks balance occupancy without a hard limit (R:8205–8226). C/capacity.rs:98–123 registers pools only.

Replace seat ranking with cardinality and distinct acting assignments. Capture-enabled vacancy suppresses coup even if capture fails. Coup targets occupied seats. Preserve contest, fill, open and candidate exclusions (A:2404–2427,2506–2518, S/seats.rs:195–199,280–305). Investigators rank by speed among free candidates. Preserve urgent hostage cases (regime/court.rs:52–85, R:7188–7229).

Label tiers new policy. Scheduled work and planner precede tax today, ordinary wage repayment precedes lenders, lender recovery precedes later wage enforcement (lib.rs:1676–1715, R:3256,3429–3448,9855). Preserve payroll and borrower floors (R:9803–9813,10141–51). Subsidy dust currently rounds down (R:10505–10518). Restore October §4 preclaim order unless expressly superseded. Specify one tier per bundle and mixed-use balance conflicts. Host supplies audited world rankings, protections and override precedence. Core validates complete unique orders and immutable feasibility. Retain all four ADR modes, distinguishing global seeded priority and October ID ties from local draws.

### 7. Correct K4

Use bound, pooled favoured from both partitions, remaining first, remaining after. Compare against the same draw without favour on the clone. Keep membership lookup sorted separately. Partition by first queued binding, including unqueued actors in first. Record last successful work by selected action’s first queued payer in asked order. Rank the cursor even if ineligible via one full actor permutation before partitioning. One unique ordered core batch API suffices. Only decision emission stays actor sorted. Travel emits while iterating (lib.rs:1824–52, R:2803–2847, S/favours.rs:128–194, C/actions.rs:180–212, travel.rs:315–422).

## Can be handled at its node

P3 should use local effect handles resolved from receipts at commit, including dependent input strings. Replace order max and offence tail lookups (R:9572–86,4500–02,4633,10438–60, S/inner.rs:103–130, C/founding.rs:387). Persist shipment draw keys. A1 should specify unique composite key encoding, fixed round zero, collision fallback and canonical errors/events (C/../draw.rs:22–38,113–138).

## Note

Retain ADR-0003's pre-update needs, one writer and typed ContendedLost with causal proposal and arbitration events. Explicitly supersede October §4's losers-only residual fallback with displacement as the December answer requires. The switch to per-resource draws, remainder draws and rejection of same-tick released capacity needs explicit scope for each mode. Never let caps override account, legal, staffing or office invariants. Keep observation states distinct (C/operations.rs:335–342).

Decisions 1–7 are real. Recommend scoped delays, oldest then shares, revised tiers, retaining separately scoped attempt/success caps (R:7229,7286,9798,9875,10145,10451), provisional 64 after defining work, full-permutation rotation and delayed release. Also ask about incompatible priorities, authority timing, partial enforcement and changed seat policy. I sampled code paths, without exhaustively checking every submodule, loyalty arithmetic, persistence or compatibility. No builds or tests ran.

**Verdict — rework.**
