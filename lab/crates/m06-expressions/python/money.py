"""Article: Decimal arithmetic. Compare the same formulas in three engines.
Run from lab/: python3 crates/m06-expressions/python/money.py
"""
from pathlib import Path
from tempfile import TemporaryDirectory

import duckdb
import pgserver
import psycopg
from pyspark.sql import SparkSession

# Reuse the exact SQL captured by the Rust program.
source = Path(__file__).resolve().parents[1] / "recordings/money-56.txt"
cases = [block.splitlines()[:2] for block in source.read_text().split("=== ")[1:]]
cases = [(label, sql) for label, sql in cases if label != "Wide"]
create = "CREATE TABLE lines (id BIGINT, price DECIMAL(8,2), rate DECIMAL(5,3))"
insert = "INSERT INTO lines VALUES (1,'0.05','0.100'),(2,'0.05','0.100'),(3,'-0.05','0.100'),(4,'1.00','0.300'),(5,'999999.99','0.015'),(6,NULL,'0.100')"

print("DuckDB", duckdb.__version__)
db = duckdb.connect()
db.execute(create)
db.execute(insert)
db.execute("SET explain_output = 'all'")
for label, sql in cases:
    print("===", label)
    print(db.execute("DESCRIBE " + sql).fetchall())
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

spark = SparkSession.builder.master("local[1]").appName("money").getOrCreate()
print("Spark", spark.version)
spark.sql("CREATE OR REPLACE TEMP VIEW lines AS SELECT id, CAST(p AS DECIMAL(8,2)) price, CAST(r AS DECIMAL(5,3)) rate FROM VALUES " + insert.split("VALUES ")[1] + " AS t(id,p,r)")
for label, sql in cases:
    print("===", label)
    frame = spark.sql(sql)
    print(sql, frame.collect())
    frame.explain("extended")
spark.stop()
