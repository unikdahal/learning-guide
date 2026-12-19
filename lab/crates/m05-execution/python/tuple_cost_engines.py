"""Article: "The cost of tuple-at-a-time execution" (the "In real engines" section).
Times SELECT sum(amount * 2) FROM orders WHERE amount > 20 over the same 10,000,000 rows as tuple_cost.rs,
on one thread: PostgreSQL 16 (a tuple-at-a-time executor) with its expression JIT off and on, and DuckDB
(a vectorized engine). Each figure is the median of 7 warm runs.
Usage: python3 tuple_cost_engines.py OUT_FILE   (expects PostgreSQL on socket /tmp/pg, port 5433, database m05)
"""
import re, statistics, subprocess, sys, time, duckdb

out = sys.argv[1]
N = 10_000_000
Q = "SELECT sum(amount * 2) FROM orders10m WHERE amount > 20"
EXPECTED = 968000000
lines = []

psql = ["psql", "-h", "/tmp/pg", "-p", "5433", "-U", "postgres", "-d", "m05", "-X", "-q", "-At", "-v", "ON_ERROR_STOP=1"]
subprocess.run(psql, check=True, input=f"""DROP TABLE IF EXISTS orders10m;
CREATE TABLE orders10m AS SELECT i AS id, (i * 7919) % 100000 AS customer_id, 1 + (i * 31) % 100 AS amount
FROM generate_series(0::bigint, {N - 1}) AS t(i);
VACUUM ANALYZE orders10m;""", text=True)


def pg_ms(settings):
    sets = "SET max_parallel_workers_per_gather = 0;\n" + "".join(f"SET {s};\n" for s in settings)
    got = subprocess.run(psql, input=sets + Q + ";", capture_output=True, text=True, check=True).stdout.strip()
    assert int(got) == EXPECTED, got
    times = []
    for _ in range(8):
        r = subprocess.run(psql, input=sets + "EXPLAIN (ANALYZE, TIMING OFF) " + Q + ";",
                           capture_output=True, text=True, check=True).stdout
        times.append(float(re.search(r"Execution Time: ([\d.]+) ms", r).group(1)))
    return statistics.median(times[1:]), r  # the first run warms the cache


for label, settings in [("PostgreSQL 16, JIT off", ["jit = off"]),
                        ("PostgreSQL 16, JIT on", ["jit = on", "jit_above_cost = 0", "jit_inline_above_cost = 0",
                                                    "jit_optimize_above_cost = 0"])]:
    ms, plan = pg_ms(settings)
    lines.append(f"{label}|{ms:.1f}|{ms * 1e6 / N:.2f}")
    print(label, ms, "\n", plan)

d = duckdb.connect()
d.execute("SET threads = 1")
d.execute(f"""CREATE TABLE orders10m AS SELECT i AS id, (i * 7919) % 100000 AS customer_id, 1 + (i * 31) % 100 AS amount
FROM range({N}) t(i)""")
assert d.execute(Q).fetchone()[0] == EXPECTED
times = []
for _ in range(8):
    t = time.perf_counter()
    d.execute(Q).fetchone()
    times.append((time.perf_counter() - t) * 1e3)
ms = statistics.median(times[1:])
lines.append(f"DuckDB {duckdb.__version__}, one thread|{ms:.1f}|{ms * 1e6 / N:.2f}")

open(out, "w").write("\n".join(lines) + "\n")
print("\n".join(lines))
