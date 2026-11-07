# Coordinator handoff — Claude Opus → Codex (GPT-6.1-Sol), 2026-10-28

The user asked Codex (GPT-6.1-Sol) to take over as worktree coordinator for G07, because Claude is close to its weekly limit. You authored the approved plan and the HOLD acceptance review, so this note covers only what isn't already in those documents.

## Authoritative sources (read in this order)
1. `AGENTS.md`: binding rules and the parallel worktree routine (commit first, then one fresh worktree and agent per task, coordinator review and merge, then cleanup).
2. `docs/plans/2026-10-28-g07-g17-simul-tick.md`: the approved plan. G07 → G17 → simul-tick.
3. `docs/handoffs/2026-10-28-g07-acceptance-review.md`: your HOLD review (F1–F5 plus the freeze list).
4. `docs/progress/g07-ledger.md`, section "Claude continuation — 2026-10-28": every round, decision, RED/GREEN record and known gap.
5. `docs/handoffs/2026-10-28-worker-*.md`: archived worker reports.

## State at handoff
- Branch `g07-integration` at `fa66f85` (local only; **nothing has been pushed**; push only on explicit user request). Its base is master `b47bbc1`.
- The last full verification (all crates, 240-tick release, Clippy, fmt, frontend, both browser smokes) was at `4e1a88b`. Since then:
  - `472d342` (F4) and `645bb7d` + `fa66f85` (F5) were verified per crate: fde-server, fde-cli, budget_preflight, the updated runtime limits test, Clippy and fmt.
  - **A full re-verification of `fa66f85` has not been run yet.**
- Review findings:

| Finding | Status |
|---|---|
| F4 (null-valued unknown fields) | **Fixed** (`472d342`, test-first). |
| F5 (budget preflight) | **Merged** with a real `--no-ff` merge (`645bb7d`). Coordinator test update in `fa66f85`. |
| F1 (operations step 7; institutions step 8) | Worker **finished, not yet reviewed or merged**. See below. |
| F3 (live tuning) | Worker **still running** (or just finished). See below. |
| F2 (connected three-faction spatial laboratory) | **Not started.** It is the next round, and builds on F1. |

- The "must fix before v1 freeze" items from the review are not done yet. These are: declaring the first frozen revision and the policy for saves made before the freeze; and rerunning acceptance at that exact revision.

## Open worktrees (Orca, under `/home/ai-debian/orca/workspaces/fde/`)

| Worktree / branch | Base | Agent | State |
|---|---|---|---|
| `operations-institutions-schedule` / `Danilo/operations-institutions-schedule` | 948ca8a | Claude Sonnet (terminal `term_8fc530eb-…`) | Done. `WORKER_REPORT.md` present: 12 + 15 tests, API inventory, step-8 order. Uncommitted diff. |
| `live-tuning` / `Danilo/live-tuning` | 948ca8a | opencode DeepSeek V4.1 Flash (terminal `term_40ed4cf4-…`) | Was still running at handoff. Wait for `WORKER_REPORT.md`. |

Briefs for both are summarized in the ledger entry for round 7. The F1 brief told the worker NOT to change the judicial phase; see "Pending user decision".

## Merge procedure (adopted after your process finding)
Workers deliver uncommitted diffs. For each one:
1. Review the diff and `WORKER_REPORT.md`, checking the scope against the brief's assigned files.
2. In the worker's worktree, commit its diff on its task branch, excluding `WORKER_REPORT.md`. Use a Conventional Commit ending with the agent attribution.
3. In the main checkout, run `git merge --no-ff Danilo/<task>`.
4. Fix whatever review finds, test-first, in follow-up commits.
5. Re-verify (see below). Copy the report to `docs/handoffs/2026-10-28-worker-<task>.md` (the filename must contain the task name, or the removal guard refuses), and add a ledger entry.
6. Run `orca terminal close --worktree path:<wt> --all`, then `scripts/worktree.sh remove <task>`. Add `--reviewed` only if the coordinator superseded worker changes. The script checks that the report is committed and the branch has been merged, then deletes the branch with `-d`.

**Expected conflict:** F1 and F3 both touch `crates/fde-runtime/src/lib.rs`. F3 should only add a `mod tuning;` / `pub use` pair, but check, because F3 also lists `lib.rs` as modified. F1 also adds `CommandPayload::{Operation, Institution}`.
- After merging F1, extend F5's `BudgetInputs` with terms for the new step-7 and step-8 pending work, and bump `BUDGET_ESTIMATOR_VERSION`. F5's report requests this.
- If F3 adds `set_needs` or a tuning route, re-check the server's strict payload check, including the null probe in `host_payload`.

