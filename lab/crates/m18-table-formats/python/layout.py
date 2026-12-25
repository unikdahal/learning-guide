"""Article: Sorting, clustering and Z-order. Check file skipping with real Iceberg tables.
Run from lab/: python3 crates/m18-table-formats/python/layout.py
The same 65,536 rows are written as 64 files in four orders. PyIceberg plans each query and DuckDB runs it.
"""
import re

import numpy as np
import pyarrow as pa

from common import duck, run, warehouse

SIDE = 256


def z_order(x, y):
    key = np.zeros_like(x)
    for bit in range(8):
        key |= ((x >> bit) & 1) << (2 * bit + 1) | ((y >> bit) & 1) << (2 * bit)
    return key


def main(say, case):
    db = duck()
    schema = pa.schema([("x", pa.int64()), ("y", pa.int64())])
    x, y = (a.ravel() for a in np.meshgrid(np.arange(SIDE), np.arange(SIDE), indexing="ij"))
    orders = [("Arrival order", np.random.default_rng(18).permutation(SIDE * SIDE), "Every file spans nearly the whole range of both columns, so its bounds rule nothing out."),
              ("Sorted by x, y", np.lexsort((y, x)), "Each file covers four values of x and every value of y. Perfect for x, useless for y alone."),
              ("Z-order", np.argsort(z_order(x, y)), "Each file is a 32 by 32 square. A filter on either column keeps 8 of 64 files."),
              ("Z-order, 1,000 rows", np.argsort(z_order(x, y)), "The same order cut into files of 1,000 rows. Files no longer line up with the squares, so some cover two distant blocks.")]
    queries = ["x = 100", "y = 100", "x = 100 and y = 100", "x >= 64 and x < 128", "y >= 64 and y < 128"]
    for name, order, note in orders:
        size = 1000 if "1,000" in name else 1024
        with warehouse() as (root, catalog):
            table = catalog.create_table("shop.points", schema=schema)
            chunks = [order[i:i + size] for i in range(0, SIDE * SIDE, size)]
            with table.transaction() as tx:
                for c in chunks:
                    tx.append(pa.table({"x": x[c], "y": y[c]}, schema=schema))
            table.refresh()
            path = table.metadata_location.removeprefix("file://")
            lines, tiles = [f"files: {len(chunks)}"], []
            for q in queries:
                planned = len(list(table.scan(row_filter=q).plan_files()))
                plan = db.execute(f"EXPLAIN ANALYZE SELECT count(*) FROM iceberg_scan('{path}') WHERE {q}").fetchall()[0][1]
                read = re.search(r"Total Files Read: (\d+)", plan)
                lines.append(f"{q:<24}planned {planned:>2}, read by DuckDB {int(read[1]) if read else 0:>2}")
                tiles.append({"name": q, "sub": f"{planned} of {len(chunks)} files", "state": "read"})
            say(f"=== {name}\n" + "\n".join(lines))
            case(name, note=note, trace="\n".join(lines), lanes=[{"title": "Files kept by each query", "tiles": tiles}])


run("layout", main)
