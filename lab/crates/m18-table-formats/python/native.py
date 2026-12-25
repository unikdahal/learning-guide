"""Article: Reading Iceberg from a native engine. Give iceberg-rust tables with every kind of delete.
Run from lab/: python3 crates/m18-table-formats/python/native.py
"""
import re
import subprocess

import pyarrow as pa

from common import CRATE, duck, run, warehouse
from crafted import CraftedTable
from vectors import dv_blob, puffin

COLUMNS = [(1, "id", "long", pa.int64()), (2, "city", "string", pa.string())]
MANIFEST = CRATE.parents[1] / "iceberg-native/Cargo.toml"


def main(say, case):
    db = duck()

    def read(label, note, path, minimum=None):
        command = ["cargo", "run", "-q", "--manifest-path", str(MANIFEST), "--", path] + ([str(minimum)] if minimum else [])
        done = subprocess.run(command, capture_output=True, text=True)
        text = done.stdout.strip() or done.stderr.strip().splitlines()[-1]
        where = f" WHERE id >= {minimum}" if minimum else ""
        expect = db.execute(f"SELECT id, city FROM iceberg_scan('{path}'){where} ORDER BY id, city").fetchall()
        mine = sorted((int(a), b or None) for a, b in re.findall(r"\| (\d+) +\| (\w*) +\|", text))
        verdict = "DuckDB returns the same rows" if mine == expect else f"DuckDB returns {expect}"
        say(f"=== {label}\n{text}\n{verdict}")
        tasks = re.findall(r"task (\S+) deletes \[(.*)\]", text)
        case(label, note=note, code=f"id >= {minimum}" if minimum else None, trace=text + "\n" + verdict, lanes=[{"title": "Scan tasks", "tiles": [
            {"name": f, "sub": "with " + d.replace('"', "") if d else "no deletes", "state": "read"} for f, d in tasks]}])

    with warehouse() as (root, _):
        t = CraftedTable(root / "v2", COLUMNS)
        a = t.data("A.parquet", {"id": [1, 2, 3, 4], "city": ["Pune", "Delhi", "Pune", "Agra"]})
        b = t.data("B.parquet", {"id": [5, 6], "city": ["Agra", "Surat"]})
        path = t.commit([a, b])
        read("Plain", "Two data files become two tasks. Nothing has been deleted.", path)
        path = t.commit([t.position_deletes("P.parquet", [("A.parquet", 1)])], operation="delete")
        read("Position delete", "This position delete file does not name its data file in the manifest, so the planner attaches it to both tasks.", path)
        path = t.commit([t.equality_deletes("E.parquet", [1], {"id": [3]}), t.data("C.parquet", {"id": [3], "city": ["Surat"]})], operation="overwrite")
        read("Equality delete", "The equality delete goes to the two older files. File C was added in the same commit, so its task does not get it.", path)
        read("With a filter", "The filter runs together with the deletes inside the Parquet reader. All three files are still planned, because these manifests carry no column bounds.", path, 4)

        v = CraftedTable(root / "v3", COLUMNS, version=3)
        v.commit([v.data("A.parquet", {"id": [1, 2, 3, 4], "city": ["Pune", "Delhi", "Pune", "Agra"]}), v.data("B.parquet", {"id": [5, 6], "city": ["Agra", "Surat"]})])
        blob = dv_blob([1, 2])
        offset, = puffin(root / "v3/data/dv.puffin", [(v.uri("A.parquet"), blob, 2)])
        path = v.commit([v.vector("dv.puffin", "A.parquet", blob, offset, 2)], operation="delete")
        read("Deletion vector", "A deletion vector names its data file, so only the task for file A gets it.", path)

        n = CraftedTable(root / "nulls", COLUMNS)
        n.commit([n.data("A.parquet", {"id": [1, 2, 3], "city": ["Pune", None, "Agra"]})])
        path = n.commit([n.equality_deletes("E.parquet", [2], {"city": ["Pune"]})], operation="delete")
        read("Null city", "The delete says city = Pune. A null city is not equal to Pune, so order 2 must stay.", path)


if __name__ == "__main__":
    run("native", main)
