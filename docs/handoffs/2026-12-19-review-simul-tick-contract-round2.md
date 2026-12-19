# Review of the simul-tick contracts, round 2 (Codex, GPT-6.3-Astra, 2026-12-19)

Read-only review of draft 2 of [`docs/simul-tick-contract.md`](../simul-tick-contract.md) at commit `daa30ff`. Verdict: rework. It accepts the single pass for ordinary bundles under a strict order and the description of today's hiring order; it asks for a strict total order, a defined group allocation, an explicit budget for authority, and the constraints of dispatch. The reviewer's text follows unchanged. Draft 3 answers it.

---

# V1 round two — daa30ff

I checked the draft against round one and the December decisions. Code references below are verified, with R meaning runtime/src/regime.rs and C meaning fde-core/src. Examples and proposed edits are design analysis. I ran no tests or builds and did not exhaustively check persistence, arithmetic, every regime branch or performance.

## Blockers

### Round one 2 partly resolved — group arbitration (268–293, 303–306, 321–345)

Equal lots eliminate the unequal-lot counterexample. But step 1 bypasses requirements, private claims and deduction. With one lot, a group taking it and a later singleton asking for it, following the written steps grants two. A dissolved creditor can still receive a share. Two creditors needing the last repayment-count token violate 277–278. Gang collection aggregates multiple wallets before distribution (regime/allegiance/gain.rs:286–302,338–366). It cannot generally join a single-wallet group intact.

Even one subsidy lot and two equal payrolls require both allocating the last lot (285–288) and retaining it (292–293). With independent weights 9:1, ten lots and requests 1:9, capped floors give 1:1. One extra each cannot place the remaining eight.

**Replace step 1 and 283–293.** “A group is one ordered unit. Exclude invalid members and those whose private claims fail. Require no cross-member invalidations. Contested caps, multi-wallet transactions and incompatible precedence use ordinary ordered bundles unless separately specified. For debts weight by requested lots, allocate min(free, total demand) proportionally with checked floors, then largest remainders among unsatisfied members, draw then full key. Empty demand grants zero. Subsidies floor payroll fractions of the earmarked pool and retain dust, explicitly exempt from exact fill. Reject unspecified weight/cap combinations. Deduct all grants and private claims atomically once. Zero grants have no effects.” State which creditor groups actually remain eligible under caps.

### Round one 1 partly resolved — priority and determinism (216–266, 317–358, 434–442)

For a fixed strict order and monotonically decreasing budget, ordinary proposals terminate and get their first feasible choice by induction. No displacement search is needed. The literal holder claim fails. With one x and zero y, earlier A needs x+y, later B takes x. A lacked y without any earlier holder. Even with all bundles individually feasible, let supply x=2, first take one, A require two, B take the last one. A loses despite a later holder. Neither example violates first-feasible choice.

**Replace 337–345.** “Given the frame, seed, policy revision and canonical proposals, each unit receives its first feasible alternative or its specified group allocation against the prefix. Later units cannot change that decision. Record initial shortages, earlier consumption, failed requirements and zero shares separately.” Limit ContendedLost to actual contention. Reject over-limit ticks before publication without truncation.

There is no total comparator yet. If the subject is the debtor, two due debts of the same debtor can tie on phase, age, subject draw and subject ID. Input traversal then decides the last count token. Using obligation IDs would fix that example. A group has no specified draw identity. Prices are missing. “Fastest investigator” ranks candidates within a case, not cases against each other.

**Replace 246–266.** “Order by enumerated phase and subphase, typed rule priority (empty by default), host rank or seeded draw, then unique canonical unit key (rule, origin, subjects, occurrence). Reject duplicate keys. Group by phase, equal priority, rule, shared key and cohort before ranking. Host orders cover units and cannot split groups.” Add a row per rule including prices, pending stages, cross-phase transactions and travel. Define simul queue permutation separately from K4. Specify mode precedence, ProRata fallback and remainder ties. Delete “draws by resource” at 434. Only binary encoding can wait.

### Round one 3 partly resolved — authority versus spendable funds (35–69, 321, 362–364)

