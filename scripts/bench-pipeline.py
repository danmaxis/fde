#!/usr/bin/env python3
"""M0 baseline: measure the sequential tick pipeline at several populations.

Runs release ``fde-cli`` under GNU ``/usr/bin/time -v`` for each laboratory
kind and population, records profiler phase shares, wall time, peak RSS and
stdout size, and measures per-ID admissions on the standard laboratory.

No behaviour is changed. Raw outputs go under ``target/bench`` by default.
The limits are fixed before running: 30 minutes wall per run and 16 GiB peak
RSS. A run that hits either limit is recorded as "did not fit", never as a
success.
"""
import argparse
from collections import Counter
from datetime import datetime, timezone
import json
import math
import os
from pathlib import Path
import platform
import re
import shutil
import signal
import statistics
import subprocess
import sys
import threading
import time

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_POPULATIONS = [30, 100, 300, 1000, 3000, 10000]
DEFAULT_KINDS = ["standard", "daily_life"]
CONTESTED_REJECTION = "known_unavailable"


def utc_stamp():
    return datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%S.%fZ")


def parse_int_list(text):
    try:
        values = [int(value) for value in text.split(",")]
    except ValueError as error:
        raise argparse.ArgumentTypeError("expected comma-separated integers") from error
    if not values or any(value <= 0 for value in values):
        raise argparse.ArgumentTypeError("values must be positive integers")
    return values


def parse_seed_range(text):
    match = re.fullmatch(r"(\d+):(\d+)", text)
    if not match:
        raise argparse.ArgumentTypeError("expected FIRST:LAST, for example 1:200")
    first, last = int(match.group(1)), int(match.group(2))
    if first < 1 or last < first:
        raise argparse.ArgumentTypeError("seed range must satisfy 1 <= FIRST <= LAST")
    return list(range(first, last + 1))


def load_averages():
    text = subprocess.check_output(["uptime"], text=True).strip()
    match = re.search(
        r"load average[s]?:\s*"
        r"([0-9]+(?:[.,][0-9]+)?)[,\s]+"
        r"([0-9]+(?:[.,][0-9]+)?)[,\s]+"
        r"([0-9]+(?:[.,][0-9]+)?)",
        text,
    )
    if not match:
        return {"uptime": text, "load_1": None, "load_5": None, "load_15": None}
    values = [float(value.replace(",", ".")) for value in match.groups()]
    return dict(zip(["load_1", "load_5", "load_15"], values), uptime=text)


def total_memory_bytes():
    with open("/proc/meminfo", encoding="utf-8") as stream:
        for line in stream:
            if line.startswith("MemTotal:"):
                return int(line.split()[1]) * 1024
    return None


def find_time_binary(explicit):
    if explicit is not None:
        if not explicit.is_file():
            raise ValueError(f"GNU time binary not found: {explicit}")
        return explicit.resolve()
    found = shutil.which("time")
    if found:
        return Path(found)
    for candidate in [Path("/usr/bin/time"), ROOT / "target/bench/gnu-time"]:
        if candidate.is_file():
            return candidate.resolve()
    raise ValueError(
        "GNU /usr/bin/time is required but was not found. On Debian, download "
        "the 'time' package and extract it without root, for example: "
        "apt-get download time && dpkg-deb -x time_*.deb target/bench/time-pkg"
    )


def process_tree_rss(pid):
    """Resident bytes of pid and its descendants; missing processes count 0."""
    total = 0
    stack = [pid]
    seen = set()
    while stack:
        current = stack.pop()
        if current in seen:
            continue
        seen.add(current)
        try:
            with open(f"/proc/{current}/status", encoding="utf-8") as stream:
                for line in stream:
                    if line.startswith("VmRSS:"):
                        total += int(line.split()[1]) * 1024
                        break
            with open(
                f"/proc/{current}/task/{current}/children", encoding="utf-8"
            ) as stream:
                stack.extend(int(child) for child in stream.read().split())
        except (FileNotFoundError, ProcessLookupError, PermissionError):
            continue
    return total


