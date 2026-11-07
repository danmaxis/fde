# FDE v1 freeze fixture

`manifest.json` pins the canonical v1 output of `fde-cli` as SHA-256 digests:

- `stdout_sha256` — full JSON stdout of `fde-cli run` (keys: `events`,
  `input_log`, `profiler`, `schema_version`, `state_hash`, `state_version`,
  `tick`).
- `snapshot_sha256` — the canonical save produced with `--save` (where
  `pipeline_version` lives).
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
pre-optimization baseline; the G07 independent review re-derived all digests
against a binary built from the pre-optimization commit across 7 configs).
Contract versions at freeze time: `schema_version` as emitted in each stdout
payload, `pipeline_version` in the canonical save and hash input; adapter
protocol v1 (`fde-host::adapter`), observation schema 1 (`fde-environment-api`),
effect journal schema 1.

Coverage note (independent review F5, accepted limitation): CLI scenarios
populate only `maintenance_jobs` of the optional canonical cursors; the
command-driven cursors (`travel_causes`, `shipment_causes`, `justice_pending`,
`operation_pending`, `institution_pending`) stay empty in every CLI-reproducible
run, including 240-tick fuel_shortage. Those populated states are pinned by the
runtime integration suites (`native_confirmation`, `batch_profile`, causality
suites), not by this fixture. The five pinned cases cover all four
`LaboratoryKind`s plus the `--spatial` variant.

Do not edit `manifest.json` by hand. A v2 contract gets its own fixture
directory; this one stays the v1 reference.
