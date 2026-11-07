# Stage 2 execution map

Preparation only. No Stage 2 implementation, v1 freeze, or G17 acceptance is
claimed by this document. The approved scope remains
[daily life and recovery](2026-10-29-daily-life-recovery.md). Stage 1 evidence is
in [the acceptance report](../handoffs/2026-10-29-daily-life-stage1-acceptance.md).

## Packets and shared decisions

| Packet | Owned behavior | Implementation prerequisite |
| --- | --- | --- |
| [Travel](2026-10-30-stage2-travel-packet.md) | Recorded opportunities, destination choice, outward/return journeys, finite purse and local spending | Receipted cargo transitions and actor-owned local account selection |
| [Recovery](2026-10-30-stage2-recovery-packet.md) | Bounded organization planning, escrow funding, remote dispatch, replenishment, paid recruitment | Declared demand and lane evidence, conserved funding, shared labor interface |
| [Construction](2026-10-30-stage2-construction-packet.md) | Five funded blueprints, material/labor accounting, completion and actual facility use | Dynamic asset/service/binding registration, named labor claims and blueprint configuration |

The packets describe proposals, including APIs that do not exist. Their test
specifications are future RED/GREEN work, not observed failures or passes.
Shared decisions below take precedence over competing sketches in the packets.

1. **Versions have one owner.** Coordinator reserves World/runtime schemas,
   pipeline, rules, input and profile versions together after freeze/G17.
   `v_next` is a placeholder, not a literal accepted version. Legacy v1 replay
   follows its frozen pipeline. Shared IDs and quantities belong in `fde-types`.
2. **One policy phase.** Runtime owns organization planning and autonomous
   destination choices. Core accepts canonical ordered inputs and validates
   invariants. A new pipeline version specifies their exact phase relative to
   arrivals, scheduled work, needs and decisions; it must preserve the user's
   choice of immediate judicial inputs in step 1 and scheduled inputs in step 8.
   No packet silently inserts or reorders phases in frozen v1.
3. **Policy is auditable configuration.** Four-tick planning, urgency 30,
   recovery 60, four-tick destination cooldown and the two-period-plus-lead
   reorder rule are the approved profile defaults. Revisions are validated,
   versioned, journaled and replayable. Conservation, authorization, locality,
   idempotency and ownership history are domain invariants, never sliders.
   Emergency threshold 10 remains a proposal; emergency cannot bypass those
   invariants or host movement authority.
4. **Cargo is physically accounted.** Reserve before departure; once departed,
   record cargo as in transit with owner and journey provenance. A mid-route
   interruption, custody, death or unknown native confirmation cannot refund
   cargo to the origin or credit the destination without confirmed recovery or
   arrival. Only a never-departed reservation can be released at origin.
   Narrow economy operations must be guarded by validated World receipts,
   not a caller-supplied purpose-string prefix alone.
5. **Local spending is part of delivery.** Arrival credits an explicitly selected
   actor-owned destination account. Bound decisions select that local account;
   the home wallet stays at home. Positive acceptance includes purchase, paid
   work/service use and a funded return journey, alongside wrong-site rejection.
6. **One labor claim and payment.** Construction and recruitment share a named
   worker/tick claim, checked against regular actions, service staffing and
   operation claims. Generic supply-contract `wage_per_period` prices goods;
   it is not individual payroll. A worked tick is paid exactly once from real
   reserved funds; interruption/cancel preserves earned pay and releases only
   unearned balances. Reserve arithmetic uses checked quantities.
7. **Completion installs usable facilities.** New asset provenance, service
   definitions, actor/action bindings and production access are installed in one
   validated transaction. Bootstrap-only APIs are insufficient. A depot may
   have no service grant; it still needs an enforceable storage/market function.
   Construction requires organization funding and permits independent workers.
   Site exclusivity concerns a stable host-approved build allocation, not an
   entire `LocationId`: several facilities must be possible at one town/site.
   Any packet's `site_claims[LocationId]` sketch must be refined before coding.
8. **One chain catalogue.** The scenario owner reconciles timber/tools/materials,
   extraction access, fuel and parts recipes before fixtures are implemented.
   Material bootstrap is finite until an explicit extraction/recycling path is
   available. Labor-only fuel bootstrap avoids circular fuel requirements.
   A natural feature grants access, not inventory; observed native output and
   FDE production cannot both create the same stock. No unlimited supply claim.
9. **Bounded and fair planning.** Count usable stock and uniquely identified
   inbound shipments against each obligation without double-counting holds.
   Compare cover thresholds with checked integer cross multiplication. Global
   caps require a persistent deterministic organization cursor so low IDs do
   not monopolize work. Scheduler arrival receipts have one causal owner;
   planner commitments link to them without duplicating ledger movements.

## Implementation waves after the gates

Commit accepted integration first. Every independent task gets a fresh session
and worktree from that exact commit. Reuse is only for direct review follow-ups.
Worker source ownership is disjoint; shared files stay coordinator-owned.

| Wave | Coordinator | Three independent task scopes |
| --- | --- | --- |
| 0 | Freeze only with approval; finish G17; reserve versions and shared interfaces | Read-only contract reviews as needed; no speculative production edits |
| 1 | `fde-types`, World/economy entry points, rules snapshots and compatibility wiring | Cargo domain/tests; dynamic facility domain/tests; scenario chain/profile fixtures in assigned files |
| 2 | Integrate Wave 1, settle labor/account-selection interfaces and runtime pipeline | Recorded travel policy/tests; organization planner/tests; construction project/tests |
| 3 | Integrate Wave 2, CLI/server/environment input and save/replay wiring | End-to-end return/spending tests; feasible/blocked recovery and construction tests; read-only UI diagnostics |

This is an ownership proposal, not permission to edit a shared file. Before each
dispatch, replace these broad scopes with exact file lists and API contracts.
No worker changes root manifests, lockfile, AGENTS or IMPLEMENTATION unless
explicitly assigned. Reports name changed files, exact observed RED/GREEN,
decisions and gaps; completion alone is not acceptance.

## Acceptance gates

Write behavior tests first, observe failure, implement, then run relevant tests.
On the integration branch verify deterministic save continuation/replay and
CLI/headless/browser parity, profiler invariance and camera independence. Run
the normal full verification once at the accepted integrated revision; repeat
only for a change or unresolved concern. Preserve both existing previews unless
the user requests replacement.

The feasible fixture must prove all 30 actors can reach food, paid work and
supported needs, with real outward/return travel and conserved local spending;
stranded food moves through funded escrow/dispatch/arrival; funded construction
ends in actual facility use. Negative fixtures retain explained unfunded,
unreachable, depleted-access, missing-labor and interrupted cases. Report the
1,000-tick opening/closing ledger, costs and blocks honestly; finite acceptance
does not imply indefinite sustainability. No simultaneous-tick work precedes
this delivery.

## Design acceptance limits

Packet acceptance means the current APIs were investigated and test cases and
gaps are concrete enough to guide contract work. It does not approve every
Rust-shaped sketch as a finished API. In particular, the packets place planning
at different points in the tick; the coordinator must choose one versioned
pipeline in Wave 0. Cargo witnesses need a constructible Rust visibility design
that still prevents unvalidated transitions. Production's existing aggregate
labor cannot prove named-worker exclusivity by itself, and generic payroll
payouts are insufficient proof of completed construction labor. Those shared
interfaces need semantic RED/GREEN tests before independent implementation.
