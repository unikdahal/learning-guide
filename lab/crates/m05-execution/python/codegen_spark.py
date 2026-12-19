"""Article: "Query compilation with produce/consume" (the "In real engines" section).
Spark's whole-stage code generation is produce/consume compilation in a production engine. This prints the Java
code Spark generates for a filter-and-sum query, and times a join-and-group-by query with whole-stage code
generation on and off, on one core, over the Parquet files written by physical_plans.rs (2,000,000 orders).
Usage: python3 codegen_spark.py OUT_DIR
"""
import os, statistics, sys, time
from pyspark.sql import SparkSession

out = sys.argv[1]
os.makedirs(out, exist_ok=True)
spark = (SparkSession.builder.master("local[1]").config("spark.ui.enabled", "false")
         .config("spark.sql.shuffle.partitions", "1").config("spark.sql.adaptive.enabled", "false").getOrCreate())
spark.sparkContext.setLogLevel("OFF")
spark.read.parquet("/tmp/m05-physical/orders.parquet").createOrReplaceTempView("orders")
spark.read.parquet("/tmp/m05-physical/customers.parquet").createOrReplaceTempView("customers")

SUM = "SELECT sum(amount * 2) AS s FROM orders WHERE amount > 20"
JOIN = """SELECT c.region, sum(o.amount) AS total FROM orders o JOIN customers c ON o.customer_id = c.id
WHERE o.amount > 20 GROUP BY c.region"""

codegen = spark._jvm.PythonSQLUtils.explainString(spark.sql(SUM)._jdf.queryExecution(), "codegen")
open(os.path.join(out, "spark_codegen.txt"), "w").write(codegen)
plan = spark._jvm.PythonSQLUtils.explainString(spark.sql(JOIN)._jdf.queryExecution(), "simple")
open(os.path.join(out, "spark_join_plan.txt"), "w").write(plan)

lines = []
for label, on in [("whole-stage codegen on", "true"), ("whole-stage codegen off", "false")]:
    spark.conf.set("spark.sql.codegen.wholeStage", on)
    for name, q in [("q_sum", SUM), ("q_join", JOIN)]:
        spark.sql(q).collect()  # warm up: JIT compilation of Spark itself, file metadata
        times = []
        for _ in range(7):
            t = time.perf_counter()
            spark.sql(q).collect()
            times.append((time.perf_counter() - t) * 1e3)
        ms = statistics.median(times)
        lines.append(f"{label}|{name}|{ms:.1f}|{ms * 1e6 / 2_000_000:.1f}")
open(os.path.join(out, "spark_timings.txt"), "w").write("\n".join(lines) + "\n")
print("\n".join(lines))