def parse_time_report(path):
    text = Path(path).read_text(encoding="utf-8", errors="replace")
    elapsed_match = re.search(
        r"Elapsed \(wall clock\) time \(h:mm:ss or m:ss\):\s*(\S+)", text
    )
    rss_match = re.search(r"Maximum resident set size \(kbytes\):\s*(\d+)", text)
    exit_match = re.search(r"Exit status:\s*(\d+)", text)
    signal_match = re.search(r"Command terminated by signal\s*(\d+)", text)
    nonzero_match = re.search(r"Command exited with non-zero status\s*(\d+)", text)
    wall = None
    if elapsed_match:
        parts = elapsed_match.group(1).split(":")
        try:
            if len(parts) == 3:
                wall = int(parts[0]) * 3600 + int(parts[1]) * 60 + float(parts[2])
            elif len(parts) == 2:
                wall = int(parts[0]) * 60 + float(parts[1])
            elif len(parts) == 1:
                wall = float(parts[0])
        except ValueError:
            wall = None
    return {
        "wall_seconds": wall,
        "max_rss_bytes": int(rss_match.group(1)) * 1024 if rss_match else None,
        "exit_status": int(exit_match.group(1)) if exit_match else None,
        "signal": int(signal_match.group(1)) if signal_match else None,
        "nonzero_status": int(nonzero_match.group(1)) if nonzero_match else None,
        "raw": text,
    }


def extract_profile_and_head(path):
    """Read tick/state_hash from the head and the final profiler object.

    Benchmark stdout can be hundreds of MB. The profiler is the last top-level
    member, so a bounded tail avoids materialising the events array.
    """
    size = path.stat().st_size
    tail_bytes = 4 * 1024 * 1024
    with path.open("rb") as stream:
        stream.seek(max(0, size - tail_bytes))
        tail = stream.read()
    # serde_json writes the top-level map in sorted key order, so the tick,
    # state hash and profiler are all at the end after the large events array.
    tick_match = re.search(rb'"tick":(\d+)\}\s*$', tail)
    hash_match = re.search(rb'"state_hash":"([0-9a-f]{64})"', tail)
    marker = b'"profiler":'
    position = tail.rfind(marker)
    if position < 0:
        raise ValueError("profiler member not found in stdout")
    payload = tail[position + len(marker):].decode("utf-8")
    profiler, _ = json.JSONDecoder().raw_decode(payload)
    return {
        "tick": int(tick_match.group(1)) if tick_match else None,
        "state_hash": hash_match.group(1).decode("ascii") if hash_match else None,
        "profiler": profiler,
    }


def phase_rows(profiler):
    phases = profiler.get("phases", {})
    whole = phases.get("whole_tick", {}).get("total_elapsed_ns", 0)
    rows = {}
    for name, row in phases.items():
        rows[name] = {
            "calls": row.get("calls"),
            "work_items": row.get("work_items"),
            "total_elapsed_ns": row.get("total_elapsed_ns"),
            "mean_ns": row.get("mean_ns"),
            "p50_ns": row.get("p50_ns"),
            "p95_ns": row.get("p95_ns"),
            "max_ns": row.get("max_ns"),
            "totals_saturated": row.get("totals_saturated"),
            "share_of_whole_tick": (
                row.get("total_elapsed_ns", 0) / whole if whole else None
            ),
        }
    return rows


