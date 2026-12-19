# WORKER_REPORT — M0 baseline measurement

## Scope

Baseline of the pipeline as it is on commit `e864fed39d245acdedd28efc3939f9cf86b95fc6`,
before any simul-tick change. No behaviour was changed and no Rust source was edited.

- Branch: `Danilo/simul-m0-baseline`; worktree directory:
  `<worktree>`.
- CLI: `target/release/fde-cli`, built with `cargo build --release -p fde-cli`.
- `rustc 1.99.1 (58cf8f9c3 2026-10-13)`.
- Command measured: `run --seed 1 --ticks 24 --population N --laboratory-kind KIND --profile --process-metrics`.
- Full run: `python3 scripts/bench-pipeline.py --time-bin target/bench/gnu-time`
  (defaults for everything else).
- Kinds: `standard` and `daily_life`.
- Populations: 30, 100, 300, 1000, 3000, 10000.
- Fixed limits: 30 minutes (1800 s) wall per run and 16 GiB peak RSS.
- Repeat rule: a size whose first run took under 120 s was run three times;
  the tables show the median and [min, max]. Larger sizes ran once.
- New script: `scripts/bench-pipeline.py` (committed). Raw output is under
  `target/bench/` (ignored, not committed).

### How to run

```bash
export CARGO_TARGET_DIR="$PWD/target"
cargo build --release -p fde-cli
python3 scripts/bench-pipeline.py --help
python3 scripts/bench-pipeline.py                 # uses /usr/bin/time if present
python3 scripts/bench-pipeline.py --time-bin /path/to/gnu/time
```

Defaults are the populations, kinds, 24 ticks, seed 1, limits and repeat rule
above, with ID bias over seeds 1..200. `--output-dir`, `--populations`,
`--kinds`, `--repeats`, `--repeat-under`, `--timeout`, `--memory-limit-gib`,
`--skip-benchmark` and `--skip-id-bias` are available. The script writes
`conditions.json`, per-run `runs/<kind>/<population>/run-N/` directories, an
ID-bias directory, and final `benchmark-<UTC stamp>.json` / `.md` files.

### Environment and noise

- `nproc`: 8. Total RAM: 12,542,181,376 bytes (about 11 GiB; `free -h` reports
  11 GiB). The 16 GiB limit is therefore above physical RAM; the OS OOM killer
  can act before the monitor's limit.
- Platform: `Linux-6.12.121+deb13-amd64-x86_64-with-glibc2.41`.
- The machine is shared. `uptime` was recorded before every run in each
  `run.json` (`uptime_before`). Load average was **above 1 for many runs**:
  standard ranged from 0.17 to 1.92, daily_life from 1.05 to 29.24 (the high
  values followed the killed 10,000-person standard run and decayed during the
  daily_life runs). **Timings are noisy.** The three repeats were nevertheless
  close for every repeated size. Exact per-run `uptime` strings are in the raw
  `run.json` files; the load-1 values are:

| kind | population | load-1 before run 1, 2, 3 |
|---|---:|---|
| standard | 30 | 0.17, 0.24, 0.24 |
| standard | 100 | 0.24, 0.24, 0.24 |
| standard | 300 | 0.38, 0.51, 0.63 |
| standard | 1000 | 0.74, 0.81, 1.00 |
| standard | 3000 | 1.25 |
| standard | 10000 | 1.92 |
| daily_life | 30 | 29.24, 29.24, 29.24 |
| daily_life | 100 | 29.24, 26.98, 26.98 |
| daily_life | 300 | 24.90, 22.98, 19.60 |
| daily_life | 1000 | 18.11, 9.78, 5.50 |
| daily_life | 3000 | 3.12 |
| daily_life | 10000 | 1.05 |

