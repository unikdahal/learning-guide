"""Spilling aggregation. Compare DuckDB query-wide temporary storage with two input orders.
Run from lab/: python3 crates/m09-aggregation/python/overflow.py
"""
import json
from pathlib import Path
from tempfile import TemporaryDirectory

import duckdb

sql = "SELECT count(*) AS accounts, min(net) AS low, max(net) AS high, sum(net) AS total FROM (SELECT account, sum(delta) AS net FROM ledger GROUP BY account) AS balances"
print("DuckDB", duckdb.__version__)
for label, limit, paired in [("Roomy", 64, False), ("Split", 16, False), ("Pairs", 16, True)]:
    with TemporaryDirectory() as folder, duckdb.connect() as db:
        db.execute("SET threads=1")
        db.execute(f"SET memory_limit='{limit}MiB'")
        db.execute(f"SET temp_directory='{folder}/spill'")
        key, phase = ("i // 2", "i % 2") if paired else ("i % 262144", "i // 262144")
        db.execute(f"""CREATE VIEW ledger AS SELECT {key} AS account,
                   CASE WHEN {phase}=0 THEN 10 ELSE -7 END::BIGINT AS delta FROM range(524288) t(i)""")
        print("===", label, limit, "MiB")
        print(db.execute("EXPLAIN " + sql).fetchone()[1].rstrip())
        path = Path(folder) / "profile.json"
        db.execute("SET enable_profiling='json'")
        db.execute(f"SET profiling_output='{path}'")
        print(sql, db.execute(sql).fetchall())
        print("system.peak_temp_dir_size", json.loads(path.read_text())["system"]["peak_temp_dir_size"])
