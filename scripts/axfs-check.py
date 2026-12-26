"""Recompute all policies from QEMU read completions and export checked CSVs."""
import ast
import csv
import re
import statistics
import sys
from collections import defaultdict
from pathlib import Path

out = Path(sys.argv[1] if len(sys.argv) > 1 else 'results')
lines = re.sub(r'\x1b\[[0-9;]*m', '', (out / 'experiment.log').read_text()).splitlines()
assert 'AXFS_DONE' in lines and __debug__
events = defaultdict(list)
bench = defaultdict(list)
filters, covers, templates = {}, {}, {}
hot = defaultdict(list)
model, = [int(row.split(',')[1]) for row in lines if row.startswith('MODEL,')]

for row in lines:
    tag, _, rest = row.partition(',')
    mode, _, data = rest.partition(',')
    if tag == 'TEMPLATE':
        templates[mode] = ast.literal_eval(data)
    elif tag == 'EVENT':
        phase, values = data.split(',', 1)
        events[mode, phase].append(tuple(map(int, values.split(','))))
    elif tag in ('BENCH', 'FILTER', 'COVER', 'HOT'):
        values = tuple(map(int, data.split(',')))
        if tag == 'BENCH':
            bench[int(mode)].append(values)
        elif tag == 'HOT':
            hot[mode].append(values)
        else:
            table = filters if tag == 'FILTER' else covers
            key = mode, values[0]
            assert key not in table
            table[key] = values[1:]


def selected(records, stage):
    for seq, file_id, pos, size, n in records:
        if stage >= 1 and file_id != model:
            continue
        if stage >= 2 and not 4096 <= pos < 33*4096:
            continue
        if stage >= 3 and not (4096 <= size <= 65536 and n > 0):
            continue
        yield size, pos, n


def touches(records):
    for _, pos, n in selected(records, 3):
        for p in range(pos//4096, (pos+n+4095)//4096):
            yield p, min((p+1)*4096, pos+n) - max(p*4096, pos)


def save(name, header, rows):
    with (out / (name+'.csv')).open('w', newline='') as f:
        writer = csv.writer(f, lineterminator='\n')
        writer.writerow(header.split(','))
        writer.writerows(rows)


reduction, coverage, summary = [], [], []
for mode in ('scan', 'hot', 'mixed'):
    train, test = events[mode, 'train'], events[mode, 'test']
    for records in (train, test):
        assert len(records) == (192 if mode == 'mixed' else 96)
        assert all(seq == i and 0 < n <= size for i, (seq, _, _, size, n)
                   in enumerate(records, 1))
    assert train != test
    for stage in range(4):
        rows = list(selected(train, stage))
        total = sum(n for _, _, n in rows)
        short = sum(n < size for size, _, n in rows)
        assert filters[mode, stage] == (len(rows), total, short, 0)
        reduction.append((mode, stage, len(rows), total, short,
                          round(100*(1-len(rows)/len(train)), 3)))
    heat = defaultdict(list)
    for p, n in touches(train):
        heat[p].append(n)
    assert list(heat) == templates[mode]
    ranking = sorted(heat, key=lambda p: (-len(heat[p]), -sum(heat[p]), p))
    assert hot[mode] == [(p, len(heat[p]), sum(heat[p])) for p in ranking]
    future = [p for p, _ in touches(test)]
    for k in (1, 4, 8, 16, 32):
        top = ranking[:k]
        hits = sum(p in top for p in future)
        base = sum(1 <= p <= len(top) for p in future)
        assert covers[mode, k] == (len(top), hits, len(future), base)
        coverage.append((mode, k, len(top), hits, len(future), base,
                         round(100*hits/len(future), 3), round(100*base/len(future), 3)))

for size in [512, 4096]:
    rows = bench[size]
    assert [r[0] for r in rows] == list(range(6))
    assert len({r[2] for r in rows}) == 1
    assert all(count == 128 and 0 < n <= size*count and min(off, on) > 0
               for _, count, n, off, on in rows)
    off, on = (statistics.median(row[i] for row in rows) for i in (3, 4))
    summary.append((size, len(rows), rows[0][1], rows[0][2], off, on,
                    round((on/off-1)*100, 3)))

save('benchmark', 'request_B,trial,reads,actual_B,off_ns,on_ns',
     [(size, *r) for size in sorted(bench) for r in bench[size]])
save('summary', 'request_B,pairs,reads,actual_B,median_off_ns,median_on_ns,overhead_pct', summary)
save('filter', 'mode,stage,events,actual_B,short,event_reduction_pct', reduction)
save('coverage', 'mode,k,returned,hits,touches,prefix_hits,coverage_pct,prefix_pct', coverage)
print('PASS:', sum(map(len, events.values())), 'events,', len(coverage),
      'coverage checks, 3 templates and rankings, 12 filters, 12 timing pairs')
