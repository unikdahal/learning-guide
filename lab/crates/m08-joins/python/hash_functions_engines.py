"""Article: "Hash functions for query engines" (the PostgreSQL and DuckDB part of its "In real engines" section).
Hashes the same three shapes of 65,536 integer keys as hash_functions.rs (sequential, multiples of 1024, midnight
timestamps) with each engine's own hash function for 64-bit integers, PostgreSQL's hashint8() and DuckDB's hash(),
puts them into 65,536 buckets by the low 16 bits, and reports empty buckets, the fullest bucket and the average
number of keys a lookup of a present key compares.
Usage: python3 hash_functions_engines.py            (PostgreSQL at /tmp/pg, port 5433, database m08)
"""
import subprocess
import duckdb

N = 65_536
SHAPES = [
    ("sequential", "i"),
    ("multiples of 1024", "i * 1024"),
    ("midnight timestamps", "1577836800 + i * 86400"),
]

psql = ["psql", "-v", "ON_ERROR_STOP=1", "-h", "/tmp/pg", "-p", "5433", "-U", "postgres", "-d", "m08", "-X", "-q", "-At", "-F", " "]
def pg(sql):
    return subprocess.run(psql, input=sql, text=True, check=True, capture_output=True).stdout.split()

for shape, expr in SHAPES:
    buckets = f"""
    WITH k AS (SELECT ({expr})::bigint AS key FROM generate_series(0::bigint, {N - 1}) AS t(i)),
         b AS (SELECT hashint8(key) & {N - 1} AS bucket, count(*) AS c FROM k GROUP BY 1)"""
    empty, fullest, cmp = pg(buckets + f" SELECT {N} - count(*), max(c), round(sum(c * c)::numeric / {N}, 2) FROM b;")
    hist = pg(buckets + " SELECT count(*) FILTER (WHERE least(c, 8) = s) FROM b, generate_series(1, 8) AS g(s) GROUP BY s ORDER BY s;")
    print(f"POSTGRES {shape} | hashint8 | empty {100 * int(empty) / N:.1f}% | fullest {fullest} | compared per hit {float(cmp):.2f} | buckets by size {empty} {' '.join(hist)}")

con = duckdb.connect()
for shape, expr in SHAPES:
    empty, fullest, cmp = con.execute(f"""
    WITH k AS (SELECT ({expr})::BIGINT AS key FROM range({N}) AS t(i)),
         b AS (SELECT hash(key) % {N} AS bucket, count(*) AS c FROM k GROUP BY 1)
    SELECT {N} - count(*), max(c), round(sum(c * c) / {N}, 2) FROM b""").fetchone()
    hist = [con.execute(f"""
    WITH k AS (SELECT ({expr})::BIGINT AS key FROM range({N}) AS t(i)),
         b AS (SELECT hash(key) % {N} AS bucket, count(*) AS c FROM k GROUP BY 1)
    SELECT count(*) FROM b WHERE least(c, 8) = {s}""").fetchone()[0] for s in range(1, 9)]
    print(f"DUCKDB {shape} | hash | empty {100 * int(empty) / N:.1f}% | fullest {fullest} | compared per hit {float(cmp):.2f} | buckets by size {empty} {' '.join(map(str, hist))}")
