"""Article: Caching metadata and data. Replace local Parquet under a DuckDB connection.
Run from lab/: python3 crates/m07-scans/python/reuse.py
"""
import os
from pathlib import Path
from tempfile import TemporaryDirectory

import duckdb
import pyarrow as pa
import pyarrow.parquet as pq


def write(path, first):
    temp = path.with_name("next.parquet")
    pq.write_table(pa.table({"id": [first, first + 1]}), temp, compression=None)
    os.utime(temp, (1700000000, 1700000000))
    temp.replace(path)


def session(local):
    conn = duckdb.connect()
    conn.execute(f"SET cache_local_files = {local}")
    conn.execute("SET validate_external_file_cache = 'VALIDATE_ALL'")
    return conn


print("DuckDB", duckdb.__version__, "PyArrow", pa.__version__)
with TemporaryDirectory() as directory:
    path = Path(directory) / "orders.parquet"
    for local in [False, True]:
        print("cache_local_files", local)
        write(path, 1)
        db = session(local)
        for name in ["First", "Repeat", "Absent", "Replaced", "Fresh", "Changed"]:
            if name == "Replaced":
                write(path, 3)
            if name == "Changed":
                os.utime(path, (1700000060, 1700000060))
            conn = session(local) if name == "Fresh" else db
            sql = "SELECT id FROM read_parquet(?) " + (
                "ORDER BY id" if name in ["First", "Repeat"] else "WHERE id = 3")
            print("===", name, path.stat().st_size, path.stat().st_mtime_ns)
            print(sql, conn.execute(sql, [str(path)]).fetchall())
            print("Direct", pq.read_table(path).to_pydict())
            print("Cache", conn.execute(
                "SELECT nr_bytes, loaded, spilled FROM duckdb_external_file_cache() ORDER BY 1"
            ).fetchall())
            print(conn.execute("EXPLAIN " + sql, [str(path)]).fetchone()[1])
            if conn is not db:
                conn.close()
        db.close()
