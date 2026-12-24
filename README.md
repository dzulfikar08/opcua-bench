# opcua-bench

How much CPU, memory and latency an OPC UA client spends per value it
receives through a subscription, for nine clients in six languages (plus
Telegraf at two buffer settings and the OPC UA session of Voltrus Tools before
and after it moved to the Voltrus ingest path), all
against the same server, with the same subscription settings, under the same
1-core and memory limits.

In short, at 10,000 tags with 1,000 value changes a second (median user-space
instructions per change, and resident memory):

| Client | Instructions per change | Memory, MiB |
|---|---|---|
| open62541 (C) | 890 | 5 |
| async-opcua, plain callback (Rust) | 2,301 | 17 |
| gopcua (Go) | 10,359 | 19 |
| Eclipse Milo (Java) | 16,848 | 138 |
| node-opcua (Node.js) | 19,157 | 128 |
| asyncua (Python) | 142,805 | 69 |

At that rate every client kept up and used under 5 % of one core, so the
difference matters most at high rates or on small devices. The order also
changes with the load: at 100,000 changes a second Milo needs only 1,569. See
[Results](#results) and [Caveats](#caveats).

I also write Voltrus SCADA and Voltrus Tools, two of the programs measured
here. The raw results and everything needed to repeat the runs are in this
repository; corrections to any client are welcome.

| Client | Language | Version | Style |
|---|---|---|---|
| `voltrus` | Rust | async-opcua 0.18.0 | The ingest path of [Voltrus SCADA](https://github.com/VoltrusID/voltrus-scada), extracted into a standalone client (`clients/rust`, `--mode ingest`): each publish response filed into a per-tag feed, then merged into a latest-value table |
| `async-opcua` | Rust | async-opcua 0.18.0 | The library's documented `DataChangeCallback`, one call per value (`clients/rust`, `--mode plain`) |
| `gopcua` | Go | gopcua v0.9.1, Go 1.27.4 | `Subscribe` + `Monitor`, notifications on a channel (`clients/go`) |
| `telegraf` | Go | Telegraf 1.40.4 (gopcua v0.9.1) | `inputs.opcua_listener`, every value written to stdout as line protocol (`outputs.file`) |
| `telegraf-discard` | Go | Telegraf 1.40.4 | The same input, every value to `outputs.discard` (no serialisation; no latency figure) |
| `telegraf-defbuf`, `telegraf-discard-defbuf` | Go | Telegraf 1.40.4 | The two above with Telegraf's default `metric_buffer_limit` (10,000) instead of 5,000,000 |
| `open62541` | C | open62541 1.4.22 | One data change callback per item, `UA_Client_run_iterate` on one thread (`clients/open62541`) |
| `milo` | Java | Eclipse Milo 1.1.8, Temurin 21 | `OpcUaSubscription` with a `DataValueListener` per item (`clients/milo`) |
| `asyncua` | Python | asyncua 2.1.0 | `subscribe_data_change` with a handler (`clients/python`) |
| `node-opcua` | Node.js | node-opcua-client 2.160.0 | `ClientSubscription.monitorItems` groups (`clients/node`) |
| `voltrus-tools` | Rust | async-opcua 0.18.0 | The OPC UA client session of Voltrus Tools (`vt-engine` from voltrus-explorers, with the batched feed of the Voltrus ingest path in `mt-opcua`), driven through the engine's command/event API the way the app drives it (`clients/tools`) |
| `voltrus-tools-before` | Rust | async-opcua 0.18.0 | The same session before that change: a `DataChangeCallback` per value, one channel message per value |

Every client only counts the values it receives and logs the latency of one
tag; none stores or forwards them, except `voltrus`, which keeps the latest
value of each tag in a table (as a SCADA's live cache does), `telegraf`,
which serialises every value, and `voltrus-tools`, which runs the whole Tools
session: a latest-value table, a value frame of every point for the app every
100 ms and the text of each changed point.

## What a run measures

`bench/bench.py` runs one client against `opcua-sim` (in `sim/`, built on
async-opcua's server) for one *cell*: N tags, a tick every M ms, P % of the
tags changed per tick.

1. The simulator serves N Double tags (`ns=2;s=Bench.T000000`…) and
   `Bench.SendTime`. Every tick it changes P % of the tags (a window that
   moves on, so each tag changes in turn) and then `SendTime`, which carries
   the tick's send time in Unix ms. It runs in a systemd scope of its own,
   never limited.
2. The client subscribes to `SendTime` and N − 1 data tags on one
   subscription: publishing and sampling interval = M ms, queue size 10,
   discard oldest, lifetime count 90, keep-alive count 30, at most 5,000
   notifications per publish, monitored items created in calls of at most
   1,000 (or the server's MaxMonitoredItemsPerCall). Security None, anonymous.
3. The client runs in a systemd user scope with `CPUQuota=100%` (one core)
   and `MemoryMax=512M`, `MemorySwapMax=0`, pinned with taskset to one
   physical core (both SMT threads; the simulator and the harness each get
   another one), under `bench/perfcount.py`,
   which counts its user-space instructions and CPU time (all threads) with
   `perf_event_open`, over the measured window only.
4. After a 20 s warm-up, a 60 s window opens and closes on the client's
   once-a-second counter lines.

| Field | Meaning |
|---|---|
| instr/change | User-space instructions of the client in the window ÷ changes the simulator made among the monitored tags. Hardly moves with machine load, so it is the figure to compare |
| CPU % | CPU time of the client (perf task clock) in % of one core. Depends on the machine, its clock and what else runs |
| delivered % | Values the client received ÷ changes the simulator really made in the window (from its tick count). The window edges give about ±2 % |
| sim ticks % | Ticks the simulator made in % of its nominal rate (below 100 when the machine was too busy to tick on time) |
| RSS | Resident memory at the end of the window, and of it the anonymous part (heap, stacks; the rest is mostly the executable and libraries); peak RSS over the whole run |
| latency p50/p99 | Simulator send time of `SendTime` to the client's handler, one sample per tick. See the caveat below |
| allocs/value | Heap allocations in the window ÷ values received, for the clients that can count them |

For `voltrus`, the client also checks every change tick by tick (the
simulator writes tick n to tag k as n + k·10⁻⁶): `delivered_exact_pct`,
missing, repeated and reordered changes, in `results/results.jsonl`.

## Results

A quiet rerun of `bench/study.sh` on 2026-12-08 (01:24–09:24 UTC), replacing
the first study of 2026-12-07, which ran on the same laptop without pinning
while it was busy (load average 0.4–8.5). That run is kept, unchanged, in
[results/archive/2026-12-07-busy-laptop/](results/archive/2026-12-07-busy-laptop/).

Every cell 3 times (repeat, then cell, then client, round-robin), 20 s
warm-up, 60 s window, each client limited to one core (`CPUQuota=100%`) and
`MemoryMax=512M` without swap; then each client once at 10,000 tags under
`MemoryMax=64M`. Each row is the median of the runs that completed;
*min–max* is the spread of instr/change. Raw results:
[results/results.jsonl](results/results.jsonl) (every run's load evidence is
in it), runs rejected as disturbed: [results/rejected.jsonl](results/rejected.jsonl),
environment: [results/env.txt](results/env.txt).

### Machine and method

Machine: a laptop, AMD Ryzen 5 PRO 4650U (6 cores, 12 threads, two core
complexes of 3 cores with 4 MB L3 each), 31 GB RAM, Arch Linux, kernel
7.2.11, `schedutil` governor, SMT on.

- **Pinning.** All the benchmark's processes run on the second core complex:
  the client under test on core 5 (CPUs 10, 11), the simulator on core 4
  (CPUs 8, 9), this harness and the Telegraf sink on core 3 (CPUs 6, 7).
  Other processes are not kept off these cores (that needs root); how much
  they used them is measured instead.
- **Quiet gate.** Before each run the harness waits until processes other
  than its own use less than 3 cores of CPU (5 s samples, from `/proc/stat`
  less the harness's process tree). During the window it measures the CPU
  other processes used on the whole machine, on the client's two CPUs and on
  the simulator's two CPUs. A run in which they used 3 cores or more of the
  machine, or more than 0.5 core of the client's or the simulator's CPUs, is
  rejected (`results/rejected.jsonl`) and run again after 60 s, up to 3
  tries; 50 runs were rejected, and 7 runs were kept after 3 disturbed tries,
  flagged `under_load` (listed under the load table). Each result line also
  has the 1-minute load average at both ends of the window.
- **Why not "load average below 1".** On this machine the 1-minute load
  average stays at 1–5 even with the CPU 90 % idle: Linux counts every
  runnable and uninterruptible task, and the desktop, background
  services, browsers and other jobs keep several hundred threads waking.
  A gate on it never opened. The gate above measures CPU time instead. The
  idle floor is about 1 core of other work across the machine, 0.1–0.2 core
  on each pinned pair.
- **Why not a GitHub-hosted runner.** The runner a private repository gets
  (2 vCPUs, Intel Xeon 6973P-C, Azure, kernel 7.0.0-1020-azure) does not
  expose the hardware instruction counter to the guest (`perf_event_open`
  for `PERF_COUNT_HW_INSTRUCTIONS` fails with ENOENT), so instr/change, the
  figure to compare, cannot be measured there.
- **How much load moves the numbers.** The first cell (Voltrus, 1,000 tags)
  was run 5 times while other processes used 2 to 12 cores
  ([results/calibration-busy-machine.jsonl](results/calibration-busy-machine.jsonl)): instr/change
  was 3,630–3,649 against 3,568–3,687 in the quiet runs. Instructions per
  change hardly move with load; CPU % and latency do.

```
date: 2026-12-08T01:24Z
commit: 7b27341
cpu: AMD Ryzen 5 PRO 4650U with Radeon Graphics, 12 logical CPUs
kernel: 7.2.11-arch1-1
governor: schedutil
memory: 31303 MiB
rustc: rustc 1.100.0 (0ef1bc386 2026-11-09)
systemd: systemd 262 (262.1-1-arch)
python (harness): Python 3.14.8
client: async-opcua 0.18.0 (opcua-bench-client, release build, counting allocator)
client: asyncua 2.1.0 (Python 3.14.8)
client: node-opcua-client 2.160.0 (Node.js v26.12.0)
client: Telegraf 1.40.4 (git: HEAD@c1b3d7f7)
client: gopcua v0.9.1 (go1.27.4)
client: open62541 1.4.22 (cc (GCC) 16.2.1 20260810, -O2, amalgamated, encryption off)
client: milo 1.1.8 (openjdk version "21.0.13.1" 2026-11-17 LTS)
limits: CPUQuota=100% MemoryMax=512M MemorySwapMax=0 (measured process only)
runs: REPEATS=3 WARMUP=20 WINDOW=60
client: voltrus-tools (after): vt-engine at voltrus-explorers 228449e (async-opcua 0.18.0, release build, counting allocator)
client: voltrus-tools (before): vt-engine at voltrus-explorers d72bef5 (async-opcua 0.18.0, release build, counting allocator)
smt: 1 (active)
pinning: client 10,11 sim 8,9 harness+sink 6,7
quiet gate: other processes < 3.0 cores machine-wide and <= 0.5 cores on the client's and the simulator's CPUs, before and during each window; rejected runs retried (up to 3 tries)
```

![Instructions per change](results/instr-10k.svg)

![CPU](results/cpu-10k.svg)

![Memory](results/rss-10k.svg)


#### 1,000 tags, 1,000 ms, 10 % change per tick

| Client | delivered % | sim ticks % | instr/change (median) | instr/change (min–max) | CPU % of one core | RSS MiB, end of window | of which anonymous | peak RSS MiB | latency p50 ms | latency p99 ms | runs |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Voltrus ingest path (Rust, async-opcua) | 98.3 | 101.7 | 3,629 | 3,568–3,687 | 0.1 | 13 | 3 | 13 | 507 | 908 | 3 |
| async-opcua, plain callback (Rust) | 100.0 | 100.0 | 3,135 | 3,091–3,184 | 0.1 | 13 | 3 | 13 | 510 | 1,007 | 3 |
| gopcua (Go) | 100.0 | 100.0 | 9,593 | 9,542–9,615 | 0.1 | 13 | 6 | 13 | 409 | 1,009 | 3 |
| Telegraf opcua_listener, file output | 101.7 | 98.3 | 33,154 | 32,610–33,213 | 0.8 | 175 | 48 | 175 | 545 | 1,067 | 3 |
| Telegraf opcua_listener, discard output | 100.0 | 100.0 | 32,071 | 31,998–32,082 | 0.9 | 171 | 45 | 171 | – | – | 3 |
| Telegraf opcua_listener, file output, default buffer | 100.0 | 100.0 | 50,560 | 33,245–50,736 | 0.8 | 170 | 44 | 170 | 470 | 1,048 | 3 |
| Telegraf opcua_listener, discard output, default buffer | 100.0 | 100.0 | 50,313 | 49,557–50,373 | 1.0 | 170 | 44 | 170 | – | – | 3 |
| open62541 (C) | 98.3 | 101.7 | 1,070 | 1,050–1,070 | 0.1 | 4 | 0 | 4 | 506 | 1,007 | 3 |
| Eclipse Milo (Java) | 100.0 | 99.9 | 92,031 | 85,842–94,968 | 1.1 | 127 | 104 | 132 | 509 | 1,009 | 3 |
| asyncua (Python) | 100.0 | 99.9 | 147,737 | 145,956–150,295 | 0.6 | 58 | 39 | 58 | 512 | 1,014 | 3 |
| node-opcua (Node.js) | 100.0 | 99.9 | 31,479 | 31,297–31,773 | 0.3 | 113 | 58 | 119 | 507 | 1,008 | 3 |
| Voltrus Tools engine, batched feed (Rust, async-opcua) | 100.0 | 100.0 | 10,820 | 10,780–10,940 | 0.1 | 22 | 6 | 22 | 507 | 908 | 3 |
| Voltrus Tools engine, before: callback per value (Rust, async-opcua) | created 0 of 1000 monitored items (3/3 runs) | | | | | | | | | | |

#### 10,000 tags, 1,000 ms, 10 % change per tick

| Client | delivered % | sim ticks % | instr/change (median) | instr/change (min–max) | CPU % of one core | RSS MiB, end of window | of which anonymous | peak RSS MiB | latency p50 ms | latency p99 ms | runs |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Voltrus ingest path (Rust, async-opcua) | 100.0 | 100.0 | 2,756 | 2,711–2,801 | 0.2 | 19 | 9 | 19 | 508 | 909 | 3 |
| async-opcua, plain callback (Rust) | 100.0 | 100.0 | 2,301 | 2,301–2,302 | 0.1 | 17 | 7 | 17 | 508 | 1,009 | 3 |
| gopcua (Go) | 100.0 | 100.0 | 10,359 | 10,204–10,686 | 0.5 | 19 | 12 | 20 | 510 | 1,013 | 3 |
| Telegraf opcua_listener, file output | 100.0 | 100.0 | 37,362 | 37,315–37,413 | 2.7 | 246 | 120 | 246 | 517 | 1,069 | 3 |
| Telegraf opcua_listener, discard output | 100.0 | 100.0 | 36,028 | 35,949–36,273 | 3.1 | 246 | 122 | 246 | – | – | 3 |
| Telegraf opcua_listener, file output, default buffer | 100.0 | 100.0 | 36,908 | 34,214–37,135 | 2.9 | 191 | 65 | 206 | 507 | 1,086 | 3 |
| Telegraf opcua_listener, discard output, default buffer | 100.0 | 100.0 | 35,435 | 35,003–35,695 | 3.4 | 192 | 68 | 211 | – | – | 3 |
| open62541 (C) | 98.3 | 100.0 | 890 | 887–918 | 0.1 | 5 | 2 | 5 | 506 | 1,008 | 3 |
| Eclipse Milo (Java) | 100.0 | 100.0 | 16,848 | 16,018–21,457 | 1.3 | 138 | 115 | 149 | 409 | 1,010 | 3 |
| asyncua (Python) | 98.3 | 101.5 | 142,805 | 142,347–145,077 | 4.1 | 69 | 51 | 70 | 547 | 1,069 | 3 |
| node-opcua (Node.js) | 98.3 | 99.9 | 19,157 | 18,929–19,248 | 0.7 | 128 | 73 | 129 | 410 | 1,013 | 3 |
| Voltrus Tools engine, batched feed (Rust, async-opcua) | 101.7 | 98.3 | 9,781 | 9,738–10,011 | 0.4 | 42 | 26 | 42 | 508 | 909 | 3 |
| Voltrus Tools engine, before: callback per value (Rust, async-opcua) | created 0 of 10000 monitored items (3/3 runs) | | | | | | | | | | |

#### 50,000 tags, 1,000 ms, 10 % change per tick

| Client | delivered % | sim ticks % | instr/change (median) | instr/change (min–max) | CPU % of one core | RSS MiB, end of window | of which anonymous | peak RSS MiB | latency p50 ms | latency p99 ms | runs |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Voltrus ingest path (Rust, async-opcua) | 101.7 | 98.3 | 2,697 | 2,695–2,698 | 0.7 | 43 | 33 | 43 | 512 | 913 | 3 |
| async-opcua, plain callback (Rust) | 100.0 | 100.0 | 2,244 | 2,207–2,245 | 0.6 | 33 | 22 | 36 | 512 | 1,026 | 3 |
| gopcua (Go) | 100.0 | 100.0 | 10,987 | 10,947–11,027 | 2.1 | 50 | 44 | 52 | 520 | 1,029 | 3 |
| Telegraf opcua_listener, file output | 100.0 | 100.0 | 36,133 | 35,943–36,862 | 12.0 | 359 | 233 | 405 | 596 | 1,181 | 3 |
| Telegraf opcua_listener, discard output | 101.7 | 98.3 | 37,130 | 34,349–37,230 | 11.0 | 342 | 216 | 405 | – | – | 3 |
| Telegraf opcua_listener, file output, default buffer | 100.0 | 100.0 | 36,145 | 35,794–36,438 | 11.9 | 274 | 148 | 485 | 565 | 1,092 | 3 |
| Telegraf opcua_listener, discard output, default buffer | 100.0 | 99.9 | 34,667 | 34,499–35,650 | 10.8 | 271 | 145 | 478 | – | – | 3 |
| open62541 (C) | 100.0 | 100.0 | 904 | 895–907 | 0.3 | 8 | 4 | 8 | 507 | 1,018 | 3 |
| Eclipse Milo (Java) | 100.0 | 100.0 | 5,185 | 3,559–7,040 | 1.7 | 181 | 158 | 181 | 510 | 1,025 | 3 |
| asyncua (Python) | 100.0 | 101.1 | 149,617 | 148,848–151,583 | 12.2 | 101 | 83 | 101 | 524 | 1,171 | 3 |
| node-opcua (Node.js) | 100.0 | 99.9 | 32,716 | 30,858–32,804 | 4.6 | 161 | 105 | 187 | 529 | 1,064 | 3 |
| Voltrus Tools engine, batched feed (Rust, async-opcua) | 101.7 | 100.0 | 9,670 | 9,635–9,875 | 1.6 | 134 | 118 | 134 | 478 | 915 | 3 |
| Voltrus Tools engine, before: callback per value (Rust, async-opcua) | created 0 of 50000 monitored items (3/3 runs) | | | | | | | | | | |

#### 10,000 tags, 100 ms, 100 % change per tick

| Client | delivered % | sim ticks % | instr/change (median) | instr/change (min–max) | CPU % of one core | RSS MiB, end of window | of which anonymous | peak RSS MiB | latency p50 ms | latency p99 ms | runs |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Voltrus ingest path (Rust, async-opcua) | 100.5 | 99.7 | 2,399 | 2,383–2,420 | 10.1 | 20 | 10 | 21 | 129 | 132 | 3 |
| async-opcua, plain callback (Rust) | 100.2 | 99.7 | 2,225 | 2,224–2,232 | 8.9 | 17 | 7 | 18 | 125 | 227 | 3 |
| gopcua (Go) | 101.0 | 99.0 | 10,490 | 10,471–10,514 | 39.6 | 21 | 14 | 23 | 144 | 247 | 3 |
| Telegraf opcua_listener, file output (2 of 3 runs: killed at the memory limit) | 3.2 | 100.7 | 1,709 | 1,709–1,709 | 100.5 | 509 | 505 | 513 | 9,271 | 9,925 | 1 |
| Telegraf opcua_listener, discard output | killed at the memory limit (3/3 runs) | | | | | | | | | | |
| Telegraf opcua_listener, file output, default buffer | killed at the memory limit (3/3 runs) | | | | | | | | | | |
| Telegraf opcua_listener, discard output, default buffer | 67.0 | 99.5 | 23,887 | 23,406–25,070 | 98.0 | 532 | 494 | 538 | – | – | 3 |
| open62541 (C) | 101.0 | 99.2 | 894 | 888–895 | 4.0 | 5 | 2 | 5 | 125 | 229 | 3 |
| Eclipse Milo (Java) | 100.0 | 99.8 | 1,569 | 1,497–1,571 | 7.1 | 167 | 144 | 167 | 114 | 223 | 3 |
| asyncua (Python) | 50.8 | 99.9 | 73,643 | 73,197–76,976 | 99.9 | 72 | 54 | 72 | 1,018 | 1,180 | 3 |
| node-opcua (Node.js) | 99.3 | 100.7 | 20,086 | 19,880–20,089 | 45.0 | 135 | 80 | 145 | 138 | 247 | 3 |
| Voltrus Tools engine, batched feed (Rust, async-opcua) | 98.9 | 101.0 | 6,529 | 6,435–6,536 | 24.9 | 43 | 27 | 43 | 135 | 231 | 3 |
| Voltrus Tools engine, before: callback per value (Rust, async-opcua) | created 0 of 10000 monitored items (3/3 runs) | | | | | | | | | | |

#### 200 tags, 100 ms, 100 % change per tick

| Client | delivered % | sim ticks % | instr/change (median) | instr/change (min–max) | CPU % of one core | RSS MiB, end of window | of which anonymous | peak RSS MiB | latency p50 ms | latency p99 ms | runs |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Voltrus ingest path (Rust, async-opcua) | 100.7 | 99.2 | 2,680 | 2,637–2,690 | 0.4 | 12 | 2 | 12 | 7 | 8 | 3 |
| async-opcua, plain callback (Rust) | 100.7 | 99.3 | 2,475 | 2,468–2,479 | 0.4 | 12 | 2 | 12 | 8 | 109 | 3 |
| gopcua (Go) | 100.7 | 99.3 | 7,544 | 7,544–7,563 | 1.1 | 13 | 6 | 13 | 8 | 110 | 3 |
| open62541 (C) | 100.0 | 100.1 | 877 | 875–889 | 0.2 | 4 | 0 | 4 | 7 | 107 | 3 |
| Voltrus Tools engine, batched feed (Rust, async-opcua) | 100.0 | 100.0 | 7,009 | 6,947–7,133 | 1.0 | 19 | 3 | 19 | 8 | 11 | 3 |
| Voltrus Tools engine, before: callback per value (Rust, async-opcua) | 99.7 | 100.0 | 11,277 | 11,236–11,331 | 1.9 | 20 | 3 | 20 | 9 | 109 | 3 |

#### 10,000 tags, 1,000 ms, 10 % under MemoryMax=64M

| Client | delivered % | sim ticks % | instr/change (median) | instr/change (min–max) | CPU % of one core | RSS MiB, end of window | of which anonymous | peak RSS MiB | latency p50 ms | latency p99 ms | runs |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Voltrus ingest path (Rust, async-opcua), MemoryMax=64M | 100.0 | 100.0 | 2,713 | 2,713–2,713 | 0.2 | 20 | 10 | 20 | 508 | 908 | 1 |
| async-opcua, plain callback (Rust), MemoryMax=64M | 100.0 | 100.0 | 2,301 | 2,301–2,301 | 0.2 | 17 | 7 | 17 | 508 | 1,010 | 1 |
| gopcua (Go), MemoryMax=64M | 100.0 | 100.0 | 10,208 | 10,208–10,208 | 0.6 | 19 | 12 | 20 | 510 | 1,013 | 1 |
| Telegraf opcua_listener, file output, MemoryMax=64M | killed at the memory limit (1/1 runs) | | | | | | | | | | |
| Telegraf opcua_listener, discard output, MemoryMax=64M | killed at the memory limit (1/1 runs) | | | | | | | | | | |
| Telegraf opcua_listener, file output, default buffer, MemoryMax=64M | killed at the memory limit (1/1 runs) | | | | | | | | | | |
| Telegraf opcua_listener, discard output, default buffer, MemoryMax=64M | killed at the memory limit (1/1 runs) | | | | | | | | | | |
| open62541 (C), MemoryMax=64M | 96.7 | 101.6 | 886 | 886–886 | 0.1 | 5 | 2 | 5 | 506 | 1,008 | 1 |
| Eclipse Milo (Java), MemoryMax=64M | killed at the memory limit (1/1 runs) | | | | | | | | | | |
| asyncua (Python), MemoryMax=64M | 101.7 | 98.2 | 142,993 | 142,993–142,993 | 4.5 | 69 | 51 | 70 | 548 | 1,069 | 1 |
| node-opcua (Node.js), MemoryMax=64M | killed at the memory limit (1/1 runs) | | | | | | | | | | |
| Voltrus Tools engine, batched feed (Rust, async-opcua), MemoryMax=64M | 100.0 | 100.0 | 9,694 | 9,694–9,694 | 0.4 | 45 | 28 | 45 | 508 | 910 | 1 |
| Voltrus Tools engine, before: callback per value (Rust, async-opcua), MemoryMax=64M | created 0 of 10000 monitored items (1/1 runs) | | | | | | | | | | |

#### Heap allocations per value delivered (median)

Rust clients: calls to the global allocator (counting allocator). gopcua: heap objects allocated (Go runtime metric `/gc/heap/allocs:objects`), not the same unit. Other clients: not measured.

| Cell | Voltrus ingest path (Rust, async-opcua) | async-opcua, plain callback (Rust) | Voltrus Tools engine, batched feed (Rust, async-opcua) | Voltrus Tools engine, before: callback per value (Rust, async-opcua) | gopcua (Go) |
|---|---|---|---|---|---|
| 1,000 tags, 1,000 ms, 10 % | 0.19 | 0.18 | 9.16 | – | 8.72 |
| 10,000 tags, 1,000 ms, 10 % | 0.02 | 0.02 | 8.93 | – | 7.99 |
| 50,000 tags, 1,000 ms, 10 % | 0.01 | 0.01 | 8.91 | – | 8.03 |
| 10,000 tags, 100 ms, 100 % | 0.00 | 0.00 | 5.05 | – | 8.01 |
| 200 tags, 100 ms, 100 % | 0.06 | 0.05 | 5.35 | 8.50 | 8.02 |

#### Telegraf: large buffer against the default buffer

| Cell | Output | metric_buffer_limit | delivered % | CPU % of one core | RSS MiB | peak RSS MiB | outcome |
|---|---|---|---|---|---|---|---|
| 1,000 tags, 1,000 ms, 10 %, MemoryMax=512M | file | 5,000,000 | 101.7 | 0.8 | 175 | 175 | ran |
| 1,000 tags, 1,000 ms, 10 %, MemoryMax=512M | file | default (10,000) | 100.0 | 0.8 | 170 | 170 | ran |
| 1,000 tags, 1,000 ms, 10 %, MemoryMax=512M | discard | 5,000,000 | 100.0 | 0.9 | 171 | 171 | ran |
| 1,000 tags, 1,000 ms, 10 %, MemoryMax=512M | discard | default (10,000) | 100.0 | 1.0 | 170 | 170 | ran |
| 10,000 tags, 1,000 ms, 10 %, MemoryMax=512M | file | 5,000,000 | 100.0 | 2.7 | 246 | 246 | ran |
| 10,000 tags, 1,000 ms, 10 %, MemoryMax=512M | file | default (10,000) | 100.0 | 2.9 | 191 | 206 | ran |
| 10,000 tags, 1,000 ms, 10 %, MemoryMax=512M | discard | 5,000,000 | 100.0 | 3.1 | 246 | 246 | ran |
| 10,000 tags, 1,000 ms, 10 %, MemoryMax=512M | discard | default (10,000) | 100.0 | 3.4 | 192 | 211 | ran |
| 50,000 tags, 1,000 ms, 10 %, MemoryMax=512M | file | 5,000,000 | 100.0 | 12.0 | 359 | 405 | ran |
| 50,000 tags, 1,000 ms, 10 %, MemoryMax=512M | file | default (10,000) | 100.0 | 11.9 | 274 | 485 | ran |
| 50,000 tags, 1,000 ms, 10 %, MemoryMax=512M | discard | 5,000,000 | 101.7 | 11.0 | 342 | 405 | ran |
| 50,000 tags, 1,000 ms, 10 %, MemoryMax=512M | discard | default (10,000) | 100.0 | 10.8 | 271 | 478 | ran |
| 10,000 tags, 100 ms, 100 %, MemoryMax=512M | file | 5,000,000 | 3.2 | 100.5 | 509 | 513 | killed at the memory limit (2/3 runs) |
| 10,000 tags, 100 ms, 100 %, MemoryMax=512M | file | default (10,000) | – | – | – | – | killed at the memory limit (3/3 runs) |
| 10,000 tags, 100 ms, 100 %, MemoryMax=512M | discard | 5,000,000 | – | – | – | – | killed at the memory limit (3/3 runs) |
| 10,000 tags, 100 ms, 100 %, MemoryMax=512M | discard | default (10,000) | 67.0 | 98.0 | 532 | 538 | ran |
| 10,000 tags, 1,000 ms, 10 %, MemoryMax=64M | file | 5,000,000 | – | – | – | – | killed at the memory limit (1/1 runs) |
| 10,000 tags, 1,000 ms, 10 %, MemoryMax=64M | file | default (10,000) | – | – | – | – | killed at the memory limit (1/1 runs) |
| 10,000 tags, 1,000 ms, 10 %, MemoryMax=64M | discard | 5,000,000 | – | – | – | – | killed at the memory limit (1/1 runs) |
| 10,000 tags, 1,000 ms, 10 %, MemoryMax=64M | discard | default (10,000) | – | – | – | – | killed at the memory limit (1/1 runs) |

#### Load during the runs (median / max over all runs)

| Runs | load average, start of window | load average, end of window | end, less our own processes | other processes on the client's CPUs, cores | on the simulator's CPUs, cores | on the whole machine, cores |
|---|---|---|---|---|---|---|
| 160 | 2.01 / 14.69 | 1.90 / 18.97 | 1.81 / 18.94 | 0.18 / 1.99 | 0.19 / 1.97 | 1.16 / 11.93 |

7 run(s) kept after every retry was disturbed: asyncua 1000/1000/10 (other processes used 7.51 cores during the window; other processes used 1.23 cores of the client CPUs; other processes used 1.27 cores of the sim CPUs); node-opcua 1000/1000/10 (other processes used 4.27 cores during the window; other processes used 0.71 cores of the client CPUs; other processes used 0.71 cores of the sim CPUs); node-opcua 1000/1000/10 (other processes used 7.52 cores during the window; other processes used 1.28 cores of the client CPUs; other processes used 1.29 cores of the sim CPUs); voltrus-tools 10000/1000/10 (other processes used 7.15 cores during the window; other processes used 1.20 cores of the client CPUs; other processes used 1.23 cores of the sim CPUs); async-opcua 50000/1000/10 (other processes used 11.93 cores during the window; other processes used 1.99 cores of the client CPUs; other processes used 1.97 cores of the sim CPUs); telegraf 50000/1000/10 (other processes used 9.34 cores during the window; other processes used 1.46 cores of the client CPUs; other processes used 1.56 cores of the sim CPUs); milo 50000/1000/10 (other processes used 6.03 cores during the window; other processes used 0.99 cores of the client CPUs; other processes used 0.97 cores of the sim CPUs)


### What the data shows

- **The quiet rerun confirms the first study.** Every client's
  instructions per change is within a few % of the busy-laptop run (for
  example Voltrus 3,629 / 2,756 / 2,697 / 2,399 against 3,615 / 2,798 /
  2,698 / 2,363), so the ranking and the ratios stand. Milo moved more
  (82,000 → 92,000 at 1,000 tags, 2,800 → 5,200 at 50,000), as its fixed
  background work does.
- **Instructions per change.** open62541 needs the fewest in every cell
  (about 880–1,070). The two async-opcua clients come next (2,200–3,600); the
  Voltrus ingest path costs 8–20 % more than async-opcua's plain callback,
  which is the per-tag feed and the latest-value table. gopcua needs about
  7,500–11,000; Telegraf, built on the same gopcua version, 32,000–38,000
  at its large buffer. node-opcua needs 19,000–33,000 and asyncua
  73,600–150,000. Milo falls from about 92,000 at 100 changes/s to 1,600 at
  100,000 changes/s (fixed background work dominates at low rates).
- **At 100,000 changes/s on one core** every client except asyncua and
  Telegraf kept up. asyncua used the whole core and delivered 51 %. Of the
  Telegraf rows only the discard output at the default buffer survived (67 %
  delivered, the core saturated); the others were killed at 512 MiB (see
  Telegraf below).
- **Memory.** open62541 stays at 4–8 MiB resident, the Rust ingest clients at
  12–43 MiB, gopcua at 13–52 MiB, Voltrus Tools at 19–134 MiB (its value
  frames and texts). asyncua uses 58–101 MiB, node-opcua 113–161, Milo
  127–181, Telegraf 171–359 at its large buffer.
- **Under `MemoryMax=64M`** the Rust clients (Voltrus Tools included),
  gopcua, open62541 and asyncua ran; Telegraf (all four variants), Milo and
  node-opcua were killed at the limit with their default settings.
- **Latency** at 100 ms (p50): 114–144 ms for every client that kept up
  (the phase effect, see the caveats, dominates); asyncua over 1 s.

### Telegraf at its default buffer

Telegraf keeps metrics that its outputs have not written yet in a buffer per
output, `metric_buffer_limit` metrics long (default 10,000). When the buffer
is full it drops the oldest metrics and logs it; when the limit is large it
grows instead. The first study set 5,000,000 so that no value would be lost
silently. Both are now measured:

- **When Telegraf keeps up** (up to 5,000 changes/s here: 1,000 to 50,000
  tags at 1 s) the buffer never fills, both settings deliver 100 %, and the
  cost per change is the same (34,000–37,000 instructions). Resident memory
  is lower at the default (191 against 246 MiB at 10,000 tags, 271–274
  against 342–359 MiB at 50,000), but peak memory is not (478–485 MiB at
  50,000 tags with either). At 1,000 tags and 100 changes/s the default
  buffer measured 50,000 instructions per change against 32,000–33,000, in
  5 of 6 runs; at that rate fixed background work dominates.
- **When it cannot keep up** (100,000 changes/s on one core) the buffer
  setting decides between losing values and losing the process, and with
  file output it loses the process either way: at the default buffer the
  file output was killed at 512 MiB in 3 of 3 runs (at 5,000,000, 2 of 3; the
  third delivered 3 %). The input side queues values ahead of the output
  buffer, so a small buffer does not cap memory. With the discard output the
  default buffer kept Telegraf alive in all 3 runs, at 98 % of the core,
  delivering 67 % of the values and dropping a third; with the 5,000,000
  buffer it was killed in 3 of 3.
- **At `MemoryMax=64M`** (10,000 tags, 1 s) every Telegraf variant was killed
  at the limit: its resident memory before any value arrives is already
  about 170 MiB.

In short: the default buffer trades lost values for bounded output memory;
it does not make Telegraf fit 64 MiB or keep up at 100,000 changes/s on one
core.

### Voltrus Tools before and after the batched feed

`voltrus-tools-before` is the Voltrus Tools OPC UA session at voltrus-explorers
`d72bef5`; `voltrus-tools` is the same session after it moved to the batched
feed. It was measured at the unpublished commit `228449e`; the work was then
merged as [`7e38fc2`](https://github.com/VoltrusID/voltrus-explorers/commit/7e38fc2)
(#142), which is the one to check out to repeat it.
Both include everything the engine does for the app: the latest-value
table, a frame with every point's value every 100 ms, and the text of each
changed point.

- **Before, it cannot monitor 1,000 tags at all.** It describes the
  variables with one Read of 4 attributes per node, and async-opcua decodes
  arrays of at most 1,000 elements by default; above 250 nodes the response
  is refused and no item is created. It also asked for unlimited
  notifications per publish and created every monitored item in one call.
  The extra cell of 200 tags at 100 ms (2,000 changes/s) is there to compare
  the two.
- **After**: reads, browses and item creation go in calls of at most 1,000
  (or the server's MaxMonitoredItemsPerCall), publish responses carry at
  most 5,000 values and the client decodes arrays that long. It ran every
  cell, including 50,000 tags and 100,000 changes/s (99 % delivered at a
  quarter of a core).
- **At 200 tags, 2,000 changes/s**: 7,009 instructions per change against
  11,277 (−38 %), 1.0 % of a core against 1.9 %, 5.4 allocations per value
  against 8.5, latency p99 11 ms against 109 ms.
- **What is left** is the engine's work for the app, not ingest: the batched
  path itself costs what the Voltrus row costs (2,400–3,600), and Tools
  spends another 4,000–7,000 instructions and 5–9 allocations per change
  building the 100 ms frame of every point and the text of changed points.
  At low change rates the full frame dominates (10,820 at 1,000 tags,
  100 changes/s).

## Caveats

- **Telegraf's buffer.** The rows named "default buffer" use Telegraf's
  default `metric_buffer_limit`; the others 5,000,000, so that values are not
  dropped silently. See "Telegraf at its default buffer".
- **One machine, one server.** All numbers come from one laptop CPU and one
  server implementation (async-opcua's). Another server may batch
  notifications differently, and that changes every client's cost per value.
- **Latency at 1 s is mostly phase.** The simulator's tick and the
  subscription's publishing timer have the same period but an arbitrary
  phase, fixed for a run. At 1,000 ms, latency is mostly the time from the
  tick to the server's next publish (anywhere from 0 to 1,000 ms) and says
  little about the client; it varies between runs of the same client. At
  100 ms the same effect is at most 100 ms. Compare clients on latency only
  at 100 ms, and even there with care.
- **The machine was shared.** The cores the benchmark used were not
  reserved: other processes used a median 0.18 core of the client's two CPUs
  during a window (max 1.99 in runs kept after 3 disturbed tries), and a
  median 1.2 cores of the machine. Every result line has these figures.
  Instructions per change hardly move with that load; CPU % and latency
  move with it.
- **What a client does with a value differs.** `voltrus` stores each value
  in a table keyed by tag name and `telegraf` serialises it; the other clients
  only count. A real application adds its own work on top.
- **Timestamps.** asyncua and Milo's high-level subscription API ask for
  source and server timestamps (8 bytes more per value to decode); the other
  clients ask for source timestamps only.
- **Allocation counts are not comparable across languages.** The Rust
  client counts calls to its global allocator (a counting allocator, which
  costs one atomic add per allocation); gopcua reports the Go runtime's heap
  objects (`/gc/heap/allocs:objects`), which batches small objects. The
  other clients are not counted.
- **The JIT and garbage collectors are in the numbers.** Milo and node-opcua
  run with their default JVM and V8 settings; 20 s of warm-up is short for
  a JIT. Go and Java size their runtimes to the CPU limit.
- **open62541 1.5.x is not measured.** open62541 1.5 checks that the
  ActivateSession response carries a server nonce of at least 32 bytes, and
  async-opcua 0.18's server sends an empty one under SecurityPolicy None, so
  1.5.10 cannot open a session with this simulator. 1.4.22, released the same
  day, is measured instead.
- **Four runs were redone (first study only).** In the 2026-12-07 study, two gopcua and two open62541 runs
  at 50,000 tags failed to connect: the harness started the client as soon as
  the simulator logged its namespace, before it listened, and these two
  clients do not retry their first connect. bench.py now waits for the port;
  the four runs were run again with it and the failed lines are kept in
  [results/archive/2026-12-07-busy-laptop/harness-failures.jsonl](results/archive/2026-12-07-busy-laptop/harness-failures.jsonl).
- **Python asyncua and node-opcua** are measured as plain library users
  would write them; neither was tuned.

## Reproduce

Linux with systemd (a user session with the cpu and memory controllers
delegated, the default on most distributions), `kernel.perf_event_paranoid`
at 2 or lower (no root), Rust, Python 3 with venv, Node.js and npm, a C
compiler, cmake and make. Go, a JDK and Maven are downloaded by
`clients/setup.sh` into `tools/`, pinned and checked against their checksums;
nothing is installed globally.

```bash
cargo build --release --features opcua-bench-client/alloc-count
clients/setup.sh                       # every other client, into tools/
clients/setup-tools.sh <voltrus-explorers checkout> [<checkout, before>]   # the Voltrus Tools clients
CLIENT_CPUS=10,11 SIM_CPUS=8,9 AUX_CPUS=6,7 MAX_FOREIGN=3.0 MAX_FOREIGN_PINNED=0.5 \
  QUIET_WAIT=600 RETRIES=3 RETRY_PAUSE=60 bench/study.sh   # the whole study as run on 2026-12-08: results/
```

The study took 8 hours on a shared machine (about 4.5 without retries).
Pick CPU lists that put each process on its own physical core (`lscpu -e`);
without the pinning and gate variables the study runs as the first one did.
`clients/setup-tools.sh` needs a voltrus-explorers checkout (public, GPL);
without it, leave `voltrus-tools` and `voltrus-tools-before` out of `CLIENTS`
and `EXTRA_CLIENTS`.

`study.sh` copies the two Rust binaries into `tools/bin`, runs every cell for
every client (`REPEATS`, default 3, round-robin), then each client once at
10,000 tags under `MemoryMax=64M`, and writes `results/tables.md` and the
charts. Settings are environment variables listed in its header (`CELLS`,
`CLIENTS`, `EXTRA_CELLS`, `EXTRA_CLIENTS`, `CPU_QUOTA`, `MEMORY_MAX`,
`WARMUP`, `WINDOW`, `SKIP_BUILD`, the pinning and quiet-gate settings…).

One run:

```bash
bench/bench.py --client gopcua --tags 10000 --rate-ms 1000 --change-pct 10 \
    --cpu-quota 100 --memory-max 512M --out results.jsonl
bench/report.py results.jsonl          # median tables
bench/table.py results.jsonl           # one row per run
```

## Layout

| Path | |
|---|---|
| `sim/` | `opcua-sim`, the server |
| `clients/rust/` | async-opcua client: `--mode ingest` (Voltrus ingest path) and `--mode plain` |
| `clients/go/`, `clients/open62541/`, `clients/milo/`, `clients/python/`, `clients/node/` | The other clients |
| `clients/telegraf_sink.py` | Reads Telegraf's output (outside the measured process) and prints the lines bench.py reads |
| `clients/tools/`, `clients/setup-tools.sh` | The Voltrus Tools client, built against a voltrus-explorers checkout (GPL-3.0-or-later, not in the workspace) |
| `clients/setup.sh` | Installs the clients, pinned |
| `bench/` | `bench.py` (one run), `perfcount.py`, `study.sh`, `report.py`, `table.py` |
| `results/` | The study's raw results (`results.jsonl`, `rejected.jsonl`), environment (`env.txt`), tables and charts; `results/archive/` the earlier runs |

## Licence

MIT OR Apache-2.0, at your option ([LICENSE-MIT](LICENSE-MIT),
[LICENSE-APACHE](LICENSE-APACHE)). The clients link their libraries under
those libraries' own licences (async-opcua MPL-2.0, gopcua MIT, open62541
MPL-2.0, Eclipse Milo EPL-2.0, asyncua LGPL-3.0, node-opcua MIT, Telegraf
MIT); none of their code is in this repository. `clients/tools` is
GPL-3.0-or-later, as the voltrus-explorers crates it builds on.
