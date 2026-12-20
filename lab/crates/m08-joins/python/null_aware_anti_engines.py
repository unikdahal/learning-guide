"""Article: "Null-aware anti join" (the PostgreSQL and DuckDB part of its "In real engines" section).
1. The four small cases of the article (l = {1, 2, NULL} against {2, 3}, {2, NULL}, {NULL}, {}), with NOT IN and
   NOT EXISTS, in both engines.
2. At scale, single-threaded: 4,194,304 outer rows (1% NULL) against 1,048,576 subquery rows, with and without one
   NULL, uncorrelated and correlated (1,024 groups). The plan each engine picks, its result and its time.
3. PostgreSQL's plain (unhashed) SubPlan: NOT IN with a small work_mem, at growing sizes, against NOT EXISTS.
Usage: python3 null_aware_anti_engines.py      (PostgreSQL at /tmp/pg, port 5433, database m08)
"""
import re, statistics, subprocess, time
import duckdb

L, R, RANGE, GROUPS, SUB = 4_194_304, 1_048_576, 1 << 24, 1024, 16384
RUNS = 3
CASES = [("{2, 3}", "(2::BIGINT), (3)"), ("{2, NULL}", "(2::BIGINT), (NULL)"), ("{NULL}", "(NULL::BIGINT)"), ("{}", None)]

psql = ["psql", "-v", "ON_ERROR_STOP=1", "-h", "/tmp/pg", "-p", "5433", "-U", "postgres", "-d", "m08", "-X", "-q", "-At", "-F", " "]
PRE = "SET max_parallel_workers_per_gather = 0; SET jit = off;\n"


def pg(sql, settings=""):
    return subprocess.run(psql, input=PRE + settings + sql, text=True, check=True, capture_output=True).stdout


con = duckdb.connect()
con.execute("SET threads = 1")

# ---------------------------------------------------------------- 1. small cases
for case, values in CASES:
    r_sql = f"SELECT * FROM (VALUES {values}) AS t(y)" if values else "SELECT NULL::BIGINT AS y WHERE false"
    for engine in ["PostgreSQL 16", "DuckDB 2.0.1"]:
        for kind, where in [("NOT IN", "x NOT IN (SELECT y FROM r)"), ("NOT EXISTS", "NOT EXISTS (SELECT 1 FROM r WHERE r.y = l.x)")]:
            q = (f"WITH l(name, x) AS (VALUES ('l1', 1::BIGINT), ('l2', 2::BIGINT), ('l3', NULL::BIGINT)), "
                 f"r AS ({r_sql}) SELECT name FROM l WHERE {where} ORDER BY name")
            if engine.startswith("Postgre"):
                got = pg(q + ";").split()
            else:
                got = [row[0] for row in con.execute(q).fetchall()]
            print(f"ENGINE CASE {engine} | {case} | {kind} | {' '.join(got)}")

# ---------------------------------------------------------------- 2. at scale
QUERIES = [
    ("NOT EXISTS", "SELECT count(*) FROM l WHERE NOT EXISTS (SELECT 1 FROM r WHERE r.y = l.x)"),
    ("NOT IN", "SELECT count(*) FROM l WHERE x NOT IN (SELECT y FROM r)"),
    ("NOT IN, R has a NULL", "SELECT count(*) FROM l WHERE x NOT IN (SELECT y FROM rn)"),
    ("correlated NOT IN", "SELECT count(*) FROM l WHERE v NOT IN (SELECT w FROM r WHERE r.g = l.g)"),
    ("correlated NOT IN, R has a NULL", "SELECT count(*) FROM l WHERE v NOT IN (SELECT w FROM rn WHERE rn.g = l.g)"),
    ("correlated NOT EXISTS, R has a NULL", "SELECT count(*) FROM l WHERE NOT EXISTS (SELECT 1 FROM rn WHERE rn.g = l.g AND rn.w = l.v)"),
]

con.execute(f"""CREATE TABLE l AS SELECT x, (hash(i + {3 * L}) % {GROUPS})::BIGINT AS g, x % {SUB} AS v FROM (
  SELECT i, CASE WHEN hash(i + {L}) % 100 = 0 THEN NULL ELSE (hash(i) % {RANGE})::BIGINT END AS x FROM range({L}) t(i))""")
con.execute(f"""CREATE TABLE r AS SELECT y, (hash(i + {5 * L}) % {GROUPS})::BIGINT AS g, y % {SUB} AS w FROM (
  SELECT i, (hash(i + {2 * L}) % {RANGE})::BIGINT AS y FROM range({R}) t(i))""")
con.execute(f"CREATE TABLE rn AS SELECT CASE WHEN rowid = {R // 2} THEN NULL ELSE y END AS y, g, "
            f"CASE WHEN rowid = {R // 2} THEN NULL ELSE w END AS w FROM r")
assert con.execute("SELECT count(*) - count(y) FROM rn").fetchone()[0] == 1
for label, q in QUERIES:
    plan = con.execute("EXPLAIN " + q).fetchall()[0][1]
    jt = re.search(r"Join Type: (\w+)", plan)
    op = re.search(r"(HASH_JOIN|Hash Join|NESTED_LOOP_JOIN|Nested Loop Join|PIECEWISE_MERGE_JOIN)", plan, re.I)
    times, result = [], None
    for _ in range(RUNS):
        t = time.perf_counter()
        result = con.execute(q).fetchone()[0]
        times.append((time.perf_counter() - t) * 1e3)
    print(f"DUCKDB {label} | {op[1] if op else '?'} {jt[1] if jt else ''} | rows {result} | {statistics.median(times):.1f} ms")

