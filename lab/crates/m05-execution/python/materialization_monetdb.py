"""Article: "The materialization model" (the "In real engines" section).
Runs SELECT sum(amount * 2) FROM orders WHERE amount > T in embedded MonetDB (MonetDBe) on one thread, over the
same 10,000,000 rows as materialize.rs. Prints MonetDB's own TRACE of the query, its MAL program with the size of
every intermediate column and the microseconds of each statement, and the process's peak memory growth.
Needs Python 3.10 (the newest MonetDBe wheels are for 3.10): uv venv -p 3.10 /tmp/mdb && uv pip install -p
/tmp/mdb/bin/python monetdbe numpy "setuptools<70"
Usage: /tmp/mdb/bin/python materialization_monetdb.py OUT_FILE
"""
import statistics, sys, time
import numpy as np
import monetdbe
from monetdbe._cffi.internal import result_fetch_numpy, version

N = 10_000_000
out = open(sys.argv[1], "w")


def say(line=""):
    print(line)
    out.write(line + "\n")


def rss_kb(field):
    for line in open("/proc/self/status"):
        if line.startswith(field):
            return int(line.split()[1])


con = monetdbe.connect(":memory:", nr_threads=1)
cur = con.cursor()
i = np.arange(N, dtype=np.int64)
cur.execute("CREATE TABLE orders (id bigint, customer_id bigint, amount bigint)")
con.append("orders", {"id": i, "customer_id": (i * 7919) % 100000, "amount": 1 + (i * 31) % 100})
del i
say(f"MonetDBe {version()}, nr_threads=1, {N} rows")


def run(sql):
    res, _ = con._internal.query(sql, make_result=True)
    data = result_fetch_numpy(res) if res and res.nrows else {}
    con._internal.cleanup_result(res)
    return data


for t in [99, 50, 20, 0]:
    q = f"SELECT cast(sum(amount * 2) AS bigint) FROM orders WHERE amount > {t}"
    expected = int(sum(a * 2 for a in range(1, 101) if a > t) * (N // 100))
    got = int(list(run(q).values())[0][0])
    assert got == expected, (got, expected)
    times = []
    for _ in range(7):
        s = time.perf_counter()
        run(q)
        times.append((time.perf_counter() - s) * 1e3)
    # Reset the peak resident size, run once, and see how far it rose above where it started.
    open("/proc/self/clear_refs", "w").write("5")
    before = rss_kb("VmRSS")
    run(q)
    peak = rss_kb("VmHWM") - before
    say(f"-- threshold {t}: median {statistics.median(times):.1f} ms, peak memory growth {peak / 1024:.1f} MB")
    trace = run("TRACE " + q)
    for usec, stmt in zip(trace["usec"], trace["statement"]):
        if any(k in stmt for k in ("algebra.", "batcalc.", "aggr.", "sql.bind(")):
            say(f"{int(usec):>8} us  {stmt}")
out.close()
