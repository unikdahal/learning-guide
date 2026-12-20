"""Article: "Grace hash join" (the PostgreSQL and DuckDB part of its "In real engines" section).
The join of the Rust example's shape: 4,194,304 build rows and 16,777,216 probe rows of (key, payload), keys random in
[0, 8,388,608), single-threaded.
  PostgreSQL 16: the Hash Join at work_mem from 1 GB down to 1 MB: Batches (its partitions), temp blocks written, time.
  DuckDB 2.0.1:  the hash join at memory_limit from 4 GB down to 64 MB: time, and whether it finished.
Usage: python3 grace_engines.py      (PostgreSQL at /tmp/pg, port 5433, database m08)
"""
import re, shutil, statistics, subprocess, time
import duckdb

B, P, RANGE = 4_194_304, 16_777_216, 8_388_608
psql = ["psql", "-v", "ON_ERROR_STOP=1", "-h", "/tmp/pg", "-p", "5433", "-U", "postgres", "-d", "m08", "-X", "-q", "-At", "-F", " "]
PRE = "SET max_parallel_workers_per_gather = 0; SET jit = off;\n"
Q = "SELECT count(*) FROM gp p JOIN gb b ON b.k = p.k"


def pg(sql, settings=""):
    return subprocess.run(psql, input=PRE + settings + sql, text=True, check=True, capture_output=True).stdout


pg(f"""
DROP TABLE IF EXISTS gb; DROP TABLE IF EXISTS gp;
CREATE TABLE gb AS SELECT abs(hashint8(i)) % {RANGE} AS k, abs(hashint8(i + {P})) % 1000 AS v FROM generate_series(0::bigint, {B - 1}) AS t(i);
CREATE TABLE gp AS SELECT abs(hashint8(i + {2 * P})) % {RANGE} AS k, abs(hashint8(i + {3 * P})) % 1000 AS v FROM generate_series(0::bigint, {P - 1}) AS t(i);
VACUUM ANALYZE gb; VACUUM ANALYZE gp;
""")
for wm in ["1GB", "256MB", "64MB", "16MB", "4MB", "1MB"]:
    out = pg("EXPLAIN (ANALYZE, BUFFERS, TIMING OFF, COSTS OFF) " + Q + ";", f"SET work_mem = '{wm}'; SET enable_mergejoin = off;\n")
    ms = float(re.search(r"Execution Time: ([\d.]+) ms", out).group(1))
    hb = re.search(r"Buckets: (\d+)\s+Batches: (\d+)\s+Memory Usage: (\d+)kB", out)
    hj = next(l for l in out.splitlines() if "Hash Join" in l)
    i = out.splitlines().index(hj)
    temp = re.search(r"temp read=(\d+) written=(\d+)", "\n".join(out.splitlines()[i:i + 3]))
    rows = pg(Q + ";", f"SET work_mem = '{wm}'; SET enable_mergejoin = off;\n").strip()
    print(f"POSTGRES work_mem {wm} | rows {rows} | batches {hb[2]} | memory {hb[3]} kB | "
          f"temp written {temp[2] if temp else 0} blocks | {ms:.1f} ms")

shutil.rmtree("/tmp/m08-duck-tmp", ignore_errors=True)
for limit in ["4GB", "1GB", "256MB", "128MB", "64MB"]:
    con = duckdb.connect()
    con.execute("SET threads = 1")
    con.execute("SET temp_directory = '/tmp/m08-duck-tmp'")
    con.execute(f"CREATE TABLE gb AS SELECT (hash(i) % {RANGE})::BIGINT AS k, (hash(i + {P}) % 1000)::BIGINT AS v FROM range({B}) t(i)")
    con.execute(f"CREATE TABLE gp AS SELECT (hash(i + {2 * P}) % {RANGE})::BIGINT AS k, (hash(i + {3 * P}) % 1000)::BIGINT AS v FROM range({P}) t(i)")
    con.execute(f"SET memory_limit = '{limit}'")
    times, rows, err = [], None, None
    for _ in range(3):
        t = time.perf_counter()
        try:
            rows = con.execute(Q).fetchone()[0]
        except Exception as e:  # noqa: BLE001 - report the engine's refusal
            err = str(e).splitlines()[0][:120]
            break
        times.append((time.perf_counter() - t) * 1e3)
    status = f"rows {rows} | {statistics.median(times):.1f} ms" if not err else f"error: {err}"
    print(f"DUCKDB memory_limit {limit} | {status}")
    con.close()
shutil.rmtree("/tmp/m08-duck-tmp", ignore_errors=True)