- `/usr/bin/time` is not installed on this image and root is unavailable. I
  downloaded the Debian `time` package (GNU time 1.9-0.2) and extracted it
  without root. The same `time -v` binary is at `target/bench/gnu-time` and was
  used for every measured run. Wall time and peak RSS come from its report.
  For the one run killed by my timeout, GNU time was killed too, so wall time
  is the Python monotonic clock around the process and peak RSS is the
  `/proc` monitor's 0.25 s sample. The monitor also enforces the 16 GiB limit.

## Results

Phase shares are inclusive profiler time divided by `whole_tick`; phases nest
and must not be summed. `whole_tick` is 100% by definition. Shares come from
the run whose wall time is the median (the only run for one-run sizes). Peak
RSS is the maximum across the repeats. `stdout` is the size of the CLI's JSON
output. `-` means unavailable because the run did not fit.

The phases `regime`, `planner`, `prices` and `travel_policy` were **absent**
from every snapshot: these two laboratory kinds do not configure them (the
runtime only opens the `regime` span when `config.regime` is set). Therefore a
`regime` share cannot be measured for these kinds; it is not zero.

### standard

| Population | Wall s median [min, max] (runs) | s/tick | decisions_and_admissions | validation_hash_diff | needs | prior_activities | prior_journeys | scheduled_work | commands | Peak RSS MiB | stdout MiB | Fit |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|
| 30 | 0.400 [0.380, 0.420] (3) | 0.0167 | 12.70% | 57.72% | 9.88% | 6.81% | 0.00% | 0.04% | 0.00% | 61.5 | 1.56 | yes |
| 100 | 1.390 [1.360, 1.430] (3) | 0.0579 | 12.66% | 60.36% | 9.91% | 7.14% | 0.00% | 0.01% | 0.00% | 177.7 | 5.19 | yes |
| 300 | 4.830 [4.830, 4.860] (3) | 0.2013 | 13.98% | 56.60% | 11.40% | 9.19% | 0.00% | 0.00% | 0.00% | 503.5 | 15.69 | yes |
| 1000 | 22.030 [22.000, 22.280] (3) | 0.9179 | 17.16% | 45.59% | 12.87% | 13.43% | 0.00% | 0.00% | 0.00% | 1647.6 | 52.47 | yes |
| 3000 | 128.320 (1) | 5.3467 | 20.60% | 33.19% | 14.50% | 17.87% | 0.00% | 0.00% | 0.00% | 4903.0 | 158.85 | yes |
| 10000 | did not fit | - | - | - | - | - | - | - | - | - | - | no |

### daily_life

| Population | Wall s median [min, max] (runs) | s/tick | decisions_and_admissions | validation_hash_diff | needs | prior_activities | prior_journeys | scheduled_work | commands | Peak RSS MiB | stdout MiB | Fit |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|
| 30 | 0.620 [0.620, 0.730] (3) | 0.0258 | 9.91% | 51.26% | 7.43% | 4.25% | 0.00% | 16.65% | 0.00% | 69.3 | 1.57 | yes |
| 100 | 2.100 [2.090, 2.170] (3) | 0.0875 | 10.42% | 50.31% | 7.30% | 4.86% | 0.00% | 17.62% | 0.00% | 201.2 | 5.16 | yes |
| 300 | 7.510 [7.490, 7.530] (3) | 0.3129 | 13.25% | 45.46% | 9.04% | 7.61% | 0.00% | 16.68% | 0.00% | 571.3 | 15.54 | yes |
| 1000 | 40.850 [40.730, 40.970] (3) | 1.7021 | 17.97% | 33.10% | 11.41% | 12.03% | 0.00% | 14.79% | 0.00% | 1873.4 | 51.92 | yes |
| 3000 | 270.510 (1) | 11.2713 | 22.20% | 23.31% | 13.11% | 15.60% | 0.00% | 12.91% | 0.00% | 5613.8 | 156.97 | yes |
| 10000 | did not fit | - | - | - | - | - | - | - | - | - | - | no |

## ID bias — standard, population 30, seeds 1..200, 24 ticks each

