"""Article: Join elimination. Test duplicate-sensitive consumers.
Run from lab/: python3 crates/m12-logical-opt/python/remove_join.py
"""
from pathlib import Path
from tempfile import TemporaryDirectory

import duckdb
import pgserver
import psycopg
from pyspark.sql import SparkSession

# Reuse the exact SQL captured by the Rust program.
source = Path(__file__).resolve().parents[1] / "recordings/remove_join-56.txt"
cases = [block.splitlines()[:2] for block in source.read_text().split("=== ")[1:]]
setup = [
    "CREATE TABLE buyers (id INT, active INT)",
    "INSERT INTO buyers VALUES (1,1),(2,0),(3,1),(4,1)",
    "CREATE TABLE sales (sid INT, buyer INT, fee INT)",
    "INSERT INTO sales VALUES (10,1,7),(11,1,7),(12,2,2),(13,3,NULL),(14,NULL,9)",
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
        # Test the same queries with an enforced nullable foreign key in PostgreSQL.
        pg.execute("ALTER TABLE buyers ADD PRIMARY KEY (id)")
        pg.execute("ALTER TABLE sales ADD FOREIGN KEY (buyer) REFERENCES buyers(id)")
        for label, sql in cases + [
            ("Key left", "SELECT sid FROM sales LEFT JOIN buyers ON buyer = id ORDER BY sid"),
            ("Key filter", "SELECT sid FROM sales WHERE buyer IS NOT NULL ORDER BY sid"),
        ]:
            print("===", label)
            print(sql, pg.execute(sql).fetchall())
            prefix = "EXPLAIN (ANALYZE, COSTS OFF, TIMING OFF, SUMMARY OFF) "
            for row in pg.execute(prefix + sql):
                print(row[0])
    server.cleanup()

spark = SparkSession.builder.master("local[1]").appName("Join elimination").getOrCreate()
print("Spark", spark.version)
spark.createDataFrame([(1, 1), (2, 0), (3, 1), (4, 1)], "id INT, active INT").createOrReplaceTempView("buyers")
spark.createDataFrame(
    [(10, 1, 7), (11, 1, 7), (12, 2, 2), (13, 3, None), (14, None, 9)],
    "sid INT, buyer INT, fee INT",
).createOrReplaceTempView("sales")
for label, sql in cases:
    print("===", label)
    frame = spark.sql(sql)
    print(sql, frame.collect())
    frame.explain("extended")
spark.stop()
