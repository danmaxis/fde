# Stage 2 preparation round

User requested three supervised agents, one worktree each, with DeepSeek V4.1
Flash through OpenCode Go and Synthetic. All checkouts branch from committed
`84da46abb03626e76723a19ff374aa08998f42b6`. Run: `run_3de5a8e19710`.

This round prepares concrete API-grounded design and failing-test specifications.
It does not implement Stage 2 before the pending v1 freeze approval and G17.
Authoritative scope: `docs/plans/2026-10-29-daily-life-recovery.md`.

| Task | Worktree | Assigned packet | Initial dispatch |
| --- | --- | --- | --- |
| Construction | deepseek-flash-ready | 2026-10-30-stage2-construction-packet.md | ctx_c40ee0dee40f |
| Recovery | stage2-recovery-packet | 2026-10-30-stage2-recovery-packet.md | ctx_e2c9d44cfa45 |
| Travel and purse | stage2-travel-packet | 2026-10-30-stage2-travel-packet.md | ctx_471696c658d3 |

Construction's existing ready terminal visibly confirmed OpenCode Go DeepSeek
V4.1 Flash. Recovery's Synthetic launch matched the requested model but its first
turn ended with `Authorization header required`; coordinator stopped that exact
agent. Travel's Synthetic attempt failed before terminal creation: `The execution
host cannot verify this OpenCode model launch`, with no residual resources.
Coordinator informed the user and retried both tasks on OpenCode Go with the
same model. No credential values were read or copied.

Cost controls: disjoint bounded packets; no nested workers, duplicate builds,
or broad test runs for documentation; no silent model changes. Local OpenCode
usage statistics did not expose these workers or remaining provider quota, so
no remaining-credit claim is supported. Authentication failure is distinct from
quota exhaustion. Both preview processes and their static roots are preserved.

Acceptance remains coordinator review of each packet and real API references,
report archival, focused local merges, and guarded worktree cleanup. Production
test evidence from Stage 1 is not evidence of implementation of these proposals.
