"""Article: Projection pruning. Compare the same queries across three engines.
Run from lab/: python3 crates/m12-logical-opt/python/columns.py
"""
from pathlib import Path
from tempfile import TemporaryDirectory

import duckdb
import pgserver
import psycopg
from pyspark.sql import SparkSession

# Reuse the exact SQL captured by the Rust program.
source = Path(__file__).resolve().parents[1] / "recordings/columns-56.txt"
cases = [block.splitlines()[:2] for block in source.read_text().split("=== ")[1:]]
create = "CREATE TABLE visits (shop INT, visitor INT, spend INT, channel INT, memo VARCHAR)"
insert = "INSERT INTO visits VALUES (1,10,4,2,'a'),(1,10,4,2,'b'),(1,11,NULL,1,'c'),(2,10,8,1,'d'),(2,10,8,1,'d')"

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

spark = SparkSession.builder.master("local[1]").appName("Projection pruning").getOrCreate()
print("Spark", spark.version)
spark.createDataFrame(
    [(1,10,4,2,'a'),(1,10,4,2,'b'),(1,11,None,1,'c'),(2,10,8,1,'d'),(2,10,8,1,'d')],
    "shop INT, visitor INT, spend INT, channel INT, memo STRING",
).createOrReplaceTempView("visits")
for label, sql in cases:
    print("===", label)
    frame = spark.sql(sql)
    print(sql, frame.collect())
    frame.explain("extended")
spark.stop()
