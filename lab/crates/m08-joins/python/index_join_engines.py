"""Article: "Index nested loop join" (the PostgreSQL and DuckDB part of its "In real engines" section).
Builds 4,194,304 orders with random customer ids in [0, 1048576) and an index on orders(customer_id), then joins
M random wanted ids with them, single-threaded:
  PostgreSQL 16: the plan the planner picks, and the time with nested loops only and with hash joins only;
                 the plan it picks with random_page_cost = 1.1;
                 a repeated-key outer input with and without Memoize; and nested loops after CLUSTER.
  DuckDB 2.0.1:  the time with an ART index on orders(customer_id), and from EXPLAIN ANALYZE whether the hash
                 join's dynamic filter turned the orders scan into an index scan.
Usage: python3 index_join_engines.py            (PostgreSQL at /tmp/pg, port 5433, database m08)
"""
import re, statistics, subprocess, time
import duckdb

N, CUSTOMERS = 4_194_304, 1_048_576
MS = [1, 10, 100, 1_000, 10_000, 100_000, 1_000_000]
RUNS = 3
QUERY = "SELECT count(*), sum(o.amount) FROM wanted_{m} w JOIN orders o ON o.customer_id = w.id"

psql = ["psql", "-v", "ON_ERROR_STOP=1", "-h", "/tmp/pg", "-p", "5433", "-U", "postgres", "-d", "m08", "-X", "-q", "-At", "-F", " "]
PRE = "SET max_parallel_workers_per_gather = 0; SET jit = off;\n"

def run(sql, settings=""):
    return subprocess.run(psql, input=PRE + settings + sql, text=True, check=True, capture_output=True).stdout

def explain(sql, settings=""):
    """Median execution time over RUNS, the result, and the plan's node lines (with Memoize counters)."""
    times, plan = [], ""
    for _ in range(RUNS):
        plan = run("EXPLAIN (ANALYZE, TIMING OFF, COSTS OFF) " + sql + ";", settings)
        times.append(float(re.search(r"Execution Time: ([\d.]+) ms", plan).group(1)))
    nodes = []
    for line in plan.splitlines():
        s = line.strip().removeprefix("->").strip()
        if re.match(r"(Nested Loop|Hash Join|Merge Join|Hash|Memoize|Index Scan|Index Only Scan|Bitmap|Seq Scan|Sort)\b", s):
            nodes.append(re.sub(r"\s*\(actual.*", "", s))
        elif s.startswith("Hits:"):
            nodes.append(s)
    result = run(sql + ";", settings).strip()
    return statistics.median(times), result, " / ".join(nodes)

SETUP = f"""
DROP TABLE IF EXISTS orders; DROP TABLE IF EXISTS wanted_dup;
CREATE TABLE orders AS
  SELECT abs(hashint8(i)) % {CUSTOMERS} AS customer_id, abs(hashint8(i + {N})) % 1000 AS amount
  FROM generate_series(0::bigint, {N - 1}) AS t(i);
CREATE INDEX orders_customer ON orders (customer_id);
VACUUM ANALYZE orders;
""" + "".join(
    f"DROP TABLE IF EXISTS wanted_{m}; CREATE TABLE wanted_{m} AS SELECT abs(hashint8(-i)) % {CUSTOMERS} AS id "
    f"FROM generate_series(1::bigint, {m}) AS t(i); ANALYZE wanted_{m};\n" for m in MS
) + """
CREATE TABLE wanted_dup AS SELECT abs(hashint8(-(i % 100) - 1)) % 1048576 AS id FROM generate_series(1::bigint, 100000) AS t(i);
ANALYZE wanted_dup;
"""
run(SETUP)

NL = "SET enable_hashjoin = off; SET enable_mergejoin = off;\n"
HASH = "SET enable_nestloop = off; SET enable_mergejoin = off;\n"
for m in MS:
    q = QUERY.format(m=m)
    for label, settings in [("planner", ""), ("nested loop", NL), ("hash join", HASH)]:
        ms, result, nodes = explain(q, settings)
        print(f"POSTGRES m {m} | {label} | {ms:.2f} ms | result {result} | plan: {nodes}")

# The planner charges an index probe's page reads at random_page_cost (default 4, four times a sequential page).
# Here every page is already in memory; with random_page_cost = 1.1, which planner picks where?
for m in MS:
    plan = run("SET random_page_cost = 1.1;\nEXPLAIN (COSTS OFF) " + QUERY.format(m=m) + ";")
    print(f"POSTGRES rpc m {m} | planner with random_page_cost = 1.1 | {plan.splitlines()[1].strip().removeprefix('->').strip()}")

q = "SELECT count(*), sum(o.amount) FROM wanted_dup w JOIN orders o ON o.customer_id = w.id"
for label, settings in [("repeated keys, planner", ""), ("repeated keys, no memoize", "SET enable_memoize = off;\n"),
                        ("repeated keys, hash join", HASH)]:
    ms, result, nodes = explain(q, settings)
    print(f"POSTGRES dup | {label} | {ms:.2f} ms | result {result} | plan: {nodes}")

run("CLUSTER orders USING orders_customer; VACUUM ANALYZE orders;")
for m in [10_000, 100_000, 1_000_000]:
    ms, result, nodes = explain(QUERY.format(m=m), NL)
    print(f"POSTGRES clustered m {m} | nested loop | {ms:.2f} ms | result {result} | plan: {nodes}")

# DuckDB
con = duckdb.connect()
con.execute("SET threads = 1")
con.execute(f"""CREATE TABLE orders AS
  SELECT (hash(i) % {CUSTOMERS})::BIGINT AS customer_id, (hash(i + {N}) % 1000)::BIGINT AS amount
  FROM range({N}) AS t(i)""")
con.execute("CREATE INDEX orders_customer ON orders (customer_id)")
for m in [10, 100, 1_000, 100_000]:
    con.execute(f"CREATE TABLE wanted_{m} AS SELECT (hash(-i - 1) % {CUSTOMERS})::BIGINT AS id FROM range({m}) AS t(i)")
    q = QUERY.format(m=m)
    plan = con.execute("EXPLAIN ANALYZE " + q).fetchall()[0][1]
    # The orders scan: its box is the one naming memory.main.orders. Boxes sit side by side, so read the
    # column of text under "Table: memory.main.orders".
    lines = plan.splitlines()
    row = next(i for i, l in enumerate(lines) if "Table: memory.main.orders" in l)
    col = lines[row].index("Table: memory.main.orders")
    box = []
    for l in lines[row:]:
        cell = l[col:].split("│")[0].strip()
        if l[col:].startswith("─") or not cell:
            break
        box.append(cell)
    text = " ".join(box)
    scan = re.search(r"Type: (\w+ Scan)", text).group(1)
    groups = re.search(r"Row Groups Scanned: ([\d,]+ / [\d,]+)", text).group(1)
    in_list = "IN (" in text
    times, rows = [], None
    for _ in range(5):
        t = time.perf_counter()
        rows = con.execute(q).fetchall()
        times.append(time.perf_counter() - t)
    print(f"DUCKDB m {m} | {statistics.median(times) * 1e3:.2f} ms | result {rows[0][0]} {rows[0][1]} | join Hash Join | "
          f"orders scan {scan} | row groups {groups} | dynamic IN list {'yes' if in_list else 'no'}")
