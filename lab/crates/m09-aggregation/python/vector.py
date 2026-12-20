"""Lab: a vectorized hash aggregate in Rust. Check the same meter batches in DuckDB.
Run from lab/: python3 crates/m09-aggregation/python/vector.py
"""
import duckdb

a = [(7, 5), (3, None), (7, -5), (None, 4)]
b = [(3, None), (None, 2), (7, 6), (1, None)]
c = [(1, -2), (7, None)]
sql = "SELECT meter, count(delta) AS n, sum(delta) AS net FROM readings GROUP BY meter ORDER BY meter NULLS FIRST"
db = duckdb.connect()
print("DuckDB", duckdb.__version__)
for name, rows in [("Overlap", a+b), ("Reverse", b+a), ("Batches", a+b+c), ("Zero", a), ("Empty", [])]:
    db.execute("CREATE OR REPLACE TABLE readings(meter BIGINT, delta BIGINT)")
    if rows:
        db.executemany("INSERT INTO readings VALUES (?, ?)", rows)
    print(name, sql, db.execute(sql).fetchall())
    print(db.execute("EXPLAIN " + sql).fetchone()[1].rstrip())
