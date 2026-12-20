"""Top-K with heaps. Inspect DuckDB plans near the Top N threshold.
Run from lab/: python3 crates/m10-sorting-windows/python/bids.py
"""
import duckdb

print("DuckDB", duckdb.__version__)
duckdb.execute("CREATE TABLE bids AS SELECT * FROM (VALUES (45,7),(60,9),(30,4),(45,3),(12,1),(90,5),(60,2),(60,8)) t(amount,id)")
for limit, skip in [(3, 0), (3, 2), (9, 0), (5000, 0), (5001, 0)]:
    sql = f"SELECT amount,id FROM bids ORDER BY amount DESC,id ASC LIMIT {limit} OFFSET {skip}"
    print("===", sql)
    print(duckdb.execute("EXPLAIN " + sql).fetchone()[1].rstrip())
    print(duckdb.execute(sql).fetchall())