All 200 runs completed 24 ticks; there were no CLI failures.

**What the CLI exposes.** Each event carries `actor`. `decision` events carry
`inputs.selected` and `inputs.rejected` (`{action_id, reason}`), and
`decision_skipped` carries reason `busy` or `ineligible`. Admissions are
visible as `action_started`; `action_settled` is the completion/progress
outcome. There is no separate `admission_rejected` event. Candidate rejection
is evaluated against earlier actors' writes, so a contested shared resource
would appear as `known_unavailable` in `decision.inputs.rejected`. I counted
that reason as "rejection for lack of a contested resource". The only other
reason seen was `over_budget`, which means the actor's own available balance or
known stock cannot cover a candidate (not a contested shared resource).

**Result.** There were **zero** `known_unavailable` rejections in 144,000
actor-ticks. All 72,457 decision rejections were `over_budget`. The standard
laboratory's shop stock and funds scale with population and are not exhausted
in 24 ticks, so no contested-resource exclusion occurred.

| ID | admissions (action_started) | action_settled | started + settled | contested rejections (known_unavailable) | all decision rejections | decision_skipped |
|---:|---:|---:|---:|---:|---:|---:|
| 1 | 1364 | 3436 | 4800 | 0 | 2409 | 1296 |
| 2 | 1358 | 3442 | 4800 | 0 | 2423 | 1296 |
| 3 | 1341 | 3459 | 4800 | 0 | 2411 | 1288 |
| 4 | 1362 | 3438 | 4800 | 0 | 2439 | 1294 |
| 5 | 1365 | 3435 | 4800 | 0 | 2394 | 1297 |
| 6 | 1362 | 3438 | 4800 | 0 | 2409 | 1295 |
| 7 | 1368 | 3432 | 4800 | 0 | 2394 | 1301 |
| 8 | 1362 | 3438 | 4800 | 0 | 2489 | 1288 |
| 9 | 1363 | 3437 | 4800 | 0 | 2369 | 1296 |
| 10 | 1353 | 3447 | 4800 | 0 | 2406 | 1293 |
| 11 | 1353 | 3447 | 4800 | 0 | 2435 | 1290 |
| 12 | 1368 | 3432 | 4800 | 0 | 2357 | 1299 |
| 13 | 1359 | 3441 | 4800 | 0 | 2401 | 1303 |
| 14 | 1367 | 3433 | 4800 | 0 | 2377 | 1296 |
| 15 | 1355 | 3445 | 4800 | 0 | 2430 | 1288 |
| 16 | 1362 | 3438 | 4800 | 0 | 2369 | 1301 |
| 17 | 1355 | 3445 | 4800 | 0 | 2458 | 1285 |
| 18 | 1346 | 3454 | 4800 | 0 | 2423 | 1277 |
| 19 | 1354 | 3446 | 4800 | 0 | 2429 | 1296 |
| 20 | 1348 | 3452 | 4800 | 0 | 2421 | 1287 |
| 21 | 1347 | 3453 | 4800 | 0 | 2433 | 1278 |
| 22 | 1373 | 3427 | 4800 | 0 | 2353 | 1302 |
| 23 | 1354 | 3446 | 4800 | 0 | 2437 | 1299 |
| 24 | 1342 | 3458 | 4800 | 0 | 2463 | 1281 |
| 25 | 1357 | 3443 | 4800 | 0 | 2424 | 1288 |
| 26 | 1366 | 3434 | 4800 | 0 | 2438 | 1285 |
| 27 | 1365 | 3435 | 4800 | 0 | 2381 | 1287 |
| 28 | 1356 | 3444 | 4800 | 0 | 2422 | 1288 |
| 29 | 1371 | 3429 | 4800 | 0 | 2401 | 1292 |
| 30 | 1349 | 3451 | 4800 | 0 | 2462 | 1284 |
| **total** | 40745 | 103255 | 144000 | 0 | 72457 | 38750 |

