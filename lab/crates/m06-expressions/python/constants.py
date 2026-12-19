"""Article: Constant folding and simplification. Compare the same formulas in three engines.
Run from lab/: python3 crates/m06-expressions/python/constants.py
"""
from pathlib import Path
from tempfile import TemporaryDirectory

import duckdb
import pgserver
import psycopg
from pyspark.sql import SparkSession

# Reuse the exact SQL captured by the Rust program.
source = Path(__file__).resolve().parents[1] / "recordings/constants-56.txt"
cases = [block.splitlines()[:2] for block in source.read_text().split("=== ")[1:]]
create = "CREATE TABLE orders (id BIGINT, qty BIGINT)"
insert = "INSERT INTO orders VALUES (1,5),(2,NULL),(3,0),(4,5)"

print("DuckDB", duckdb.__version__)
db = duckdb.connect()
db.execute(create)
db.execute(insert)
db.execute("SET explain_output = 'all'")
for label, sql in cases:
    print("===", label)
    print(sql, db.execute(sql).fetchall())
    for stage, plan in db.execute("EXPLAIN " + sql).fetchall():
        print(stage, plan, sep="\n")

probe = "SELECT CASE WHEN id > 0 THEN qty ELSE CAST('bad' AS BIGINT) END FROM orders"
print(probe, db.execute(probe).fetchall())
with TemporaryDirectory() as directory:
    server = pgserver.get_server(Path(directory))
    with psycopg.connect(server.get_uri(), autocommit=True) as pg:
        print(pg.execute("SELECT version()").fetchone()[0])
        pg.execute(create)
        pg.execute(insert)
        for sql in [probe, cases[-1][1]]:
            try:
                print(sql, pg.execute("EXPLAIN " + sql).fetchall())
            except psycopg.Error as exc:
                print(sql, str(exc))
                pg.rollback()
        for label, sql in cases[:-1]:
            print("===", label)
            print(sql, pg.execute(sql).fetchall())
            prefix = "EXPLAIN (ANALYZE, VERBOSE, COSTS OFF, TIMING OFF, SUMMARY OFF) "
            for row in pg.execute(prefix + sql):
                print(row[0])
    server.cleanup()

spark = SparkSession.builder.master("local[1]").appName("constants").getOrCreate()
print("Spark", spark.version)
spark.createDataFrame(
    [(1,5),(2,None),(3,0),(4,5)],
    "id BIGINT, qty BIGINT",
).createOrReplaceTempView("orders")
for label, sql in cases:
    print("===", label)
    frame = spark.sql(sql)
    print(sql, frame.collect())
    frame.explain("extended")
print(probe, spark.sql(probe).collect())
spark.stop()
