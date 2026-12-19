"""Article: Eager aggregation. Compare direct and grouped formulations.
Run from lab/: python3 crates/m12-logical-opt/python/eager.py
"""
from pathlib import Path
from tempfile import TemporaryDirectory

import duckdb
import pgserver
import psycopg
from pyspark.sql import SparkSession

# Reuse the exact SQL captured by the Rust program.
source = Path(__file__).resolve().parents[1] / "recordings/eager-56.txt"
cases = []
for block in source.read_text().split("=== ")[1:]:
    label, sql, _, alternate = block.splitlines()[:4]
    cases.extend([(label, sql), (label + " alternate", alternate)])
setup = [
    "CREATE TABLE buyers (id INT, active INT)",
    "INSERT INTO buyers VALUES (1,1),(2,1),(3,0),(4,1)",
    "CREATE TABLE sales (sid INT, buyer INT, fee INT)",
    "INSERT INTO sales VALUES (10,1,7),(11,1,7),(12,2,1),(13,3,NULL),(14,NULL,9)",
]

print("DuckDB", duckdb.__version__)
db = duckdb.connect()
for sql in setup:
    db.execute(sql)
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
        for sql in setup:
            pg.execute(sql)
        for label, sql in cases:
            print("===", label)
            print(sql, pg.execute(sql).fetchall())
            prefix = "EXPLAIN (ANALYZE, COSTS OFF, TIMING OFF, SUMMARY OFF) "
            for row in pg.execute(prefix + sql):
                print(row[0])
    server.cleanup()

spark = SparkSession.builder.master("local[1]").appName("Eager aggregation").getOrCreate()
print("Spark", spark.version)
spark.createDataFrame([(1, 1), (2, 1), (3, 0), (4, 1)], "id INT, active INT").createOrReplaceTempView("buyers")
spark.createDataFrame(
    [(10, 1, 7), (11, 1, 7), (12, 2, 1), (13, 3, None), (14, None, 9)],
    "sid INT, buyer INT, fee INT",
).createOrReplaceTempView("sales")
for label, sql in cases:
    print("===", label)
    sql = sql.replace("DOUBLE PRECISION", "DOUBLE")  # Spark type spelling
    frame = spark.sql(sql)
    print(sql, frame.collect())
    frame.explain("extended")
spark.stop()

# Isolate DuckDB's automatic partial aggregate pushdown on a larger input.
print("DuckDB", duckdb.__version__)
extra = duckdb.connect()
for setup_sql in [
    "CREATE TABLE buyers AS SELECT i::INT id, (i%2)::INT active FROM range(4) r(i)",
    "CREATE TABLE sales AS SELECT (i%4)::INT buyer, 1::INT fee FROM range(400) r(i)",
    "SET explain_output = 'all'",
]:
    print(setup_sql)
    extra.execute(setup_sql)
for group in ["active", "id, active"]:
    sql = (f"SELECT {group}, sum(fee) AS total FROM buyers JOIN sales ON id = buyer "
           f"GROUP BY {group} ORDER BY {group}")
    for disabled in ["", "partial_aggregate_pushdown"]:
        print("disabled_optimizers", repr(disabled))
        extra.execute(f"SET disabled_optimizers = '{disabled}'")
        print(sql, extra.execute(sql).fetchall())
        for stage, plan in extra.execute("EXPLAIN " + sql).fetchall():
            print(stage, plan, sep="\n")
