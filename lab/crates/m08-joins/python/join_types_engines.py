"""Article: "Join types: inner, outer, semi, anti, mark" (the DuckDB and PostgreSQL part of its worked example).
Creates the same customers and orders tables in DuckDB and PostgreSQL, runs the article's joins and subqueries,
and prints each result and the join operator each engine's EXPLAIN shows.
PostgreSQL has no LEFT SEMI / LEFT ANTI syntax, so those two cases run only in DuckDB.
Usage: python3 join_types_engines.py            (PostgreSQL at /tmp/pg, port 5433, database m08)
"""
import re, subprocess
import duckdb

SETUP = [
    "DROP TABLE IF EXISTS customers", "DROP TABLE IF EXISTS orders",
    "CREATE TABLE customers (id BIGINT, name VARCHAR)",
    "INSERT INTO customers VALUES (1, 'Ana'), (2, 'Bo'), (3, 'Cy'), (NULL, 'Dee')",
    "CREATE TABLE orders (order_id BIGINT, customer_id BIGINT)",
    "INSERT INTO orders VALUES (10, 1), (11, 1), (12, 2), (13, 5), (14, NULL)",
]
CASES = [
    ("inner", "SELECT c.name, o.order_id FROM customers c JOIN orders o ON c.id = o.customer_id"),
    ("left outer", "SELECT c.name, o.order_id FROM customers c LEFT JOIN orders o ON c.id = o.customer_id"),
    ("right outer", "SELECT c.name, o.order_id FROM customers c RIGHT JOIN orders o ON c.id = o.customer_id"),
    ("full outer", "SELECT c.name, o.order_id FROM customers c FULL JOIN orders o ON c.id = o.customer_id"),
    ("left semi", "SELECT c.name FROM customers c SEMI JOIN orders o ON c.id = o.customer_id"),
    ("left anti", "SELECT c.name FROM customers c ANTI JOIN orders o ON c.id = o.customer_id"),
    ("EXISTS", "SELECT c.name FROM customers c WHERE EXISTS (SELECT 1 FROM orders o WHERE o.customer_id = c.id)"),
    ("NOT EXISTS", "SELECT c.name FROM customers c WHERE NOT EXISTS (SELECT 1 FROM orders o WHERE o.customer_id = c.id)"),
    ("NOT IN", "SELECT c.name FROM customers c WHERE c.id NOT IN (SELECT customer_id FROM orders)"),
    ("IN inside OR", "SELECT c.name FROM customers c WHERE c.name = 'Cy' OR c.id IN (SELECT customer_id FROM orders)"),
    ("mark", "SELECT c.name, c.id IN (SELECT customer_id FROM orders) AS mark FROM customers c"),
]

def text(v):
    if v is None:
        return "NULL"
    if isinstance(v, bool):
        return "true" if v else "false"
    return str(v)

def rows_text(rows):
    return " ; ".join(sorted(" ".join(text(v) for v in r) for r in rows))

# DuckDB
con = duckdb.connect()
for s in SETUP:
    con.execute(s)
for name, sql in CASES:
    rows = con.execute(sql).fetchall()
    plan = con.execute("EXPLAIN " + sql).fetchall()[0][1]
    ops = re.findall(r"╭─ ([A-Za-z_ ]*Join[A-Za-z_ ]*?) ─", plan)
    types = re.findall(r"Join Type:\s*(\w+)", plan)
    print(f"DUCKDB {name} | rows: {rows_text(rows)} | plan: {', '.join(f'{o} {t}' for o, t in zip(ops, types))}")

# PostgreSQL
psql = ["psql", "-h", "/tmp/pg", "-p", "5433", "-U", "postgres", "-d", "m08", "-X", "-q", "-At", "-F", "\t"]
subprocess.run(psql, input=";\n".join(SETUP) + ";", text=True, check=True, capture_output=True)
for name, sql in CASES:
    if name in ("left semi", "left anti"):
        continue
    out = subprocess.run(psql, input=sql + ";", text=True, check=True, capture_output=True).stdout
    rows = [[None if v == "" else {"t": True, "f": False}.get(v, v) for v in line.split("\t")] for line in out.splitlines()]
    plan = subprocess.run(psql, input="EXPLAIN (COSTS OFF) " + sql + ";", text=True, check=True, capture_output=True).stdout
    nodes = []
    for line in plan.splitlines():
        n = line.strip().removeprefix("->").strip()
        if "Cond:" in n or n == "Hash":
            continue
        if re.match(r"(Hash|Merge|Nested Loop|Unique)", n) or "SubPlan" in n:
            nodes.append(re.sub(r"\s+", " ", n))
    print(f"POSTGRES {name} | rows: {rows_text(rows)} | plan: {', '.join(nodes)}")
