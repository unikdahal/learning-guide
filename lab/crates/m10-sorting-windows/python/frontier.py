"""Dynamic filters from top-K. Record DuckDB scan profiles for the same score layouts.
Run from lab/: python3 crates/m10-sorting-windows/python/frontier.py
"""
import json
from pathlib import Path
from tempfile import TemporaryDirectory

import duckdb

print("DuckDB", duckdb.__version__)
for case, expr in [("NoAhead", "(31-i//8192)*8192+i%8192"), ("Early", "(31-i//8192)*8192+i%8192"), ("Late", "i"), ("Spread", "(i%8192)*32+i//8192")]:
    with TemporaryDirectory() as folder, duckdb.connect() as db:
        db.execute("SET threads=1")
        if case == "NoAhead":
            db.execute("SET read_ahead_depth=0")
        db.execute(f"COPY (SELECT {expr} AS score FROM range(262144) t(i)) TO '{folder}/scores.parquet' (FORMAT PARQUET, ROW_GROUP_SIZE 8192)")
        db.execute(f"CREATE VIEW scores AS FROM read_parquet('{folder}/scores.parquet')")
        sql = "SELECT score FROM scores ORDER BY score DESC LIMIT 3"
        print("===", case)
        print("Groups, min and max rows", db.execute(f"SELECT count(*), min(row_group_num_rows), max(row_group_num_rows) FROM parquet_metadata('{folder}/scores.parquet')").fetchone())
        print(sql)
        print(db.execute("EXPLAIN " + sql).fetchone()[1].rstrip())
        path = Path(folder) / "profile.json"
        db.execute("SET enable_profiling='json'")
        db.execute(f"SET profiling_output='{path}'")
        print(db.execute(sql).fetchall())
        node = json.loads(path.read_text())["operator"][0]
        while node.get("children"):
            node = node["children"][0]
        for key in ("total_row_groups_to_scan", "row_groups_scanned", "rows_scanned", "intermediate_rows", "bytes_scanned"):
            print(key, node[key])
