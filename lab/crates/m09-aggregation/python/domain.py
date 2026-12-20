"""Low vs high cardinality grouping. Probe DuckDB's perfect hash threshold.
Run from lab/: python3 crates/m09-aggregation/python/domain.py
"""
import duckdb

db = duckdb.connect()
print("DuckDB", duckdb.__version__)
print("perfect_ht_threshold", db.execute("SELECT current_setting('perfect_ht_threshold')").fetchone()[0])
sql = "SELECT count(*) AS groups_seen, min(n) AS smallest, max(n) AS largest, sum(n) AS tickets FROM (SELECT desk, count(*) AS n FROM queue GROUP BY desk) AS sizes"
for name, distinct, last in [
    ("Dense", 8, 7), ("Edge", 8, 4093), ("Beyond", 8, 4094),
    ("Wide", 8, 7000000), ("Unique", 4096, 4095),
]:
    db.execute(f"""CREATE OR REPLACE TABLE queue AS SELECT
        CASE WHEN i % {distinct} = {distinct - 1} THEN {last}
        ELSE i % {distinct} END AS desk FROM range(4096) t(i)""")
    print("===", name)
    print(sql, db.execute(sql).fetchall())
    print(db.execute("EXPLAIN " + sql).fetchone()[1].rstrip())
