"""Article: Casts and type conversion. Compare the same formulas in three engines.
Run from lab/: python3 crates/m06-expressions/python/casts.py
"""
from pathlib import Path
from tempfile import TemporaryDirectory

import duckdb
import pgserver
import psycopg
from pyspark.sql import SparkSession

# Reuse the exact SQL captured by the Rust program.
source = Path(__file__).resolve().parents[1] / "recordings/casts-56.txt"
cases = [block.splitlines()[:2] for block in source.read_text().split("=== ")[1:]]
create = "CREATE TABLE incoming (id BIGINT, raw VARCHAR)"
insert = "INSERT INTO incoming VALUES (1,'007'),(2,' 7 '),(3,'2.5'),(4,'-2.5'),(5,'2147483648'),(6,'bad'),(7,NULL),(8,'7'),(9,'1e2')"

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
            if label == "Two steps":
                continue  # a numeric-to-integer cast also needs a range check
            for target in ["INTEGER", "BIGINT", "DECIMAL(12,1)"]:
                sql = sql.replace(f"TRY_CAST(raw AS {target})",
                                  f"CASE WHEN pg_input_is_valid(raw, '{target}') THEN CAST(raw AS {target}) END")
            print("===", label)
            print(sql, pg.execute(sql).fetchall())
            prefix = "EXPLAIN (ANALYZE, VERBOSE, COSTS OFF, TIMING OFF, SUMMARY OFF) "
            for row in pg.execute(prefix + sql):
                print(row[0])
    server.cleanup()

spark = SparkSession.builder.master("local[1]").appName("casts").getOrCreate()
print("Spark", spark.version)
spark.createDataFrame(
    [(1,'007'),(2,' 7 '),(3,'2.5'),(4,'-2.5'),(5,'2147483648'),(6,'bad'),(7,None),(8,'7'),(9,'1e2')],
    "id BIGINT, raw STRING",
).createOrReplaceTempView("incoming")
for label, sql in cases:
    print("===", label)
    frame = spark.sql(sql)
    print(sql, frame.collect())
    frame.explain("extended")
spark.stop()
