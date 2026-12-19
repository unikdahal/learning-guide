"""Article: String functions at speed. Compare the same formulas in three engines.
Run from lab/: python3 crates/m06-expressions/python/strings.py
"""
from pathlib import Path
from tempfile import TemporaryDirectory

import duckdb
import pgserver
import psycopg
from pyspark.sql import SparkSession

# Reuse the exact SQL captured by the Rust program.
source = Path(__file__).resolve().parents[1] / "recordings/strings-56.txt"
cases = [block.splitlines()[:2] for block in source.read_text().split("=== ")[1:]]
create = "CREATE TABLE labels (id BIGINT, tag VARCHAR)"
insert = "INSERT INTO labels VALUES (1,'a'),(2,'aa'),(3,'abc'),(4,'café'),(5,'café'),(6,'猫'),(7,'CAB'),(8,''),(9,NULL)"

print("DuckDB", duckdb.__version__)
db = duckdb.connect()
db.execute(create)
db.execute(insert)
# DuckDB octet_length expects a blob. Encode the text as UTF-8.
db.execute("SET explain_output = 'all'")
for label, sql in cases:
    sql = sql.replace("octet_length(tag)", "octet_length(encode(tag))")
    sql = sql.replace("regexp_like(", "regexp_matches(")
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

spark = SparkSession.builder.master("local[1]").appName("strings").getOrCreate()
print("Spark", spark.version)
spark.createDataFrame(
    [(1,'a'),(2,'aa'),(3,'abc'),(4,'café'),(5,'café'),(6,'猫'),(7,'CAB'),(8,''),(9,None)],
    "id BIGINT, tag STRING",
).createOrReplaceTempView("labels")
for label, sql in cases:
    print("===", label)
    frame = spark.sql(sql)
    print(sql, frame.collect())
    frame.explain("extended")
spark.stop()
