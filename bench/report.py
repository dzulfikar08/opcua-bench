#!/usr/bin/env python3
"""bench.py results (JSON lines) to the tables and charts of the README.

    report.py results.jsonl [--env env.txt] [--charts DIR]

One row per client and cell: the median of the runs that completed, with the run count; runs that ended early
are counted and named. "instr/change" is instructions per second / changes per second made by the simulator
among the monitored tags, the figure to compare (it hardly moves with load). Writes Markdown to stdout and, with
--charts, cpu-10k.svg, instr-10k.svg and rss-10k.svg to DIR.
"""
import argparse
import json
import os
import statistics
from collections import defaultdict

NAMES = {
    'voltrus': 'Voltrus ingest path (Rust, async-opcua)',
    'async-opcua': 'async-opcua, plain callback (Rust)',
    'gopcua': 'gopcua (Go)',
    'telegraf': 'Telegraf opcua_listener, file output',
    'telegraf-discard': 'Telegraf opcua_listener, discard output',
    'telegraf-defbuf': 'Telegraf opcua_listener, file output, default buffer',
    'telegraf-discard-defbuf': 'Telegraf opcua_listener, discard output, default buffer',
    'open62541': 'open62541 (C)',
    'milo': 'Eclipse Milo (Java)',
    'asyncua': 'asyncua (Python)',
    'node-opcua': 'node-opcua (Node.js)',
    'voltrus-tools': 'Voltrus Tools engine, batched feed (Rust, async-opcua)',
    'voltrus-tools-before': 'Voltrus Tools engine, before: callback per value (Rust, async-opcua)',
}
NAMES.update({f'{k}-64M': f'{v}, MemoryMax=64M' for k, v in list(NAMES.items())})
ORDER = list(NAMES)
CELLS = [(1000, 1000, 10), (10000, 1000, 10), (50000, 1000, 10), (10000, 100, 100), (200, 100, 100)]
METRICS = ['delivered_pct', 'sim_ticks_pct', 'instr_per_change', 'cpu_pct_task_clock', 'rss_mib', 'rss_anon_mib', 'rss_peak_mib',
           'latency_p50_ms', 'latency_p99_ms', 'allocs_per_value']


def load(paths):
    groups = defaultdict(list)
    for path in paths:
        for line in open(path):
            if not line.strip():
                continue
            r = json.loads(line)
            if r.get('instructions_per_s') and r.get('produced_per_s'):
                r['instr_per_change'] = r['instructions_per_s'] / r['produced_per_s']
            key = (r.get('label') or r.get('client'), r['tags'], r['rate_ms'], int(r['change_pct']))
            groups[key].append(r)
    return groups


def mib(limit):
    """'512M' -> 512.0 (MiB), None when not set."""
    if not limit:
        return None
    n, unit = float(limit[:-1]), limit[-1].upper()
    return n * {'K': 1 / 1024, 'M': 1, 'G': 1024}.get(unit, 1)


def classify(r):
    """A run that completed but delivered nothing counts as failed: a client stuck at its memory limit spends
    the window in the kernel's reclaim (task clock runs, user-space instructions do not)."""
    if r.get('error') or r.get('delivered_pct') is None or r['delivered_pct'] >= 1:
        return r
    limit = mib(r.get('memory_max'))
    near = limit and (r.get('rss_anon_mib') or 0) > 0.9 * limit
    return {**r, 'error': 'stalled at the memory limit (nothing delivered in the window)' if near
            else 'nothing delivered in the window'}


def summary(runs):
    runs = [classify(r) for r in runs]
    ok = [r for r in runs if not r.get('error') and r.get('instr_per_change')]
    out = {'n': len(ok), 'runs': len(runs), 'errors': sorted({r['error'] for r in runs if r.get('error')})}
    for m in METRICS:
        xs = [r[m] for r in ok if r.get(m) is not None]
        out[m] = statistics.median(xs) if xs else None
        out[m + '_range'] = (min(xs), max(xs)) if xs else None
    return out


def num(v, digits=0):
    if v is None:
        return '–'
    if digits == 0:
        return f'{round(v):,}'
    return f'{v:,.{digits}f}'


def short_error(errors):
    if any('memory limit' in e for e in errors):
        kinds = {'killed' if 'killed' in e else 'stalled' for e in errors if 'memory limit' in e}
        return ' or '.join(sorted(kinds)) + ' at the memory limit'
    return '; '.join(e[:60] for e in errors) or 'failed'


