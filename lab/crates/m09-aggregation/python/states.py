"""Decomposable and holistic aggregates. Compare the same partitions in DuckDB and Spark.
Run from lab/: python3 crates/m09-aggregation/python/states.py
"""
import duckdb
from pyspark.sql import SparkSession

sql = "SELECT count(x) AS n, sum(x) AS total, avg(x) AS mean, median(x) AS mid FROM sales"
local = "SELECT part, count(x), sum(x), avg(x), median(x) FROM sales GROUP BY part ORDER BY part"
spark = (SparkSession.builder.master("local[2]").appName("states")
         .config("spark.ui.enabled", "false").config("spark.sql.shuffle.partitions", "2")
         .getOrCreate())
db = duckdb.connect()
print("DuckDB", duckdb.__version__, "Spark", spark.version)
for label, a, b in [
    ("Uneven", [2, None], [8, 8, 20]),
    ("Separated", [1, 2, 3], [10, 11, 12]),
    ("Crossed", [1, 2, 90], [10, 11, 12]),
    ("Missing", [None, None], [0, 4]),
    ("All null", [None], [None, None]),
]:
    print("===", label)
    rows = [(i, x) for i, values in enumerate([a, b]) for x in values]
    db.execute("CREATE OR REPLACE TABLE sales(part INTEGER, x BIGINT)")
    db.executemany("INSERT INTO sales VALUES (?, ?)", rows)
    spark.createDataFrame(rows, "part INT, x LONG").createOrReplaceTempView("sales")
    for query in (local, sql):
        result = db.execute(query).fetchall()
        frame = spark.sql(query)
        assert result == [tuple(row) for row in frame.collect()]
        print(query, result)
    if label == "Uneven":
        print(db.execute("EXPLAIN " + sql).fetchone()[1])
        spark.sql(sql).explain("extended")
spark.stop()
