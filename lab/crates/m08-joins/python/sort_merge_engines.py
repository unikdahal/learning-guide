"""Article: "Sort-merge join" (the PostgreSQL and DuckDB part of its "In real engines" section).
Builds 1,048,576 customers (primary key id) and 4,194,304 orders in random order, and joins them single-threaded:
  PostgreSQL 16: the planner's choice; a forced Merge Join with and without an index on orders(customer_id),
                 with the default work_mem (4MB) and with 1GB, reporting each Sort node's method; a forced Hash Join.
  DuckDB 2.0.1:  its plan and time, with the tables stored in random order and stored sorted by the key.
Usage: python3 sort_merge_engines.py            (PostgreSQL at /tmp/pg, port 5433, database m08)
"""
import re, statistics, subprocess, time
import duckdb

CUSTOMERS, ORDERS = 1_048_576, 4_194_304
RUNS = 3
QUERY = "SELECT count(*), sum(c.region * o.amount) FROM orders o JOIN customers c ON o.customer_id = c.id"

psql = ["psql", "-v", "ON_ERROR_STOP=1", "-h", "/tmp/pg", "-p", "5433", "-U", "postgres", "-d", "m08", "-X", "-q", "-At", "-F", " "]
PRE = "SET max_parallel_workers_per_gather = 0; SET jit = off;\n"

def run(sql, settings=""):
    return subprocess.run(psql, input=PRE + settings + sql, text=True, check=True, capture_output=True).stdout

def explain(sql, settings=""):
    times, plan = [], ""
    for _ in range(RUNS):
        plan = run("EXPLAIN (ANALYZE, TIMING OFF, COSTS OFF) " + sql + ";", settings)
        times.append(float(re.search(r"Execution Time: ([\d.]+) ms", plan).group(1)))
    nodes = []
    for line in plan.splitlines():
        s = line.strip().removeprefix("->").strip()
        if re.match(r"(Merge Join|Hash Join|Nested Loop|Hash|Sort|Materialize|Index Scan|Index Only Scan|Seq Scan)\b", s):
            nodes.append(re.sub(r"\s*\(actual.*", "", s))
        elif s.startswith("Sort Method:"):
            nodes.append(re.sub(r"\s+", " ", s))
    return statistics.median(times), run(sql + ";", settings).strip(), " / ".join(nodes)

run(f"""
DROP TABLE IF EXISTS orders; DROP TABLE IF EXISTS customers;
CREATE TABLE customers AS
  SELECT id, abs(hashint8(id + {ORDERS})) % 100 AS region
  FROM (SELECT i AS id FROM generate_series(0::bigint, {CUSTOMERS - 1}) AS t(i) ORDER BY hashint8(i)) AS s;
ALTER TABLE customers ADD PRIMARY KEY (id);
CREATE TABLE orders AS
  SELECT abs(hashint8(i)) % {CUSTOMERS} AS customer_id, abs(hashint8(i + {2 * ORDERS})) % 1000 AS amount
  FROM generate_series(0::bigint, {ORDERS - 1}) AS t(i);
VACUUM ANALYZE customers; VACUUM ANALYZE orders;
""")

MERGE = "SET enable_hashjoin = off; SET enable_nestloop = off;\n"
HASH = "SET enable_mergejoin = off; SET enable_nestloop = off;\n"
BIG = "SET work_mem = '1GB';\n"
cases = [
    ("no index on orders", "planner", ""),
    ("no index on orders", "merge join", MERGE),
    ("no index on orders", "merge join, work_mem 1GB", MERGE + BIG),
    ("no index on orders", "hash join", HASH),
]
for table_state, label, settings in cases:
    ms, result, nodes = explain(QUERY, settings)
    print(f"POSTGRES {table_state} | {label} | {ms:.1f} ms | result {result} | plan: {nodes}")
run("CREATE INDEX orders_customer ON orders (customer_id); VACUUM ANALYZE orders;")
for table_state, label, settings in [("index on orders", "planner", ""), ("index on orders", "merge join", MERGE)]:
    ms, result, nodes = explain(QUERY, settings)
    print(f"POSTGRES {table_state} | {label} | {ms:.1f} ms | result {result} | plan: {nodes}")
run("CLUSTER orders USING orders_customer; CLUSTER customers USING customers_pkey; VACUUM ANALYZE orders; VACUUM ANALYZE customers;")
for table_state, label, settings in [("index on orders, both tables clustered", "planner", ""),
                                     ("index on orders, both tables clustered", "merge join", MERGE),
                                     ("index on orders, both tables clustered", "hash join", HASH)]:
    ms, result, nodes = explain(QUERY, settings)
    print(f"POSTGRES {table_state} | {label} | {ms:.1f} ms | result {result} | plan: {nodes}")

# DuckDB: there is no merge join for equality conditions; tables stored sorted still get a hash join.
con = duckdb.connect()
con.execute("SET threads = 1")
for order in ["random", "sorted"]:
    con.execute("DROP TABLE IF EXISTS customers; DROP TABLE IF EXISTS orders")
    by_c = "ORDER BY id" if order == "sorted" else "ORDER BY hash(id)"
    by_o = "ORDER BY customer_id" if order == "sorted" else ""
    con.execute(f"CREATE TABLE customers AS SELECT * FROM (SELECT i::BIGINT AS id, (hash(i + {ORDERS}) % 100)::BIGINT AS region FROM range({CUSTOMERS}) t(i)) {by_c}")
    con.execute(f"CREATE TABLE orders AS SELECT * FROM (SELECT (hash(i) % {CUSTOMERS})::BIGINT AS customer_id, (hash(i + {2 * ORDERS}) % 1000)::BIGINT AS amount FROM range({ORDERS}) t(i)) {by_o}")
    plan = con.execute("EXPLAIN " + QUERY).fetchall()[0][1]
    ops = [o for o in re.findall(r"╭─ ([A-Za-z ]+?) ─", plan) if "Join" in o]
    times, rows = [], None
    for _ in range(5):
        t = time.perf_counter()
        rows = con.execute(QUERY).fetchall()
        times.append(time.perf_counter() - t)
    print(f"DUCKDB tables stored {order} | {statistics.median(times) * 1e3:.1f} ms | result {rows[0][0]} {rows[0][1]} | join {', '.join(ops)}")
