"""Vectorized aggregate updates. Check paid and booked totals with DuckDB and Spark.
Run from lab/: python3 crates/m09-aggregation/python/scatter.py
"""
from pyspark.sql import SparkSession
import duckdb

spark = (SparkSession.builder.master("local[2]").appName("scatter")
         .config("spark.ui.enabled", "false").config("spark.sql.shuffle.partitions", "2")
         .getOrCreate())
db = duckdb.connect()
print("DuckDB", duckdb.__version__, "Spark", spark.version)
sql = "SELECT shop, sum(amount) FILTER (WHERE paid) AS receipts, sum(amount) AS booked FROM sales GROUP BY shop ORDER BY shop"
keys = [1, 2, 1, 1, 3, 2, 2, 4]
amounts = [5, 30, 7, -5, None, 20, 4, 9]
for label, flags in [
    ("Mixed", [True, False, True, None, True, False, True, False]),
    ("All", [True] * 8), ("None", [False] * 8), ("Unknown", [None] * 8),
    ("Cancel", [True, False, False, True, False, False, False, False]),
]:
    rows = list(zip(keys, amounts, flags))
    db.execute("CREATE OR REPLACE TABLE sales(shop BIGINT, amount BIGINT, paid BOOLEAN)")
    db.executemany("INSERT INTO sales VALUES (?,?,?)", rows)
    spark.createDataFrame(rows, "shop LONG, amount LONG, paid BOOLEAN").createOrReplaceTempView("sales")
    results = db.execute(sql).fetchall()
    frame = spark.sql(sql)
    assert results == [tuple(row) for row in frame.collect()]
    print(label, sql, results)
    if label == "Mixed":
        print(db.execute("EXPLAIN " + sql).fetchone()[1])
        frame.explain("extended")
spark.stop()
