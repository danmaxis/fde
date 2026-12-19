#!/usr/bin/env bash
# Propose seeds for the "one run shows each rule" tests.
#
#   scripts/sweep-seeds.sh runtime FIRST LAST
#   scripts/sweep-seeds.sh server "SEED SEED ..."
#
# `runtime` runs `tune_the_servitude_kind` (fde-runtime, regime_scenarios)
# over the range; `server` runs `tune_the_servitude_export` (fde-server,
# lab_replay_export) over the seeds given, which is slower: sweep the
# runtime first and pass its best seeds here. Both print one line per seed,
# fewest rules missing first:
#
#   MISSING <seed>: <count> [<lines of the coverage list not shown>]
#
# A seed with count 0 shows every line. Nothing is checked or changed: the
# seeds named in the tests are edited by hand afterwards. The release build
# goes to target/fg so it does not disturb a verification under way; the
# raw output of each worker stays in target/logs/.
set -euo pipefail
cd "$(dirname "$0")/.."

usage() {
    sed -n '2,8p' "$0" | sed 's/^# \{0,1\}//' >&2
    exit 2
}

[ $# -ge 2 ] || usage
mode=$1
case "$mode" in
runtime)
    [ $# -eq 3 ] || usage
    package=fde-runtime
    test=regime_scenarios
    seeds=$(seq "$2" "$3")
    ;;
server)
    [ $# -eq 2 ] || usage
    package=fde-server
    test=lab_replay_export
    seeds=$(echo "$2" | tr ' ,' '\n\n' | sed '/^$/d')
    ;;
*) usage ;;
esac

workers=${FDE_SWEEP_WORKERS:-$(nproc)}
mkdir -p target/logs
CARGO_TARGET_DIR=target/fg cargo test --release -p "$package" --test "$test" --no-run
binary=$(find target/fg/release/deps -maxdepth 1 -type f -name "${test}-*" ! -name '*.d' -printf '%T@ %p\n' |
    sort -n | tail -1 | cut -d' ' -f2)
[ -x "$binary" ] || { echo "no test binary for $test" >&2; exit 1; }

rm -f target/logs/sweep-"$mode"-*.log
pids=()
for worker in $(seq 0 $((workers - 1))); do
    share=$(echo "$seeds" | awk -v w="$worker" -v n="$workers" 'NR % n == w' | paste -sd, -)
    [ -n "$share" ] || continue
    FDE_TUNE_SEEDS=$share "$binary" --ignored tune_ --nocapture \
        >"target/logs/sweep-$mode-$worker.log" 2>&1 &
    pids+=($!)
done
wait "${pids[@]}" || true
cat target/logs/sweep-"$mode"-*.log | grep -E '^MISSING|^FAILED|^UNACCOUNTED|panicked' | sort -t' ' -k3 -n
