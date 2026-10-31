#!/usr/bin/env python3
"""Verify frozen CLI/snapshot/event bytes with separate resume/replay processes.

Pass a built fde-cli path. Fixture regeneration is deliberately not supported.
No running preview is accessed. Scratch exports use a new temporary directory.
"""
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT / "scenarios/frozen_v1/manifest.json"


def digest(data):
    return hashlib.sha256(data).hexdigest()


def measure(binary, case):
    with tempfile.TemporaryDirectory(prefix="fde-v1-freeze-") as scratch:
        save = Path(scratch) / "snapshot.json"
        log = Path(scratch) / "inputs.json"
        args = [str(binary), "run", "--seed", str(case["seed"]),
                "--population", str(case["population"]), "--ticks", str(case["ticks"]),
                "--laboratory-kind", case["kind"], "--save", str(save),
                "--export-input-log", str(log)]
        if case.get("spatial"):
            args.append("--spatial")
        raw = subprocess.check_output(args)
        output = json.loads(raw)
        for command in ([str(binary), "resume", "--snapshot", str(save), "--ticks", "0"],
                        [str(binary), "replay", "--input-log", str(log)]):
            replay = subprocess.check_output(command)
            if replay != raw:
                raise AssertionError(f"{case}: resume/replay output differs")
        profiled_args = args[:]
        # Exports are exclusive; profile comparison must not reuse those paths.
        for flag in ("--save", "--export-input-log"):
            index = profiled_args.index(flag)
            del profiled_args[index:index + 2]
        profiled = json.loads(subprocess.check_output(profiled_args + ["--profile"]))
        profiled["profiler"] = None
        if profiled != output:
            raise AssertionError(f"{case}: profiler changed canonical output")
        return {"stdout_sha256": digest(raw), "snapshot_sha256": digest(save.read_bytes()),
                "input_log_sha256": digest(log.read_bytes()),
                "state_hash": output["state_hash"], "events": len(output["events"])}


def main():
    if len(sys.argv) != 2:
        raise SystemExit("usage: check-v1-freeze.py /path/to/fde-cli")
    manifest = json.loads(FIXTURE.read_text())
    if manifest["fixture_version"] != 1:
        raise SystemExit("unsupported freeze fixture version")
    binary = Path(sys.argv[1]).resolve()
    for case in manifest["cases"]:
        actual = measure(binary, case["scenario"])
        if actual != case["expected"]:
            raise AssertionError(f"v1 bytes changed: {case['scenario']}\n{actual}")
        print(f"PASS v1 {case['scenario']}", flush=True)
    print(f"PASS {len(manifest['cases'])} frozen cases; separate resume/replay; profiler invariance")


if __name__ == "__main__":
    main()