## Pending user decision (ask before changing anything)
The phase of immediate judicial inputs. Today, justice inputs without `due` apply in the command phase (step 1), and due ones apply in step 8.
- **Option A:** keep and document. This was Claude's recommendation, with no fixture or event churn.
- **Option B:** move all judicial actions to step 8, keeping status (custody, release, death) in step 1. This means regenerating `lab/replay/src/model/fde15Fixture.json`, the FDE-15 tests, the HTTP story test and `smoke:fde15` timing.

The user has not answered yet.

## Next steps
1. Review and merge F1, then F3 (procedure above), then run the full verification.
2. Round 8: F2, a connected spatial three-faction laboratory. Give FDE-15 (or a new kind) runtime locations, facilities and routes. Geometry stays in `fde-environment`, outside core. Connect resupply and travel flows, and add a server and browser scenario that proves it. The fixtures and hashes will change: regenerate `fde15Fixture.json` with a temporary dump test, as before.
3. Get the user's decision on the judicial phase; implement it if it's Option B.
4. Declare the first frozen v1 revision and the policy for saves made before the freeze, as a decision doc under `docs/decisions/`. The original docs must not be modified.
5. Launch a fresh independent acceptance review in a read-only worktree. Its only output is `REVIEW_REPORT.md`. **Ask the user before any v1 byte-for-byte freeze.**

## Verification commands
```sh
df -h /                       # check disk BEFORE builds; the VM has run out mid-build before
cargo test --workspace -j2 -- --skip two_hundred_forty_ticks_preserve_world_and_finite_credit_stock
cargo test --release -p fde-runtime --test runtime two_hundred_forty_ticks -j2   # ~100–120 s
cargo clippy --workspace --all-targets -j2 -- -D warnings
cargo fmt --all -- --check ; git diff --check
cd lab/replay && npm test && npm run typecheck && npm run build -- --outDir <scratch>
cargo build -p fde-server -p fde-cli -j2
export FDE_CHROMIUM_EXECUTABLE=$HOME/.cache/ms-playwright/chromium_headless_shell-1223/chrome-headless-shell-linux64/chrome-headless-shell
npm run smoke:fde15 ; npm run smoke:live   # smoke:live needs lab/replay/dist built
```
Golden: the 12-tick hash `d885ba8d778894a96f7250a6742cd3665413970ee1550af977d8b52a66685647`, 1,080 events (tests/admission_batch.rs). Last counts: runtime 144 tests plus the new ones; other crates 1,000; frontend 291.

## Operating notes
- **Orca CLI:** `/home/ai-debian/.config/orca/cli/bin/orca`. Never run bare `orca`; on Linux it starts the GNOME screen reader.
  - Create worktrees with `scripts/worktree.sh create <task> --base <sha> [--agent claude --model sonnet --prompt-file <brief>]`.
  - For opencode, create without an agent, then run `orca agent launch --agent opencode --model opencode-go/deepseek-v4.1-flash --worktree path:<wt> --prompt "$(cat brief)"`. If the launch returns `"ok": false`, retry once, then check `orca terminal list` so you don't end up with two agents.
  - Wait with `orca terminal wait --terminal <handle> --for tui-idle --timeout-ms 3600000`.
- **UI worktrees:** copy `node_modules` with `mkdir -p <wt>/lab/replay/node_modules && cp -a lab/replay/node_modules/. <wt>/lab/replay/node_modules/`. Hard links fail across devices. It is gitignored.
- **Disk:** about 58 GB free after cleanup. The main `target/debug` is about 63 GB, of which about 32 GB is incremental. Tell workers to use `CARGO_INCREMENTAL=0`. A review with release builds took about 40 GB transiently.
- **Formatting:** do not run `cargo fmt` workspace-wide or rustfmt on `lib.rs` files that declare submodules. Fix by hand from `cargo fmt --all -- --check`, and run `rustfmt --edition 2024` only on leaf files.
- **Codex update prompt:** if one appears in a Codex worker, choose Skip and never run its `curl | sh` installer.
- **Credentials:** never copy `.forgejo_token` into worktrees or briefs, and never modify credentials.
- **Commits:** Conventional Commits. Check disk before Docker builds (none are needed so far).
- **Slow test:** `runtime.rs::limits_fail_atomically_without_losing_history` takes about 206 s in debug after `fa66f85`; it exhausts the smallest accepted budget at population 100. Consider a smaller population; that is a test-speed change, not a weakening.

## Known gaps carried forward (see the ledger for the full list)
- **UI race:** controls are disabled during background resnapshots (a click or fill can be dropped). It needs a UI fix with no automatic mutation retries.
- No live rejected command in the browser smoke; no browser assertion of post-resupply production; no forced reconnection of the real stream in the browser.
- Live snapshots carry no account labels; there is no virtualization at 3,000 people; there are no DOM click tests.
- The scheduled custody event has `actor: None`; settle its final event form before the freeze.
