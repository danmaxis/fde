# Worker report: reference documents brought up to the December 2026 code

Date: 2026-12-14. Branch `docs-contract-2026-12-14`, based on `7144950`
(`docs(arrears): record the breakaway and takeover addendum A11 as answered on
2026-12-14`). Documentation only: no code, Cargo, plan, ledger, `AGENTS.md`,
`IMPLEMENTATION.md` or `FDE_Documentacao_v0.2/` file was touched. No cargo
build or test was run. Nothing was pushed.

## Files changed

| File | Change |
|---|---|
| `docs/world-execution-contract.md` | Dated note under the status line; new section "World operations added in December 2026" (obligation `Deliver`/`Expire`, assault, regard, people of several organizations, founding). |
| `docs/g07-live-protocol.md` | Three dated correction notes in "Host commands"; new section "Regime state and regime events (added 2026-12-14)" before "Stream and reconnection". |
| `docs/replay-recorded-file.md` | New. `lab/replay/README.md` does not exist, so the fallback file was created. |
| `WORKER_REPORT.md` | This report. |

No existing text was rewritten or deleted.

## Existing statements found to be outdated

Line numbers are those of the base commit `7144950`.

| File | Line | Statement | Why it is outdated | What was done |
|---|---|---|---|---|
| `docs/world-execution-contract.md` | 3 | "Status: implementation target for gates 08/07, not evidence that the composed runtime exists." | A composed `World` (`crates/fde-core/src/world.rs`) and `crates/fde-runtime` exist at this revision. | Dated note added under it. The note states only that the code exists, not that any gate is accepted. |
| `docs/g07-live-protocol.md` | 539-541 | The list of `payload` kinds ends at `set_travel_policy`, `set_planner`, `set_prices`. | `host_payload` in `crates/fde-server/src/lib.rs` also admits `set_regime`, `rob`, `collector_stance`, `lose_records`, `lose_court_records`, `destroy_location`, `leave_servitude`, `flee_servitude`. | Dated correction added under the paragraph. Payload shapes of those kinds were not documented (out of scope). |
| `docs/g07-live-protocol.md` | 551-556 | The `scenario.configuration` example shows `pipeline_version`, `travel`, `planner`, `prices` only. | The snapshot also carries `regime: {revision, config}` (`crates/fde-server/src/runtime_backend.rs`). | Dated correction added under the example. |
| `docs/g07-live-protocol.md` | 570 | "Sections are `travel`, `planner` and `prices`, in that order." | `describe_configuration` (`crates/fde-runtime/src/configuration.rs`) builds a fourth section `regime` (`set_regime`, `config`). | Dated correction added directly above the sentence (it opens a paragraph, so the note could not go under the sentence without splitting the paragraph). |

Not changed, but worth a coordinator decision: `docs/g07-live-protocol.md`
line 3 ("Status: implementation target, not verified functionality"). The
server code exists, but whether it counts as verified is an acceptance
question, so no note was added.

## Acts and fields not traced

- Acts: every `act` value found in `crates/fde-runtime/src/regime.rs` and
  `regime/allegiance.rs` is listed in the protocol document, and every act the
  viewer labels in `lab/replay/src/components/RecoveryPanel.vue` was found in
  the runtime. None is untraced.
- Case id formats for the charges `unpaid_debt`, lender-table
  `escape_from_custody`, `served_another_organization` and
  `assault_on_a_guard` were not read; the table marks them "not read".
- Rows of the lists `slain`, `abducted` and `pressed` are documented with their
  first fields and "…": the remaining members were not read field by field.
- The inner shape of a captive's `rule` (`GuardHostage`), `hurt` and `grudge`
  in `regime_state.captives` is named but not expanded.
- The events `regime_deferral`, `regime_blocked`, `regime_rescue`,
  `regime_loan`, `regime_allowance`, `regime_repayment` and `regime_tax` are
  listed as not covered.

## Unverified

- Nothing was executed: all statements come from reading the code and tests.
- One-line meanings of acts are taken from code comments, the surrounding
  conditions and the viewer's labels. For `hostage_turned`, `guard_left`,
  `joined_gang` and `fight` no test was read.
- "Only accounts at one site can pay each other" (reason for `Deliver`) is
  quoted from the command's doc comment and the test in
  `crates/fde-core/tests/world_disruption_recovery.rs`; the economy transfer
  check itself was not read.
- The exact effect of the frozen price level on `Expire` (`forgive`) was not
  read; the document repeats the code comment only.
- `Organization::new` name rules (founding) were not read; the document says
  the name must be accepted by it.
- That `Deliver` and `Expire` write no offence record was checked by reading
  the arms of `offence_of` up to `Harm` and by searching the file for
  `Deliver`; the remaining arms of that function were not read line by line.
- The claim that events in a frame are oldest first rests on the exporter
  taking the tail of the snapshot window in order.

## Notes for the coordinator

- The brief points to `world_garnish.rs` for the obligation tests. `Expire` is
  tested there (`a_served_term_may_end_with_the_debt_still_owed`); `Deliver`
  is tested in `crates/fde-core/tests/world_disruption_recovery.rs`.
- The replay exporter saves only `regime_recovery`, `regime_offences` and
  `contract_shipment_lost`. `regime_allegiance` events are not in recorded
  files; this is documented as current behaviour, not as a defect.
- `Runtime::expelled()`, `Runtime::lost_records()` and collector states are
  regime state that `scenario.regime_state` does not expose.
- Nothing from `docs/plans/2026-12-02-arrears-and-debt-recovery.md` was
  described; the plan was not used as a source.
- Process deviation: the long section of `docs/world-execution-contract.md`
  was appended with a shell heredoc rather than the edit tool. All other edits
  used the edit tool.
