# FDE v1 freeze fixture

`manifest.json` pins the canonical v1 output of `fde-cli` as SHA-256 digests:

- `stdout_sha256` — full JSON stdout of `fde-cli run` (events, changes, state_hash).
- `snapshot_sha256` — the canonical save produced with `--save`.
- `input_log_sha256` — the canonical input log produced with `--export-input-log`.
- `state_hash`, `events` — the acceptance values.

The fixture **bytes are never stored**. Verification recomputes them in a fresh
temporary directory and runs `resume` and `replay` as separate processes, plus a
`--profile` run that must not alter canonical output:

    cargo build --release -p fde-cli
    scripts/check-v1-freeze.py target/release/fde-cli

Any change to the CLI output, save format, input-log format, event order, or hash
contract that is not version-gated fails this harness with `v1 bytes changed`.

Frozen at commit `e77b9f9` (post G07 tick-cost merge, byte-identical to the
pre-optimization baseline). Contract versions at freeze time: `schema_version`
and `pipeline_version` as emitted by the binary in each stdout payload; adapter
protocol v1 (`fde-host::adapter`), observation schema 1 (`fde-environment-api`),
effect journal schema 1.

Do not edit `manifest.json` by hand. A v2 contract gets its own fixture
directory; this one stays the v1 reference.
