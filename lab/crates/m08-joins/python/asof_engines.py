"""Article: "As-of joins" (the PostgreSQL and DuckDB part of its "In real engines" section).
Trades and quotes of the Rust example's shape (65,536 rows a side over 64 symbols, and 4,194,304 over 1,024),
single-threaded: for each trade, the price of the latest quote of its symbol at or before its time.
  DuckDB 2.0.1:  ASOF JOIN, and the inequality-join rewrite at the small size.
  PostgreSQL 16: a LATERAL subquery (ORDER BY ts DESC LIMIT 1) with an index on quotes (sym, ts), and the rewrite at the
                 small size.
Usage: python3 asof_engines.py      (PostgreSQL at /tmp/pg, port 5433, database m08)
"""
import re, shutil, statistics, subprocess, time
import duckdb

psql = ["psql", "-v", "ON_ERROR_STOP=1", "-h", "/tmp/pg", "-p", "5433", "-U", "postgres", "-d", "m08", "-X", "-q", "-At", "-F", " "]
PRE = "SET max_parallel_workers_per_gather = 0; SET jit = off; SET work_mem = '256MB';\n"
REWRITE = ("SELECT count(price), sum(price) FROM (SELECT t.id, (array_agg(q.price ORDER BY q.ts DESC))[1] AS price "
           "FROM trades t LEFT JOIN quotes q ON t.sym = q.sym AND q.ts <= t.ts GROUP BY t.id) s")
DUCK_REWRITE = ("SELECT count(price), sum(price) FROM (SELECT t.id, arg_max(q.price, q.ts) AS price "
                "FROM trades t LEFT JOIN quotes q ON t.sym = q.sym AND q.ts <= t.ts GROUP BY t.id)")
DUCK_ASOF = "SELECT count(q.price), sum(q.price) FROM trades t ASOF LEFT JOIN quotes q ON t.sym = q.sym AND t.ts >= q.ts"
PG_LATERAL = ("SELECT count(price), sum(price) FROM trades t LEFT JOIN LATERAL "
              "(SELECT q.price FROM quotes q WHERE q.sym = t.sym AND q.ts <= t.ts ORDER BY q.ts DESC LIMIT 1) l ON true")


def pg(sql):
    return subprocess.run(psql, input=PRE + sql, text=True, check=True, capture_output=True).stdout


for n, syms in [(65536, 64), (4194304, 1024)]:
    con = duckdb.connect()
    con.execute("SET threads = 1")
    con.execute("SET temp_directory = '/tmp/m08-duck-tmp'")
    con.execute(f"CREATE TABLE trades AS SELECT i::BIGINT AS id, (hash(i) % {syms})::BIGINT AS sym, (hash(i + {n}) % 1073741824)::BIGINT AS ts FROM range({n}) x(i)")
    con.execute(f"CREATE TABLE quotes AS SELECT (hash(i + {2 * n}) % {syms})::BIGINT AS sym, ((i * 2654435761) % 1073741824)::BIGINT AS ts, (hash(i + {3 * n}) % 10000)::BIGINT AS price FROM range({n}) x(i)")
    for label, q in [("ASOF JOIN", DUCK_ASOF)] + ([("rewrite", DUCK_REWRITE)] if n <= 65536 else []):
        plan = con.execute("EXPLAIN " + q).fetchall()[0][1]
        op = re.search(r"(Asof Join|AsOf Join|ASOF_JOIN|Hash Join|Piecewise Merge Join|IE Join|Nested Loop Join)", plan)
        times, res = [], None
        for _ in range(3):
            t = time.perf_counter()
            res = con.execute(q).fetchone()
            times.append((time.perf_counter() - t) * 1e3)
        print(f"DUCKDB {label} | rows {n} | {op[1] if op else '?'} | matched {res[0]} | {statistics.median(times):.1f} ms")
    con.close()
shutil.rmtree("/tmp/m08-duck-tmp", ignore_errors=True)

for n, syms in [(65536, 64), (4194304, 1024)]:
    pg(f"""
DROP TABLE IF EXISTS trades; DROP TABLE IF EXISTS quotes;
CREATE TABLE trades AS SELECT i AS id, abs(hashint8(i)) % {syms} AS sym, abs(hashint8(i + {n})) % 1073741824 AS ts FROM generate_series(0::bigint, {n - 1}) AS x(i);
CREATE TABLE quotes AS SELECT abs(hashint8(i + {2 * n})) % {syms} AS sym, (i * 2654435761) % 1073741824 AS ts, abs(hashint8(i + {3 * n})) % 10000 AS price FROM generate_series(0::bigint, {n - 1}) AS x(i);
CREATE INDEX ON quotes (sym, ts);
VACUUM ANALYZE trades; VACUUM ANALYZE quotes;
""")
    for label, q in [("LATERAL with an index", PG_LATERAL)] + ([("rewrite", REWRITE)] if n <= 65536 else []):
        out = pg("EXPLAIN (ANALYZE, TIMING OFF, COSTS OFF) " + q + ";")
        ms = float(re.search(r"Execution Time: ([\d.]+) ms", out)[1])
        node = next((l.strip().removeprefix("->").strip().split("(")[0].strip() for l in out.splitlines()
                     if "Join" in l or "Nested Loop" in l), "?")
        res = pg(q + ";").split()
        print(f"POSTGRES {label} | rows {n} | {node} | matched {res[0]} | {ms:.1f} ms")
pg("DROP TABLE IF EXISTS trades; DROP TABLE IF EXISTS quotes;")
