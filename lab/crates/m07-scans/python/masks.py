"""Article: Bitmaps and selection vectors in filters. Compare nullable Arrow selections.
Run from lab/: python3 crates/m07-scans/python/masks.py
"""
import duckdb
import pyarrow as pa
import pyarrow.compute as pc

orders = pa.table({"id": range(100, 110),
                   "flag": [True, None, False, True, False, None, False, True, None, True]})
print("DuckDB", duckdb.__version__, "PyArrow", pa.__version__)
db = duckdb.connect()
db.register("orders", orders)
for test in ["flag", "NOT flag", "flag IS NULL", "flag IS NOT FALSE", "flag AND NOT flag"]:
    sql = f"SELECT id FROM orders WHERE {test} ORDER BY id"
    print(sql)
    rows = db.execute(sql).fetchall()
    print("DuckDB", rows)
    print(db.execute("EXPLAIN " + sql).fetchone()[1])
    mask = db.sql(f"SELECT {test} FROM orders ORDER BY id").to_arrow_table()[0]
    for mode in ("drop", "emit_null"):
        values = pc.filter(orders["id"], mask, null_selection_behavior=mode).to_pylist()
        print(mode, values)
        if mode == "drop":
            assert values == [v[0] for v in rows]
print("Repeated gather", pc.take(orders["id"], pa.array([9, 0, 9])).to_pylist())
