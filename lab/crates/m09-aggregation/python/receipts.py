"""DISTINCT aggregates. Compare DuckDB and Spark on the same seven receipt queries.
Run from lab/: python3 crates/m09-aggregation/python/receipts.py
"""
from pathlib import Path

import duckdb
from pyspark.sql import SparkSession

setup, *queries = (Path(__file__).resolve().parents[1] / "examples/receipts.sql").read_text().splitlines()
db = duckdb.connect()
db.execute(setup)
spark = (SparkSession.builder.master("local[2]").appName("receipts")
         .config("spark.ui.enabled", "false").config("spark.sql.shuffle.partitions", "2")
         .getOrCreate())
spark.sql(setup.replace("CREATE TABLE", "CREATE TEMP VIEW"))
print("DuckDB", duckdb.__version__, "Spark", spark.version)
for sql in queries:
    expected = db.execute(sql).fetchall()
    print(sql, expected)
    print(db.execute("EXPLAIN " + sql).fetchone()[1])
    report = spark.sql(sql)
    actual = [tuple(r) for r in report.collect()]
    print("Spark", actual)
    assert actual == expected
    report.explain("extended")
spark.stop()