Numbers, using `action_started` as admissions:

- Lowest five IDs (1–5): 6,790 admissions. Highest five IDs (26–30): 6,807.
  Ratio lowest/highest = **0.9975025708829146**.
- Pearson correlation between ID and admissions = **-0.1043821468923207**.
- Every ID has exactly 4,800 `action_started + action_settled` outcomes
  (200 seeds × 24 ticks), so the lowest/highest ratio for all action outcomes
  is exactly 1. The `action_started`/`action_settled` split differs by ID
  because work lasts two ticks and busy actors progress an existing action;
  this is not an admission preference.

## What did not fit, and why

No population or tick count was refused by the CLI (24 is below the 240-tick
batch ceiling; there is no default population ceiling). No run was retried
with easier settings.

- **standard, population 10000: did not fit.** GNU time reports
  `Command terminated by signal 9` after **1077.57 s** (17:57.57), with peak
  RSS **10,414,686,208 bytes** (about 9.70 GiB) and 0 bytes of stdout. My
  16 GiB monitor did not fire. The signal-9 kill at about 9.7 GiB RSS on an
  11 GiB shared machine is consistent with the OS OOM killer; I could not read
  the kernel log to prove it. The CLI prints its JSON only after all ticks, so
  the number of ticks reached is not observable.
- **daily_life, population 10000: did not fit.** It reached the fixed
  **1800 s wall-time limit** and was killed. Outer wall time was
  1800.0065 s. The `/proc` monitor's last peak RSS was **10,131,570,688 bytes**
  (about 9.44 GiB), below the 16 GiB limit; stdout was 0 bytes and ticks
  reached are not observable. Because GNU time was killed with the process
  group, there is no GNU time report for this run.

## Verification run

```text
$ df -h .
Filesystem      Size  Used Avail Use% Mounted on
/dev/vda2       206G   69G  129G  35% /

$ export CARGO_TARGET_DIR="$PWD/target" && cargo build --release -p fde-cli
    Finished `release` profile [optimized] target(s) in 2m 12s

$ python3 scripts/bench-pipeline.py --help
(prints usage; exit 0)

$ python3 -m unittest scripts.test_profile_sim
.....
Ran 5 tests in 0.001s
OK
```

`scripts/verify.sh` was not run, as instructed. Smoke tests of the new script
were also made in `target/bench/smoke` and `target/bench/timeout-smoke`
(including the timeout path); they are not part of the committed change.

## Files and raw evidence

- Committed: `scripts/bench-pipeline.py`.
- Uncommitted: this `WORKER_REPORT.md` (as required).
- `target/bench/conditions.json` — commit, toolchain, memory, limits, start load.
- `target/bench/benchmark-20261219T063132.json` and `.md` — full final report,
  including every repeat and the complete profiler snapshots.
- `target/bench/runs/<kind>/<population>/run-N/` — `stdout.json` (raw CLI
  output), `stderr.txt`, `time.txt` (GNU time `-v`), `run.json` (parsed
  summary, per-run uptime, phases, load and failure).
- `target/bench/id-bias/id-bias.json` — per-ID counts, totals, ratio,
  correlation, and all rejection reasons.
- `target/bench/full-run.log` / `full-run.out` — console progress and final
  paths.

## Gaps / not measurable

- `regime`, `planner`, `prices` and `travel_policy` phases were not emitted by
  either kind, so their shares are unknown here, not zero.
- Ticks reached by the two failed 10,000-person runs are unknown: the CLI emits
  nothing until all 24 ticks finish.
- The 16 GiB limit could not be reached before the OS killed the standard
  10,000-person run, because the machine has only about 11 GiB RAM. The kill is
  recorded as a failure, not a pass.
- No per-actor admission-failure event exists in this CLI output; contested
  rejection is observable only through `decision.inputs.rejected` reasons.