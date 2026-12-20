"""Article: "Spilling hash joins" (the PostgreSQL and DuckDB part of its "In real engines" section).
4,194,304 build rows and 16,777,216 probe rows (16 of them with the hot key), single-threaded, with the build side
either uniform or with one key repeated 1,048,576 times.
  PostgreSQL 16 at work_mem = 4MB: which input its Hash node builds on, its batches and memory, temp blocks, time.
  DuckDB 2.0.1 at memory limits of 4 GB and 64 MB: time, and whether it finished.
Usage: python3 spill_engines.py      (PostgreSQL at /tmp/pg, port 5433, database m08)
"""
import re, shutil, statistics, subprocess, time
import duckdb

B, P, RANGE, HOT = 4_194_304, 16_777_216, 8_388_608, 1_048_576
psql = ["psql", "-v", "ON_ERROR_STOP=1", "-h", "/tmp/pg", "-p", "5433", "-U", "postgres", "-d", "m08", "-X", "-q", "-At", "-F", " "]
PRE = "SET max_parallel_workers_per_gather = 0; SET jit = off; SET enable_mergejoin = off;\n"


def pg(sql, settings=""):
    return subprocess.run(psql, input=PRE + settings + sql, text=True, check=True, capture_output=True).stdout


pg(f"""
DROP TABLE IF EXISTS kb; DROP TABLE IF EXISTS ku; DROP TABLE IF EXISTS kp;
CREATE TABLE kb AS SELECT CASE WHEN i < {HOT} THEN 7 ELSE abs(hashint8(i)) % {RANGE} END AS k, i % 1000 AS v FROM generate_series(0::bigint, {B - 1}) AS t(i);
CREATE TABLE ku AS SELECT abs(hashint8(i)) % {RANGE} AS k, i % 1000 AS v FROM generate_series(0::bigint, {B - 1}) AS t(i);
CREATE TABLE kp AS SELECT CASE WHEN i < 16 THEN 7 ELSE abs(hashint8(i + {4 * P})) % {RANGE} END AS k FROM generate_series(0::bigint, {P - 1}) AS t(i);
VACUUM ANALYZE kb; VACUUM ANALYZE ku; VACUUM ANALYZE kp;
""")
for label, table in [("uniform", "ku"), ("one key 1048576 times", "kb")]:
    q = f"SELECT count(*) FROM kp JOIN {table} b ON b.k = kp.k"
    out = pg("EXPLAIN (ANALYZE, BUFFERS, TIMING OFF, COSTS OFF) " + q + ";", "SET work_mem = '4MB';\n")
    lines = out.splitlines()
    h = next(i for i, l in enumerate(lines) if l.strip().startswith("->  Hash  ") or l.strip().startswith("->  Hash ("))
    built = re.search(r"Seq Scan on (\w+)", "\n".join(lines[h:h + 4]))[1]
    hb = re.search(r"Batches: (\d+)\s+Memory Usage: (\d+)kB", out)
    temp = re.search(r"temp read=(\d+) written=(\d+)", out)
    ms = float(re.search(r"Execution Time: ([\d.]+) ms", out)[1])
    rows = pg(q + ";", "SET work_mem = '4MB';\n").strip()
    print(f"POSTGRES {label} | rows {rows} | builds on {'kp (probe input)' if built == 'kp' else built + ' (build input)'} | "
          f"batches {hb[1]} | memory {hb[2]} kB | temp written {temp[2] if temp else 0} blocks | {ms:.1f} ms")

shutil.rmtree("/tmp/m08-duck-tmp", ignore_errors=True)
for label, hot in [("uniform", 0), ("one key 1048576 times", HOT)]:
    for limit in ["4GB", "64MB"]:
        con = duckdb.connect()
        con.execute("SET threads = 1")
        con.execute("SET temp_directory = '/tmp/m08-duck-tmp'")
        con.execute(f"CREATE TABLE b AS SELECT CASE WHEN i < {hot} THEN 7 ELSE (hash(i) % {RANGE})::BIGINT END AS k, i % 1000 AS v FROM range({B}) t(i)")
        con.execute(f"CREATE TABLE p AS SELECT CASE WHEN i < 16 THEN 7 ELSE (hash(i + {4 * P}) % {RANGE})::BIGINT END AS k FROM range({P}) t(i)")
        con.execute(f"SET memory_limit = '{limit}'")
        times, rows, err = [], None, None
        for _ in range(3):
            t = time.perf_counter()
            try:
                rows = con.execute("SELECT count(*) FROM p JOIN b ON b.k = p.k").fetchone()[0]
            except Exception as e:  # noqa: BLE001 - report the engine's refusal
                err = str(e).splitlines()[0][:120]
                break
            times.append((time.perf_counter() - t) * 1e3)
        status = f"rows {rows} | {statistics.median(times):.1f} ms" if not err else f"error: {err}"
        print(f"DUCKDB {label} | memory_limit {limit} | {status}")
        con.close()
shutil.rmtree("/tmp/m08-duck-tmp", ignore_errors=True)
