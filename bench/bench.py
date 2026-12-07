#!/usr/bin/env python3
"""OPC UA client benchmark: one simulator, one client under test, N tags on one subscription.

    bench.py --client gopcua --tags 10000 [--rate-ms 1000] [--change-pct 10] [--warmup 20] [--window 60]
             [--cpu-quota 100] [--memory-max 512M] [--max-items-per-call N] [--label NAME] [--out results.jsonl]
             [--bin target/release] [--tools tools] [--keep]

One run:
  1. starts `opcua-sim --tags N --rate-ms M --change-pct P` (Double tags `Bench.T000000`... and `Bench.SendTime`),
     in a systemd user scope of its own, never limited;
  2. starts the client (CLIENTS below) under perfcount.py (user-space instructions and CPU time over the window
     only), in a systemd user scope with --cpu-quota / --memory-max (MemorySwapMax=0). Every client subscribes to
     SendTime + N - 1 data tags with the same settings and logs "OPC-UA device bench0 created x/y monitored items",
     once a second "opcua_bench delivered=... superseded=... allocs=...", and "opcua_bench latency_ms=..." for
     every SendTime value; connect_create_s is the time from start to the "created" line;
  3. waits --warmup seconds, then measures --window seconds between two counter lines of the log: values
     delivered, allocations (clients that count them), instructions, CPU, RSS/PSS at the end, and the latency of
     SendTime (simulator send time to the client's handler) for p50/p99;
  4. for the `voltrus` client (BENCH_SEQ=1, set here), counts every change of the ticks the simulator made in the
     window by the tick it was made in, and compares each tick with what the simulator changed in it:
     delivered_exact_pct, seq_missing, seq_repeated, seq_reordered, cached_pct. delivered_pct divides two counters
     read about a second apart at each window edge and is good to about +-2 %; the per-tick count is exact.
Prints one JSON line and appends it to --out. Needs Linux, systemd (user session), kernel.perf_event_paranoid
<= 2, python3, and the clients installed by clients/setup.sh and built by cargo.
"""
import argparse
import json
import os
import re
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
CLIENTS = os.path.join(ROOT, 'clients')
# Client names: the measured process and the row it gets in the report.
CLIENT_NAMES = ['voltrus', 'async-opcua', 'gopcua', 'telegraf', 'telegraf-discard', 'open62541', 'milo', 'asyncua',
                'node-opcua']
# Before the coalescing feed the client dropped values on a full queue; after it, it counts superseded ones.
STATS = re.compile(r'opcua_bench delivered=(\d+) (?:dropped|superseded)=(\d+) allocs=(\d+)')
LATENCY = re.compile(r'opcua_bench latency_ms=(-?[\d.]+)')
SIM_TICKS = re.compile(r'bench ticks=(\d+) produced=(\d+)')
# BENCH_SEQ (voltrus client): per simulator tick, distinct changes received, those that reached the table, repeats,
# reordered.
SEQ = re.compile(r'opcua_bench seq tick=(\d+) received=(\d+) cached=(\d+) repeated=(\d+) reordered=(\d+)')
CREATED = re.compile(r'OPC-UA device (\S+) created (\d+)/(\d+) monitored items|OPC-UA device (\S+) error: (.*)')


class StopRun(Exception):
    """The run cannot be measured (the error is in the result)."""


def free_port():
    with socket.socket() as s:
        s.bind(('127.0.0.1', 0))
        return s.getsockname()[1]


def proc_sample(pid):
    """(utime + stime ticks, RSS MiB, PSS MiB, peak RSS MiB, anonymous RSS MiB, file-backed RSS MiB)."""
    with open(f'/proc/{pid}/stat') as f:
        fields = f.read().rsplit(')', 1)[1].split()
    ticks = int(fields[11]) + int(fields[12])  # utime + stime
    rss = pss = hwm = anon = file_ = 0
    with open(f'/proc/{pid}/status') as f:
        for line in f:
            if line.startswith('VmRSS:'):
                rss = int(line.split()[1])
            elif line.startswith('VmHWM:'):
                hwm = int(line.split()[1])
            elif line.startswith('RssAnon:'):
                anon = int(line.split()[1])
            elif line.startswith('RssFile:'):
                file_ = int(line.split()[1])
    with open(f'/proc/{pid}/smaps_rollup') as f:
        for line in f:
            if line.startswith('Pss:'):
                pss = int(line.split()[1])
    return ticks, rss / 1024, pss / 1024, hwm / 1024, anon / 1024, file_ / 1024


