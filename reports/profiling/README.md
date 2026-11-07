# Headless profiling

Build explicitly with `cargo build --release -p fde-cli`, then run
`python3 scripts/profile_sim.py --ticks 1,60,240`. `--build` opts into building.
Use `--populations 30,300,3000`, `--seeds 42011,42`, and `--timeout 600` to
select a matrix. `--process-metrics` requests OS metrics when available.
Reports are created exclusively under this directory, or `--output-dir`.

Each case executes with diagnostics disabled and enabled, checking the full
canonical CLI result (events and inputs as well as tick and hash). A mismatch,
failed subprocess or timeout is an error, not a successful measurement.

Runs use batches of 32 ticks, continuing through uniquely named temporary
snapshots. That keeps the current seven phase streams inside the 256-sample
profiler window. Reports always disclose dropped samples; if phases grow or
other diagnostics cause eviction, statistics cover retained windows only.
Quantiles remain separate per batch; they are not averaged. Saturated totals
are explicitly marked. Metric `Available(0)`, `Unsupported`, and
`Unavailable(Overflow)` remain distinct in JSON.

Engine timings are inclusive: `whole_tick` includes the nested phases, so
adding all phase totals double-counts work. The separate subprocess wall times
include initialization, replay validation, exports and stdout; they are not
engine CPU time. CPU counters remain OS ticks without an assumed clock rate.
Reports contain wall time only as noncanonical diagnostics.

Verify parsing and aggregation without compiling Rust:
`python3 -m unittest scripts/test_profile_sim.py -v`.
