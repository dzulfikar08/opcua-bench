# opcua-bench

How much CPU, memory and latency an OPC UA client spends per value it
receives through a subscription, for nine clients in six languages, all
against the same server, with the same subscription settings, under the same
1-core and memory limits.

| Client | Language | Version | Style |
|---|---|---|---|
| `voltrus` | Rust | async-opcua 0.18.0 | The ingest path of [Voltrus SCADA](https://github.com/VoltrusID/voltrus-scada), extracted into a standalone client (`clients/rust`, `--mode ingest`): each publish response filed into a per-tag feed, then merged into a latest-value table |
| `async-opcua` | Rust | async-opcua 0.18.0 | The library's documented `DataChangeCallback`, one call per value (`clients/rust`, `--mode plain`) |
| `gopcua` | Go | gopcua v0.9.1, Go 1.27.4 | `Subscribe` + `Monitor`, notifications on a channel (`clients/go`) |
| `telegraf` | Go | Telegraf 1.40.4 (gopcua v0.9.1) | `inputs.opcua_listener`, every value written to stdout as line protocol (`outputs.file`) |
| `telegraf-discard` | Go | Telegraf 1.40.4 | The same input, every value to `outputs.discard` (no serialisation; no latency figure) |
| `open62541` | C | open62541 1.4.22 | One data change callback per item, `UA_Client_run_iterate` on one thread (`clients/open62541`) |
| `milo` | Java | Eclipse Milo 1.1.8, Temurin 21 | `OpcUaSubscription` with a `DataValueListener` per item (`clients/milo`) |
| `asyncua` | Python | asyncua 2.1.0 | `subscribe_data_change` with a handler (`clients/python`) |
| `node-opcua` | Node.js | node-opcua-client 2.160.0 | `ClientSubscription.monitorItems` groups (`clients/node`) |

Every client only counts the values it receives and logs the latency of one
tag; none stores or forwards them, except `voltrus`, which keeps the latest
value of each tag in a table (as a SCADA's live cache does), and `telegraf`,
which serialises every value.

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
   and `MemoryMax=512M`, `MemorySwapMax=0`, under `bench/perfcount.py`,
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

Fresh run of `bench/study.sh` on 2026-12-07/08: every cell 3 times (repeat,
then cell, then client, round-robin), 20 s warm-up, 60 s window, each client
limited to one core (`CPUQuota=100%`) and `MemoryMax=512M` without swap; then
each client once at 10,000 tags under `MemoryMax=64M`. Each row is the median
of the runs that completed; *min–max* is the spread of instr/change. Raw
results: [results/results.jsonl](results/results.jsonl), environment:
[results/env.txt](results/env.txt).

Machine: a laptop, AMD Ryzen 5 PRO 4650U (6 cores, 12 threads), 31 GB RAM,
Arch Linux, kernel 7.2.11, `schedutil` governor, not idle (1-minute load
average 0.4–8.5 across the runs, median 1.3).

```
date: 2026-12-07T15:50Z
commit: 3859899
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
```

![Instructions per change](results/instr-10k.svg)

![CPU](results/cpu-10k.svg)

![Memory](results/rss-10k.svg)

#### 1,000 tags, 1,000 ms, 10 % change per tick

| Client | delivered % | sim ticks % | instr/change (median) | instr/change (min–max) | CPU % of one core | RSS MiB, end of window | of which anonymous | peak RSS MiB | latency p50 ms | latency p99 ms | runs |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Voltrus ingest path (Rust, async-opcua) | 98.3 | 100.0 | 3,615 | 3,563–3,621 | 0.1 | 13 | 3 | 13 | 506 | 908 | 3 |
| async-opcua, plain callback (Rust) | 100.0 | 100.0 | 3,122 | 3,118–3,167 | 0.1 | 13 | 3 | 13 | 506 | 1,007 | 3 |
| gopcua (Go) | 98.3 | 101.7 | 9,588 | 9,573–9,623 | 0.1 | 13 | 6 | 13 | 507 | 1,007 | 3 |
| Telegraf opcua_listener, file output | 100.0 | 100.0 | 33,140 | 32,780–33,246 | 0.8 | 173 | 47 | 173 | 551 | 1,063 | 3 |
| Telegraf opcua_listener, discard output | 98.3 | 101.7 | 32,238 | 32,091–32,239 | 0.7 | 172 | 46 | 172 | – | – | 3 |
| open62541 (C) | 100.0 | 100.0 | 1,072 | 1,067–1,073 | 0.1 | 4 | 0 | 4 | 506 | 1,006 | 3 |
| Eclipse Milo (Java) | 100.0 | 100.0 | 81,974 | 79,856–83,546 | 0.9 | 131 | 109 | 134 | 409 | 1,008 | 3 |
| asyncua (Python) | 100.0 | 99.9 | 148,492 | 148,178–150,820 | 0.6 | 57 | 39 | 57 | 522 | 1,015 | 3 |
| node-opcua (Node.js) | 101.7 | 100.0 | 30,980 | 30,874–31,855 | 0.2 | 111 | 56 | 116 | 508 | 1,008 | 3 |

#### 10,000 tags, 1,000 ms, 10 % change per tick

| Client | delivered % | sim ticks % | instr/change (median) | instr/change (min–max) | CPU % of one core | RSS MiB, end of window | of which anonymous | peak RSS MiB | latency p50 ms | latency p99 ms | runs |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Voltrus ingest path (Rust, async-opcua) | 101.7 | 100.0 | 2,798 | 2,797–2,799 | 0.2 | 19 | 9 | 19 | 508 | 909 | 3 |
| async-opcua, plain callback (Rust) | 100.0 | 100.0 | 2,300 | 2,299–2,338 | 0.1 | 17 | 7 | 17 | 508 | 1,009 | 3 |
| gopcua (Go) | 100.0 | 100.0 | 10,765 | 10,272–10,765 | 0.4 | 18 | 11 | 19 | 508 | 1,012 | 3 |
| Telegraf opcua_listener, file output | 100.0 | 100.0 | 37,382 | 37,376–37,562 | 2.5 | 259 | 133 | 259 | 575 | 1,080 | 3 |
| Telegraf opcua_listener, discard output | 101.7 | 100.0 | 36,289 | 36,202–36,462 | 2.6 | 247 | 122 | 247 | – | – | 3 |
| open62541 (C) | 98.3 | 99.9 | 889 | 888–906 | 0.1 | 5 | 2 | 5 | 407 | 1,007 | 3 |
| Eclipse Milo (Java) | 101.7 | 99.9 | 15,464 | 12,151–22,061 | 1.0 | 138 | 115 | 138 | 507 | 1,009 | 3 |
| asyncua (Python) | 101.7 | 98.2 | 142,515 | 142,417–144,431 | 3.5 | 69 | 51 | 70 | 446 | 1,059 | 3 |
| node-opcua (Node.js) | 100.0 | 100.0 | 19,119 | 19,116–23,662 | 0.7 | 122 | 68 | 122 | 408 | 1,012 | 3 |

#### 50,000 tags, 1,000 ms, 10 % change per tick

| Client | delivered % | sim ticks % | instr/change (median) | instr/change (min–max) | CPU % of one core | RSS MiB, end of window | of which anonymous | peak RSS MiB | latency p50 ms | latency p99 ms | runs |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Voltrus ingest path (Rust, async-opcua) | 101.7 | 98.3 | 2,698 | 2,696–2,698 | 0.6 | 43 | 33 | 43 | 505 | 1,008 | 3 |
| async-opcua, plain callback (Rust) | 100.0 | 100.0 | 2,244 | 2,244–2,282 | 0.5 | 32 | 22 | 36 | 510 | 1,118 | 3 |
| gopcua (Go) | 100.0 | 100.0 | 11,144 | 10,924–11,415 | 1.6 | 50 | 42 | 51 | 604 | 1,126 | 3 |
| Telegraf opcua_listener, file output | 100.0 | 100.0 | 35,840 | 33,629–36,563 | 10.8 | 361 | 233 | 404 | 549 | 1,178 | 3 |
| Telegraf opcua_listener, discard output | 103.4 | 98.3 | 37,512 | 36,827–37,579 | 10.5 | 351 | 225 | 402 | – | – | 3 |
| open62541 (C) | 101.7 | 98.3 | 913 | 902–917 | 0.2 | 8 | 4 | 8 | 508 | 1,102 | 3 |
| Eclipse Milo (Java) | 100.0 | 100.0 | 2,790 | 2,689–3,036 | 1.2 | 173 | 150 | 173 | 508 | 1,109 | 3 |
| asyncua (Python) | 98.3 | 101.1 | 149,245 | 148,513–150,353 | 11.5 | 101 | 83 | 101 | 713 | 1,289 | 3 |
| node-opcua (Node.js) | 100.0 | 99.9 | 32,725 | 30,921–33,111 | 5.4 | 158 | 103 | 167 | 519 | 1,122 | 3 |

#### 10,000 tags, 100 ms, 100 % change per tick

| Client | delivered % | sim ticks % | instr/change (median) | instr/change (min–max) | CPU % of one core | RSS MiB, end of window | of which anonymous | peak RSS MiB | latency p50 ms | latency p99 ms | runs |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Voltrus ingest path (Rust, async-opcua) | 100.0 | 100.0 | 2,363 | 2,356–2,379 | 8.9 | 21 | 10 | 21 | 30 | 44 | 3 |
| async-opcua, plain callback (Rust) | 100.2 | 99.8 | 2,228 | 2,228–2,232 | 8.3 | 17 | 7 | 17 | 32 | 134 | 3 |
| gopcua (Go) | 100.0 | 100.0 | 10,504 | 10,478–10,545 | 27.5 | 21 | 14 | 22 | 71 | 178 | 3 |
| Telegraf opcua_listener, file output | killed at the memory limit (3/3 runs) | | | | | | | | | | |
| Telegraf opcua_listener, discard output | killed at the memory limit (3/3 runs) | | | | | | | | | | |
| open62541 (C) | 100.2 | 99.8 | 892 | 890–893 | 3.1 | 5 | 2 | 5 | 31 | 138 | 3 |
| Eclipse Milo (Java) | 100.3 | 100.0 | 1,568 | 1,525–1,611 | 7.5 | 168 | 145 | 168 | 36 | 139 | 3 |
| asyncua (Python) | 53.8 | 98.9 | 77,309 | 77,214–77,685 | 99.9 | 72 | 54 | 72 | 1,112 | 1,275 | 3 |
| node-opcua (Node.js) | 100.2 | 100.0 | 20,146 | 20,142–20,407 | 57.0 | 129 | 74 | 134 | 87 | 196 | 3 |

#### 10,000 tags, 1,000 ms, 10 % under MemoryMax=64M

| Client | delivered % | sim ticks % | instr/change (median) | instr/change (min–max) | CPU % of one core | RSS MiB, end of window | of which anonymous | peak RSS MiB | latency p50 ms | latency p99 ms | runs |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Voltrus ingest path (Rust, async-opcua), MemoryMax=64M | 101.7 | 98.3 | 2,757 | 2,757–2,757 | 0.2 | 19 | 9 | 19 | 507 | 908 | 1 |
| async-opcua, plain callback (Rust), MemoryMax=64M | 98.3 | 101.7 | 2,300 | 2,300–2,300 | 0.1 | 17 | 7 | 17 | 508 | 1,011 | 1 |
| gopcua (Go), MemoryMax=64M | 101.7 | 100.0 | 10,811 | 10,811–10,811 | 0.4 | 18 | 11 | 18 | 515 | 1,018 | 1 |
| Telegraf opcua_listener, file output, MemoryMax=64M | killed at the memory limit (1/1 runs) | | | | | | | | | | |
| Telegraf opcua_listener, discard output, MemoryMax=64M | killed at the memory limit (1/1 runs) | | | | | | | | | | |
| open62541 (C), MemoryMax=64M | 98.3 | 99.9 | 889 | 889–889 | 0.1 | 5 | 2 | 5 | 506 | 1,007 | 1 |
| Eclipse Milo (Java), MemoryMax=64M | killed at the memory limit (1/1 runs) | | | | | | | | | | |
| asyncua (Python), MemoryMax=64M | 96.7 | 103.2 | 142,838 | 142,838–142,838 | 4.0 | 69 | 51 | 69 | 521 | 1,067 | 1 |
| node-opcua (Node.js), MemoryMax=64M | killed at the memory limit (1/1 runs) | | | | | | | | | | |

#### Heap allocations per value delivered (median)

Rust clients: calls to the global allocator (counting allocator). gopcua: heap objects allocated (Go runtime metric `/gc/heap/allocs:objects`), not the same unit. Other clients: not measured.

| Cell | Voltrus ingest path (Rust, async-opcua) | async-opcua, plain callback (Rust) | gopcua (Go) |
|---|---|---|---|
| 1,000 tags, 1,000 ms, 10 % | 0.19 | 0.18 | 8.69 |
| 10,000 tags, 1,000 ms, 10 % | 0.02 | 0.02 | 8.00 |
| 50,000 tags, 1,000 ms, 10 % | 0.01 | 0.01 | 8.03 |
| 10,000 tags, 100 ms, 100 % | 0.00 | 0.00 | 8.01 |

### What the data shows

- **Instructions per change.** open62541 needs the fewest in every cell
  (about 900–1,100). The two async-opcua clients come next (2,200–3,600);
  the Voltrus ingest path costs 6–22 % more than async-opcua's plain
  callback, which is the per-tag feed and the latest-value table. gopcua
  needs about 10,000–11,000, Telegraf, built on the same gopcua version,
  33,000–38,000 whether it serialises values or discards them. node-opcua
  needs 19,000–33,000 and asyncua 77,000–149,000.
- **Milo's cost per change falls with the rate**: about 82,000 at 100
  changes/s, 1,600 at 100,000 changes/s. At low rates fixed background
  work (timers, JIT, garbage collection, most likely) dominates; at 100,000 changes/s it is the second lowest.
- **At 100,000 changes/s on one core**,
  every client except asyncua and Telegraf kept up (delivered 100 %).
  asyncua used the whole core and delivered 54 % of the changes; both
  Telegraf rows were killed at the 512 MiB limit in all three
  runs (see the caveats).
- **Memory**: open62541 stays at 4–8 MiB resident, the Rust clients at
  13–43 MiB and gopcua at 13–50 MiB. asyncua uses 57–101 MiB, node-opcua
  111–158, Milo 131–173 and Telegraf 172–361 (default runtime settings, no
  heap tuning).
- **Under `MemoryMax=64M`** (10,000 tags, 1 s) the two Rust clients, gopcua,
  open62541 and asyncua ran normally; Telegraf, Milo and node-opcua were
  killed at the limit with their default settings.
- **Allocations**: both Rust clients make well under one heap allocation per
  value once running (0.00–0.19, most of it start-up and timers spread over
  few values at low rates); gopcua allocates about 8 heap objects per value.
- **Latency** at 100 ms (p50): 29–39 ms for the Rust clients, open62541 and
  Milo, 59–77 ms for gopcua, 66–91 ms for node-opcua, over 1 s for asyncua
  (saturated). p99 is 133–204 ms for every other client that kept up;
  `voltrus` had 40, 44 and 126 ms in its three runs. With the phase effect
  below, that difference is not established.

Not measured here: security modes other than None, more than one
subscription or session, reconnects, servers other than async-opcua's, and
machines other than this laptop.

## Caveats

- **Telegraf's buffer.** The harness sets `metric_buffer_limit` to
  5,000,000 so that no value is dropped silently. When the output falls
  behind, the buffer grows; at 100,000 changes/s on one core it grew past
  512 MiB. With Telegraf's default (10,000) it would drop values instead of
  growing; that setting was not measured.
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
- **The machine was not idle.** Other jobs (builds, other services) ran
  during the study. Runs go round-robin so load hits every client about
  equally, and the load average is in every result line, but CPU % and
  latency move with load. Instructions per change hardly do.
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
- **Four runs were redone.** In the study, two gopcua and two open62541 runs
  at 50,000 tags failed to connect: the harness started the client as soon as
  the simulator logged its namespace, before it listened, and these two
  clients do not retry their first connect. bench.py now waits for the port;
  the four runs were run again with it and the failed lines are kept in
  [results/harness-failures.jsonl](results/harness-failures.jsonl).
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
bench/study.sh                         # the whole study (about 3.5 hours): results/
```

`study.sh` copies the two Rust binaries into `tools/bin`, runs every cell for
every client (`REPEATS`, default 3, round-robin), then each client once at
10,000 tags under `MemoryMax=64M`, and writes `results/tables.md` and the
charts. Settings are environment variables listed in its header (`CELLS`,
`CLIENTS`, `CPU_QUOTA`, `MEMORY_MAX`, `WARMUP`, `WINDOW`, `SKIP_BUILD`…).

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
| `clients/setup.sh` | Installs the clients, pinned |
| `bench/` | `bench.py` (one run), `perfcount.py`, `study.sh`, `report.py`, `table.py` |
| `results/` | The study's raw results (`results.jsonl`), environment (`env.txt`), tables and charts |

## Licence

MIT OR Apache-2.0, at your option ([LICENSE-MIT](LICENSE-MIT),
[LICENSE-APACHE](LICENSE-APACHE)). The clients link their libraries under
those libraries' own licences (async-opcua MPL-2.0, gopcua MIT, open62541
MPL-2.0, Eclipse Milo EPL-2.0, asyncua LGPL-3.0, node-opcua MIT, Telegraf
MIT); none of their code is in this repository.
