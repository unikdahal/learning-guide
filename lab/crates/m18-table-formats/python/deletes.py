"""Article: Row-level deletes. Position and equality deletes, with their sequence number rules.
Run from lab/: python3 crates/m18-table-formats/python/deletes.py
"""
import pyarrow as pa
from pyiceberg.table import StaticTable

from common import duck, run, warehouse
from crafted import CraftedTable

COLUMNS = [(1, "id", "long", pa.int64()), (2, "city", "string", pa.string())]
KIND = {0: "data", 1: "position deletes", 2: "equality deletes"}


def main(say, case):
    with warehouse() as (root, _):
        table, db = CraftedTable(root / "orders", COLUMNS), duck()
        contents = {}

        def data(name, ids, cities):
            contents[name] = "ids " + ", ".join(map(str, ids))
            return table.data(name, {"id": ids, "city": cities})

        def positions(name, pairs):
            contents[name] = "; ".join(f"{f} row {p}" for f, p in pairs)
            return table.position_deletes(name, pairs)

        def equal(name, ids):
            contents[name] = "id = " + ", ".join(map(str, ids))
            return table.equality_deletes(name, [1], {"id": ids})

        def look(label, note, path, applied):
            rows = db.execute(f"SELECT id, city FROM iceberg_scan('{path}') ORDER BY id, city").fetchall()
            try:
                mine = StaticTable.from_metadata(path).scan().to_arrow().to_pylist()
                other = sorted((r["id"], r["city"]) for r in mine)
                assert other == rows
                other = "same rows"
            except ValueError as error:
                other = "refuses: " + str(error).split(":")[0]
            lines = [f"{'seq':<4}{'file':<8}{'kind':<18}contents"]
            for s, f in table.live:
                name = f["file_path"].rsplit("/", 1)[-1].removesuffix(".parquet")
                lines.append(f"{s:<4}{name:<8}{KIND[f['content']]:<18}{contents[name + '.parquet'].replace('.parquet', '')}")
            trace = "\n".join(lines + ["", "DuckDB 2.0.0: " + ", ".join(f"({i}, {c})" for i, c in rows), "PyIceberg 0.12.0: " + other])
            say(f"=== {label}\n{trace}")
            lanes = []
            for kind, title in ((0, "Data files"), (None, "Delete files")):
                tiles = []
                for s, f in table.live:
                    if (f["content"] == 0) == (kind == 0):
                        name = f["file_path"].rsplit("/", 1)[-1]
                        tiles.append({"name": name.removesuffix(".parquet"), "sub": f"seq {s}; {contents[name].replace('.parquet', '')}",
                                      "state": "live" if kind == 0 else applied.get(name, "applies")})
                if tiles:
                    lanes.append({"title": title, "tiles": tiles})
            case(label, note=note, lanes=lanes, trace=trace)

        path = table.commit([data("A.parquet", [1, 2, 3, 4], ["Pune", "Delhi", "Pune", "Agra"])])
        look("Commit 1", "One data file with four rows. Rows are numbered from 0, so order 2 is row 1.", path, {})
        path = table.commit([positions("P.parquet", [("A.parquet", 1)])], operation="delete")
        look("Commit 2", "A position delete names file A and row 1. File A itself has not changed.", path, {})
        path = table.commit([equal("E.parquet", [3]), data("B.parquet", [3], ["Surat"])], operation="overwrite")
        look("Commit 3", "Order 3 moves to Surat. The equality delete has sequence 3, so it removes id 3 from file A (sequence 1) but not from file B, which is just as new.", path, {})
        path = table.commit([data("C.parquet", [3, 5], ["Delhi", "Pune"])])
        look("Commit 4", "A later file also contains id 3. The old equality delete does not reach forward, so the table now has two rows with id 3.", path, {})
        # The same change, but the writer gives the new row the old sequence number by mistake.
        wrong = CraftedTable(root / "wrong", COLUMNS)
        a = wrong.data("A.parquet", {"id": [1, 2, 3, 4], "city": ["Pune", "Delhi", "Pune", "Agra"]})
        b = wrong.data("B.parquet", {"id": [3], "city": ["Surat"]})
        wrong.commit([a, b])
        path = wrong.commit([wrong.equality_deletes("E.parquet", [1], {"id": [3]})], operation="delete")
        say("=== New row committed before the equality delete")
        say(db.execute(f"SELECT id, city FROM iceberg_scan('{path}') ORDER BY id").fetchall())


run("deletes", main)
