"""Hash aggregation. Compare repeated keys, NULLs and filter placement in DuckDB and Spark.
Run from lab/: python3 crates/m09-aggregation/python/hash_groups.py
"""
from pathlib import Path
import duckdb
from pyspark.sql import SparkSession

queries = Path(__file__).resolve().parents[1] / "recordings/hash_groups-56.txt"
db = duckdb.connect()
spark = (SparkSession.builder.master("local[2]").appName("hash_groups")
         .config("spark.ui.enabled", "false").config("spark.sql.shuffle.partitions", "2")
         .getOrCreate())
print("DuckDB", duckdb.__version__, "Spark", spark.version)
first = "(9,6),(NULL,5),(9,-6),(2,NULL)"
second = "(2,3),(9,6),(NULL,NULL),(7,NULL)"
for block in queries.read_text().split("=== ")[1:]:
    name, sql = block.splitlines()[:2]
    print("===", name)
    print(sql)
    values = [second, first] if name == "Reversed" else [first, second]
    table = "SELECT * FROM (VALUES " + ",".join(values) + ") AS t(shop,amount)"
    db.execute("CREATE OR REPLACE TABLE sales AS " + table)
    spark.sql("CREATE OR REPLACE TEMP VIEW sales AS " + table)
    result = db.execute(sql).fetchall()
    frame = spark.sql(sql)
    assert result == [tuple(row) for row in frame.collect()]
    print("DuckDB and Spark", result)
    print(db.execute("EXPLAIN " + sql).fetchone()[1])
    frame.explain("extended")
spark.stop()
