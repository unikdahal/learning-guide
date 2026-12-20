"""Skipping partial aggregation adaptively. Read Spark output counters with two source partitions.
Run from lab/: python3 crates/m09-aggregation/python/probe.py
"""
from pyspark.sql import SparkSession


def counters(node):
    if node.nodeName() == "HashAggregate":
        print("HashAggregate output rows", node.metrics().apply("numOutputRows").value())
    children = node.children()
    for i in range(children.size()):
        counters(children.apply(i))


spark = (SparkSession.builder.master("local[2]").appName("probe")
         .config("spark.ui.enabled", "false").config("spark.sql.shuffle.partitions", "2")
         .config("spark.sql.adaptive.enabled", "false").getOrCreate())
print("Spark", spark.version)
sql = "SELECT sensor, count(*) AS readings FROM events GROUP BY sensor ORDER BY sensor"
for name, widths in [("Burst", [10, 1, 1, 1]), ("Quiet", [1, 1, 1, 10]),
                     ("Boundary", [8, 1, 1, 1]), ("Late", [8, 10, 1, 1])]:
    rows = [((8 if name == "Late" and i == 1 else 0) + j % width,)
            for i, width in enumerate(widths) for j in range(10)]
    rdd = spark.sparkContext.parallelize([rows, rows], 2).flatMap(lambda part: part)
    spark.createDataFrame(rdd, "sensor LONG").createOrReplaceTempView("events")
    for query in [sql.removesuffix(" ORDER BY sensor"), sql]:
        report = spark.sql(query)
        print(name, query, sorted(tuple(r) for r in report.collect()))
        counters(report._jdf.queryExecution().executedPlan())
        report.explain("extended")
spark.stop()
