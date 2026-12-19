"""Article: "Join hash table layout and cache behavior" (the DuckDB part of its "In real engines" section).
Joins 4,194,304 probe rows with build sides of 1,024 to 4,194,304 rows with unique random keys, single-threaded,
and reports the median time over five runs of SELECT count(*), sum(b.v % 1000) FROM p JOIN b ON p.k = b.k.
Usage: python3 cache_layout_engines.py
"""
import statistics, time
import duckdb

PROBES = 4_194_304
con = duckdb.connect()
con.execute("SET threads = 1")
for bits in range(10, 23, 2):
    n = 1 << bits
    con.execute("DROP TABLE IF EXISTS b; DROP TABLE IF EXISTS p")
    con.execute(f"CREATE TABLE b AS SELECT (hash(i) >> 1)::BIGINT AS k, (hash(i + 1000000000) >> 1)::BIGINT AS v FROM range({n}) t(i)")
    con.execute(f"CREATE TABLE p AS SELECT (hash(hash(i) % {n}) >> 1)::BIGINT AS k FROM range({PROBES}) t(i)")
    q = "SELECT count(*), sum(b.v % 1000) FROM p JOIN b ON p.k = b.k"
    times, rows = [], None
    for _ in range(5):
        t = time.perf_counter()
        rows = con.execute(q).fetchall()
        times.append(time.perf_counter() - t)
    assert rows[0][0] == PROBES, rows
    print(f"DUCKDB n {n} | {statistics.median(times) * 1e3:.1f} ms | {statistics.median(times) * 1e9 / PROBES:.2f} ns per probe row")
