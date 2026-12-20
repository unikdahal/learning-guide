"""External merge sort. Verify the complete DuckDB output and inspect temporary storage.
Run from lab/: python3 crates/m10-sorting-windows/python/spill.py
"""
import json
from pathlib import Path
from tempfile import TemporaryDirectory

import duckdb

sql = "SELECT slot, parcel FROM depot ORDER BY slot"
n = 1 << 20
print("DuckDB", duckdb.__version__)
for limit in (64, 32, 16, 8):
    with TemporaryDirectory() as folder, duckdb.connect() as db:
        db.execute("SET threads=1")
        db.execute(f"SET memory_limit='{limit}MiB'")
        db.execute(f"SET temp_directory='{folder}/spill'")
        db.execute(f"CREATE VIEW depot AS SELECT i*65537%{n} AS slot,i AS parcel FROM range({n}) t(i)")
        print("===", limit, "MiB")
        print(sql)
        print(db.execute("EXPLAIN " + sql).fetchone()[1].rstrip())
        path = Path(folder) / "profile.json"
        db.execute("SET enable_profiling='json'")
        db.execute(f"SET profiling_output='{path}'")
        try:
            cur = db.execute(sql)
            count = 0
            while rows := cur.fetchmany(4096):
                for slot, parcel in rows:
                    assert slot == count and 0 <= parcel < n and parcel * 65537 % n == slot
                    if count < 3 or count >= n - 3:
                        print(slot, "|", parcel)
                    count += 1
            assert count == n
            print("Verified", count, "rows")
            print("system.peak_temp_dir_size", json.loads(path.read_text())["system"]["peak_temp_dir_size"])
        except duckdb.OutOfMemoryException as exc:
            print(str(exc).splitlines()[0])
