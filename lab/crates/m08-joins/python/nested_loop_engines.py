"""Article: "Nested loop join" (the DuckDB and PostgreSQL part of its "In real engines" section).
Builds a 1,000,000-row orders table and a 100-row price-band table in DuckDB and PostgreSQL, both on one thread,
and for four join predicates prints the join operator each engine chooses and its median time over five runs.
Then it adds an index on orders(amount) in PostgreSQL and shows the plan turn into an index nested loop.
Usage: python3 nested_loop_engines.py            (PostgreSQL at /tmp/pg, port 5433, database m08)
"""
import re, statistics, subprocess, time
import duckdb

SETUP = [
    "DROP TABLE IF EXISTS orders", "DROP TABLE IF EXISTS bands",
    "CREATE TABLE orders AS SELECT i::BIGINT AS id, (i::BIGINT * 7919) % 10000 AS amount FROM generate_series(0, 999999) AS t(i)",
    "CREATE TABLE bands AS SELECT k::BIGINT * 100 AS lo, (k::BIGINT + 1) * 100 AS hi, k::BIGINT % 7 + 1 AS rate FROM generate_series(0, 99) AS t(k)",
]
CASES = [
    ("equality", "SELECT count(*), sum(b.rate) FROM orders o JOIN bands b ON o.amount = b.lo"),
    ("band", "SELECT count(*), sum(b.rate) FROM orders o JOIN bands b ON o.amount >= b.lo AND o.amount < b.hi"),
    ("inequality", "SELECT count(*), sum(b.rate) FROM orders o JOIN bands b ON o.amount < b.lo"),
    ("or of equalities", "SELECT count(*), sum(b.rate) FROM orders o JOIN bands b ON o.amount = b.lo OR o.amount = b.hi"),
]
RUNS = 5

# DuckDB
con = duckdb.connect()
con.execute("SET threads = 1")
for s in SETUP:
    con.execute(s)
for name, sql in CASES:
    plan = con.execute("EXPLAIN " + sql).fetchall()[0][1]
    ops = re.findall(r"╭─ ([A-Za-z ]*Join[A-Za-z ]*?) ─", plan)
    times, rows = [], None
    for _ in range(RUNS):
        t = time.perf_counter()
        rows = con.execute(sql).fetchall()
        times.append(time.perf_counter() - t)
    print(f"DUCKDB {name} | rows {rows[0][0]} sum {rows[0][1]} | {statistics.median(times) * 1e3:.1f} ms | plan: {', '.join(ops)}")

# PostgreSQL
psql = ["psql", "-v", "ON_ERROR_STOP=1", "-h", "/tmp/pg", "-p", "5433", "-U", "postgres", "-d", "m08", "-X", "-q", "-At", "-F", "\t"]
PRE = "SET max_parallel_workers_per_gather = 0; SET jit = off;\n"

def run(sql):
    return subprocess.run(psql, input=PRE + sql, text=True, check=True, capture_output=True).stdout

run(";\n".join(SETUP) + "; ANALYZE orders; ANALYZE bands;")

def pg_cases(label):
    for name, sql in CASES:
        plan = run("EXPLAIN (COSTS OFF) " + sql + ";")
        nodes = [l.strip().lstrip("-> ").strip() for l in plan.splitlines()
                 if re.search(r"Nested Loop|Hash Join|Merge Join|Materialize|Index|Seq Scan|Join Filter|Index Cond|Hash Cond", l)]
        times = []
        for _ in range(RUNS):
            out = run("EXPLAIN (ANALYZE, TIMING OFF) " + sql + ";")
            times.append(float(re.search(r"Execution Time: ([\d.]+) ms", out).group(1)))
        rows = run(sql + ";").strip()
        print(f"POSTGRES{label} {name} | rows {rows.replace(chr(9), ' sum ')} | {statistics.median(times):.1f} ms | plan: {' / '.join(nodes)}")

pg_cases("")
run("CREATE INDEX orders_amount ON orders (amount); ANALYZE orders;")
pg_cases(" with index on orders(amount)")
run("DROP INDEX orders_amount;")