def row(name, s):
    if not s['n']:
        return f"| {name} | {short_error(s['errors'])} ({s['runs'] - s['n']}/{s['runs']} runs) |" + ' |' * 10
    lo, hi = s['instr_per_change_range']
    note = '' if s['n'] == s['runs'] else f" ({s['runs'] - s['n']} of {s['runs']} runs: {short_error(s['errors'])})"
    return (f"| {name}{note} | {num(s['delivered_pct'], 1)} | {num(s['sim_ticks_pct'], 1)} "
            f"| {num(s['instr_per_change'])} "
            f"| {num(lo)}–{num(hi)} | {num(s['cpu_pct_task_clock'], 1)} | {num(s['rss_mib'])} "
            f"| {num(s['rss_anon_mib'])} | {num(s['rss_peak_mib'])} | {num(s['latency_p50_ms'])} | {num(s['latency_p99_ms'])} "
            f"| {s['n']} |")


HEADER = ('| Client | delivered % | sim ticks % | instr/change (median) | instr/change (min–max) | CPU % of one core '
          '| RSS MiB, end of window | of which anonymous | peak RSS MiB | latency p50 ms | latency p99 ms | runs |\n'
          '|---|---|---|---|---|---|---|---|---|---|---|---|')


def tables(groups):
    out = []
    for tags, rate, pct in CELLS:
        present = [c for c in ORDER if (c, tags, rate, pct) in groups and not c.endswith('-64M')]
        if not present:
            continue
        out.append(f'\n### {tags:,} tags, {rate:,} ms, {pct} % change per tick\n')
        out.append(HEADER)
        for c in present:
            out.append(row(NAMES[c], summary(groups[(c, tags, rate, pct)])))
    capped = [c for c in ORDER if c.endswith('-64M') and (c, 10000, 1000, 10) in groups]
    if capped:
        out.append('\n### 10,000 tags, 1,000 ms, 10 % under MemoryMax=64M\n')
        out.append(HEADER)
        for c in capped:
            out.append(row(NAMES[c], summary(groups[(c, 10000, 1000, 10)])))
    counted = [c for c in ('voltrus', 'async-opcua', 'voltrus-tools', 'voltrus-tools-before', 'gopcua')
               if any((c, *cell) in groups for cell in CELLS)]
    if counted:
        out.append('\n### Heap allocations per value delivered (median)\n')
        out.append('Rust clients: calls to the global allocator (counting allocator). gopcua: heap objects allocated '
                   '(Go runtime metric `/gc/heap/allocs:objects`), not the same unit. Other clients: not measured.\n')
        out.append('| Cell | ' + ' | '.join(NAMES[c] for c in counted) + ' |\n' + '|---' * (len(counted) + 1) + '|')
        for tags, rate, pct in CELLS:
            vals = [summary(groups[(c, tags, rate, pct)])['allocs_per_value'] if (c, tags, rate, pct) in groups
                    else None for c in counted]
            out.append(f"| {tags:,} tags, {rate:,} ms, {pct} % | " + ' | '.join(num(v, 2) for v in vals) + ' |')
    out.append(telegraf_table(groups))
    out.append(load_table(groups))
    return '\n'.join(out)


def telegraf_table(groups):
    """Telegraf with a large metric buffer (5,000,000) and with its default (10,000), side by side."""
    pairs = [('telegraf', 'telegraf-defbuf'), ('telegraf-discard', 'telegraf-discard-defbuf')]
    cells = [(c, 'MemoryMax=512M') for c in CELLS] + [((10000, 1000, 10), 'MemoryMax=64M')]
    lines = ['\n### Telegraf: large buffer against the default buffer\n',
             '| Cell | Output | metric_buffer_limit | delivered % | dropped by the buffer (window) | RSS MiB | peak RSS MiB '
             '| outcome |', '|---|---|---|---|---|---|---|---|']
    any_row = False
    for cell, limit in cells:
        for big, small in pairs:
            for name, buf in ((big, '5,000,000'), (small, 'default (10,000)')):
                key = (name + ('-64M' if limit.endswith('64M') else ''), *cell)
                if key not in groups:
                    continue
                any_row = True
                runs = [classify(r) for r in groups[key]]
                s = summary(groups[key])
                ok = [r for r in runs if not r.get('error')]
                dropped = statistics.median([r.get('telegraf_buffer_dropped') or 0 for r in ok]) if ok else None
                outcome = 'ran' if s['n'] == s['runs'] else (
                    f"{short_error(s['errors'])} ({s['runs'] - s['n']}/{s['runs']} runs)")
                tags, rate, pct = cell
                lines.append(f"| {tags:,} tags, {rate:,} ms, {pct} %, {limit} | {'discard' if 'discard' in name else 'file'} "
                             f"| {buf} | {num(s['delivered_pct'], 1)} | {num(dropped)} | {num(s['rss_mib'])} "
                             f"| {num(s['rss_peak_mib'])} | {outcome} |")
    return '\n'.join(lines) if any_row else ''


