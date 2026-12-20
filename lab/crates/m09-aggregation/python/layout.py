"""Designing the aggregation hash table. Check four key layouts with DuckDB.
Run from lab/: python3 crates/m09-aggregation/python/layout.py
"""
import duckdb

db = duckdb.connect()
print("DuckDB", duckdb.__version__)
sql = "SELECT count(*) AS groups_seen, sum(net) AS total FROM (SELECT account, sum(amount) AS net FROM sales GROUP BY account) AS daily"
for label, width, distinct in [("Integer", 0, 512), ("Short", 8, 512), ("Long", 128, 512), ("Repeat", 128, 8)]:
    key = f"i % {distinct}"
    if width:
        key = f"lpad(CAST({key} AS VARCHAR), {width}, '0')"
    db.execute(f"""CREATE OR REPLACE TABLE sales AS SELECT {key} AS account,
                CASE WHEN i % 13 <> 0 THEN i % 5 - 1 END AS amount FROM range(1024) AS t(i)""")
    print(label, sql, db.execute(sql).fetchall())
    print(db.execute("EXPLAIN " + sql).fetchone()[1])
