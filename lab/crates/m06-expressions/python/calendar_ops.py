"""Article: Date and timestamp arithmetic. Compare the same formulas in three engines.
Run from lab/: python3 crates/m06-expressions/python/calendar_ops.py
"""
from pathlib import Path
from tempfile import TemporaryDirectory

import duckdb
import pgserver
import psycopg
from pyspark.sql import SparkSession

# Reuse the exact SQL captured by the Rust program.
source = Path(__file__).resolve().parents[1] / "recordings/calendar_ops-56.txt"
cases = [block.splitlines()[:2] for block in source.read_text().split("=== ")[1:]]
create = "CREATE TABLE events (id BIGINT, stamp VARCHAR)"
insert = "INSERT INTO events VALUES (1,'2024-03-09 12:00:00-05:00'),(2,'2024-11-02 12:00:00-04:00'),(3,'2024-01-31 12:00:00-05:00'),(4,'2024-01-30 12:00:00-05:00'),(5,NULL)"

print("DuckDB", duckdb.__version__)
db = duckdb.connect()
db.execute("SET TimeZone='America/New_York'")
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
        pg.execute("SET TIME ZONE 'America/New_York'")
        pg.execute(create)
        pg.execute(insert)
        for label, sql in cases:
            print("===", label)
            print(sql, pg.execute(sql).fetchall())
            prefix = "EXPLAIN (ANALYZE, VERBOSE, COSTS OFF, TIMING OFF, SUMMARY OFF) "
            for row in pg.execute(prefix + sql):
                print(row[0])
    server.cleanup()

spark = SparkSession.builder.master("local[1]").appName("calendar_ops").getOrCreate()
print("Spark", spark.version)
spark.conf.set("spark.sql.session.timeZone", "America/New_York")
spark.createDataFrame(
    [(1,'2024-03-09 12:00:00-05:00'),(2,'2024-11-02 12:00:00-04:00'),(3,'2024-01-31 12:00:00-05:00'),(4,'2024-01-30 12:00:00-05:00'),(5,None)],
    "id BIGINT, stamp STRING",
).createOrReplaceTempView("events")
for label, sql in cases:
    print("===", label)
    sql = sql.replace("TIMESTAMP WITH TIME ZONE", "TIMESTAMP")
    frame = spark.sql(sql)
    print(sql)
    frame.selectExpr("id", "CAST(t AS STRING)", "CAST(finish AS STRING)", "(unix_timestamp(finish)-unix_timestamp(t))/3600 AS hours").show(truncate=False)
    frame.explain("extended")
spark.stop()
