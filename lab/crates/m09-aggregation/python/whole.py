"""Ungrouped aggregation. Compare empty inputs and filters in DuckDB and Spark.
Run from lab/: python3 crates/m09-aggregation/python/whole.py
"""
from pathlib import Path
import duckdb
from pyspark.sql import SparkSession

queries = Path(__file__).resolve().parents[1] / "recordings/whole-56.txt"
db = duckdb.connect()
spark = (SparkSession.builder.master("local[2]").appName("whole")
         .config("spark.ui.enabled", "false").config("spark.sql.shuffle.partitions", "3")
         .getOrCreate())
print("DuckDB", duckdb.__version__, "Spark", spark.version)
for engine in (db, spark):
    engine.sql("CREATE TEMP VIEW sales AS SELECT * FROM (VALUES (7), (NULL), (-7), (4), (4)) AS t(amount)")
for block in queries.read_text().split("=== ")[1:]:
    name, sql = block.splitlines()[:2]
    print("===", name)
    print(sql)
    result = db.execute(sql).fetchall()
    print("DuckDB", result)
    frame = spark.sql(sql)
    print("Spark", [tuple(row) for row in frame.collect()])
    print(db.execute("EXPLAIN " + sql).fetchone()[1])
    frame.explain("extended")
spark.stop()
