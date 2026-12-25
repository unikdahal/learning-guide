"""Article: The Apache Iceberg metadata tree. Commit three appends and look at every file written.
Run from lab/: python3 crates/m18-table-formats/python/tree.py
Add --fixture to refresh the table that the Rust walker reads.
"""
import json
import shutil
import sys

import pyarrow as pa

from common import CRATE, Names, duck, run, warehouse

SCHEMA = pa.schema([("id", pa.int64()), ("city", pa.string()), ("amount", pa.int64())])
BATCHES = [
    ([1, 2, 3], ["Pune", "Delhi", "Pune"], [10, 20, 30]),
    ([4, 5, 6], ["Delhi", "Delhi", "Agra"], [40, 50, 60]),
    ([7, 8, 9], ["Pune", "Agra", "Agra"], [70, 80, 90]),
]


def main(say, case):
    with warehouse() as (root, catalog):
        table = catalog.create_table("shop.orders", schema=SCHEMA, properties={"format-version": "2"})
        home = root / "shop/orders"
        names, before = Names(), set()

        def kind(path):
            if path.suffix == ".json":
                return "metadata"
            if path.name.startswith("snap-"):
                return "list"
            return "manifest" if path.suffix == ".avro" else "data"

        def look(label, note):
            nonlocal before
            now = {p for p in home.rglob("*") if p.is_file()}
            for p in sorted(now - before, key=lambda p: (kind(p), p.stat().st_mtime_ns)):
                names(kind(p), p)
            reachable = {table.metadata_location.rsplit("/", 1)[-1]}
            snapshot = table.current_snapshot()
            if snapshot:
                reachable.add(snapshot.manifest_list.rsplit("/", 1)[-1])
                for m in snapshot.manifests(table.io):
                    reachable.add(m.manifest_path.rsplit("/", 1)[-1])
                    reachable |= {e.data_file.file_path.rsplit("/", 1)[-1] for e in m.fetch_manifest_entry(table.io)}
            lanes, lines = [], []
            for k, title in (("metadata", "Table metadata (JSON)"), ("list", "Manifest lists (Avro)"),
                             ("manifest", "Manifests (Avro)"), ("data", "Data files (Parquet)")):
                tiles = []
                for p in sorted((p for p in now if kind(p) == k), key=lambda p: names(k, p)):
                    size = p.stat().st_size
                    state = "new" if p not in before else "unchanged"
                    use = "current" if p.name in reachable else "older version"
                    tiles.append({"name": names(k, p), "sub": f"{size:,} bytes, {use}", "state": state})
                    lines.append(f"{names(k, p):<11}{size:>6} bytes  {state:<10} {use}")
                if tiles:
                    lanes.append({"title": title, "tiles": tiles})
            say(f"=== {label}")
            say("\n".join(lines))
            case(label, note=note, lanes=lanes, trace="\n".join(lines))
            before = now

        look("Create", "An empty table is one JSON file and a row in the catalog that names it.")
        for i, (ids, cities, amounts) in enumerate(BATCHES, 1):
            table.append(pa.table({"id": ids, "city": cities, "amount": amounts}, schema=SCHEMA))
            look(f"Append {i}", {
                1: "One append writes one file at every level, from the bottom up.",
                2: "Four new files again. Manifest 1 and data 1 are reused by the new manifest list.",
                3: "The commit still writes four files. Everything older stays exactly as it was.",
            }[i])
        db = duck()
        path = table.metadata_location.removeprefix("file://")
        say("=== DuckDB", db.execute("SELECT version()").fetchone()[0])
        say(db.execute(f"SELECT count(*), sum(amount) FROM iceberg_scan('{path}')").fetchall())
        meta = json.loads(open(path).read())
        say("=== Keys of the current metadata file")
        say(", ".join(sorted(meta)))
        say("snapshots:", len(meta["snapshots"]), "| schemas:", len(meta["schemas"]), "| partition specs:", len(meta["partition-specs"]))
        if "--fixture" in sys.argv:
            target = CRATE / "fixtures/orders"
            shutil.rmtree(target, ignore_errors=True)
            shutil.copytree(home, target)
            shutil.copy(path, target / "metadata/current.metadata.json")


run("tree", main)
