#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets
cargo test -p fde-core --no-default-features

# Audit the complete transitive dependency graph, not just direct imports.
cargo metadata --format-version 1 > "${TMPDIR:-/tmp/opencode}/fde-metadata.json"
python3 - "${TMPDIR:-/tmp/opencode}/fde-metadata.json" <<'PY'
import json
import sys

with open(sys.argv[1], encoding="utf-8") as stream:
    metadata = json.load(stream)
packages = {package["id"]: package["name"] for package in metadata["packages"]}
nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
root = next(key for key, name in packages.items() if name == "fde-core")
pending, seen = [root], set()
forbidden = {"tokio", "axum", "bevy", "bevy_ecs", "hecs", "rusqlite", "fde-environment", "fde-host", "fde-runtime", "fde-projection"}
while pending:
    node = pending.pop()
    if node in seen:
        continue
    seen.add(node)
    assert packages[node] not in forbidden, f"Forbidden core dependency: {packages[node]}"
    pending.extend(dependency["pkg"] for dependency in nodes[node]["deps"])
print("Core dependency boundary verified.")
PY
