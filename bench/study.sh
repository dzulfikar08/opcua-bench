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
#
# Quiet runs on a shared machine: CLIENT_CPUS, SIM_CPUS and AUX_CPUS (taskset lists, e.g. "10,11", "8,9", "6,7":
# one physical core each, both SMT threads) pin the measured client, the simulator, and this harness with the
# Telegraf sink. MAX_FOREIGN (e.g. 1.0) makes every run wait until processes other than the study's use less than
# that many cores of CPU, and reject a run during which they used more, or more than MAX_FOREIGN_PINNED (0.10)
# cores of the client's or the simulator's CPUs (bench.py --max-foreign). A rejected run goes to
# <dir>/rejected.jsonl and is retried, up to RETRIES (5) times, after RETRY_PAUSE (120 s); the last try is kept,
# flagged `under_load`.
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
CLIENTS=${CLIENTS:-"voltrus async-opcua voltrus-tools voltrus-tools-before gopcua telegraf telegraf-discard telegraf-defbuf telegraf-discard-defbuf open62541 milo asyncua node-opcua"}
# A small cell for the clients that cannot monitor more (Voltrus Tools before the batched feed reads 4 attributes
# per node in one Read, so at most 250 nodes fit its 1,000-element decode limit), with a few others to compare.
EXTRA_CELLS=${EXTRA_CELLS-"200:100:100"}
EXTRA_CLIENTS=${EXTRA_CLIENTS:-"voltrus async-opcua voltrus-tools voltrus-tools-before gopcua open62541"}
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
pin=()
[[ -n ${CLIENT_CPUS:-} ]] && pin+=(--client-cpus "$CLIENT_CPUS")
[[ -n ${SIM_CPUS:-} ]] && pin+=(--sim-cpus "$SIM_CPUS")
[[ -n ${AUX_CPUS:-} ]] && pin+=(--aux-cpus "$AUX_CPUS")
[[ -n ${MAX_FOREIGN:-} ]] && pin+=(--max-foreign "$MAX_FOREIGN" --max-foreign-pinned "${MAX_FOREIGN_PINNED:-0.10}" --quiet-wait "${QUIET_WAIT:-1800}" --rejected "$out/rejected.jsonl")
RETRIES=${RETRIES:-5}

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
  [[ -f $tools/vt-versions.txt ]] && sed 's/^/client: /' "$tools/vt-versions.txt"
  echo "smt: $(cat /sys/devices/system/cpu/smt/active 2>/dev/null || echo unknown) (active)"
  echo "pinning: client ${CLIENT_CPUS:-none} sim ${SIM_CPUS:-none} harness+sink ${AUX_CPUS:-none}"
  echo "quiet gate: ${MAX_FOREIGN:+other processes < $MAX_FOREIGN cores machine-wide and <= ${MAX_FOREIGN_PINNED:-0.10} cores on the client's and the simulator's CPUs, before and during each window; rejected runs retried (up to $RETRIES tries)}"
} > "$out/env.txt"
cat "$out/env.txt"

run() {  # run <label> <client> <tags> <rate> <pct> <memory max>
  local try code
  for try in $(seq 1 "$RETRIES"); do
    code=0
    python3 -I "$here/bench.py" --client "$2" --tools "$tools" --tags "$3" --rate-ms "$4" --change-pct "$5" \
      --warmup "${WARMUP:-20}" --window "${WINDOW:-60}" --cpu-quota "$CPU_QUOTA" --memory-max "$6" \
      --label "$1" --out "$out/results.jsonl" "${pin[@]}" || code=$?
    [[ $code -ne 3 ]] && break
    echo "   rejected (other work on the machine), try $try/$RETRIES" >&2
    # The last try's run counts, flagged, so the cell is not empty.
    if [[ $try -eq $RETRIES ]]; then
      tail -1 "$out/rejected.jsonl" | python3 -c 'import json,sys; r=json.loads(sys.stdin.read()); r["under_load"]=r.pop("rejected"); print(json.dumps(r))' >> "$out/results.jsonl"
      code=0
    else
      sleep "${RETRY_PAUSE:-120}"
    fi
  done
  if [[ $code -ne 0 ]]; then
    echo "{\"label\": \"$1\", \"client\": \"$2\", \"tags\": $3, \"rate_ms\": $4, \"change_pct\": $5, \"memory_max\": \"$6\", \"error\": \"bench.py failed\"}" >> "$out/results.jsonl"
  fi
}

for rep in $(seq 1 "$REPEATS"); do
  for cell in $CELLS; do
    IFS=: read -r tags rate pct <<< "$cell"
    for client in $CLIENTS; do
      echo "== rep $rep/$REPEATS  $client  $tags tags  $rate ms  $pct %" >&2
      run "$client" "$client" "$tags" "$rate" "$pct" "$MEMORY_MAX"
    done
  done
  for cell in $EXTRA_CELLS; do
    IFS=: read -r tags rate pct <<< "$cell"
    for client in $EXTRA_CLIENTS; do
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
