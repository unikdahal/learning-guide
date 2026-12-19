"""Article: Bloom filters for pruning. Inspect DuckDB probes and compare PyArrow.
Run from lab/: python3 crates/m07-scans/python/bloom.py
"""
import duckdb
import pyarrow as pa
import pyarrow.parquet as pq
from fixture import fixture

with fixture("bloom") as (path, cases):
    print("DuckDB", duckdb.__version__, "PyArrow", pa.__version__)
    db = duckdb.connect()
    db.read_parquet(str(path)).create_view("orders")
    for name, sql in cases:
        print("===", name, sql)
        col = sql.split(" WHERE ")[1].split()[0]
        value = 0.0 if col == "amount" else int(sql.split()[-1])
        print("DuckDB", db.execute(sql).fetchall())
        print("PyArrow", pq.read_table(path, columns=["sku"], filters=[(col, "=", value)]).to_pydict())
        print("Excluded", db.execute(
            "SELECT row_group_id, bloom_filter_excludes FROM parquet_bloom_probe(?, ?, ?) ORDER BY 1",
            [str(path), col, value]).fetchall())
        print(db.execute("EXPLAIN " + sql).fetchone()[1])