class Died(Exception):
    """The measured process ended during the run."""


def rss_mib(pid):
    try:
        with open(f'/proc/{pid}/status') as f:
            for line in f:
                if line.startswith('VmRSS:'):
                    return int(line.split()[1]) / 1024
    except FileNotFoundError:
        raise Died from None
    return 0.0


def scoped(cmd):
    """`cmd` in a systemd user scope of its own, without limits: the simulator and the Telegraf sink get the
    same CPU share as the measured process instead of competing with everything else in the caller's cgroup
    (on a busy machine a starved simulator ticks late)."""
    return ['systemd-run', '--user', '--scope', '--quiet', '--collect', '--'] + cmd


def last_ticks(log):
    """The simulator's latest tick count, from its once-a-second log line."""
    found = None
    for line in log.lines():
        m = SIM_TICKS.search(line)
        if m:
            found = int(m.group(1))
    return found


def limited(cmd, a):
    """`cmd` in a systemd user scope with the CPU and memory limits asked for. `systemd-run --scope` execs the
    command in place, so perfcount's counters (attached to the forked child before exec) still count it."""
    if not a.cpu_quota and not a.memory_max:
        return cmd
    props = []
    if a.cpu_quota:
        props += ['-p', f'CPUQuota={a.cpu_quota}%']
    if a.memory_max:
        props += ['-p', f'MemoryMax={a.memory_max}', '-p', 'MemorySwapMax=0']
    return ['systemd-run', '--user', '--scope', '--quiet', '--collect'] + props + ['--'] + cmd


def client_cmd(a, url, ns):
    """Command (and environment additions) of a client, all subscribing to send_time + tags - 1 data tags with the
    same settings."""
    common = ['--url', url, '--ns', ns, '--tags', str(a.tags), '--interval-ms', str(a.rate_ms)]
    tools = a.tools
    if a.client == 'voltrus':
        return [os.path.join(a.bin, 'opcua-bench-client'), '--mode', 'ingest'] + common, {'BENCH_SEQ': '1'}
    if a.client == 'async-opcua':
        return [os.path.join(a.bin, 'opcua-bench-client'), '--mode', 'plain'] + common, {}
    if a.client == 'gopcua':
        return [os.path.join(tools, 'bin', 'gopcua-client')] + common, {}
    if a.client == 'open62541':
        return [os.path.join(tools, 'bin', 'open62541-client')] + common, {}
    if a.client == 'milo':
        cp = os.path.join(tools, 'milo', 'classes') + ':' + os.path.join(tools, 'milo', 'lib', '*')
        return [os.path.join(tools, 'jdk', 'bin', 'java'), '-cp', cp, 'MiloClient'] + common, {}
    if a.client == 'asyncua':
        return [os.path.join(tools, 'venv', 'bin', 'python'), '-I',
                os.path.join(CLIENTS, 'python', 'asyncua_client.py')] + common, {}
    if a.client == 'node-opcua':
        return ['node', os.path.join(CLIENTS, 'node', 'nodeopcua_client.cjs')] + common, \
            {'NODE_OPCUA_DIR': os.path.join(tools, 'node')}
    raise ValueError(a.client)