Due queues, frame binding, needs and resumption are addressed. Inject into an empty wallet then transfer or buy (lib.rs:2873–2890). Serial writes and frame availability permit spending despite 58–59. Available balances already exclude reservations (C/world/actions.rs:699–706).

**Replace 46–48 and 321.** “Authority may observe earlier facts. Spendable amounts start at N available, less accepted new debits and holds exactly once. No credit or release increases them, even between inputs. Track release exclusions separately. Commit replays aggregate deductions and invalidations against this budget atomically.” If host commands may chain receipts, request that exception explicitly.

### Round one 6 partly resolved — missing constraints (194–214)

Registration alone at 210 misses dispatch. C/economy.rs:1467–1511,4180–4212 checks both route/resource load and normalized pool load for in-transit, blocked and diverted shipments. Two otherwise independent dispatches can overbook one pool. C/world/cases.rs:2183–2199 requires separate stage caps alongside shared staff.

**Add rows** for route sequence/resource, pool/profile normalized units until released, and court/stage count. Separate acting coverage from titular cardinality. Require cumulative floors across claims. Two lenders independently taking five from ten with floor five must leave five.

## Fix before approval

### Round one 4 partly resolved — invalidation (99–124, 138–140)

Earlier attacks and office history are covered. Clarify later invalidation of continuing commitments. **Add** “Check frame eligibility plus accumulated prohibitions only. Never enable new choices. Preserve completed acts. Interrupt incompatible ongoing work and journeys through domain transitions, quarantine releases and filter prior progress.” Apply this to groups too.

### Round one 5 partly resolved — chains and phases (62–64, 85–88, 153–186, 220–244, 429–431)

Phase precedence alone introduces no same-tick read. Computing idle travel after admissions would. Precompute travel from the frame and require an unused personal slot. Predeclare shorter atomic alternatives for levy alone, verdict/order alone and maintenance with feasible production subsets. Specify deterministic subset priority. No allowance currently permits funded payment (C/world/actions.rs:709–731). Distinguish absence from zero. Define pending key, bounded stage list, duplicate payload mismatch rejection and period-one overlap with regular turns.

**Correct “today”.** Planner landings follow local contracts, prices follow planner (lib.rs:1684–1714, planner.rs:941–951). Each lender repays, recovers, then lends before the next (R:3429–3432,9855–9875). Label regrouping new policy. Specify whether full payment prevents same-tick debt conviction, given R:6465–6481 and 176. Make seat suppression a frame vacancy predicate, followed by contest/fill/open (regime/allegiance.rs:2404–2427, allegiance/seats.rs:195–198).

## Can be handled at its node

Round one handles resolved (131–145), draw details partly resolved (252–255,440–442). Use receipt handles and distinguish multiple shipments per proposal. Round one 7 resolved (375–399). I rechecked bound, pooled favoured, both partitions, clone, cursor and event paths (lib.rs:1811–1852,1899–1902, R:2803–2847, regime/allegiance/favours.rs:128–190, travel.rs:315–422). Specify ORDER round zero (C/draw.rs:113–138). One ordered batch API suffices.

## Note on decisions 1–8 (401–422)

Round one's ADR note is partly resolved (53–54, 295–299, 366–373, 424–436). Restore explicit proposal → arbitration → admission/settlement causes in that order, including group witnesses. Distinguish draft one's resource draws from ADR global priority. Keep world-specific protection and rankings in host inputs even when they override the default order.

1. Approve earlier authority with explicit budget semantics.
2. Prefer ordered attacks. Mutual execution needs a separate rule.
3. Approve scoped delays after overlap rules.
4. Prefer shares only for eligible cohorts. Explain cap fallback.
5. Keep distinct attempt and success limits.
6. Approve single pass only as explicit replacement of December’s ceiling and priority semantics.
7. Offer actual versus proposed precedence. October leaves regime placement open.
8. Preserve vacancy suppression. This confirms existing policy unless an alternative is offered.

Also ask about host credit reuse, payment versus conviction, reduced sharing scope and delayed host release.

**Verdict — rework.**
