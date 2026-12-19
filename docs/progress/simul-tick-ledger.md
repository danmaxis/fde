# simul-tick ledger

Plan: [`2026-12-19-simul-tick.md`](../plans/2026-12-19-simul-tick.md). New
entries go at the end.

### D0: plan, research and review recorded (2026-12-19)

- **Recorded:** the plan with the user's answers verbatim, three research
  reports in `docs/research/`, and the review of the first plan in
  `docs/handoffs/`. A note in ADR-0003 points to the plan.
- **Workers and reviewer (user, 2026-12-19):** a mix of DeepSeek V4.1 Flash,
  Claude Sonnet 5.5 and Amazon Ergo; in opencode only models of the Synthetic
  provider. Reviews by Codex GPT-6.3-Astra. Commits and pushes after each
  validation stage.
- **Process:** these files were written by script, not the patch tool.

### R0: the indexed draw (2026-12-19)

- **Built by** a worker (DeepSeek V4.1 Flash) in its own worktree, to the
  brief `simul-tick-r0-indexed-draw`. Report:
  `docs/handoffs/2026-12-19-worker-simul-r0-indexed-draw.md`.
- **What:** `fde_core::draw`: `draw(DrawKey)`, `draw_below` (no modulo bias)
  and `drawn_order`. No state, no dependency. Fields are absorbed one at a
  time, so swapping two fields' values changes the result.
- **Coordinator review:** the construction matches the brief line for line.
  Six of the eleven golden vectors were recomputed independently in Python
  and agree. 12 tests pass; fmt and clippy clean. One doc comment was on the
  wrong item and was moved.
- **Test first:** the worker's report holds the failing output (no module;
  then `draw` returning 0: four tests fail).
- **Not yet:** nothing uses the draw. Full verification runs with C0.

### I0: inventory of the tick and the regime (2026-12-19)

- **Read by** four Claude Sonnet 5.5 readers, read-only, one a family. Their
  reports, unchanged, are `docs/handoffs/2026-12-19-inventory-simul-*.md`
  (planner, prices and travel; employers, lenders and collection; court and
  prison; loyalty). Each lists what it did not read.
- **What they establish, for the contracts:**
  - The tick already works on a copy and publishes once. What is missing is
    that rules read the state the tick began with.
  - A debtor's money is contested in an order fixed in code: tax, then
    lenders by ID, then collection. Each reads the balance the one before
    left, and the code relies on it not to punish a debt paid in the same
    tick.
  - A verdict, its custody order and the detention happen in one call, by
    one actor on one case. That is one compound act, not contention.
  - Shipment, contract, order, organization and group numbers are given in
    the order of creation, and route loss is drawn from the shipment's
    number. Under a simultaneous tick numbers must be given at commit, in a
    canonical order.
  - Where today a lower ID, a rotation or "the first processed" decides:
    hiring, loans, a lender's cash, the subsidy's dust, an investigator, a
    court slot, a cell block, solitary, a bringer of contraband, the
    workshop's wage, a way out, a vacant seat, bystanders' stock.
- **Not verified by the coordinator** beyond the points the contracts cite.

