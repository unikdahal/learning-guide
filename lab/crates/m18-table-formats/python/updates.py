"""Article: Copy-on-write vs merge-on-read. Apply the same updates both ways and count bytes.
Run from lab/: python3 crates/m18-table-formats/python/updates.py
Byte counts are exact. Scan times are medians on one small machine.
"""
import random
import statistics
import time

import numpy as np
import pyarrow as pa

from common import duck, run, warehouse
from crafted import CraftedTable

COLUMNS = [(1, "id", "long", pa.int64()), (2, "amount", "long", pa.int64()), (3, "note", "string", pa.string())]
FILES, PER_FILE, ROUNDS, CHANGED = 10, 100_000, 10, 100


def main(say, case):
    db = duck()
    db.execute("SET threads = 1")
    words = ["gift", "rush", "fragile", "repeat", "pickup", "return"]

    def rows(ids, amounts):
        return {"id": ids, "amount": amounts, "note": [f"{words[i % 6]}-{i * 7919 % 100_003}" for i in ids]}

    def scan(path):
        times = []
        for _ in range(9):
            start = time.perf_counter()
            answer = db.execute(f"SELECT count(*), sum(amount) FROM iceberg_scan('{path}')").fetchone()
            times.append((time.perf_counter() - start) * 1000)
        return answer, statistics.median(times)

    for spread in ("scattered", "clustered"):
        with warehouse() as (root, _):
            rng = random.Random(18)
            truth = np.arange(FILES * PER_FILE) % 1000
            picks = [sorted(rng.sample(range(FILES * PER_FILE) if spread == "scattered" else range(3 * PER_FILE, 4 * PER_FILE), CHANGED)) for _ in range(ROUNDS)]
            tables = {k: CraftedTable(root / k, COLUMNS) for k in ("cow", "mor")}
            size = lambda t, entries: sum((t.root / "data" / e["file_path"].rsplit("/", 1)[-1]).stat().st_size for e in entries)
            base = {}
            for k, t in tables.items():
                first = [t.data(f"base-{f}.parquet", rows(range(f * PER_FILE, (f + 1) * PER_FILE), truth[f * PER_FILE:(f + 1) * PER_FILE])) for f in range(FILES)]
                base[k] = t.commit(first)
                table_bytes = size(t, first)
            written = {"cow": 0, "mor": 0}
            where = {i: (f"base-{i // PER_FILE}.parquet", i % PER_FILE) for p in picks for i in p}
            current = {f: f"base-{f}.parquet" for f in range(FILES)}
            values, checkpoints = truth.copy(), {}
            for n, ids in enumerate(picks, 1):
                values[ids] += 1
                # Copy-on-write: rewrite every file that holds a changed row.
                t, touched = tables["cow"], sorted({i // PER_FILE for i in ids})
                new = [t.data(f"r{n}-{f}.parquet", rows(range(f * PER_FILE, (f + 1) * PER_FILE), values[f * PER_FILE:(f + 1) * PER_FILE])) for f in touched]
                cow = t.commit(new, remove=[current[f] for f in touched], operation="overwrite")
                current |= {f: f"r{n}-{f}.parquet" for f in touched}
                written["cow"] += size(t, new)
                # Merge-on-read: delete the old positions and append the new rows.
                t = tables["mor"]
                gone = t.position_deletes(f"del-{n}.parquet", sorted(where[i] for i in ids))
                fresh = t.data(f"new-{n}.parquet", rows(ids, values[ids]))
                mor = t.commit([gone, fresh], operation="overwrite")
                where |= {i: (f"new-{n}.parquet", p) for p, i in enumerate(ids)}
                written["mor"] += size(t, [gone, fresh])
                if n in (1, ROUNDS):
                    checkpoints[n] = (cow, mor, dict(written), {k: (sum(f["content"] == 0 for _, f in t.live), sum(f["content"] == 1 for _, f in t.live)) for k, t in tables.items()}, len(touched))
            say(f"=== {spread}: {CHANGED} of {FILES * PER_FILE:,} rows changed per commit, {FILES} files, {table_bytes:,} bytes")
            before = scan(base["cow"])
            say(f"before any update: scan {before[1]:.1f} ms")
            for n, (cow, mor, w, live, touched) in checkpoints.items():
                a, b = scan(cow), scan(mor)
                assert a[0] == b[0]
                lines = [f"commits: {n}, base files touched each time: {touched}" if spread == "scattered" else f"commits: {n}, base files touched each time: 1",
                         f"copy-on-write wrote {w['cow']:>12,} bytes; {live['cow'][0]} data files; scan {a[1]:.1f} ms",
                         f"merge-on-read wrote {w['mor']:>12,} bytes; {live['mor'][0]} data files, {live['mor'][1]} delete files; scan {b[1]:.1f} ms",
                         f"both return {a[0]}"]
                say("\n".join(lines))
                case(f"{spread.capitalize()}, {n} commit{'s' * (n > 1)}", trace="\n".join(lines), note={
                    ("scattered", 1): "The 100 changed rows fall in all ten files, so copy-on-write rewrites the whole table to change 0.01% of it.",
                    ("scattered", 10): "Ten commits later, copy-on-write has written the table ten times over. Merge-on-read wrote little, and a scan now opens 20 data files and 10 delete files.",
                    ("clustered", 1): "The same 100 changes sit in one file. Copy-on-write now rewrites a tenth of the table.",
                    ("clustered", 10): "Clustering cuts the copy-on-write cost by ten. Merge-on-read writes the same small amount either way."}[spread, n],
                     lanes=[{"title": "Copy-on-write", "tiles": [{"name": "written", "sub": f"{w['cow'] / 1e6:,.2f} MB", "state": "rewritten"}, {"name": "scan", "sub": f"{live['cow'][0]} files, {a[1]:.1f} ms", "state": "read"}]},
                            {"title": "Merge-on-read", "tiles": [{"name": "written", "sub": f"{w['mor'] / 1e6:,.3f} MB", "state": "new"}, {"name": "scan", "sub": f"{sum(live['mor'])} files, {b[1]:.1f} ms", "state": "read"}]}])
            t = tables["mor"]
            merged = [t.data(f"compact-{f}.parquet", rows(range(f * PER_FILE, (f + 1) * PER_FILE), values[f * PER_FILE:(f + 1) * PER_FILE])) for f in range(FILES)]
            path = t.commit(merged, remove=[f["file_path"].rsplit("/", 1)[-1] for _, f in t.live], operation="replace")
            after = scan(path)
            assert after[0] == scan(cow)[0]
            say(f"merge-on-read after compaction: {len(t.live)} files, {size(t, merged):,} more bytes written, scan {after[1]:.1f} ms")


run("updates", main)