def load_table(groups):
    """How quiet the machine was: per client and cell, the load average at the start and the end of the window,
    the load average less our own processes' CPU use, and other processes' CPU use on the pinned CPUs."""
    runs = [r for rs in groups.values() for r in rs if r.get('loadavg_1min')]
    if not runs:
        return ''
    def stat(xs):
        xs = [x for x in xs if x is not None]
        return f'{statistics.median(xs):.2f} / {max(xs):.2f}' if xs else '–'
    flagged = [r for r in runs if r.get('under_load')]
    lines = ['\n### Load during the runs (median / max over all runs)\n',
             '| Runs | load average, start of window | load average, end of window | end, less our own processes '
             '| other processes on the pinned CPUs, cores | other processes on the whole machine, cores |',
             '|---|---|---|---|---|---|',
             f"| {len(runs)} | {stat([r['loadavg_1min'][0] for r in runs])} "
             f"| {stat([r['loadavg_1min'][1] for r in runs])} | {stat([r.get('foreign_load') for r in runs])} "
             f"| {stat([(r.get('machine') or {}).get('foreign_pinned_cores') for r in runs])} "
             f"| {stat([(r.get('machine') or {}).get('foreign_cores') for r in runs])} |"]
    if flagged:
        lines.append(f'\n{len(flagged)} run(s) kept after every retry was disturbed: '
                     + '; '.join(f"{r['label']} {r['tags']}/{r['rate_ms']}/{r['change_pct']:g} ({r['under_load']})"
                                 for r in flagged))
    return '\n'.join(lines)


# ── Charts: horizontal bars, one series, value labelled on every bar ──

INK, MUTED, GRID, SURFACE, BAR, LIGHT = '#0b0b0b', '#52514e', '#e4e3df', '#fcfcfb', '#2a78d6', '#a9c6ec'


def esc(t):
    return str(t).replace('&', '&amp;').replace('<', '&lt;').replace('>', '&gt;')


def hbar_panels(title, panels, unit, path, cap=None, legend=None):
    """panels: [(subtitle, [(label, value, note)])]; value is a number, None (note says why), or (part, total) for
    a bar whose first `part` is drawn solid and the rest light (`legend` names the two). One x scale for all."""
    label_w, bar_w, row_h, gap = 300, 380, 26, 30
    total = lambda v: v[1] if isinstance(v, tuple) else v
    vmax = max([total(v) for _, rows in panels for _, v, _ in rows if v is not None] + [cap or 0]) * 1.12
    top = 48 + (22 if legend else 0)
    height = top + sum(40 + row_h * len(rows) + gap for _, rows in panels)
    width = label_w + bar_w + 200
    svg = [f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" '
           f'viewBox="0 0 {width} {height}" font-family="system-ui, -apple-system, Segoe UI, sans-serif" '
           f'font-size="13" role="img" aria-label="{esc(title)}">',
           f'<rect width="100%" height="100%" fill="{SURFACE}"/>',
           f'<text x="16" y="26" font-size="15" font-weight="600" fill="{INK}">{esc(title)}</text>']
    if legend:
        svg.append(f'<rect x="16" y="40" width="12" height="12" rx="2" fill="{BAR}"/>'
                   f'<text x="34" y="50" fill="{MUTED}">{esc(legend[0])}</text>'
                   f'<rect x="{34 + 8 * len(legend[0]) + 16}" y="40" width="12" height="12" rx="2" fill="{LIGHT}"/>'
                   f'<text x="{34 + 8 * len(legend[0]) + 34}" y="50" fill="{MUTED}">{esc(legend[1])}</text>')
    y = top
    for sub, rows in panels:
        svg.append(f'<text x="16" y="{y + 16}" font-weight="600" fill="{MUTED}">{esc(sub)}</text>')
        y += 40
        if cap:
            cx = label_w + bar_w * cap / vmax
            svg.append(f'<line x1="{cx:.1f}" y1="{y - 6}" x2="{cx:.1f}" y2="{y + row_h * len(rows)}" '
                       f'stroke="{MUTED}" stroke-dasharray="3 3"/>')
            svg.append(f'<text x="{cx:.1f}" y="{y - 10}" text-anchor="middle" font-size="11" fill="{MUTED}">'
                       f'{cap:g} {esc(unit)}</text>')
        for label, v, note in rows:
            svg.append(f'<text x="{label_w - 10}" y="{y + 17}" text-anchor="end" fill="{INK}">{esc(label)}</text>')
            svg.append(f'<line x1="{label_w}" y1="{y + 2}" x2="{label_w}" y2="{y + row_h - 2}" stroke="{GRID}"/>')
            if v is None:
                svg.append(f'<text x="{label_w + 6}" y="{y + 17}" fill="{MUTED}">{esc(note or "no result")}</text>')
                y += row_h
                continue
            part, whole = v if isinstance(v, tuple) else (v, v)
            w = max(2.0, bar_w * whole / vmax)
            tip = f'{label}: {whole:,.1f} {unit}' + (f' ({part:,.1f} {legend[0]})' if isinstance(v, tuple) else '')
            if isinstance(v, tuple):
                wp = max(2.0, bar_w * part / vmax)
                svg.append(f'<rect x="{label_w}" y="{y + 5}" width="{w:.1f}" height="{row_h - 10}" rx="4" '
                           f'fill="{LIGHT}"><title>{esc(tip)}</title></rect>')
                svg.append(f'<rect x="{label_w}" y="{y + 5}" width="{wp:.1f}" height="{row_h - 10}" rx="4" '
                           f'fill="{BAR}" stroke="{SURFACE}" stroke-width="1"><title>{esc(tip)}</title></rect>')
                text = f'{whole:,.0f} {unit} ({part:,.0f} {legend[0]})'
            else:
                # In a chart with a legend, a plain total is neither of the two parts: gray.
                fill = '#7d7c78' if legend else BAR
                svg.append(f'<rect x="{label_w}" y="{y + 5}" width="{w:.1f}" height="{row_h - 10}" rx="4" '
                           f'fill="{fill}"><title>{esc(tip)}</title></rect>')
                text = f'{whole:,.0f} {unit}' if whole >= 100 else f'{whole:,.1f} {unit}'
            svg.append(f'<text x="{label_w + w + 6:.1f}" y="{y + 17}" fill="{INK}">'
                       f'{esc(text)}{esc(" " + note if note else "")}</text>')
            y += row_h
        y += gap
    svg.append('</svg>')
    with open(path, 'w') as f:
        f.write('\n'.join(svg) + '\n')