def telegraf_conf(path, url, ns, tags, rate_ms, discard):
    """Telegraf configuration: opcua_listener with the same subscription settings (one group; queue size 10 and
    discard oldest are the plugin's defaults), every metric written to stdout in line protocol. Flushed every
    100 ms with a buffer that does not overflow within a run. With `discard`, every metric goes to
    outputs.discard instead (the input path without serialisation; a second output for send_time alone would
    make Telegraf copy every metric, so this variant has no latency)."""
    if discard:
        outputs = '[[outputs.discard]]'
    else:
        outputs = '''[[outputs.file]]
  files = ["stdout"]
  data_format = "influx"'''

    nodes = [f'{{name="send_time", identifier="Bench.SendTime"}}'] + \
        [f'{{name="t{k:06d}", identifier="Bench.T{k:06d}"}}' for k in range(tags - 1)]
    with open(path, 'w') as f:
        f.write(f'''[agent]
  interval = "10s"
  flush_interval = "100ms"
  flush_jitter = "0s"
  metric_batch_size = 5000
  metric_buffer_limit = 5000000
  omit_hostname = true

{outputs}

[[inputs.opcua_listener]]
  name = "bench"
  endpoint = "{url}"
  connect_timeout = "30s"
  request_timeout = "30s"
  security_policy = "None"
  security_mode = "None"
  auth_method = "Anonymous"
  subscription_interval = "{rate_ms}ms"
  timestamp = "source"

  [[inputs.opcua_listener.group]]
    name = "bench"
    namespace = "{ns}"
    identifier_type = "s"
    sampling_interval = "{rate_ms}ms"
    nodes = [
      {(",\n      ").join(nodes)}
    ]
''')


def child_pid(ppid):
    for _ in range(100):
        try:
            with open(f'/proc/{ppid}/task/{ppid}/children') as f:
                kids = f.read().split()
            if kids:
                return int(kids[0])
        except FileNotFoundError:
            pass
        time.sleep(0.05)
    raise SystemExit('the client did not start')


class Log:
    """Follows a log file; lines are handed out once, in order."""

    def __init__(self, path):
        self.path, self.pos, self.buf, self.queue = path, 0, '', []

    def lines(self):
        """Every line not handed out yet."""
        with open(self.path, errors='ignore') as f:
            f.seek(self.pos)
            chunk = f.read()
            self.pos = f.tell()
        self.buf += chunk
        *done, self.buf = self.buf.split('\n')
        out, self.queue = self.queue + done, []
        return out

    def wait_for(self, regex, timeout, on_line=None):
        """The next line matching `regex`; the lines after it stay for the next call."""
        end = time.time() + timeout
        while time.time() < end:
            lines = self.lines()
            for i, line in enumerate(lines):
                if on_line:
                    on_line(line)
                m = regex.search(line)
                if m:
                    self.queue = lines[i + 1:]
                    return m
            time.sleep(0.02)
        raise SystemExit(f'timed out waiting for {regex.pattern!r} in {self.path}')


