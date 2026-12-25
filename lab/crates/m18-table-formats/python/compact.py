"""Article: Compaction and table maintenance. Many small commits, then rewrite the files.
Run from lab/: python3 crates/m18-table-formats/python/compact.py
Counts and bytes are exact. Times are medians on one small machine with local files.
"""
import statistics
import time

import pyarrow as pa
import pyarrow.compute as pc

from common import duck, run, warehouse

COMMITS, PER_COMMIT = 200, 500


def main(say, case):
    db = duck()
    schema = pa.schema([("id", pa.int64()), ("city", pa.string()), ("amount", pa.int64())])
    cities = ["Agra", "Delhi", "Pune", "Surat"]

    def rows(first, n):
        ids = range(first, first + n)
        return pa.table({"id": ids, "city": [cities[i * 7 % 4] for i in ids], "amount": [i * 31 % 997 for i in ids]}, schema=schema)

    def timed(work, runs=7):
        times = []
        for _ in range(runs):
            start = time.perf_counter()
            answer = work()
            times.append((time.perf_counter() - start) * 1000)
        return answer, statistics.median(times)

    with warehouse() as (root, catalog):
        table = catalog.create_table("shop.orders", schema=schema, properties={"commit.manifest-merge.enabled": "false"})
        for n in range(COMMITS):
            table.append(rows(n * PER_COMMIT, PER_COMMIT))
        home = root / "shop/orders"

        def look(label, note, state):
            table.refresh()
            snapshot = table.current_snapshot()
            manifests = snapshot.manifests(table.io)
            files = [t.file for t in table.scan().plan_files()]
            path = table.metadata_location.removeprefix("file://")
            planned, plan_ms = timed(lambda: len(list(table.scan(row_filter="id = 42000").plan_files())))
            answer, scan_ms = timed(lambda: db.execute(f"SELECT count(*), sum(amount) FROM iceberg_scan('{path}')").fetchone())
            disk = [p for p in home.rglob("*") if p.is_file()]
            data_disk = [p for p in disk if p.suffix == ".parquet"]
            import os
            lines = [f"data files: {len(files)}, {sum(f.file_size_in_bytes for f in files):,} bytes", f"manifests: {len(manifests)}, {sum(m.manifest_length for m in manifests):,} bytes",
                     f"snapshots: {len(table.metadata.snapshots)}, metadata JSON: {os.path.getsize(path):,} bytes",
                     f"files kept for id = 42000: {planned}", f"plan: {plan_ms:.1f} ms (PyIceberg), full scan: {scan_ms:.1f} ms (DuckDB)",
                     f"on disk: {len(data_disk)} data files, {len(disk) - len(data_disk)} metadata files", f"answer: {answer}"]
            say(f"=== {label}\n" + "\n".join(lines))
            case(label, note=note, trace="\n".join(lines), lanes=[{"title": "What a full scan opens", "tiles": [
                {"name": "data files", "sub": f"{len(files)}", "state": state[0]}, {"name": "manifests", "sub": f"{len(manifests)}", "state": state[1]},
                {"name": "snapshots kept", "sub": f"{len(table.metadata.snapshots)}", "state": state[2]}]}])
            return answer

        first = look("200 small commits", "Each commit added one file and one manifest. The data is only 100,000 rows.", ("read", "read", "live"))
        # PyIceberg has no rewrite procedure yet, so read the table and overwrite it in one commit.
        everything = table.scan().to_arrow().sort_by("id")
        table.overwrite(everything)
        second = look("Data rewritten", "One data file replaces 200. The old files are still on disk, because old snapshots still point to them.", ("rewritten", "read", "live"))
        table.maintenance.expire_snapshots().by_ids([s.snapshot_id for s in table.metadata.snapshots[:-1]]).commit()
        third = look("Snapshots expired", "The metadata file shrinks to one snapshot. PyIceberg expires metadata only, so the unreferenced files need a separate cleanup.", ("live", "live", "live"))
        assert first == second == third
        used = {t.file.file_path.removeprefix("file://") for t in table.scan().plan_files()}
        orphans = [p for p in (home / "data").rglob("*.parquet") if str(p) not in used]
        say(f"unreferenced data files left on disk: {len(orphans)}, {sum(p.stat().st_size for p in orphans):,} bytes")

    say("=== Appends with manifest merging on")
    with warehouse() as (root, catalog):
        table = catalog.create_table("shop.orders", schema=schema, properties={"commit.manifest-merge.enabled": "true", "commit.manifest.min-count-to-merge": "20"})
        for n in range(COMMITS):
            table.append(rows(n * PER_COMMIT, PER_COMMIT))
        say(f"data files: {len(list(table.scan().plan_files()))}, manifests: {len(table.current_snapshot().manifests(table.io))}")

    say("=== Compaction racing with a delete")
    import logging
    logging.getLogger("pyiceberg").setLevel(logging.ERROR)
    with warehouse() as (root, catalog):
        table = catalog.create_table("shop.orders", schema=schema, properties={"commit.retry.min-wait-ms": "1"})
        for n in range(3):
            table.append(rows(n * 10, 10))
        job, user = catalog.load_table("shop.orders"), catalog.load_table("shop.orders")
        merged = job.scan().to_arrow()
        user.delete("id = 5")
        try:
            job.overwrite(merged)
            outcome = "committed"
        except Exception as error:
            outcome = f"{type(error).__name__}: {error}"
        final = catalog.load_table("shop.orders").scan().to_arrow()
        say("rewrite:", outcome, "| order 5 present:", 5 in final["id"].to_pylist(), "| rows:", final.num_rows)


run("compact", main)
