"""Partial and final aggregation. Compare partition layouts in Spark and DuckDB.
Run from lab/: python3 crates/m09-aggregation/python/phases.py
"""
import duckdb
from pyspark.sql import SparkSession

db = duckdb.connect()
spark = (SparkSession.builder.master("local[2]").appName("phases")
         .config("spark.ui.enabled", "false").config("spark.sql.shuffle.partitions", "4")
         .getOrCreate())
print("DuckDB", duckdb.__version__, "Spark", spark.version)
values = [2, 8, 20, 3, None, 9, None, None, None, -1, 1, 0]
rows = [(i // 3 + 1, x) for i, x in enumerate(values)]
sql = "SELECT shop, avg(amount) AS mean FROM sales GROUP BY shop ORDER BY shop"
db.execute("CREATE TABLE sales(shop BIGINT, amount BIGINT)")
db.executemany("INSERT INTO sales VALUES (?,?)", rows)
result = db.execute(sql).fetchall()
print(sql, result)
print(db.execute("EXPLAIN " + sql).fetchone()[1])
for case, parts in [("Local", [rows[i:i+3] for i in range(0, 12, 3)]),
                    ("Spread", [rows[i::3] for i in range(3)])]:
    rdd = spark.sparkContext.parallelize(parts, len(parts)).flatMap(lambda part: part)
    frame = spark.createDataFrame(rdd, "shop LONG, amount LONG")
    frame.createOrReplaceTempView("sales")
    print(case, frame.rdd.glom().map(lambda part: [r.shop for r in part]).collect())
    report = spark.sql(sql)
    actual = [tuple(r) for r in report.collect()]
    assert actual == result
    print(case, actual)
    report.explain("extended")
spark.stop()
