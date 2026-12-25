"""Article: Snapshots and time travel. Append, delete, append, then read each version and expire.
Run from lab/: python3 crates/m18-table-formats/python/history.py
"""
import time

import pyarrow as pa

from common import Names, duck, run, warehouse


def main(say, case):
    with warehouse() as (root, catalog):
        schema = pa.schema([("id", pa.int64()), ("amount", pa.int64())])
        table = catalog.create_table("shop.orders", schema=schema)
        names = Names()

        def batch(ids):
            return pa.table({"id": ids, "amount": [10 * i for i in ids]}, schema=schema)

        steps = [("append ids 1-4", lambda: table.append(batch([1, 2, 3, 4]))),
                 ("append ids 5-8", lambda: table.append(batch([5, 6, 7, 8]))),
                 ("delete id 2", lambda: table.delete("id = 2")),
                 ("append ids 9-10", lambda: table.append(batch([9, 10])))]
        for label, step in steps:
            step()
            time.sleep(0.01)
        history = table.metadata.snapshots

        def files(snapshot):
            return [t.file for t in table.scan(snapshot_id=snapshot.snapshot_id).plan_files()]

        for snapshot in history:
            for f in sorted(files(snapshot), key=lambda f: f.record_count, reverse=True):
                names("data", f.file_path)
        universe = sorted(names.seen.values(), key=lambda v: int(v[1].split("-")[1]))
        rowcount = {}
        for snapshot in history:
            for f in files(snapshot):
                rowcount[names("data", f.file_path)] = f.record_count
        notes = ["The first version. One data file holds orders 1 to 4.",
                 "The second append adds a file. The first file is shared by both versions.",
                 "Order 2 is gone. PyIceberg rewrote its file without that row, so data-1 leaves this version and data-3 joins it.",
                 "The current version. It no longer lists data-1, but data-1 is still on disk because older versions use it."]
        for i, (snapshot, (label, _)) in enumerate(zip(history, steps)):
            live = {names("data", f.file_path) for f in files(snapshot)}
            ids = sorted(table.scan(snapshot_id=snapshot.snapshot_id).to_arrow()["id"].to_pylist())
            trace = (f"commit: {label}\noperation: {snapshot.summary.operation.value}\n"
                     f"sequence number: {snapshot.sequence_number}\nids: {ids}")
            say(f"=== Version {i + 1}\n{trace}")
            case(f"Version {i + 1}", note=notes[i], trace=trace, lanes=[{"title": "Data files", "tiles": [
                {"name": n, "sub": f"{rowcount[n]} rows", "state": "read" if n in live else "skipped"} for _, n in universe]}])

        # A timestamp picks the last snapshot committed at or before it.
        middle = (history[1].timestamp_ms + history[2].timestamp_ms) // 2
        picked = table.snapshot_as_of_timestamp(middle)
        say("=== As of a time between versions 2 and 3")
        say("picked version", [s.snapshot_id for s in history].index(picked.snapshot_id) + 1)
        path = table.metadata_location.removeprefix("file://")
        db = duck()
        for i, snapshot in enumerate(history, 1):
            sql = f"SELECT count(*), sum(amount) FROM iceberg_scan('{path}', snapshot_from_id := {snapshot.snapshot_id})"
            say("DuckDB version", i, db.execute(sql).fetchall()[0])

        # Expire everything except the current snapshot. PyIceberg changes metadata only.
        data = root / "shop/orders/data"
        on_disk = {p.name for p in data.iterdir()}
        table.maintenance.expire_snapshots().by_ids([s.snapshot_id for s in history[:-1]]).commit()
        table = catalog.load_table("shop.orders")
        live = {f.file_path.rsplit("/", 1)[-1] for f in files(table.current_snapshot())}
        still = {p.name for p in data.iterdir()}
        lines = [f"snapshots in metadata: {len(table.metadata.snapshots)}", f"data files on disk: {len(still)}",
                 f"data files the table uses: {len(live)}"]
        for name in sorted(on_disk, key=lambda n: names('data', n)):
            lines.append(f"{names('data', name)}: {'in use' if name in live else 'no snapshot needs it'}")
        say("=== After expiry\n" + "\n".join(lines))
        case("After expiry", note="Versions 1 to 3 are gone from the metadata. No snapshot needs data-1 any more, so a cleanup job may delete it.",
             trace="\n".join(lines), lanes=[{"title": "Data files", "tiles": [
                 {"name": names("data", n), "sub": f"{rowcount[names('data', n)]} rows", "state": "live" if n in live else "expired"}
                 for n in sorted(on_disk, key=lambda n: names("data", n))]}])
        try:
            table.scan(snapshot_id=history[0].snapshot_id).to_arrow()
        except Exception as error:
            say("Reading version 1 now fails:", type(error).__name__, str(error).split(":")[0])


run("history", main)
