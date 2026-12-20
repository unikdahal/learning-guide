"""Approximate distinct counts with HyperLogLog. Compare DuckDB and two Spark precision settings.
Run from lab/: python3 crates/m09-aggregation/python/visitors.py
"""
import duckdb
from pyspark.sql import SparkSession

db = duckdb.connect()
spark = (SparkSession.builder.master("local[2]").appName("visitors")
         .config("spark.ui.enabled", "false").config("spark.sql.shuffle.partitions", "2")
         .getOrCreate())
print("DuckDB", duckdb.__version__, "Spark", spark.version)
for name, n, offset in [("One", 1, 0), ("Small", 256, 128), ("Replay", 50000, 0),
                        ("Overlap", 50000, 25000), ("Disjoint", 50000, 50000)]:
    source = f"""SELECT id AS visitor FROM range({n})
        UNION ALL SELECT id FROM range({offset}, {offset+n})
        UNION ALL SELECT CAST(NULL AS BIGINT) UNION ALL SELECT CAST(NULL AS BIGINT)"""
    db.execute("CREATE OR REPLACE VIEW visits AS " + source.replace("id ", "range "))
    spark.sql("CREATE OR REPLACE TEMP VIEW visits AS " + source)
    query = "SELECT count(DISTINCT visitor), approx_count_distinct(visitor)"
    sql = query + " FROM visits"
    print(name, "DuckDB", db.execute(sql).fetchall())
    print(db.execute("EXPLAIN " + sql).fetchone()[1])
    report = spark.sql(query + ", approx_count_distinct(visitor, 0.02) FROM visits")
    print(name, "Spark", tuple(report.collect()[0]))
    report.explain("extended")
spark.stop()
