"""Comparison sorts vs radix sort. Toggle Spark radix eligibility on the same signed keys.
Run from lab/: python3 crates/m10-sorting-windows/python/digits.py
"""
from pyspark.sql import SparkSession

spark = (SparkSession.builder.master("local[2]").appName("digits")
         .config("spark.ui.enabled", "false").config("spark.sql.shuffle.partitions", "2")
         .getOrCreate())
print("Spark", spark.version)
rows = [(257, 0), (-1, 1), (0, 2), (256, 3), (-256, 4), (1, 5)]
spark.createDataFrame(rows, "k LONG, seq LONG").createOrReplaceTempView("keys")
for order in ["k", "k, seq"]:
    for enabled in ["true", "false"]:
        spark.conf.set("spark.sql.sort.enableRadixSort", enabled)
        query = f"SELECT k, seq FROM keys ORDER BY {order}"
        report = spark.sql(query)
        print(query, "enableRadixSort", enabled, [tuple(r) for r in report.collect()])
        report.explain("extended")
spark.stop()
