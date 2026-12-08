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

### 1,000 tags, 1,000 ms, 10 % change per tick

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

### 10,000 tags, 1,000 ms, 10 % change per tick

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

### 50,000 tags, 1,000 ms, 10 % change per tick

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

### 10,000 tags, 100 ms, 100 % change per tick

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

### 200 tags, 100 ms, 100 % change per tick

| Client | delivered % | sim ticks % | instr/change (median) | instr/change (min–max) | CPU % of one core | RSS MiB, end of window | of which anonymous | peak RSS MiB | latency p50 ms | latency p99 ms | runs |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Voltrus ingest path (Rust, async-opcua) | 100.7 | 99.2 | 2,680 | 2,637–2,690 | 0.4 | 12 | 2 | 12 | 7 | 8 | 3 |
| async-opcua, plain callback (Rust) | 100.7 | 99.3 | 2,475 | 2,468–2,479 | 0.4 | 12 | 2 | 12 | 8 | 109 | 3 |
| gopcua (Go) | 100.7 | 99.3 | 7,544 | 7,544–7,563 | 1.1 | 13 | 6 | 13 | 8 | 110 | 3 |
| open62541 (C) | 100.0 | 100.1 | 877 | 875–889 | 0.2 | 4 | 0 | 4 | 7 | 107 | 3 |
| Voltrus Tools engine, batched feed (Rust, async-opcua) | 100.0 | 100.0 | 7,009 | 6,947–7,133 | 1.0 | 19 | 3 | 19 | 8 | 11 | 3 |
| Voltrus Tools engine, before: callback per value (Rust, async-opcua) | 99.7 | 100.0 | 11,277 | 11,236–11,331 | 1.9 | 20 | 3 | 20 | 9 | 109 | 3 |

### 10,000 tags, 1,000 ms, 10 % under MemoryMax=64M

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

### Heap allocations per value delivered (median)

Rust clients: calls to the global allocator (counting allocator). gopcua: heap objects allocated (Go runtime metric `/gc/heap/allocs:objects`), not the same unit. Other clients: not measured.

| Cell | Voltrus ingest path (Rust, async-opcua) | async-opcua, plain callback (Rust) | Voltrus Tools engine, batched feed (Rust, async-opcua) | Voltrus Tools engine, before: callback per value (Rust, async-opcua) | gopcua (Go) |
|---|---|---|---|---|---|
| 1,000 tags, 1,000 ms, 10 % | 0.19 | 0.18 | 9.16 | – | 8.72 |
| 10,000 tags, 1,000 ms, 10 % | 0.02 | 0.02 | 8.93 | – | 7.99 |
| 50,000 tags, 1,000 ms, 10 % | 0.01 | 0.01 | 8.91 | – | 8.03 |
| 10,000 tags, 100 ms, 100 % | 0.00 | 0.00 | 5.05 | – | 8.01 |
| 200 tags, 100 ms, 100 % | 0.06 | 0.05 | 5.35 | 8.50 | 8.02 |

### Telegraf: large buffer against the default buffer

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

### Load during the runs (median / max over all runs)

| Runs | load average, start of window | load average, end of window | end, less our own processes | other processes on the client's CPUs, cores | on the simulator's CPUs, cores | on the whole machine, cores |
|---|---|---|---|---|---|---|
| 160 | 2.01 / 14.69 | 1.90 / 18.97 | 1.81 / 18.94 | 0.18 / 1.99 | 0.19 / 1.97 | 1.16 / 11.93 |

7 run(s) kept after every retry was disturbed: asyncua 1000/1000/10 (other processes used 7.51 cores during the window; other processes used 1.23 cores of the client CPUs; other processes used 1.27 cores of the sim CPUs); node-opcua 1000/1000/10 (other processes used 4.27 cores during the window; other processes used 0.71 cores of the client CPUs; other processes used 0.71 cores of the sim CPUs); node-opcua 1000/1000/10 (other processes used 7.52 cores during the window; other processes used 1.28 cores of the client CPUs; other processes used 1.29 cores of the sim CPUs); voltrus-tools 10000/1000/10 (other processes used 7.15 cores during the window; other processes used 1.20 cores of the client CPUs; other processes used 1.23 cores of the sim CPUs); async-opcua 50000/1000/10 (other processes used 11.93 cores during the window; other processes used 1.99 cores of the client CPUs; other processes used 1.97 cores of the sim CPUs); telegraf 50000/1000/10 (other processes used 9.34 cores during the window; other processes used 1.46 cores of the client CPUs; other processes used 1.56 cores of the sim CPUs); milo 50000/1000/10 (other processes used 6.03 cores during the window; other processes used 0.99 cores of the client CPUs; other processes used 0.97 cores of the sim CPUs)
