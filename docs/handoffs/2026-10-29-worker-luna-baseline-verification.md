# WORKER_REPORT — G07 inherited integration baseline verification

Task: baseline verification for inherited G07 integration `3324b5b` in this fresh worktree. Checkout HEAD was `3324b5bcb3482fef2e27fcc95d8c6cca7b07d0bb`. No product, manifest, lock, or documentation files were changed; this report is the only worktree change.

## Verification results

Disk check before builds: `df -h /` reported 147 GB total, 94 GB used and 47 GB available (67%). The prescribed shared target was used: `CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/home/ai-debian/projects/fde/target`.

| Check | Result, exact counts and elapsed time | Log |
|---|---|---|
| `cargo test --workspace -j2 -- --skip two_hundred_forty_ticks_preserve_world_and_finite_credit_stock` | Initial attempt **failed**, Cargo exit 101 after 449.708 s: `fde-core (lib test)` rustc received SIGKILL. Per coordinator instruction, retried unchanged test selection with `-j1`; **PASS**, exit 0, 1,156 passed, 0 failed, 2 ignored, 1 filtered out, 124 test-result summaries, 882.103 s. | `/tmp/fde-luna-baseline-workspace.log` (failed initial attempt); `/tmp/fde-luna-baseline-workspace-j1.log` (passing retry) |
| `cargo test --release -p fde-runtime --test runtime two_hundred_forty_ticks -j2` | **PASS**, exit 0; 1 passed, 0 failed, 0 ignored, 17 filtered; test body 113.78 s, command elapsed 235.648 s (release compilation included). | `/tmp/fde-luna-baseline-release-240.log` |
| `cargo clippy --workspace --all-targets -j2 -- -D warnings` | The initial `-j2` invocation was interrupted while blocked on the shared target build lock and is not counted. Coordinator directed serialized verification; `-j1` retry **PASS**, exit 0, no warnings, 31.105 s. | `/tmp/fde-luna-baseline-clippy.log` (lock-wait attempt); `/tmp/fde-luna-baseline-clippy-j1.log` (passing run) |
| `cargo fmt --all -- --check` | **PASS**, exit 0, 1.143 s. | `/tmp/fde-luna-baseline-fmt.log` |
| `git diff --check` | **PASS**, exit 0, 0.006 s; no whitespace errors. | `/tmp/fde-luna-baseline-diff-check.log` |
| `cargo test -p fde-core --no-default-features -j2` | Run serialized as `-j1` under coordinator's resource guidance; **PASS**, exit 0, 891 passed, 0 failed, 1 ignored, 0 filtered, 78 test-result summaries, 590.682 s. | `/tmp/fde-luna-baseline-core-only.log` |
| `cargo tree -p fde-core --edges normal --offline` | **PASS**, exit 0, 0.032 s. | `/tmp/fde-luna-baseline-core-tree.log` |

The workspace's two ignored tests are `world_production_wages_scenario::export_scripted_replay` (explicit filesystem exporter) and `fde_profiler::overhead_characterization` (explicit timing characterization). The one workspace-filtered test is `runtime::two_hundred_forty_ticks_preserve_world_and_finite_credit_stock`, run separately in release above. The core-only ignored test is `world_production_wages_scenario::export_scripted_replay`; it does not filter tests.

## Core dependency boundary

The offline normal dependency tree is limited to `fde-types`, `serde`, and `serde_json`, with their serialization/proc-macro and JSON support dependencies (`serde_core`, `serde_derive`, `proc-macro2`, `quote`, `syn`, `unicode-ident`, `itoa`, `memchr`, `zmij`). No runtime, environment, game API, HTTP, async, filesystem, or UI dependency appears under `fde-core`'s normal edges.

## Commands and evidence notes

All build/test commands used the shared target and incremental compilation disabled. After the SIGKILL, the coordinator instructed retrying serialized with `-j1` and to preserve all test assertions; the passing retries changed only job parallelism. I did not install packages, clean the target, run browsers, or alter tests. Final `git diff --check` passed; the checkout showed only this new report as untracked. No timeout was counted as success.

Known limitation: the original `-j2` workspace attempt was killed during compilation, so the green workspace evidence is from the exact same suite at `-j1`. The prescribed core-only command likewise ran with `-j1` per serialized resource guidance. No behavior defect or test failure was observed in the completed runs.