pg(f"""
DROP TABLE IF EXISTS l; DROP TABLE IF EXISTS r; DROP TABLE IF EXISTS rn;
CREATE TABLE l AS SELECT x, abs(hashint8(i + {3 * L})) % {GROUPS} AS g, x % {SUB} AS v FROM (
  SELECT i, CASE WHEN abs(hashint8(i + {L})) % 100 = 0 THEN NULL ELSE abs(hashint8(i)) % {RANGE} END AS x
  FROM generate_series(0::bigint, {L - 1}) AS t(i)) s;
CREATE TABLE r AS SELECT i, y, abs(hashint8(i + {5 * L})) % {GROUPS} AS g, y % {SUB} AS w FROM (
  SELECT i, abs(hashint8(i + {2 * L})) % {RANGE} AS y FROM generate_series(0::bigint, {R - 1}) AS t(i)) s;
CREATE TABLE rn AS SELECT CASE WHEN i = {R // 2} THEN NULL ELSE y END AS y, g,
  CASE WHEN i = {R // 2} THEN NULL ELSE w END AS w FROM r;
VACUUM ANALYZE l; VACUUM ANALYZE r; VACUUM ANALYZE rn;
""")


def pg_node(plan):
    for line in plan.splitlines():
        s = line.strip().removeprefix("->").strip()
        m = re.match(r"(Hash Anti Join|Hash Right Anti Join|Merge Anti Join|Nested Loop Anti Join)", s)
        if m:
            return m[1]
        m = re.search(r"Filter: \(NOT \((hashed SubPlan|SubPlan) \d+\)\)", s)
        if m:
            return "NOT (" + m[1] + ")"
    return "?"


# PostgreSQL's planner only hashes a subplan whose table it expects to fit in work_mem (times hash_mem_multiplier).
for wm in ["4MB", "256MB"]:
    for label, q in QUERIES[:3]:
        plan = pg("EXPLAIN (COSTS OFF) " + q + ";", f"SET work_mem = '{wm}';\n")
        node = pg_node(plan)
        if node == "NOT (SubPlan)":
            print(f"POSTGRES work_mem {wm} | {label} | {node} | not run: one pass over r for each row of l")
            continue
        times, result = [], None
        for _ in range(RUNS):
            out = pg("EXPLAIN (ANALYZE, TIMING OFF, COSTS OFF) " + q + ";", f"SET work_mem = '{wm}';\n")
            times.append(float(re.search(r"Execution Time: ([\d.]+) ms", out).group(1)))
        result = pg(q + ";", f"SET work_mem = '{wm}';\n").strip()
        print(f"POSTGRES work_mem {wm} | {label} | {node} | rows {result} | {statistics.median(times):.1f} ms")
for label, q in QUERIES[3:]:
    plan = pg("EXPLAIN (COSTS OFF) " + q + ";", "SET work_mem = '256MB';\n")
    node = pg_node(plan)
    if node.startswith("NOT (SubPlan"):
        print(f"POSTGRES work_mem 256MB | {label} | {node} | not run: one pass over r for each row of l")
        continue
    t = pg("EXPLAIN (ANALYZE, TIMING OFF, COSTS OFF) " + q + ";", "SET work_mem = '256MB';\n")
    result = pg(q + ";", "SET work_mem = '256MB';\n").strip()
    print(f"POSTGRES work_mem 256MB | {label} | {node} | rows {result} | "
          f"{float(re.search(r'Execution Time: ([0-9.]+) ms', t).group(1)):.1f} ms")

# ---------------------------------------------------------------- 3. the plain SubPlan, at growing sizes
for n in [2048, 4096, 8192, 16384]:
    pg(f"""
DROP TABLE IF EXISTS sl; DROP TABLE IF EXISTS sr;
CREATE TABLE sl AS SELECT abs(hashint8(i)) % {RANGE} AS x FROM generate_series(0::bigint, {n - 1}) AS t(i);
CREATE TABLE sr AS SELECT abs(hashint8(i + {RANGE})) % {RANGE} AS y FROM generate_series(0::bigint, {n - 1}) AS t(i);
VACUUM ANALYZE sl; VACUUM ANALYZE sr;
""")
    for label, q in [("NOT IN", "SELECT count(*) FROM sl WHERE x NOT IN (SELECT y FROM sr)"),
                     ("NOT EXISTS", "SELECT count(*) FROM sl WHERE NOT EXISTS (SELECT 1 FROM sr WHERE sr.y = sl.x)")]:
        out = pg("EXPLAIN (ANALYZE, TIMING OFF, COSTS OFF) " + q + ";", "SET work_mem = '64kB';\n")
        ms = float(re.search(r"Execution Time: ([\d.]+) ms", out).group(1))
        result = pg(q + ";", "SET work_mem = '64kB';\n").strip()
        print(f"POSTGRES SUBPLAN n {n} | {label} | {pg_node(out)} | rows {result} | {ms:.1f} ms")
