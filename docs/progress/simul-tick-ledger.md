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

