#!/usr/bin/env bash
# The whole study in one command: builds, clients, every run, the tables and the charts.
#
#   bench/study.sh [results dir]        (default results/)
#
# Every run is one bench.py call with the measured client limited to CPU_QUOTA % of one core and MEMORY_MAX
# (swap off); the simulator is not limited. Runs go round-robin (repeat, then cell, then client), so a period of
# load on the machine hits every client about equally. Results are appended to <dir>/results.jsonl; a second call
# adds runs (delete the file to start over). Then report.py writes <dir>/tables.md and the charts.
#
# Then every client once more (MEMCAP_REPEATS times, default 1) at 10,000 tags, 1 s, 10 % under MemoryMax=64M
# (SKIP_MEMCAP=1 to leave it out).
#
# Settings (environment): REPEATS (3), WARMUP (20 s), WINDOW (60 s), CPU_QUOTA (100), MEMORY_MAX (512M),
# CELLS ("tags:rate_ms:change_pct ..."), CLIENTS (subset of the list in bench.py), SKIP_BUILD=1, TOOLS=<dir>.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/.." && pwd)
out=${1:-$root/results}
mkdir -p "$out"
out=$(cd "$out" && pwd)
tools=${TOOLS:-$root/tools}
REPEATS=${REPEATS:-3}
MEMCAP_REPEATS=${MEMCAP_REPEATS:-1}
CELLS=${CELLS:-"1000:1000:10 10000:1000:10 50000:1000:10 10000:100:100"}
CLIENTS=${CLIENTS:-"voltrus async-opcua gopcua telegraf telegraf-discard open62541 milo asyncua node-opcua"}
CPU_QUOTA=${CPU_QUOTA:-100}
MEMORY_MAX=${MEMORY_MAX:-512M}

if [[ -z ${SKIP_BUILD:-} ]]; then
  (cd "$root" && cargo build --release --features opcua-bench-client/alloc-count)
  mkdir -p "$tools/bin"
  # Copied out of target/: a build cache that cleans target/ under disk pressure must not pull the binaries away
  # in the middle of the study.
  target=$(cd "$root" && cargo metadata --format-version 1 --no-deps | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')
  cp "$target/release/opcua-sim" "$target/release/opcua-bench-client" "$tools/bin/"
fi
"$root/clients/setup.sh" "$tools"

{
  echo "date: $(date -u +%Y-%m-%dT%H:%MZ)"
  echo "commit: $(git -C "$root" rev-parse --short HEAD)$(git -C "$root" diff --quiet HEAD -- clients sim || echo ' + uncommitted changes')"
  echo "cpu: $(lscpu | sed -n 's/^Model name: *//p'), $(nproc) logical CPUs"
  echo "kernel: $(uname -r)"
  echo "governor: $(cat /sys/devices/system/cpu/cpu0/cpufreq/scaling_governor 2>/dev/null || echo unknown)"
  echo "memory: $(free -m | awk '/^Mem:/ {print $2 " MiB"}')"
  echo "rustc: $(rustc -V)"
  echo "systemd: $(systemd-run --version | head -1)"
  echo "python (harness): $(python3 -V)"
  echo "client: async-opcua 0.18.0 (opcua-bench-client, release build, counting allocator)"
  sed 's/^/client: /' "$tools/versions.txt"
  echo "limits: CPUQuota=${CPU_QUOTA}% MemoryMax=${MEMORY_MAX} MemorySwapMax=0 (measured process only)"
  echo "runs: REPEATS=$REPEATS WARMUP=${WARMUP:-20} WINDOW=${WINDOW:-60}"
} > "$out/env.txt"
cat "$out/env.txt"

run() {  # run <label> <client> <tags> <rate> <pct> <memory max>
  python3 -I "$here/bench.py" --client "$2" --tools "$tools" --tags "$3" --rate-ms "$4" --change-pct "$5" \
    --warmup "${WARMUP:-20}" --window "${WINDOW:-60}" --cpu-quota "$CPU_QUOTA" --memory-max "$6" \
    --label "$1" --out "$out/results.jsonl" \
    || echo "{\"label\": \"$1\", \"client\": \"$2\", \"tags\": $3, \"rate_ms\": $4, \"change_pct\": $5, \"memory_max\": \"$6\", \"error\": \"bench.py failed\"}" >> "$out/results.jsonl"
}

for rep in $(seq 1 "$REPEATS"); do
  for cell in $CELLS; do
    IFS=: read -r tags rate pct <<< "$cell"
    for client in $CLIENTS; do
      echo "== rep $rep/$REPEATS  $client  $tags tags  $rate ms  $pct %" >&2
      run "$client" "$client" "$tags" "$rate" "$pct" "$MEMORY_MAX"
    done
  done
done

# A small device's memory budget as a hard limit: 10,000 tags, 1 s, 10 % under MemoryMax=64M.
if [[ -z ${SKIP_MEMCAP:-} ]]; then
  for rep in $(seq 1 "$MEMCAP_REPEATS"); do
    for client in $CLIENTS; do
      echo "== rep $rep/$MEMCAP_REPEATS  $client  MemoryMax=64M" >&2
      run "$client-64M" "$client" 10000 1000 10 64M
    done
  done
fi

python3 -I "$here/report.py" "$out/results.jsonl" --env "$out/env.txt" --charts "$out" > "$out/tables.md"
echo "tables: $out/tables.md" >&2
