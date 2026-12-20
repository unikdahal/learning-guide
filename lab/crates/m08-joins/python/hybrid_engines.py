"""Article: "Hybrid hash join" (the PostgreSQL part of its "In real engines" section).
PostgreSQL 16's Hash Join is a hybrid hash join: batch 0 stays in memory. On the Rust example's shape (4,194,304
build rows and 16,777,216 probe rows, keys random in [0, 8,388,608)), single-threaded:
1. Temp blocks written with 2 batches and with 128 batches: batch 0's share is never written.
2. A build side whose size the planner underestimates (a filter it can't estimate): the Hash node starts with one
   batch and doubles its batches at run time, reported as "Batches: N (originally 1)".
Usage: python3 hybrid_engines.py      (PostgreSQL at /tmp/pg, port 5433, database m08)
"""
import re, subprocess

B, P, RANGE = 4_194_304, 16_777_216, 8_388_608
psql = ["psql", "-v", "ON_ERROR_STOP=1", "-h", "/tmp/pg", "-p", "5433", "-U", "postgres", "-d", "m08", "-X", "-q", "-At", "-F", " "]
PRE = "SET max_parallel_workers_per_gather = 0; SET jit = off; SET enable_mergejoin = off;\n"


def pg(sql, settings=""):
    return subprocess.run(psql, input=PRE + settings + sql, text=True, check=True, capture_output=True).stdout


pg(f"""
DROP TABLE IF EXISTS hb; DROP TABLE IF EXISTS hp;
CREATE TABLE hb AS SELECT abs(hashint8(i)) % {RANGE} AS k, abs(hashint8(i + {P})) % 1000 AS v FROM generate_series(0::bigint, {B - 1}) AS t(i);
CREATE TABLE hp AS SELECT abs(hashint8(i + {2 * P})) % {RANGE} AS k FROM generate_series(0::bigint, {P - 1}) AS t(i);
VACUUM ANALYZE hb; VACUUM ANALYZE hp;
""")


def explain(q, wm):
    out = pg("EXPLAIN (ANALYZE, BUFFERS, TIMING OFF) " + q + ";", f"SET work_mem = '{wm}';\n")
    lines = out.splitlines()
    hj = next(i for i, l in enumerate(lines) if "Hash Join" in l)
    temp = re.search(r"temp read=(\d+) written=(\d+)", "\n".join(lines[hj:hj + 3]))
    hl = next(l for l in lines if "Buckets:" in l)
    batches = re.search(r"Batches: (\d+)(?: \(originally (\d+)\))?", hl)
    hash_node = next(l for l in lines if l.strip().startswith("->  Hash  "))
    est = int(re.search(r"rows=(\d+) width", hash_node)[1])
    actual = int(re.search(r"actual rows=(\d+)", hash_node)[1])
    ms = float(re.search(r"Execution Time: ([\d.]+) ms", out)[1])
    return {"batches": int(batches[1]), "originally": int(batches[2] or batches[1]), "written": int(temp[2]) if temp else 0,
            "est": est, "actual": actual, "ms": ms}


q = "SELECT count(*) FROM hp p JOIN hb b ON b.k = p.k"
for wm in ["64MB", "1MB"]:
    r = explain(q, wm)
    print(f"POSTGRES batch0 work_mem {wm} | batches {r['batches']} | temp written {r['written']} blocks | {r['ms']:.1f} ms")

q = "SELECT count(*) FROM hp p JOIN (SELECT * FROM hb WHERE k % 3 = v % 3) b ON b.k = p.k"
r = explain(q, "4MB")
print(f"POSTGRES underestimate work_mem 4MB | estimated {r['est']} rows | actual {r['actual']} rows | "
      f"batches {r['batches']} | originally {r['originally']} | temp written {r['written']} blocks | {r['ms']:.1f} ms")
