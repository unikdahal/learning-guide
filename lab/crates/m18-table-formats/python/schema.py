"""Article: Schema evolution. Rename, drop and re-add columns, then compare lookup by ID and by name.
Run from lab/: python3 crates/m18-table-formats/python/schema.py
"""
import json

import pyarrow as pa
import pyarrow.parquet as pq
from pyiceberg.types import DoubleType, LongType, StringType

from common import duck, run, warehouse


def main(say, case):
    with warehouse() as (root, catalog):
        first = pa.schema([("id", pa.int64()), ("price", pa.float64()), ("note", pa.string()), ("units", pa.int32())])
        table = catalog.create_table("shop.orders", schema=first)
        table.append(pa.table({"id": [1, 2], "price": [9.5, 20.0], "note": ["gift", "rush"], "units": [1, 2]}, schema=first))
        old = next(iter(table.scan().plan_files())).file.file_path.removeprefix("file://")

        def fields():
            return [(f.field_id, f.name, str(f.field_type)) for f in table.schema().fields]

        def show(label, note, code):
            stored = {f.metadata[b"PARQUET:field_id"].decode(): f.name for f in pq.read_schema(old)}
            by_id = [r for r in table.scan().to_arrow().to_pylist() if r["id"] in (1, 2)]
            raw = pq.read_table(old).to_pylist()
            by_name = [{name: row.get(name) for _, name, _ in fields()} for row in raw]
            lines = ["table schema: " + ", ".join(f"{i}: {n} {t}" for i, n, t in fields()),
                     "names in the first file: " + ", ".join(f"{i}: {n}" for i, n in stored.items()),
                     "matched by ID:", *("  " + json.dumps(r) for r in by_id),
                     "matched by name:", *("  " + json.dumps(r) for r in by_name)]
            say(f"=== {label}\n" + "\n".join(lines))
            tiles = []
            for i, n, t in fields():
                column = stored.get(str(i))
                state = "read" if column else "ignored"
                tiles.append({"name": f"{i}: {n}", "sub": f"file column {column}" if column else "not in this file, reads as null", "state": state})
            case(label, note=note, code=code, trace="\n".join(lines),
                 lanes=[{"title": "Table columns, looked up in the first data file", "tiles": tiles}])

        show("Start", "Names and IDs agree. Both ways of matching give the same rows.", None)
        with table.update_schema() as u:
            u.rename_column("price", "amount")
        show("Rename", "Field 2 is still field 2. A reader that matched names would lose every old price.", "rename price to amount")
        with table.update_schema() as u:
            u.delete_column("note")
        with table.update_schema() as u:
            u.add_column("note", StringType())
        show("Drop, then add", "The new note is field 5. The old text belongs to field 3 and stays hidden. Matching by name would bring deleted values back.",
             "drop note; add note string")
        with table.update_schema() as u:
            u.update_column("units", LongType())
            u.move_first("units")
        show("Widen and move", "The file still stores a 4-byte integer. The reader widens it, and column order is only a matter of the schema.",
             "units int to long, moved first")
        say("=== A change that is refused")
        try:
            with table.update_schema() as u:
                u.update_column("amount", LongType())
        except Exception as error:
            say(type(error).__name__ + ":", error)
        current = {f.name: f.field_type for f in table.schema().fields}
        assert isinstance(current["amount"], DoubleType)
        data = {"units": [3], "id": [3], "amount": [7.25], "note": ["new"]}
        table.append(pa.table(data, schema=table.schema().as_arrow()))
        path = table.metadata_location.removeprefix("file://")
        say("=== Both files\nPyIceberg:", table.scan().to_arrow().sort_by("id").to_pylist())
        say("DuckDB:", duck().execute(f"SELECT * FROM iceberg_scan('{path}') ORDER BY id").fetchall())
        say("schemas kept in metadata:", len(table.metadata.schemas), "| data files:", len(list(table.scan().plan_files())))


run("schema", main)
