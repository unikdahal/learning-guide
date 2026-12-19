"""Article: "Hash join: build and probe" (the PostgreSQL and DuckDB part of its "In real engines" section).
Builds 1,048,576 customers and 4,194,304 orders, in random order, and runs the same join with the tables named in
either order, single-threaded:
  PostgreSQL 16: which table the Hash node builds on, with its Buckets, Batches and Memory Usage, at the default
                 work_mem (4MB) and at 256MB.
  DuckDB 2.0.1:  which table its HASH_JOIN builds on (the right child), and the time.
Usage: python3 hash_join_engines.py            (PostgreSQL at /tmp/pg, port 5433, database m08)
"""
import re, statistics, subprocess, time
import duckdb

CUSTOMERS, ORDERS = 1_048_576, 4_194_304
RUNS = 3
QUERIES = [
    ("orders first", "SELECT count(*), sum(c.region * o.amount) FROM orders o JOIN customers c ON o.customer_id = c.id"),
    ("customers first", "SELECT count(*), sum(c.region * o.amount) FROM customers c JOIN orders o ON o.customer_id = c.id"),
]

psql = ["psql", "-v", "ON_ERROR_STOP=1", "-h", "/tmp/pg", "-p", "5433", "-U", "postgres", "-d", "m08", "-X", "-q", "-At", "-F", " "]
PRE = "SET max_parallel_workers_per_gather = 0; SET jit = off;\n"

def run(sql, settings=""):
    return subprocess.run(psql, input=PRE + settings + sql, text=True, check=True, capture_output=True).stdout

run(f"""
DROP TABLE IF EXISTS orders; DROP TABLE IF EXISTS customers;
CREATE TABLE customers AS
  SELECT id, abs(hashint8(id + {ORDERS})) % 100 AS region
  FROM (SELECT i AS id FROM generate_series(0::bigint, {CUSTOMERS - 1}) AS t(i) ORDER BY hashint8(i)) AS s;
CREATE TABLE orders AS
  SELECT abs(hashint8(i)) % {CUSTOMERS} AS customer_id, abs(hashint8(i + {2 * ORDERS})) % 1000 AS amount
  FROM generate_series(0::bigint, {ORDERS - 1}) AS t(i);
VACUUM ANALYZE customers; VACUUM ANALYZE orders;
""")

for wm in ["4MB", "256MB"]:
    for order, q in QUERIES:
        times, plan = [], ""
        for _ in range(RUNS):
            plan = run("EXPLAIN (ANALYZE, TIMING OFF, COSTS OFF) " + q + ";", f"SET work_mem = '{wm}';\n")
            times.append(float(re.search(r"Execution Time: ([\d.]+) ms", plan).group(1)))
        lines = [l.strip().removeprefix("->").strip() for l in plan.splitlines()]
        h = next(i for i, l in enumerate(lines) if l.startswith("Hash  ") or l == "Hash" or l.startswith("Hash ("))
        built = re.search(r"Seq Scan on (\w+)", lines[h + 2] if "Buckets" in lines[h + 1] else lines[h + 1]).group(1)
        stats = re.search(r"Buckets: (\d+)\s+Batches: (\d+)\s+Memory Usage: (\d+)kB", plan)
        result = run(q + ";").strip()
        print(f"POSTGRES work_mem {wm} | {order} | {statistics.median(times):.1f} ms | result {result} | builds on {built} | "
              f"buckets {stats[1]} | batches {stats[2]} | memory {stats[3]} kB")

con = duckdb.connect()
con.execute("SET threads = 1")
con.execute(f"CREATE TABLE customers AS SELECT * FROM (SELECT i::BIGINT AS id, (hash(i + {ORDERS}) % 100)::BIGINT AS region FROM range({CUSTOMERS}) t(i)) ORDER BY hash(id)")
con.execute(f"CREATE TABLE orders AS SELECT (hash(i) % {CUSTOMERS})::BIGINT AS customer_id, (hash(i + {2 * ORDERS}) % 1000)::BIGINT AS amount FROM range({ORDERS}) t(i)")
for order, q in QUERIES:
    plan = con.execute("EXPLAIN " + q).fetchall()[0][1]
    # The hash join's children sit side by side under it: the left one is probed, the right one is built.
    tables = re.findall(r"Table: memory\.main\.(\w+)", plan)
    lines = plan.splitlines()
    cols = {t: next(l.index("memory.main." + t) for l in lines if "memory.main." + t in l) for t in tables}
    built = max(tables, key=lambda t: cols[t])
    times, rows = [], None
    for _ in range(5):
        t0 = time.perf_counter()
        rows = con.execute(q).fetchall()
        times.append(time.perf_counter() - t0)
    print(f"DUCKDB | {order} | {statistics.median(times) * 1e3:.1f} ms | result {rows[0][0]} {rows[0][1]} | builds on {built}")
