"""Article: Vectorized expression kernels. Compare the same formulas in three engines.
Run from lab/: python3 crates/m06-expressions/python/kernels.py
"""
from pathlib import Path
from tempfile import TemporaryDirectory

import duckdb
import pgserver
import psycopg
from pyspark.sql import SparkSession

# Reuse the exact SQL captured by the Rust program.
source = Path(__file__).resolve().parents[1] / "recordings/kernels-56.txt"
cases = [block.splitlines()[:2] for block in source.read_text().split("=== ")[1:]]
create = "CREATE TABLE orders (id BIGINT, qty BIGINT, price BIGINT, shipping BIGINT)"
insert = "INSERT INTO orders VALUES (1,2,7,3),(2,NULL,7,3),(3,2,7,NULL),(4,2,NULL,3),(5,2,7,3)"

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

with TemporaryDirectory() as directory:
    server = pgserver.get_server(Path(directory))
    with psycopg.connect(server.get_uri()) as pg:
        print(pg.execute("SELECT version()").fetchone()[0])
        pg.execute(create)
        pg.execute(insert)
        for label, sql in cases:
            print("===", label)
            print(sql, pg.execute(sql).fetchall())
            prefix = "EXPLAIN (ANALYZE, VERBOSE, COSTS OFF, TIMING OFF, SUMMARY OFF) "
            for row in pg.execute(prefix + sql):
                print(row[0])
    server.cleanup()

spark = SparkSession.builder.master("local[1]").appName("Expression kernels").getOrCreate()
print("Spark", spark.version)
spark.createDataFrame(
    [(1,2,7,3),(2,None,7,3),(3,2,7,None),(4,2,None,3),(5,2,7,3)],
    "id BIGINT, qty BIGINT, price BIGINT, shipping BIGINT",
).createOrReplaceTempView("orders")
for label, sql in cases:
    print("===", label)
    frame = spark.sql(sql)
    print(sql, frame.collect())
    frame.explain("extended")
spark.stop()
