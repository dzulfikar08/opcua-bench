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

### 1,000 tags, 1,000 ms, 10 % change per tick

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

### 10,000 tags, 1,000 ms, 10 % change per tick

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

### 50,000 tags, 1,000 ms, 10 % change per tick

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

### 10,000 tags, 100 ms, 100 % change per tick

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

### 10,000 tags, 1,000 ms, 10 % under MemoryMax=64M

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

### Heap allocations per value delivered (median)

Rust clients: calls to the global allocator (counting allocator). gopcua: heap objects allocated (Go runtime metric `/gc/heap/allocs:objects`), not the same unit. Other clients: not measured.

| Cell | Voltrus ingest path (Rust, async-opcua) | async-opcua, plain callback (Rust) | gopcua (Go) |
|---|---|---|---|
| 1,000 tags, 1,000 ms, 10 % | 0.19 | 0.18 | 8.69 |
| 10,000 tags, 1,000 ms, 10 % | 0.02 | 0.02 | 8.00 |
| 50,000 tags, 1,000 ms, 10 % | 0.01 | 0.01 | 8.03 |
| 10,000 tags, 100 ms, 100 % | 0.00 | 0.00 | 8.01 |