def run_measured(cli, time_bin, kind, population, ticks, seed, timeout, memory_limit,
                 directory):
    directory.mkdir(parents=True, exist_ok=True)
    stdout_path = directory / "stdout.json"
    stderr_path = directory / "stderr.txt"
    time_path = directory / "time.txt"
    for path in [stdout_path, stderr_path, time_path]:
        if path.exists():
            path.unlink()
    before = load_averages()
    command = [
        str(time_bin), "-v", "-o", str(time_path), str(cli), "run",
        "--seed", str(seed), "--ticks", str(ticks),
        "--population", str(population),
        "--laboratory-kind", kind,
        "--profile", "--process-metrics",
    ]
    state = {"peak_rss": 0, "memory_exceeded": False}
    lock = threading.Lock()
    stop = threading.Event()

    with stdout_path.open("wb") as stdout, stderr_path.open("wb") as stderr:
        started = time.perf_counter()
        process = subprocess.Popen(
            command, stdout=stdout, stderr=stderr, start_new_session=True
        )

        def watch():
            while not stop.is_set():
                rss = process_tree_rss(process.pid)
                with lock:
                    state["peak_rss"] = max(state["peak_rss"], rss)
                    exceeded = rss > memory_limit
                if exceeded:
                    with lock:
                        state["memory_exceeded"] = True
                    try:
                        os.killpg(process.pid, signal.SIGKILL)
                    except ProcessLookupError:
                        pass
                    return
                stop.wait(0.25)

        watcher = threading.Thread(target=watch, daemon=True)
        watcher.start()
        timed_out = False
        try:
            returncode = process.wait(timeout=timeout)
        except subprocess.TimeoutExpired:
            timed_out = True
            try:
                os.killpg(process.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            returncode = process.wait()
        outer_wall = time.perf_counter() - started
        stop.set()
        watcher.join(timeout=5)

    result = {
        "kind": kind,
        "population": population,
        "ticks_requested": ticks,
        "seed": seed,
        "command": command,
        "uptime_before": before,
        "returncode": returncode,
        "timed_out": timed_out,
        "timeout_seconds": timeout,
        "memory_limit_bytes": memory_limit,
        "memory_exceeded": state["memory_exceeded"],
        "monitor_peak_rss_bytes": state["peak_rss"],
        "outer_wall_seconds": outer_wall,
        "stdout_bytes": stdout_path.stat().st_size,
        "stderr_bytes": stderr_path.stat().st_size,
        "stderr_tail": stderr_path.read_text(encoding="utf-8", errors="replace")[-4000:],
    }
    if time_path.is_file():
        report = parse_time_report(time_path)
        result["time_wall_seconds"] = report["wall_seconds"]
        result["time_max_rss_bytes"] = report["max_rss_bytes"]
        result["time_exit_status"] = report["exit_status"]
        result["time_signal"] = report["signal"]
        result["time_nonzero_status"] = report["nonzero_status"]
        result["time_report"] = report["raw"]
    else:
        result["time_wall_seconds"] = None
        result["time_max_rss_bytes"] = None
        result["time_exit_status"] = None
        result["time_signal"] = None
        result["time_nonzero_status"] = None
        result["time_report"] = None
    result["wall_seconds"] = (
        result["time_wall_seconds"]
        if result["time_wall_seconds"] is not None
        else outer_wall
    )
    result["peak_rss_bytes"] = (
        result["time_max_rss_bytes"]
        if result["time_max_rss_bytes"] is not None
        else state["peak_rss"] or None
    )
    result["fit"] = (
        returncode == 0
        and not timed_out
        and not state["memory_exceeded"]
        and result["time_exit_status"] in (None, 0)
        and result["time_signal"] is None
        and result["time_nonzero_status"] is None
    )
    if result["fit"]:
        try:
            extracted = extract_profile_and_head(stdout_path)
            result["tick"] = extracted["tick"]
            result["state_hash"] = extracted["state_hash"]
            result["profiler"] = {
                key: extracted["profiler"].get(key)
                for key in [
                    "schema_version", "enabled", "capacity", "process_metrics",
                    "retained", "dropped", "diagnostics", "timings_inclusive",
                    "process",
                ]
            }
            result["phases"] = phase_rows(extracted["profiler"])
            result["fit"] = extracted["tick"] == ticks
            if not result["fit"]:
                result["failure"] = f"CLI reached tick {extracted['tick']}, not {ticks}"
        except (ValueError, OSError, json.JSONDecodeError) as error:
            result["fit"] = False
            result["failure"] = f"could not parse stdout: {error}"
    elif not result.get("failure"):
        reasons = []
        if timed_out:
            reasons.append(f"wall-time limit {timeout:g}s reached")
        if state["memory_exceeded"]:
            reasons.append("peak RSS limit reached")
        if returncode != 0:
            reasons.append(f"exit status {returncode}")
        result["failure"] = "; ".join(reasons) or "unknown failure"
        result["ticks_completed"] = None  # the CLI prints only after all ticks
    summary = {key: value for key, value in result.items() if key != "time_report"}
    (directory / "run.json").write_text(
        json.dumps(summary, indent=2) + "\n", encoding="utf-8"
    )
    return result


def pearson(xs, ys):
    if len(xs) != len(ys) or len(xs) < 2:
        return None
    mean_x = statistics.fmean(xs)
    mean_y = statistics.fmean(ys)
    dx = [value - mean_x for value in xs]
    dy = [value - mean_y for value in ys]
    denominator = math.sqrt(sum(value * value for value in dx) * sum(value * value for value in dy))
    if denominator == 0:
        return None
    return sum(a * b for a, b in zip(dx, dy)) / denominator


def run_id_bias(cli, seeds, population, ticks, timeout, directory):
    directory.mkdir(parents=True, exist_ok=True)
    started_by_id = Counter()
    settled_by_id = Counter()
    contested_by_id = Counter()
    rejected_by_id = Counter()
    decisions_by_id = Counter()
    skipped_by_id = Counter()
    reasons = Counter()
    failures = []
    started = time.perf_counter()
    for index, seed in enumerate(seeds, 1):
        command = [
            str(cli), "run", "--seed", str(seed), "--ticks", str(ticks),
            "--population", str(population), "--laboratory-kind", "standard",
        ]
        try:
            completed = subprocess.run(
                command, capture_output=True, timeout=timeout, check=False
            )
        except subprocess.TimeoutExpired:
            failures.append({"seed": seed, "error": f"timeout after {timeout:g}s"})
            continue
        if completed.returncode != 0:
            failures.append({
                "seed": seed,
                "returncode": completed.returncode,
                "stderr": completed.stderr.decode("utf-8", errors="replace")[-2000:],
            })
            continue
        try:
            output = json.loads(completed.stdout)
        except json.JSONDecodeError as error:
            failures.append({"seed": seed, "error": f"invalid JSON: {error}"})
            continue
        if output.get("tick") != ticks:
            failures.append({
                "seed": seed,
                "error": f"reached tick {output.get('tick')}, not {ticks}",
            })
            continue
        for event in output.get("events", []):
            actor = event.get("actor")
            kind = event.get("kind")
            if kind == "action_started":
                started_by_id[actor] += 1
            elif kind == "action_settled":
                settled_by_id[actor] += 1
            elif kind == "decision":
                decisions_by_id[actor] += 1
                for rejection in event.get("inputs", {}).get("rejected", []):
                    reason = rejection.get("reason")
                    reasons[reason] += 1
                    rejected_by_id[actor] += 1
                    if reason == CONTESTED_REJECTION:
                        contested_by_id[actor] += 1
            elif kind == "decision_skipped":
                skipped_by_id[actor] += 1
        if index % 25 == 0 or index == len(seeds):
            print(f"ID-bias seeds: {index}/{len(seeds)}", file=sys.stderr, flush=True)
    ids = list(range(1, population + 1))
    admissions = [started_by_id[actor] for actor in ids]
    low = sum(started_by_id[actor] for actor in range(1, 6))
    high = sum(started_by_id[actor] for actor in range(population - 4, population + 1))
    result = {
        "kind": "standard",
        "population": population,
        "ticks_per_seed": ticks,
        "seeds": seeds,
        "runs_completed": len(seeds) - len(failures),
        "failures": failures,
        "contested_rejection_reason": CONTESTED_REJECTION,
        "rejection_reasons_all": dict(reasons),
        "per_id": [
            {
                "id": actor,
                "admissions_action_started": started_by_id[actor],
                "action_settled": settled_by_id[actor],
                "contested_resource_rejections": contested_by_id[actor],
                "all_decision_rejections": rejected_by_id[actor],
                "decisions": decisions_by_id[actor],
                "decision_skipped": skipped_by_id[actor],
            }
            for actor in ids
        ],
        "totals": {
            "admissions_action_started": sum(started_by_id.values()),
            "action_settled": sum(settled_by_id.values()),
            "contested_resource_rejections": sum(contested_by_id.values()),
            "all_decision_rejections": sum(rejected_by_id.values()),
            "decisions": sum(decisions_by_id.values()),
            "decision_skipped": sum(skipped_by_id.values()),
        },
        "lowest_five_admissions": low,
        "highest_five_admissions": high,
        "lowest_to_highest_five_ratio": low / high if high else None,
        "pearson_id_admissions": pearson(ids, admissions),
        "elapsed_seconds": time.perf_counter() - started,
    }
    (directory / "id-bias.json").write_text(
        json.dumps(result, indent=2) + "\n", encoding="utf-8"
    )
    return result


def median(values):
    return statistics.median(values) if values else None


def summarise_runs(runs):
    successful = [run for run in runs if run["fit"]]
    walls = [run["wall_seconds"] for run in successful]
    chosen = None
    if successful:
        chosen = min(successful, key=lambda run: abs(run["wall_seconds"] - median(walls)))
    return {
        "runs": len(runs),
        "successful_runs": len(successful),
        "fit": len(successful) == len(runs),
        "wall_seconds_median": median(walls),
        "wall_seconds_min": min(walls) if walls else None,
        "wall_seconds_max": max(walls) if walls else None,
        "wall_seconds_spread": (max(walls) - min(walls)) if walls else None,
        "ticks_per_second_median": (
            chosen["ticks_requested"] / chosen["wall_seconds"]
            if chosen and chosen["wall_seconds"] else None
        ),
        "time_per_tick_seconds_median": (
            median(walls) / chosen["ticks_requested"]
            if chosen and chosen["ticks_requested"] else None
        ),
        "peak_rss_bytes_max": max(
            (run["peak_rss_bytes"] for run in successful if run["peak_rss_bytes"] is not None),
            default=None,
        ),
        "stdout_bytes_median": median([run["stdout_bytes"] for run in successful]),
        "representative_run": chosen,
        "all_runs": [
            {
                "wall_seconds": run["wall_seconds"],
                "peak_rss_bytes": run["peak_rss_bytes"],
                "stdout_bytes": run["stdout_bytes"],
                "fit": run["fit"],
                "failure": run.get("failure"),
                "uptime_before": run["uptime_before"],
                "returncode": run["returncode"],
                "timed_out": run["timed_out"],
                "memory_exceeded": run["memory_exceeded"],
                "tick": run.get("tick"),
            }
            for run in runs
        ],
    }


def render_markdown(report):
    lines = [
        "# M0 baseline measurement",
        "",
        "Times are inclusive wall durations; phases nest, so shares must not be summed.",
        "`time/tick` is wall time divided by 24. `fit` is false if a limit or the CLI failed.",
        "",
    ]
    for kind, cases in report["benchmark"].items():
        lines += [
            f"## {kind}",
            "",
            "| Population | Wall s (median [min, max]) | time/tick s | Phase shares of whole_tick | Peak RSS MiB | stdout MiB | Fit |",
            "|---:|---:|---:|---|---:|---:|---|",
        ]
        for case in cases:
            summary = case["summary"]
            run = summary["representative_run"]
            if run is None:
                reason = (
                    case.get("reason")
                    if case.get("skipped")
                    else case["runs"][0].get("failure", "unknown")
                )
                lines.append(
                    f"| {case['population']} | did not fit | - | - | - | - | no: "
                    f"{reason} |"
                )
                continue
            wall = (
                f"{summary['wall_seconds_median']:.3f} "
                f"[{summary['wall_seconds_min']:.3f}, {summary['wall_seconds_max']:.3f}]"
                if summary["runs"] > 1 else f"{summary['wall_seconds_median']:.3f}"
            )
            phases = ", ".join(
                f"{name}={row['share_of_whole_tick'] * 100:.2f}%"
                for name, row in sorted(run["phases"].items())
                if row["share_of_whole_tick"] is not None
            )
            rss = (
                f"{summary['peak_rss_bytes_max'] / 1048576:.1f}"
                if summary["peak_rss_bytes_max"] is not None else "unavailable"
            )
            stdout = (
                f"{summary['stdout_bytes_median'] / 1048576:.2f}"
                if summary["stdout_bytes_median"] is not None else "unavailable"
            )
            lines.append(
                f"| {case['population']} | {wall} | "
                f"{summary['time_per_tick_seconds_median']:.4f} | {phases} | {rss} | "
                f"{stdout} | {'yes' if summary['fit'] else 'no'} |"
            )
        lines.append("")
    bias = report.get("id_bias")
    if bias:
        lines += [
            "## ID bias (standard, population 30, seeds 1..200)",
            "",
            "| ID | action_started | action_settled | known_unavailable rejections | all decision rejections | decision_skipped |",
            "|---:|---:|---:|---:|---:|---:|",
        ]
        for row in bias["per_id"]:
            lines.append(
                f"| {row['id']} | {row['admissions_action_started']} | "
                f"{row['action_settled']} | {row['contested_resource_rejections']} | "
                f"{row['all_decision_rejections']} | {row['decision_skipped']} |"
            )
        lines += [
            "",
            f"Lowest five IDs admissions: {bias['lowest_five_admissions']}; "
            f"highest five: {bias['highest_five_admissions']}; "
            f"ratio: {bias['lowest_to_highest_five_ratio']}",
            "",
            f"Pearson correlation between ID and admissions: {bias['pearson_id_admissions']}",
            "",
            f"All rejection reasons: {bias['rejection_reasons_all']}",
            "",
        ]
    return "\n".join(lines) + "\n"


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", type=Path, default=ROOT / "target/release/fde-cli")
    parser.add_argument("--time-bin", type=Path, default=None,
                        help="GNU time binary (default: find /usr/bin/time)")
    parser.add_argument("--output-dir", type=Path, default=ROOT / "target/bench")
    parser.add_argument("--kinds", default=",".join(DEFAULT_KINDS),
                        help="comma-separated laboratory kinds")
    parser.add_argument("--populations", type=parse_int_list,
                        default=DEFAULT_POPULATIONS)
    parser.add_argument("--ticks", type=int, default=24)
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--timeout", type=float, default=1800,
                        help="wall-time limit per run in seconds (default 1800)")
    parser.add_argument("--memory-limit-gib", type=float, default=16)
    parser.add_argument("--repeats", type=int, default=3)
    parser.add_argument("--repeat-under", type=float, default=120,
                        help="repeat sizes whose first run is below this many seconds")
    parser.add_argument("--id-bias-seeds", type=parse_seed_range, default=parse_seed_range("1:200"))
    parser.add_argument("--id-bias-population", type=int, default=30)
    parser.add_argument("--skip-benchmark", action="store_true")
    parser.add_argument("--skip-id-bias", action="store_true")
    args = parser.parse_args(argv)

    if args.ticks <= 0 or args.ticks > 240:
        parser.error("ticks must be in 1..240")
    if args.repeats < 1:
        parser.error("repeats must be at least 1")
    if args.timeout <= 0 or args.memory_limit_gib <= 0:
        parser.error("timeout and memory limit must be positive")
    cli = args.cli.resolve()
    if not cli.is_file():
        parser.error(f"CLI missing: {cli}; run cargo build --release -p fde-cli")
    try:
        time_bin = find_time_binary(args.time_bin)
    except ValueError as error:
        parser.error(str(error))
    kinds = [kind.strip() for kind in args.kinds.split(",") if kind.strip()]
    if not kinds:
        parser.error("at least one laboratory kind is required")

    args.output_dir.mkdir(parents=True, exist_ok=True)
    commit = subprocess.check_output(
        ["git", "rev-parse", "HEAD"], cwd=ROOT, text=True
    ).strip()
    conditions = {
        "recorded_at": datetime.now(timezone.utc).isoformat(),
        "commit": commit,
        "root": str(ROOT),
        "cli": str(cli),
        "time_binary": str(time_bin),
        "nproc": os.cpu_count(),
        "total_memory_bytes": total_memory_bytes(),
        "platform": platform.platform(),
        "python": sys.version,
        "rustc": subprocess.check_output(["rustc", "--version"], text=True).strip(),
        "limits": {
            "ticks": args.ticks,
            "seed": args.seed,
            "timeout_seconds_per_run": args.timeout,
            "memory_limit_bytes": int(args.memory_limit_gib * 1024**3),
            "repeat_under_seconds": args.repeat_under,
            "repeats": args.repeats,
        },
        "kinds": kinds,
        "populations": args.populations,
        "load_at_start": load_averages(),
        "note": "The machine is shared; other builds and tests may run. "
                "Load averages are recorded before every run in each run.json.",
    }
    (args.output_dir / "conditions.json").write_text(
        json.dumps(conditions, indent=2) + "\n", encoding="utf-8"
    )
    print(json.dumps(conditions, indent=2), file=sys.stderr)

    report = {"conditions": conditions, "benchmark": {}, "id_bias": None}
    if not args.skip_benchmark:
        for kind in kinds:
            report["benchmark"][kind] = []
            stop_larger = False
            for population in args.populations:
                if stop_larger:
                    report["benchmark"][kind].append({
                        "population": population,
                        "skipped": True,
                        "reason": "a smaller size used the full wall-time limit",
                        "runs": [],
                        "summary": {"fit": False, "representative_run": None},
                    })
                    continue
                runs = []
                first = run_measured(
                    cli, time_bin, kind, population, args.ticks, args.seed,
                    args.timeout, int(args.memory_limit_gib * 1024**3),
                    args.output_dir / "runs" / kind / str(population) / "run-1",
                )
                runs.append(first)
                print(
                    f"{kind} population={population} run=1 "
                    f"wall={first['wall_seconds']:.3f}s fit={first['fit']}",
                    file=sys.stderr, flush=True,
                )
                if first["fit"] and first["wall_seconds"] < args.repeat_under:
                    for index in range(2, args.repeats + 1):
                        run = run_measured(
                            cli, time_bin, kind, population, args.ticks, args.seed,
                            args.timeout, int(args.memory_limit_gib * 1024**3),
                            args.output_dir / "runs" / kind / str(population)
                            / f"run-{index}",
                        )
                        runs.append(run)
                        print(
                            f"{kind} population={population} run={index} "
                            f"wall={run['wall_seconds']:.3f}s fit={run['fit']}",
                            file=sys.stderr, flush=True,
                        )
                summary = summarise_runs(runs)
                report["benchmark"][kind].append({
                    "population": population,
                    "skipped": False,
                    "runs": runs,
                    "summary": summary,
                })
                # A full timeout is the only result that excuses not trying the
                # larger sizes once; a memory/CLI failure does not.
                if first["timed_out"]:
                    stop_larger = True
                snapshot = args.output_dir / f"benchmark-{utc_stamp()}.json"
                snapshot.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    if not args.skip_id_bias:
        report["id_bias"] = run_id_bias(
            cli, args.id_bias_seeds, args.id_bias_population, args.ticks,
            args.timeout, args.output_dir / "id-bias",
        )
        print(
            "ID bias: "
            f"low/high ratio={report['id_bias']['lowest_to_highest_five_ratio']} "
            f"pearson={report['id_bias']['pearson_id_admissions']}",
            file=sys.stderr,
        )
    stem = args.output_dir / f"benchmark-{utc_stamp()}"
    (stem.with_suffix(".json")).write_text(
        json.dumps(report, indent=2) + "\n", encoding="utf-8"
    )
    (stem.with_suffix(".md")).write_text(render_markdown(report), encoding="utf-8")
    print(stem.with_suffix(".json"))
    print(stem.with_suffix(".md"))
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        print(f"benchmark failed: {error}", file=sys.stderr)
        raise SystemExit(1) from error