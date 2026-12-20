"""Approximate quantiles. Compare continuous p99, DuckDB t-digest and merged KLL.
Run from lab/: python3 crates/m09-aggregation/python/latency.py
"""
from importlib.metadata import version

import duckdb
from datasketches import kll_floats_sketch

db = duckdb.connect()
db.execute("SET threads=1")
print("DuckDB", duckdb.__version__, "Apache DataSketches", version("datasketches"))
print("KLL single-sided normalized rank error", kll_floats_sketch.get_normalized_rank_error(200, False))
sql = "SELECT quantile_cont(ms, 0.99), approx_quantile(ms, 0.99) FROM requests"
for name, fast in [("Flat", 10001), ("Below", 9901), ("Above", 9900)]:
    db.execute(f"""CREATE OR REPLACE TABLE requests AS
        SELECT CASE WHEN i < {fast} THEN 10.0 ELSE 1010.0 END::DOUBLE AS ms
        FROM range(10001) t(i)""")
    print(name, sql, db.execute(sql).fetchone())
    print(db.execute("EXPLAIN " + sql).fetchone()[1].rstrip())
    for trial in range(5):
        left, right = kll_floats_sketch(200), kll_floats_sketch(200)
        for i in range(10001):
            (left if i % 2 == 0 else right).update(10.0 if i < fast else 1010.0)
        left.merge(right)
        print(name, "KLL k=200", left.n, "rows", left.num_retained, "retained", left.get_quantile(0.99), "ms")
