"""Article: JIT-compiling expressions. Compare PostgreSQL LLVM and Spark generated Java.
Run from lab/: python3 crates/m06-expressions/python/compilation.py
Set PGHOST, PGPORT, PGUSER and PGDATABASE for a JIT-enabled PostgreSQL server.
"""
from pathlib import Path
from statistics import median

import psycopg
from pyspark.sql import SparkSession

source = Path(__file__).resolve().parents[1] / "recordings/compilation-56.txt"
cases = [block.splitlines()[:2] for block in source.read_text().split("=== ")[1:]]
rows = [(1,2,7),(2,None,8),(3,0,9),(4,2,7),(5,3,None)]
schema = "id BIGINT, qty BIGINT, price BIGINT"
with psycopg.connect("", prepare_threshold=None) as pg:
    print(pg.execute("SELECT version()").fetchone()[0])
    assert pg.execute("SELECT pg_jit_available()").fetchone()[0]
    pg.execute("SET LOCAL max_parallel_workers_per_gather = 0")
    pg.execute("SET LOCAL jit_above_cost = 0")
    pg.execute("SET LOCAL jit_inline_above_cost = -1")
    pg.execute("SET LOCAL jit_optimize_above_cost = -1")
    pg.execute(f"CREATE TEMP TABLE items ({schema})")
    pg.cursor().executemany("INSERT INTO items VALUES (%s, %s, %s)", rows)
    pg.execute("ANALYZE items")
    explain = "EXPLAIN (ANALYZE, TIMING OFF, FORMAT JSON) "
    for label, sql in cases:
        print("===", label)
        print(sql)
        baseline = None
        for mode in ["off", "on"]:
            pg.execute("SET LOCAL jit = " + mode)
            result = pg.execute(sql).fetchall()
            if baseline is None:
                baseline = result
            assert result == baseline
            plan = pg.execute(explain + sql).fetchone()[0][0]
            print("jit", mode, result)
            print("JIT", mode, plan.get("JIT"))
            print(plan["Plan"])

    # Same session, one warm-up pair followed by nine measured pairs per size.
    for n in [1000, 1000000]:
        pg.execute("SET LOCAL jit = off")
        table = f"bench_{n}"
        setup = (f"CREATE TEMP TABLE {table} AS SELECT i AS id, "
                 f"NULLIF(i % 7, 0)::bigint AS qty, (i % 97)::bigint AS price "
                 f"FROM generate_series(1,{n}) AS i")
        pg.execute(setup)
        pg.execute("ANALYZE " + table)
        sql = f"SELECT SUM(COALESCE(qty * price, 0) + 3) FROM {table}"
        print(setup)
        print(sql)
        samples = {"off": [], "on": []}
        for iteration in range(10):
            for mode in (["off", "on"] if iteration % 2 == 0 else ["on", "off"]):
                pg.execute("SET LOCAL jit = " + mode)
                plan = pg.execute(explain + sql).fetchone()[0][0]
                assert ("JIT" in plan) == (mode == "on")
                if iteration:
                    samples[mode].append(plan["Execution Time"])
                else:
                    print(mode, pg.execute(sql).fetchone(), plan)
        for mode, times in samples.items():
            print(n, mode, times, "median ms", median(times))

spark = SparkSession.builder.master("local[1]").appName("Compilation").getOrCreate()
spark.conf.set("spark.sql.adaptive.enabled", "false")
spark.conf.set("spark.sql.shuffle.partitions", "1")
print("Spark", spark.version)
spark.createDataFrame(rows, schema).createOrReplaceTempView("items")
for label, sql in cases:
    print("===", label)
    print(sql)
    for enabled in ["false", "true"]:
        spark.conf.set("spark.sql.codegen.wholeStage", enabled)
        frame = spark.sql(sql)
        print("wholeStage", enabled, frame.collect())
        frame.explain("extended")
        frame.explain("codegen")
spark.stop()
