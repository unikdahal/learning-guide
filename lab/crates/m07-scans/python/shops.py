"""Article: Partition pruning. Compare typed Hive keys in DuckDB and Spark.
Run from lab/: python3 crates/m07-scans/python/shops.py
"""
import duckdb
from pyspark.sql import SparkSession
from fixture import fixture


def compare(example):
    with fixture(example) as (path, cases):
        print("DuckDB", duckdb.__version__)
        db = duckdb.connect()
        db.sql("SELECT * FROM read_parquet(?, hive_partitioning=true, hive_types={'shop': BIGINT})",
               params=[str(path.parent / "sales/*/*.parquet")]).create_view("orders")
        db.execute("SET explain_output = 'all'")
        for name, sql in cases:
            print("===", name)
            print(sql, db.execute(sql).fetchall())
            for stage, plan in db.execute("EXPLAIN " + sql).fetchall():
                print(stage, plan, sep="\n")

        spark = SparkSession.builder.master("local[1]").appName(example).getOrCreate()
        print("Spark", spark.version)
        spark.read.parquet(str(path.parent / "sales")).createOrReplaceTempView("orders")
        spark.table("orders").printSchema()
        for name, sql in cases:
            print("===", name)
            frame = spark.sql(sql)
            print(sql, frame.collect())
            frame.explain("extended")
        spark.stop()
compare("shops")
