"""Article: "Range, inequality and band joins" (the PostgreSQL and DuckDB part of its "In real engines" section).
The band join b.t BETWEEN a.t - 50 AND a.t + 50 with keys in [0, 10n), and the inequality semi join (a rows with some
b.t > a.t, a in [0, n), b in [0, n/2)), single-threaded:
  DuckDB 2.0.1:  the join operator it plans (IE_JOIN, PIECEWISE_MERGE_JOIN, NESTED_LOOP_JOIN...) and its time.
  PostgreSQL 16: the plan node and its time, at the smaller sizes.
Usage: python3 band_engines.py      (PostgreSQL at /tmp/pg, port 5433, database m08)
"""
import re, shutil, statistics, subprocess, time
import duckdb

BAND = "SELECT count(*) FROM ba a JOIN bb b ON b.t BETWEEN a.t - 50 AND a.t + 50"
SEMI = "SELECT count(*) FROM sa a WHERE EXISTS (SELECT 1 FROM sb b WHERE b.t > a.t)"
psql = ["psql", "-v", "ON_ERROR_STOP=1", "-h", "/tmp/pg", "-p", "5433", "-U", "postgres", "-d", "m08", "-X", "-q", "-At", "-F", " "]
PRE = "SET max_parallel_workers_per_gather = 0; SET jit = off; SET work_mem = '256MB';\n"


def pg(sql):
    return subprocess.run(psql, input=PRE + sql, text=True, check=True, capture_output=True).stdout


def duck_op(plan):
    ops = re.findall(r"(IE Join|Piecewise Merge Join|Nested Loop Join|Blockwise NL Join|Hash Join|Cross Product)", plan)
    return " over ".join(ops) if ops else "?"


for n in [8192, 32768, 1048576]:
    con = duckdb.connect()
    con.execute("SET threads = 1")
    con.execute("SET temp_directory = '/tmp/m08-duck-tmp'")
    con.execute(f"CREATE TABLE ba AS SELECT (hash(i) % {10 * n})::BIGINT AS t FROM range({n}) x(i)")
    con.execute(f"CREATE TABLE bb AS SELECT (hash(i + {n}) % {10 * n})::BIGINT AS t FROM range({n}) x(i)")
    con.execute(f"CREATE TABLE sa AS SELECT (hash(i + {2 * n}) % {n})::BIGINT AS t FROM range({n}) x(i)")
    con.execute(f"CREATE TABLE sb AS SELECT (hash(i + {3 * n}) % {n // 2})::BIGINT AS t FROM range({n}) x(i)")
    # The semi join is decorrelated into an inner piecewise merge join that produces every qualifying pair, so it
    # grows with the square of n; it is not run at the largest size.
    for label, q in [("band", BAND)] + ([("semi", SEMI)] if n <= 32768 else []):
        op = duck_op(con.execute("EXPLAIN " + q).fetchall()[0][1])
        times, rows = [], None
        for _ in range(3):
            t = time.perf_counter()
            rows = con.execute(q).fetchone()[0]
            times.append((time.perf_counter() - t) * 1e3)
        print(f"DUCKDB {label} | rows {n} | {op} | result {rows} | {statistics.median(times):.1f} ms")
    con.close()

for n in [8192, 32768]:
    pg(f"""
DROP TABLE IF EXISTS ba; DROP TABLE IF EXISTS bb; DROP TABLE IF EXISTS sa; DROP TABLE IF EXISTS sb;
CREATE TABLE ba AS SELECT abs(hashint8(i)) % {10 * n} AS t FROM generate_series(0::bigint, {n - 1}) AS x(i);
CREATE TABLE bb AS SELECT abs(hashint8(i + {n})) % {10 * n} AS t FROM generate_series(0::bigint, {n - 1}) AS x(i);
CREATE TABLE sa AS SELECT abs(hashint8(i + {2 * n})) % {n} AS t FROM generate_series(0::bigint, {n - 1}) AS x(i);
CREATE TABLE sb AS SELECT abs(hashint8(i + {3 * n})) % {n // 2} AS t FROM generate_series(0::bigint, {n - 1}) AS x(i);
VACUUM ANALYZE ba; VACUUM ANALYZE bb; VACUUM ANALYZE sa; VACUUM ANALYZE sb;
""")
    for label, q in [("band", BAND), ("semi", SEMI)]:
        out = pg("EXPLAIN (ANALYZE, TIMING OFF, COSTS OFF) " + q + ";")
        node = next(l.strip().removeprefix("->").strip().split("(")[0].strip() for l in out.splitlines()
                    if "Join" in l or "Nested Loop" in l)
        ms = float(re.search(r"Execution Time: ([\d.]+) ms", out)[1])
        rows = pg(q + ";").strip()
        print(f"POSTGRES {label} | rows {n} | {node} | result {rows} | {ms:.1f} ms")
pg("DROP TABLE IF EXISTS ba; DROP TABLE IF EXISTS bb; DROP TABLE IF EXISTS sa; DROP TABLE IF EXISTS sb;")
shutil.rmtree("/tmp/m08-duck-tmp", ignore_errors=True)
