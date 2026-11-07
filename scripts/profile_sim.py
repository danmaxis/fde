"""Headless FDE profiling, canonical-equivalence checks and diagnostic reports."""
import argparse
from datetime import datetime, timezone
import itertools
import json
import platform
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
CANONICAL = ("tick", "state_version", "state_hash", "events", "input_log")


def batch_sizes(ticks):
    if type(ticks) is not int or ticks < 0:
        raise ValueError("ticks must be a nonnegative integer")
    # Current phases fit comfortably in the 256-sample window. Future
    # phases or rejection diagnostics can still evict; dropped is always shown.
    return [32] * (ticks // 32) + ([ticks % 32] if ticks % 32 else []) or [0]


def integer(value):
    if type(value) is not int or value < 0:
        raise ValueError("expected a nonnegative profiler integer")
    return value


def merge_profiles(profiles):
    merged = {"phases": {}, "dropped": 0, "process_by_batch": [], "scope": "retained samples per batch"}
    for index, profile in enumerate(profiles):
        if (not isinstance(profile, dict) or profile.get("schema_version") != 1
                or profile.get("enabled") is not True or profile.get("timings_inclusive") is not True
                or not isinstance(profile.get("phases"), dict)):
            raise ValueError("unsupported or disabled profiler snapshot")
        merged["dropped"] += integer(profile["dropped"])
        merged["process_by_batch"].append(profile.get("process"))
        for name, row in profile["phases"].items():
            target = merged["phases"].setdefault(name, {
                "calls": 0, "work_items": 0, "total_elapsed_ns": 0,
                "max_ns": 0, "totals_saturated": False, "batch_quantiles": [],
            })
            for key in ["calls", "work_items", "total_elapsed_ns"]:
                target[key] += integer(row[key])
            target["max_ns"] = max(target["max_ns"], integer(row["max_ns"]))
            if type(row["totals_saturated"]) is not bool:
                raise ValueError("invalid saturation flag")
            target["totals_saturated"] |= row["totals_saturated"]
            target["batch_quantiles"].append({
                "batch": index, "p50_ns": integer(row["p50_ns"]), "p95_ns": integer(row["p95_ns"]),
            })
    for phase in merged["phases"].values():
        phase["mean_ns"] = phase["total_elapsed_ns"] // phase["calls"] if phase["calls"] else None
    return merged


def run_case(cli, seed, population, ticks, timeout, process_metrics=False, runner=subprocess.run):
    final = []
    profiles = []
    process_wall_ns = []
    with tempfile.TemporaryDirectory(prefix="fde-profile-") as directory:
        for enabled in [False, True]:
            previous = None
            reached = 0
            started = time.perf_counter_ns()
            for index, count in enumerate(batch_sizes(ticks)):
                save = Path(directory) / f"{int(enabled)}-{index}.json"
                if previous is None:
                    args = [str(cli), "run", "--seed", str(seed), "--population", str(population)]
                else:
                    args = [str(cli), "resume", "--snapshot", str(previous)]
                args += ["--ticks", str(count), "--save", str(save)]
                if enabled:
                    args.append("--profile")
                    if process_metrics:
                        args.append("--process-metrics")
                result = runner(args, capture_output=True, encoding="utf-8", timeout=timeout, check=True)
                output = json.loads(result.stdout)
                reached += count
                if output.get("tick") != reached or not re.fullmatch("[0-9a-f]{64}", str(output.get("state_hash"))):
                    raise ValueError("CLI returned an invalid tick or canonical hash")
                if enabled:
                    profiles.append(output["profiler"])
                previous = save
            process_wall_ns.append(time.perf_counter_ns() - started)
            final.append({key: output[key] for key in CANONICAL})
    if final[0] != final[1]:
        raise ValueError("profiling changed canonical output")
    return {
        "seed": seed, "population": population, "ticks": ticks,
        "state_hash": final[0]["state_hash"], "profile": merge_profiles(profiles),
        "process_wall_ns_off_on": process_wall_ns,
        "wall_scope": "includes startup, replay validation, snapshot export and stdout",
    }


def render_markdown(report):
    lines = ["# FDE profiling", "", "Times are inclusive wall durations; nested phases overlap. Do not sum phases.",
             "Engine rows describe retained profiler samples, not silently reconstructed lifetime totals.",
             "p50/p95 are retained per batch in JSON; process metrics preserve their typed availability.", ""]
    for case in report["cases"]:
        profile = case["profile"]
        lines += [f"## Seed {case['seed']} · {case['population']} people · {case['ticks']} ticks", "",
                  f"Dropped samples: {profile['dropped']}. Saturated rows are lower bounds.", "",
                  "| Phase | Calls | Work items | Total ms | Mean ms | Max ms | Share of whole_tick |",
                  "|---|---:|---:|---:|---:|---:|---:|"]
        whole = profile["phases"].get("whole_tick", {}).get("total_elapsed_ns", 0)
        for name, row in sorted(profile["phases"].items()):
            share = f"{100 * row['total_elapsed_ns'] / whole:.2f}%" if whole else "unavailable"
            mean = f"{row['mean_ns'] / 1e6:.6f}" if row["mean_ns"] is not None else "unavailable"
            marker = " (saturated)" if row["totals_saturated"] else ""
            lines.append(f"| {name}{marker} | {row['calls']} | {row['work_items']} | {row['total_elapsed_ns']/1e6:.6f} | {mean} | {row['max_ns']/1e6:.6f} | {share} |")
        lines.append("")
    return "\n".join(lines)


def numbers(text):
    try:
        values = [int(value) for value in text.split(",")]
    except ValueError as error:
        raise argparse.ArgumentTypeError("expected comma-separated integers") from error
    if not values or any(value < 0 for value in values):
        raise argparse.ArgumentTypeError("negative values are not allowed")
    return values


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", type=Path, default=ROOT / "target/release/fde-cli")
    parser.add_argument("--build", action="store_true")
    parser.add_argument("--seeds", type=numbers, default=[42011])
    parser.add_argument("--populations", type=numbers, default=[30])
    parser.add_argument("--ticks", type=numbers, default=[1, 60, 240])
    parser.add_argument("--timeout", type=float, default=600)
    parser.add_argument("--process-metrics", action="store_true")
    parser.add_argument("--output-dir", type=Path, default=ROOT / "reports/profiling")
    args = parser.parse_args(argv)
    if args.timeout <= 0 or not all(args.populations) or any(seed > 0xffff_ffff for seed in args.seeds):
        parser.error("positive population/timeout and u32 seeds are required")
    if args.build:
        subprocess.run(["cargo", "build", "--release", "-p", "fde-cli"], cwd=ROOT, check=True, timeout=args.timeout)
    cli = args.cli.resolve()
    if not cli.is_file():
        parser.error("CLI missing; run: cargo build --release -p fde-cli")
    report = {"schema_version": 1, "machine": platform.platform(), "cases": []}
    for seed, population, ticks in itertools.product(args.seeds, args.populations, args.ticks):
        print(f"Profiling seed={seed}, population={population}, ticks={ticks}", file=sys.stderr)
        report["cases"].append(run_case(cli, seed, population, ticks, args.timeout, args.process_metrics))
    args.output_dir.mkdir(parents=True, exist_ok=True)
    stem = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%S.%fZ-profile")
    for suffix, content in [(".json", json.dumps(report, indent=2)), (".md", render_markdown(report))]:
        path = args.output_dir / (stem + suffix)
        with path.open("x", encoding="utf-8") as stream:
            stream.write(content + "\n")
        print(path)
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        print(f"profiling failed: {error}", file=sys.stderr)
        raise SystemExit(1) from error
