"""Article: "Worst-case optimal joins" (the PostgreSQL and DuckDB part of its "In real engines" section).
The triangle query on graphs of the Rust example's shape: about 1,048,576 random edges over 65,536 nodes, oriented
from the smaller id to the larger, without and with 4 hub nodes of 4,096 smaller and 4,096 larger neighbors each.
Single-threaded: the triangle count and the time of the three-way self-join.
Usage: python3 wcoj_engines.py      (PostgreSQL at /tmp/pg, port 5433, database m08)
"""
import re, statistics, subprocess, time
import duckdb

N, E, HUBS, DEG = 65536, 1048576, 4, 4096
Q = "SELECT count(*) FROM e r JOIN e s ON r.dst = s.src JOIN e t ON t.src = r.src AND t.dst = s.dst"
psql = ["psql", "-v", "ON_ERROR_STOP=1", "-h", "/tmp/pg", "-p", "5433", "-U", "postgres", "-d", "m08", "-X", "-q", "-At", "-F", " "]
PRE = "SET max_parallel_workers_per_gather = 0; SET jit = off; SET work_mem = '1GB';\n"


def pg(sql):
    return subprocess.run(psql, input=PRE + sql, text=True, check=True, capture_output=True).stdout


def edges_sql(hubs, h):
    """SQL for the edge table; h(x) is the engine's hash expression for x."""
    rnd = (f"SELECT least(a, b) AS src, greatest(a, b) AS dst FROM (SELECT {h('i')} % {N} AS a, {h(f'i + {E}')} % {N} AS b "
           f"FROM {{range}}) x WHERE a <> b")
    if not hubs:
        return f"SELECT DISTINCT src, dst FROM ({rnd}) y"
    hub = " UNION ALL ".join(
        f"SELECT {h(f'i + {(10 + k) * E}')} % {N // 2} AS src, {N // 2 + k} AS dst FROM {{hubrange}} UNION ALL "
        f"SELECT {N // 2 + k} AS src, {N // 2 + HUBS} + {h(f'i + {(20 + k) * E}')} % {N // 2 - HUBS} AS dst FROM {{hubrange}}"
        for k in range(HUBS))
    return f"SELECT DISTINCT src, dst FROM ({rnd} UNION ALL {hub}) y"


for label, hubs in [("random", False), ("random plus 4 hubs", True)]:
    con = duckdb.connect()
    con.execute("SET threads = 1")
    con.execute("SET temp_directory = '/tmp/m08-duck-tmp'")
    sql = edges_sql(hubs, lambda x: f"(hash({x}))").replace("{range}", f"range({E}) r(i)").replace("{hubrange}", f"range({DEG}) r(i)")
    con.execute(f"CREATE TABLE e AS SELECT src::BIGINT AS src, dst::BIGINT AS dst FROM ({sql})")
    n = con.execute("SELECT count(*) FROM e").fetchone()[0]
    times, tri = [], None
    for _ in range(3):
        t = time.perf_counter()
        tri = con.execute(Q).fetchone()[0]
        times.append((time.perf_counter() - t) * 1e3)
    print(f"DUCKDB {label} | edges {n} | triangles {tri} | {statistics.median(times):.1f} ms")
    con.close()

    sql = edges_sql(hubs, lambda x: f"abs(hashint8({x}))").replace("{range}", f"generate_series(0::bigint, {E - 1}) r(i)") \
        .replace("{hubrange}", f"generate_series(0::bigint, {DEG - 1}) r(i)")
    pg(f"DROP TABLE IF EXISTS e; CREATE TABLE e AS {sql}; VACUUM ANALYZE e;")
    n = pg("SELECT count(*) FROM e;").strip()
    out = pg("EXPLAIN (ANALYZE, TIMING OFF, COSTS OFF) " + Q + ";")
    ms = float(re.search(r"Execution Time: ([\d.]+) ms", out)[1])
    tri = pg(Q + ";").strip()
    print(f"POSTGRES {label} | edges {n} | triangles {tri} | {ms:.1f} ms")
pg("DROP TABLE IF EXISTS e;")
