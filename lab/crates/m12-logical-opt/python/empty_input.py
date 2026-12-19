"""Article: What an optimizer is for. Find scans that disappear and scans that read nothing.
Run from lab/: python3 crates/m12-logical-opt/python/empty_input.py
Requires duckdb, polars, pgserver, psycopg[binary], pyspark and Java.
"""

from pathlib import Path
from tempfile import TemporaryDirectory

import duckdb
import pgserver
import polars as pl
import psycopg
from pyspark.sql import SparkSession

cases = [
    ("Boundary", "amount >= 25"),
    ("Above maximum", "amount > 25"),
    ("Contradiction", "amount > 25 AND amount <= 25"),
    ("False", "FALSE"),
    ("Grouped", "FALSE GROUP BY amount"),
    ("Unknown", "CAST(NULL AS BOOLEAN)"),
    ("Missing amount", "amount IS NULL"),
    ("NOT IN", "amount NOT IN (8, NULL)"),
]
select = "SELECT count(*) AS n, sum(amount) AS total FROM orders WHERE "
setup = "CREATE TABLE orders (amount INT)"
insert = "INSERT INTO orders VALUES (8),(25),(25),(NULL)"


def duck():
    db = duckdb.connect()
    print("DuckDB", duckdb.__version__, setup, insert, sep="\n")
    db.execute(setup)
    db.execute(insert)
    db.execute("SET explain_output = 'all'")
    for name, condition in cases:
        sql = select + condition
        print("===", name)
        print(sql)
        for stage, plan in db.execute("EXPLAIN " + sql).fetchall():
            print("--", stage)
            print(plan)
        print(db.execute(sql).fetchall())
    db.execute("INSERT INTO orders VALUES (26)")
    for _, condition in cases[1:3]:
        sql = select + condition
        print("With 26 added", sql, db.execute(sql).fetchall())
        print(dict(db.execute("EXPLAIN " + sql).fetchall())["logical_opt"])

    big = "CREATE TABLE many AS SELECT i % 26 AS amount FROM range(1000000) t(i)"
    print(big)
    db.execute(big)
    sql = (select + "amount > 25").replace("orders", "many")
    for disabled in ["", "statistics_propagation", "statistics_propagation,filter_pushdown"]:
        db.execute(f"SET disabled_optimizers = '{disabled}'")
        print(sql, "disabled:", disabled, db.execute(sql).fetchall())
        print(db.execute("EXPLAIN ANALYZE " + sql).fetchone()[1])


def postgres():
    with TemporaryDirectory() as directory:
        server = pgserver.get_server(Path(directory))
        with psycopg.connect(server.get_uri()) as db:
            print(db.execute("SELECT version()").fetchone()[0])
            db.execute(setup)
            db.execute(insert)
            db.execute("ANALYZE orders")
            for name, condition in cases:
                sql = select + condition
                print("===", name)
                print(sql, db.execute(sql).fetchall())
                explain = "EXPLAIN (ANALYZE, COSTS OFF, TIMING OFF, SUMMARY OFF) "
                for row in db.execute(explain + sql):
                    print(row[0])
        server.cleanup()


def spark():
    session = SparkSession.builder.master("local[1]").appName("Empty input").getOrCreate()
    print("Spark", session.version)
    session.createDataFrame([(8,), (25,), (25,), (None,)], "amount INT").createOrReplaceTempView("orders")
    for name, condition in cases:
        frame = session.sql(select + condition)
        print("===", name)
        print(select + condition, frame.collect())
        frame.explain("extended")
    session.stop()


def polars():
    print("Polars", pl.__version__)
    orders = pl.LazyFrame({"amount": [8, 25, 25, None]}, schema={"amount": pl.Int32})
    for name, condition in cases[:4]:
        frame = orders.filter(pl.sql_expr(condition)).select(
            pl.len().alias("n"), pl.col("amount").sum().alias("total")
        )
        print("===", name)
        print(frame.explain(optimized=False))
        print(frame.explain())
        print(frame.collect().rows())


if __name__ == "__main__":
    duck()
    postgres()
    polars()
    spark()
