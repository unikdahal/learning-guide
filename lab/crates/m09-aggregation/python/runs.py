"""Sort-based aggregation. Compare a plain input and an ordered subquery in Spark and DuckDB.
Run from lab/: python3 crates/m09-aggregation/python/runs.py
"""
import duckdb
from pyspark.sql import SparkSession

db = duckdb.connect()
spark = (SparkSession.builder.master("local[2]").appName("ordered")
         .config("spark.ui.enabled", "false").config("spark.sql.shuffle.partitions", "2")
         .getOrCreate())
print("DuckDB", duckdb.__version__, "Spark", spark.version)
data = """SELECT * FROM (VALUES (1,1,4),(1,2,6),(1,1,NULL),(1,2,3),
          (2,1,8),(2,1,-2),(2,2,NULL),(3,1,7)) AS t(shop,day,amount)"""
db.execute("CREATE TABLE sales AS " + data)
spark.sql("CREATE TEMP VIEW sales AS " + data)
for source in ["sales", "(SELECT * FROM sales ORDER BY shop, day) AS s"]:
    sql = f"SELECT shop, day, count(*) AS n, sum(amount) AS total FROM {source} GROUP BY shop, day ORDER BY shop, day"
    print(sql)
    result = db.execute(sql).fetchall()
    frame = spark.sql(sql)
    assert result == [tuple(row) for row in frame.collect()]
    print("DuckDB and Spark", result)
    print(db.execute("EXPLAIN " + sql).fetchone()[1])
    frame.explain("extended")
spark.stop()
