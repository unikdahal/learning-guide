"""Article: "The iterator (Volcano) model" (the "In real engines" section).
PostgreSQL's executor pulls one tuple at a time. These three plans show the consequence that volcano.rs shows on
six rows: a LIMIT stops the scan below it early, while a sort or a hash aggregate must read all of its input first.
Run physical_alternatives.py --pg first: it loads the 2,000,000-row orders table into database m05.
Usage: python3 volcano_postgres.py OUT_DIR
"""
import os, subprocess, sys

out = sys.argv[1]
os.makedirs(out, exist_ok=True)
psql = ["psql", "-h", "/tmp/pg", "-p", "5433", "-U", "postgres", "-d", "m05", "-X", "-q", "-At"]
QUERIES = {
    "limit": "SELECT id, amount * 2 FROM orders WHERE amount > 20 LIMIT 2",
    "sort_limit": "SELECT id, amount * 2 FROM orders WHERE amount > 20 ORDER BY amount LIMIT 2",
    "group_limit": "SELECT customer_id, sum(amount) FROM orders GROUP BY customer_id LIMIT 2",
}
for name, q in QUERIES.items():
    # One process, so the row counts read directly as rows pulled.
    sql = f"SET max_parallel_workers_per_gather = 0;\nEXPLAIN (ANALYZE, BUFFERS, TIMING OFF) {q};\n"
    text = subprocess.run(psql, input=sql, capture_output=True, text=True, check=True).stdout
    open(os.path.join(out, f"postgres_{name}.txt"), "w").write(f"{q}\n\n{text}")
    print(f"== {name}\n{q}\n{text}")
