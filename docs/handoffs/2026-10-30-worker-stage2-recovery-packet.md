# WORKER_REPORT — Stage 2 recovery design packet (review follow-up)

Task: `task_63532c2233b7`, dispatch `ctx_928b0fe943e2`. Base `84da46a`.
Outcome: **design packet corrected; no production code or contract change.**

## Files

- `docs/plans/2026-10-30-stage2-recovery-packet.md` — corrected packet (346
  lines), commit `0b99f9d` on top of the original `24fa5c4`.
- `WORKER_REPORT.md` — this report, intentionally untracked.
- No other file changed. `IMPLEMENTATION.md`, `AGENTS.md`, root manifests,
  original documentation, previews and contracts are untouched.

## Review blockers resolved

A. **Cover holds** — replaced "same-owner reserved" with usable stock =
available at the destination site + deduplicated inbound shipments destined to
that org/resource (one `BTreeSet<ShipmentId>`) − committed outflow. Reserved
stock is explicitly excluded as another commitment's hold; provider stock and
inbound to other sites are excluded.

B. **Threshold division** — replaced flooring with checked cross multiplication
`usable*P < B*(reorder_periods*P + L)` in checked integers, overflow typed
`ArithmeticOverflow`, no floats. Worked example: `P=4`, reorder=2, `L=1`,
`B=40`; cover 89 orders (356<360), cover 90 does not (360 not <360). Strict
equality test added.

C. **Rotation starvation** — persisted bounded `rotation_cursor` in
`PlannerJournal`; category-major evaluation starts at the cursor successor in
stable ID order and advances after each accepted order. Test with
`max_orders_per_run=1` across three orgs expects 1, 2, 3 on ticks 4, 8, 12.

D. **Worked stranded food** — added exact bucket table (available/reserved/
in_transit) for accounts 2, 95 and appended market-owned escrow 97 across
initial, 100,000-credit funding, create q=200,000/pay=100,000/P=4, dispatch at
t8 and arrival at t9. Totals stay food 921,000 and credits 322,000; account 2
credits stay 0. Route capacity ≥200,000 recorded.

E. **Policy vs invariant** — `period_ticks=4`/`reorder_periods=2` are now
approved audited profile policy (versioned, replay-visible), not core domain
invariants. Conservation checks stay immutable/non-configurable.

F. **Ledger ownership** — each `ledger_id` has at most one causal owner
(planner decision, scheduler arrival, or other host receipt). Planner decisions
list only rows their own command emitted; arrival rows belong to the scheduler
event and are linked causally to the planner commitment. Disjointness/ownership
test added; no double ownership.

G. **Extraction authority** — access/`Feature` is a capability gate, not stock;
`ProductionAuthority::Fde` mints only through recipe Source rows and
`Game`-authority output is observed, never counted as FDE stock. One
scenario-owner reconciled versioned chain catalogue is the only active choice,
so production recipes and construction blueprint recipes cannot double-produce;
alternatives remain proposals.

H. **Test honesty** — all tests are marked proposed/unobserved; baseline RED is
only a compile failure and is explicitly not semantic evidence. Core same-org
test 17 is an expected-GREEN existing-behavior guard, no fabricated RED. The
1,000-tick test now uses a feasible declared fixture (no blocks) versus a
deliberate-depletion fixture with typed blocks, instead of a blanket "no
blocks" assertion.

Also incorporated the later synthesis: construction completion installs service
bindings and access, not definition alone; one named-worker claim per tick
across actions/staff/operations/construction; departed travel cargo stays
transit/inaccessible with no mid-route refund; runtime owns the planner while
core validates ordered inputs.

## Checks actually run

- `git log`/`git status`; base `84da46a`.
- Targeted `rg`/`read` on `economy.rs` (remote invariants, escrow transfer,
  dispatch bucket movement, `due_contract_periods`, `next_period`),
  `world/contracts.rs`, `world/logistics.rs`, `world/movement.rs`,
  `world/production.rs`, `resources.rs`, runtime scheduling/arrival code and
  the 1,000-tick artifact.
- Confirmed create at t4 sets `next_period=2`, so the first remote dispatch is
  due at t8 and arrival at t9 with a 1-tick lane; dispatch subtracts provider
  `available` into `in_transit`; arrival pays escrow to provider.
- `git diff --check` and `wc -l`; packet is 346 lines.

## Tests NOT run

- No build, `cargo test`, Clippy, browser or characterization run: docs-only
  follow-up, Stage 2 still gated. Proposed files do not exist and were not
  created.
- Semantic REDs remain unobserved by design; the implementation round must
  record them.

## Decisions/gaps left to the coordinator

Schema/pipeline numbers remain coordinator-reserved; lane-catalogue command and
`planner:` prefix need approval; appended escrow accounts (e.g. 97) need
approval without renumbering; recruitment/employment owner is unnamed; one
reconciled chain catalogue must be approved. Known gaps: no construction API or
completed-facility binding, no hire command, `RouteObservation` lacks
capacity/risk, no materials/fuel/parts chain exists, market credits are 0 and
must come from same-site surplus, production labor is not named workers, travel
cargo is a shared interface.

## Commit

`0b99f9d docs(stage2): correct planner cover, rotation, ledger and chain design`
contains only the packet. `WORKER_REPORT.md` stays untracked. No push.
