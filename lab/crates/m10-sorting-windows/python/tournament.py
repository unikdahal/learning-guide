"""K-way merge with tournament trees. Check ties under DuckDB SQL ordering.
Run from lab/: python3 crates/m10-sorting-windows/python/tournament.py
"""
import duckdb

print("DuckDB", duckdb.__version__)
duckdb.execute("SET threads=1")
duckdb.execute("CREATE TABLE events AS SELECT * FROM (VALUES (2,0),(2,0),(2,0),(2,1),(2,1),(2,2),(2,2),(2,3)) t(tick,lane)")
for order in ("tick", "tick,lane"):
    sql = "SELECT tick,lane FROM events ORDER BY " + order
    print(sql)
    print(duckdb.execute("EXPLAIN " + sql).fetchone()[1].rstrip())
    print(duckdb.execute(sql).fetchall())