def charts(groups, out_dir):
    def rows(cell, metric, note_delivered=False):
        out = []
        for c in ORDER:
            if (c, *cell) not in groups or c.endswith('-64M'):
                continue
            s = summary(groups[(c, *cell)])
            v = s[metric] if s['n'] else None
            if v is not None and metric == 'rss_mib' and s['rss_anon_mib'] is not None:
                v = (s['rss_anon_mib'], v)
            note = None
            if not s['n']:
                note = short_error(s['errors'])
            elif note_delivered and s['delivered_pct'] is not None and s['delivered_pct'] < 98:
                note = f"({s['delivered_pct']:.0f} % delivered)"
            out.append((NAMES[c], v, note))
        return out

    hbar_panels('User-space instructions of the client per change made by the simulator (median; 1-core limit)',
                [('10,000 tags, 1 s, 10 % change (1,000 changes/s)', rows((10000, 1000, 10), 'instr_per_change')),
                 ('10,000 tags, 100 ms, 100 % change (100,000 changes/s)',
                  rows((10000, 100, 100), 'instr_per_change', True))],
                'instr', os.path.join(out_dir, 'instr-10k.svg'))
    hbar_panels('CPU time of the client process, % of one core (1-core limit; median)',
                [('10,000 tags, 1 s, 10 % change (1,000 changes/s)', rows((10000, 1000, 10), 'cpu_pct_task_clock')),
                 ('10,000 tags, 100 ms, 100 % change (100,000 changes/s)',
                  rows((10000, 100, 100), 'cpu_pct_task_clock', True))],
                '%', os.path.join(out_dir, 'cpu-10k.svg'), cap=100)
    hbar_panels('Resident memory of the client process, MiB (10,000 tags, 1 s, 10 %; median)',
                [('End of the measured window: anonymous + file-backed', rows((10000, 1000, 10), 'rss_mib')),
                 ('Peak RSS (VmHWM, whole run, including start-up), total',
                  rows((10000, 1000, 10), 'rss_peak_mib'))],
                'MiB', os.path.join(out_dir, 'rss-10k.svg'), legend=('anonymous', 'file-backed'))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('results', nargs='+')
    ap.add_argument('--env')
    ap.add_argument('--charts')
    a = ap.parse_args()
    groups = load(a.results)
    if a.env:
        print('```\n' + open(a.env).read().rstrip() + '\n```')
    print(tables(groups))
    if a.charts:
        os.makedirs(a.charts, exist_ok=True)
        charts(groups, a.charts)


if __name__ == '__main__':
    main()
