"""Article: Null handling in kernels. Compare division and a valid zero divisor.
Run from lab/: python3 crates/m06-expressions/python/validity.py
"""
from pathlib import Path
from tempfile import TemporaryDirectory

import duckdb
import pgserver
import psycopg
from pyspark.sql import SparkSession

# Reuse the exact SQL captured by the Rust program.
source = Path(__file__).resolve().parents[1] / "recordings/validity-56.txt"
cases = [block.splitlines()[:2] for block in source.read_text().split("=== ")[1:]]
create = "CREATE TABLE shares (id BIGINT, cost BIGINT, units BIGINT)"
insert = "INSERT INTO shares VALUES (1,12,3),(2,8,NULL),(3,NULL,0),(4,NULL,NULL),(5,0,2),(6,18,3)"

probe = "SELECT cost / 0 AS rate FROM shares WHERE id = 1"
print("DuckDB", duckdb.__version__)
db = duckdb.connect()
db.execute(create)
db.execute(insert)
print(probe, db.execute(probe).fetchall())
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
        try:
            pg.execute(probe).fetchall()
        except psycopg.errors.DivisionByZero as error:
            print(probe, error.sqlstate, error.diag.message_primary)
            pg.rollback()
    server.cleanup()

spark = SparkSession.builder.master("local[1]").appName("Validity").getOrCreate()
print("Spark", spark.version)
spark.createDataFrame(
    [(1,12,3),(2,8,None),(3,None,0),(4,None,None),(5,0,2),(6,18,3)],
    "id BIGINT, cost BIGINT, units BIGINT",
).createOrReplaceTempView("shares")
for label, sql in cases:
    print("===", label)
    frame = spark.sql(sql)
    print(sql, frame.collect())
    frame.explain("extended")
print("ANSI", spark.conf.get("spark.sql.ansi.enabled"))
try:
    print(probe, spark.sql(probe).collect())
except Exception as error:
    if error.getCondition() != "DIVIDE_BY_ZERO":
        raise
    print(probe, error.getCondition())
spark.stop()
