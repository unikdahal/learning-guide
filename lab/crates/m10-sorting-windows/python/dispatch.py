"""Sorting in query engines. Replay the job queue with DuckDB and Spark defaults.
Run from lab/: python3 crates/m10-sorting-windows/python/dispatch.py
"""
from pathlib import Path

import duckdb
from pyspark.sql import SparkSession

setup, *queries = (Path(__file__).resolve().parents[1] / "examples/dispatch.sql").read_text().splitlines()
db = duckdb.connect()
db.execute(setup)
spark = (SparkSession.builder.master("local[2]").appName("dispatch")
         .config("spark.ui.enabled", "false").config("spark.sql.shuffle.partitions", "2")
         .getOrCreate())
spark.sql(setup.replace("CREATE TABLE", "CREATE TEMP VIEW"))
print("DuckDB", duckdb.__version__, "Spark", spark.version)
for sql in queries:
    print("===", sql)
    print("DuckDB:", *(row[0] for row in db.execute(sql).fetchall()))
    report = spark.sql(sql)
    print("Spark:", *(row[0] for row in report.collect()))
    print(db.execute("EXPLAIN " + sql).fetchone()[1].rstrip())
    report.explain("extended")
spark.stop()