def changes_in_tick(t, tags, change_pct):
    """Monitored data tags the simulator changed in tick t (ticks count from 1): opcua-sim changes a window of
    ceil(tags * pct / 100) tags that moves on by its length each tick; the last tag is not monitored (send_time
    takes its place)."""
    per_tick = min(tags, -(-tags * change_pct // 100))
    per_tick = int(per_tick)
    start = ((t - 1) * per_tick) % tags
    return per_tick - (1 if (tags - 1 - start) % tags < per_tick else 0)


def seq_delivery(seq, first, last, tags, change_pct):
    """Every change of ticks first..last against what the client received (BENCH_SEQ): exact, whatever the
    window edges. None when a tick's line is missing."""
    ticks = range(first, last + 1)
    if not ticks or any(t not in seq for t in ticks):
        return None
    expected = sum(changes_in_tick(t, tags, change_pct) for t in ticks)
    received = sum(seq[t][0] for t in ticks)
    return {
        'seq_ticks': len(ticks),
        'seq_expected': expected,
        'seq_received': received,
        'seq_missing': sum(max(0, changes_in_tick(t, tags, change_pct) - seq[t][0]) for t in ticks),
        'seq_extra': sum(max(0, seq[t][0] - changes_in_tick(t, tags, change_pct)) for t in ticks),
        'seq_repeated': sum(seq[t][2] for t in ticks),
        'seq_reordered': sum(seq[t][3] for t in ticks),
        'seq_cached': sum(seq[t][1] for t in ticks),
        'delivered_exact_pct': round(100 * received / expected, 3) if expected else None,
        'cached_pct': round(100 * sum(seq[t][1] for t in ticks) / expected, 1) if expected else None,
    }


def pct(xs, p):
    if not xs:
        return None
    xs = sorted(xs)
    return round(xs[min(len(xs) - 1, int(round(p / 100 * (len(xs) - 1))))], 1)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--client', required=True, choices=CLIENT_NAMES)
    ap.add_argument('--tags', type=int, required=True)
    ap.add_argument('--rate-ms', type=int, default=1000)
    ap.add_argument('--change-pct', type=float, default=10)
    ap.add_argument('--warmup', type=int, default=20)
    ap.add_argument('--window', type=int, default=60)
    ap.add_argument('--max-items-per-call', type=int)
    ap.add_argument('--label', default='')
    ap.add_argument('--out')
    ap.add_argument('--keep', action='store_true', help='keep the work directory')
    ap.add_argument('--bin', help='directory with opcua-sim and opcua-bench-client (default: <tools>/bin, where '
                    'study.sh copies them after cargo build --release)')
    ap.add_argument('--tools', default=os.path.join(ROOT, 'tools'),
                    help='where clients/setup.sh installed the other clients')
    ap.add_argument('--cpu-quota', type=int, help='CPUQuota of the measured process in %% of one core')
    ap.add_argument('--memory-max', help='MemoryMax of the measured process, e.g. 512M (swap off)')
    a = ap.parse_args()
    a.tools = os.path.abspath(a.tools)
    a.bin = os.path.abspath(a.bin or os.path.join(a.tools, 'bin'))

    work = tempfile.mkdtemp(prefix='opcua-bench-')
    sim_port = free_port()
    procs = []
    result = {'label': a.label or a.client, 'client': a.client, 'tags': a.tags, 'rate_ms': a.rate_ms,
              'change_pct': a.change_pct, 'window_s': a.window, 'cpu_quota': a.cpu_quota,
              'memory_max': a.memory_max}
    try:
        sim_cmd = [os.path.join(a.bin, 'opcua-sim'), '--port', str(sim_port), '--tags', str(a.tags),
                   '--rate-ms', str(a.rate_ms), '--change-pct', str(a.change_pct)]
        if a.max_items_per_call:
            sim_cmd += ['--max-items-per-call', str(a.max_items_per_call)]
        sim_log = os.path.join(work, 'sim.log')
        sim = subprocess.Popen(scoped(sim_cmd), cwd=work, stdout=open(sim_log, 'w'), stderr=subprocess.STDOUT,
                               env={**os.environ, 'NO_COLOR': '1'}, start_new_session=True)
        procs.append(sim)
        sim_follow = Log(sim_log)
        ns = sim_follow.wait_for(re.compile(r'has index (\d+)'), 120).group(1)
        # The namespace is logged before the server listens; with tens of thousands of tags binding takes a moment
        # longer, and a client that does not retry its first connect would fail.
        deadline = time.time() + 120
        while True:
            try:
                socket.create_connection(('127.0.0.1', sim_port), timeout=1).close()
                break
            except OSError:
                if time.time() > deadline:
                    raise SystemExit('the simulator did not listen within 120 s')
                time.sleep(0.1)

        counter_out = os.path.join(work, 'perf.json')
        srv_log = os.path.join(work, 'client.log')
        url = f'opc.tcp://127.0.0.1:{sim_port}'
        perf = [sys.executable, '-I', os.path.join(HERE, 'perfcount.py'), counter_out, '--']
        log = Log(srv_log)
        t0 = time.time()
        if a.client.startswith('telegraf'):
            discard = a.client == 'telegraf-discard'
            conf = os.path.join(work, 'telegraf.conf')
            telegraf_conf(conf, url, ns, a.tags, a.rate_ms, discard)
            cmd = [os.path.join(a.tools, 'telegraf', 'telegraf'), '--config', conf] + (['--debug'] if discard else [])
            pc = subprocess.Popen(perf + limited(cmd, a), cwd=work, stdout=subprocess.PIPE,
                                  stderr=subprocess.STDOUT if discard else open(os.path.join(work, 'telegraf.log'),
                                                                                'w'),
                                  env={**os.environ, 'NO_COLOR': '1'}, start_new_session=True)
            sink = subprocess.Popen(scoped([sys.executable, '-I', os.path.join(CLIENTS, 'telegraf_sink.py'),
                                            '--tags', str(a.tags)] + (['--discard'] if discard else [])),
                                    cwd=work, stdin=pc.stdout,
                                    stdout=open(srv_log, 'w'), stderr=subprocess.STDOUT, start_new_session=True)
            pc.stdout.close()
            procs.append(sink)
        else:
            cmd, extra_env = client_cmd(a, url, ns)
            pc = subprocess.Popen(perf + limited(cmd, a), cwd=work, stdout=open(srv_log, 'w'),
                                  stderr=subprocess.STDOUT, env={**os.environ, 'NO_COLOR': '1', **extra_env},
                                  start_new_session=True)
        procs.insert(0, pc)
        vpid = child_pid(pc.pid)
        m = log.wait_for(CREATED, 600)
        if m.group(4):
            result['error'] = m.group(5).strip()[:300]
            raise StopRun
        result['connect_create_s'] = round(time.time() - t0, 2)
        result['items_created'], result['items_requested'] = int(m.group(2)), int(m.group(3))
        if result['items_created'] < result['items_requested']:
            result['error'] = f"created {m.group(2)} of {m.group(3)} monitored items"
            raise StopRun

        time.sleep(a.warmup)
        # Start and end the window right after a counter line, so its counts match the window.
        lat = []
        seq = {}
        log.lines()  # skip what the warm-up logged
        stats0 = log.wait_for(STATS, 10)
        os.kill(pc.pid, signal.SIGUSR1)
        t_start = time.time()
        ticks0 = last_ticks(sim_follow)
        load0 = open('/proc/loadavg').read().split()[0]
        p0 = proc_sample(vpid)
        sp0 = proc_sample(sim.pid)
        def latency(line):
            m = LATENCY.search(line)
            if m:
                lat.append(float(m.group(1)))
            m = SEQ.search(line)
            if m:
                tick, *counts = (int(x) for x in m.groups())
                seq[tick] = counts

        rss = []
        while time.time() < t_start + a.window - 1.5:
            for line in log.lines():
                latency(line)
            rss.append(rss_mib(vpid))
            time.sleep(0.2)
        for line in log.lines():  # the next counter line closes the window
            latency(line)
        stats1 = log.wait_for(STATS, 10, on_line=latency)
        os.kill(pc.pid, signal.SIGUSR2)
        elapsed = time.time() - t_start
        ticks1 = last_ticks(sim_follow)
        load1 = open('/proc/loadavg').read().split()[0]
        p1 = proc_sample(vpid)
        sp1 = proc_sample(sim.pid)
        hz = os.sysconf('SC_CLK_TCK')

        d0, d1 = [int(x) for x in stats0.groups()], [int(x) for x in stats1.groups()]
        delivered, lost, allocs = (d1[i] - d0[i] for i in range(3))
        dropped, superseded = (lost, 0) if 'dropped=' in stats1.group(0) else (0, lost)
        # Changes per tick among the monitored tags: all tags but the last one, plus send_time.
        per_tick = min(a.tags, -(-a.tags * a.change_pct // 100)) * (a.tags - 1) / a.tags + 1
        result.update({
            'measured_s': round(elapsed, 2),
            'produced_per_s': round(per_tick * 1000 / a.rate_ms, 1),
            'delivered_per_s': round(delivered / elapsed, 1),
            'dropped': dropped,
            'superseded': superseded,
            'allocs_per_value': round(allocs / delivered, 2) if delivered and allocs else None,
            'cpu_pct_noisy': round((p1[0] - p0[0]) / hz / elapsed * 100, 2),
            'rss_mib': round(p1[1], 1),
            'rss_window_mean_mib': round(sum(rss) / len(rss), 1) if rss else None,
            'rss_peak_mib': round(p1[3], 1),
            'rss_anon_mib': round(p1[4], 1),
            'rss_file_mib': round(p1[5], 1),
            'delivered_pct_nominal': round(100 * delivered / elapsed / (per_tick * 1000 / a.rate_ms), 1),
            # Ticks the simulator really made in the window, in % of the nominal rate (±1 s of log lines), and
            # what was delivered of the changes it really sent.
            'sim_ticks_pct': round(100 * (ticks1 - ticks0) / (elapsed * 1000 / a.rate_ms), 1)
            if ticks0 is not None and ticks1 is not None else None,
            'delivered_pct': round(100 * delivered / (per_tick * (ticks1 - ticks0)), 1)
            if ticks0 is not None and ticks1 is not None and ticks1 > ticks0
            else round(100 * delivered / elapsed / (per_tick * 1000 / a.rate_ms), 1),
            'loadavg_1min': [float(load0), float(load1)],
            'pss_mib': round(p1[2], 1),
            'sim_cpu_pct': round((sp1[0] - sp0[0]) / hz / elapsed * 100, 2),
            'latency_p50_ms': pct(lat, 50),
            'latency_p99_ms': pct(lat, 99),
            'latency_samples': len(lat),
        })
        # Every change of the ticks the simulator made in the window, counted by tick (builds with
        # BENCH_SEQ): a tick is logged once it is 10 ticks old, after the counters stopped.
        if a.client == 'voltrus' and ticks0 is not None and ticks1 is not None:
            end = time.time() + 15 * a.rate_ms / 1000 + 5
            while time.time() < end and ticks1 not in seq:
                for line in log.lines():
                    latency(line)
                time.sleep(0.1)
            exact = seq_delivery(seq, ticks0 + 1, ticks1, a.tags, a.change_pct) if seq else None
            if exact:
                result.update(exact)
        pc.send_signal(signal.SIGTERM)
        pc.wait(timeout=60)
        if not os.path.exists(counter_out):
            raise StopRun
        counts = json.load(open(counter_out))
        result['instructions_per_value'] = round(counts['instructions'] / delivered) if delivered else None
        result['instructions_per_s'] = round(counts['instructions'] / elapsed)
        result['cpu_pct_task_clock'] = round(counts['task_clock_ns'] / 1e9 / elapsed * 100, 2)
    except StopRun:
        result.setdefault('error', 'no counts')
    except (Died, OSError, SystemExit) as e:
        # Ended early: say how, from perfcount's record of the exit, once it has written it.
        result['error'] = (f'{e}' if isinstance(e, SystemExit) else 'measured process ended during the run')[:300]
        try:
            pc.send_signal(signal.SIGTERM)
            pc.wait(timeout=30)
            counts = json.load(open(counter_out))
            if counts.get('exit_signal') == 9:
                result['error'] = 'measured process killed (SIGKILL; at the memory limit: cgroup OOM)' \
                    if a.memory_max else 'measured process killed (SIGKILL)'
            elif counts.get('exited_early'):
                result['error'] = f"measured process exited (code {counts.get('exit_code')}, " \
                    f"signal {counts.get('exit_signal')})"
        except Exception:
            pass
    finally:
        for p in procs:
            if p.poll() is None:
                try:
                    os.killpg(p.pid, signal.SIGTERM)
                    p.wait(timeout=20)
                except (ProcessLookupError, subprocess.TimeoutExpired):
                    os.killpg(p.pid, signal.SIGKILL)
        if a.keep:
            print('work directory:', work, file=sys.stderr)
        else:
            shutil.rmtree(work, ignore_errors=True)
    line = json.dumps(result)
    print(line)
    if a.out:
        with open(a.out, 'a') as f:
            f.write(line + '\n')


if __name__ == '__main__':
    main()
