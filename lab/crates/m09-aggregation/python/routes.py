"""Aggregation pushdown below joins. Compare parcel counts across Spark and DuckDB.
Run from lab/: python3 crates/m09-aggregation/python/routes.py
"""
from pathlib import Path

import duckdb
from pyspark.sql import SparkSession

setup, parcels, *queries = (Path(__file__).resolve().parents[1] / "examples/routes.sql").read_text().splitlines()
db = duckdb.connect()
db.execute(setup)
db.execute(parcels)
spark = (SparkSession.builder.master("local[2]").appName("routes")
         .config("spark.ui.enabled", "false").config("spark.sql.shuffle.partitions", "2")
         .getOrCreate())
spark.sql(setup.replace("CREATE TABLE", "CREATE TEMP VIEW"))
spark.sql(parcels.replace("CREATE TABLE", "CREATE TEMP VIEW"))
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

extra = duckdb.connect()
extra.execute("CREATE TABLE routes AS SELECT i::INT AS id, (i%2)::INT AS zone FROM range(8) t(i)")
extra.execute("CREATE TABLE parcels AS SELECT (i%8)::INT AS route, 2::INT AS kg FROM range(800) t(i)")
for keys in ["zone", "id, zone"]:
    for disabled in ["", "partial_aggregate_pushdown"]:
        extra.execute(f"SET disabled_optimizers='{disabled}'")
        sql = f"SELECT {keys}, sum(kg) AS mass FROM routes JOIN parcels ON id = route GROUP BY {keys} ORDER BY {keys}"
        print("DuckDB disabled", repr(disabled), sql, extra.execute(sql).fetchall())
        print(extra.execute("EXPLAIN " + sql).fetchone()[1].rstrip())
