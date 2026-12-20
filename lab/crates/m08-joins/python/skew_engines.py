"""Article: "Duplicate keys and skew in hash joins" (the PostgreSQL and DuckDB part of its "In real engines" section).
1. PostgreSQL 16's skew optimization: 1,048,576 build rows (unique keys) joined with 4,194,304 probe rows of which 30%
   share one key, with work_mem = 1MB so that the Hash Join splits into batches. The same join twice, once against a
   probe table with column statistics (whose most common values let the Hash node keep the hot key's build row in an
   in-memory skew table) and once against an identical table without them. Batches, temp blocks written, and time.
2. DuckDB 2.0.1 on the output explosion of the Rust example: 4,096 x 4,096 rows sharing one key.
Usage: python3 skew_engines.py      (PostgreSQL at /tmp/pg, port 5433, database m08)
"""
import re, statistics, subprocess, time
import duckdb

B, P, HOT = 1_048_576, 4_194_304, 7
RUNS = 3
psql = ["psql", "-v", "ON_ERROR_STOP=1", "-h", "/tmp/pg", "-p", "5433", "-U", "postgres", "-d", "m08", "-X", "-q", "-At", "-F", " "]
PRE = "SET max_parallel_workers_per_gather = 0; SET jit = off;\n"


def pg(sql, settings=""):
    return subprocess.run(psql, input=PRE + settings + sql, text=True, check=True, capture_output=True).stdout


pg(f"""
DROP TABLE IF EXISTS sb; DROP TABLE IF EXISTS sp_stats; DROP TABLE IF EXISTS sp_nostats;
CREATE TABLE sb AS SELECT i AS k, i % 1000 AS v FROM generate_series(0::bigint, {B - 1}) AS t(i) ORDER BY hashint8(i);
CREATE TABLE sp_stats AS SELECT CASE WHEN abs(hashint8(i)) % 10 < 3 THEN {HOT} ELSE abs(hashint8(i + {P})) % {B} END AS k
  FROM generate_series(0::bigint, {P - 1}) AS t(i);
CREATE TABLE sp_nostats AS SELECT * FROM sp_stats;
ALTER TABLE sp_nostats ALTER COLUMN k SET STATISTICS 0;
VACUUM ANALYZE sb; VACUUM ANALYZE sp_stats; VACUUM ANALYZE sp_nostats;
""")
mcv = pg("SELECT coalesce(most_common_vals::text, 'none') FROM pg_stats WHERE tablename = 'sp_stats' AND attname = 'k';").strip()
print(f"POSTGRES MCV sp_stats | {mcv[:40]}")
none = pg("SELECT count(*) FROM pg_stats WHERE tablename = 'sp_nostats';").strip()
print(f"POSTGRES stats rows sp_nostats | {none}")

for table in ["sp_stats", "sp_nostats"]:
    q = f"SELECT count(*), sum(sb.v) FROM {table} p JOIN sb ON sb.k = p.k"
    times, plan = [], ""
    for _ in range(RUNS):
        plan = pg("EXPLAIN (ANALYZE, BUFFERS, TIMING OFF, COSTS OFF) " + q + ";", "SET work_mem = '1MB';\n")
        times.append(float(re.search(r"Execution Time: ([\d.]+) ms", plan).group(1)))
    batches = re.search(r"Batches: (\d+)", plan)[1]
    written = re.search(r"Hash Join.*?\n(?:.*\n)*?.*temp read=(\d+) written=(\d+)", plan)
    hash_line = next(l for l in plan.splitlines() if "Hash Cond" in l).strip()
    builds = re.findall(r"Seq Scan on (\w+)", plan)[-1]
    result = pg(q + ";", "SET work_mem = '1MB';\n").strip()
    print(f"POSTGRES {table} | builds on {builds} | {hash_line} | batches {batches} | temp read {written[1]} | "
          f"temp written {written[2]} | result {result} | {statistics.median(times):.1f} ms")

con = duckdb.connect()
con.execute("SET threads = 1")
con.execute(f"CREATE TABLE b AS SELECT CASE WHEN i < 4096 THEN {HOT} ELSE (hash(i) % 1099511627776 // 2 * 2)::BIGINT END AS k FROM range({B}) t(i)")
con.execute(f"CREATE TABLE p AS SELECT CASE WHEN i < 4096 THEN {HOT} ELSE (hash(i + {B}) % 1099511627776 // 2 * 2 + 1)::BIGINT END AS k FROM range({P}) t(i)")
times, result = [], None
for _ in range(RUNS):
    t = time.perf_counter()
    result = con.execute("SELECT count(*) FROM p JOIN b ON b.k = p.k").fetchone()[0]
    times.append((time.perf_counter() - t) * 1e3)
print(f"DUCKDB explosion | rows {result} | {statistics.median(times):.1f} ms")
