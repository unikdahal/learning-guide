"""Article: "Join ordering basics" (the PostgreSQL and DuckDB part of its "In real engines" section).
The star query of the Rust example (fact 4,194,304 rows; a 1,024 rows, 1% pass; b 65,536, 50%; c 1,048,576), written
with the joins in the worst order (fact, c, b, a), single-threaded:
  PostgreSQL 16: with its join-order search (the default) and with join_collapse_limit = 1, which makes it follow the
                 order written. The order of its joins, read off EXPLAIN, and the time.
  DuckDB 2.0.1:  with its join-order optimizer and with that optimizer disabled.
Usage: python3 join_order_engines.py      (PostgreSQL at /tmp/pg, port 5433, database m08)
"""
import re, statistics, subprocess, time
import duckdb

FACT = 4_194_304
DIMS = [("a", 1024, 1), ("b", 65536, 50), ("c", 1048576, 100)]
Q = ("SELECT count(*) FROM fact JOIN c ON fact.c_id = c.id JOIN b ON fact.b_id = b.id JOIN a ON fact.a_id = a.id "
     "WHERE a.flag = 1 AND b.flag = 1")
psql = ["psql", "-v", "ON_ERROR_STOP=1", "-h", "/tmp/pg", "-p", "5433", "-U", "postgres", "-d", "m08", "-X", "-q", "-At", "-F", " "]
PRE = "SET max_parallel_workers_per_gather = 0; SET jit = off; SET work_mem = '256MB';\n"


def pg(sql, settings=""):
    return subprocess.run(psql, input=PRE + settings + sql, text=True, check=True, capture_output=True).stdout


dims_sql = "".join(
    f"DROP TABLE IF EXISTS {n}; CREATE TABLE {n} AS SELECT i AS id, (abs(hashint8(i + {k * 7919})) % 100 < {pct})::int AS flag "
    f"FROM generate_series(0::bigint, {rows - 1}) AS t(i);\n" for k, (n, rows, pct) in enumerate(DIMS))
pg(f"""
DROP TABLE IF EXISTS fact;
CREATE TABLE fact AS SELECT abs(hashint8(i)) % 1024 AS a_id, abs(hashint8(i + {FACT})) % 65536 AS b_id,
  abs(hashint8(i + {2 * FACT})) % 1048576 AS c_id FROM generate_series(0::bigint, {FACT - 1}) AS t(i);
{dims_sql}
VACUUM ANALYZE fact; VACUUM ANALYZE a; VACUUM ANALYZE b; VACUUM ANALYZE c;
""")


def pg_order(plan):
    conds = [re.search(r"fact\.(\w)_id", l)[1] for l in plan.splitlines() if "Hash Cond" in l or "Merge Cond" in l]
    return " then ".join(reversed(conds))


for label, settings in [("join order search (default)", ""), ("join_collapse_limit = 1", "SET join_collapse_limit = 1;\n")]:
    times, plan = [], ""
    for _ in range(3):
        plan = pg("EXPLAIN (ANALYZE, TIMING OFF, COSTS OFF) " + Q + ";", settings)
        times.append(float(re.search(r"Execution Time: ([\d.]+) ms", plan)[1]))
    rows = pg(Q + ";", settings).strip()
    print(f"POSTGRES {label} | rows {rows} | joins {pg_order(plan)} | {statistics.median(times):.1f} ms")

for label, setting in [("join order optimizer (default)", None), ("join order optimizer disabled", "SET disabled_optimizers = 'join_order'")]:
    con = duckdb.connect()
    con.execute("SET threads = 1")
    con.execute(f"CREATE TABLE fact AS SELECT (hash(i) % 1024)::BIGINT AS a_id, (hash(i + {FACT}) % 65536)::BIGINT AS b_id, "
                f"(hash(i + {2 * FACT}) % 1048576)::BIGINT AS c_id FROM range({FACT}) t(i)")
    for k, (n, rows, pct) in enumerate(DIMS):
        con.execute(f"CREATE TABLE {n} AS SELECT i::BIGINT AS id, (hash(i + {k * 7919}) % 100 < {pct})::INT AS flag FROM range({rows}) t(i)")
    if setting:
        con.execute(setting)
    plan = con.execute("EXPLAIN " + Q).fetchall()[0][1]
    conds = [x or y for x, y in re.findall(r"Conditions: (?:(\w)_id = id|id = (\w)_id)", plan)]
    times, rows = [], None
    for _ in range(3):
        t = time.perf_counter()
        rows = con.execute(Q).fetchone()[0]
        times.append((time.perf_counter() - t) * 1e3)
    print(f"DUCKDB {label} | rows {rows} | joins {' then '.join(reversed(conds))} | {statistics.median(times):.1f} ms")
    con.close()
