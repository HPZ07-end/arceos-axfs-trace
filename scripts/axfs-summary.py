"""Pool equal-sized QEMU timing pairs and the separate FAT16 host control."""
import csv
import statistics
from pathlib import Path
import subprocess
import sys

base = Path("results")
runs = [base / "4k"] + [base / f"4k-{i}" for i in range(2, 6)]
pairs = {512: [], 4096: []}
for folder in runs:
    subprocess.run([sys.executable, "scripts/axfs-check.py", folder], check=True)
    for name in ("filter.csv", "coverage.csv"):
        assert (folder / name).read_bytes() == (runs[0] / name).read_bytes()
    with (folder / "benchmark.csv").open() as f:
        for r in csv.DictReader(f):
            size = int(r["request_B"])
            assert int(r["actual_B"]) == size * 128
            pairs[size].append((int(r["off_ns"]), int(r["on_ns"])))

ram = []
for line in (base / "ram-control.log").read_text().splitlines():
    if line.startswith("RAM,"):
        _, i, n, off, on = line.split(",")
        assert int(i) == len(ram) and int(n) == 32768
        ram.append((int(off), int(on)))
assert len(ram) == 12


def stats(source, size, count, samples):
    off, on = [statistics.median(g) for g in zip(*samples)]
    changes = [100*(b/a-1) for a, b in samples]
    return (source, size, count, len(samples), off, on, round(100*(on/off-1), 3),
            round(min(changes), 3), round(max(changes), 3), round((on-off)/count, 2))


with (base / "timing.csv").open("w", newline="") as f:
    writer = csv.writer(f, lineterminator="\n")
    writer.writerow("source,request_B,reads,pairs,median_off_ns,median_on_ns,delta_pct,min_pair_pct,max_pair_pct,delta_ns_per_read".split(","))
    for size, samples in pairs.items():
        writer.writerow(stats("qemu-fat32", size, 128, samples))
    writer.writerow(stats("host-fat16", 512, 32768, ram))
print((base / "timing.csv").read_text())
