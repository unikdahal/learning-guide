"""Article: User-defined functions. Trace Python, Arrow and PL/pgSQL callback boundaries.
Run from lab/: python3 crates/m06-expressions/python/callbacks.py
Set PGHOST, PGPORT, PGUSER and PGDATABASE for a local PostgreSQL server.
"""
from pathlib import Path

import duckdb
import psycopg
import pyarrow as pa
import pyarrow.compute as pc
from pyspark.sql import SparkSession
from pyspark.sql.functions import udf

source = Path(__file__).resolve().parents[1] / "recordings/callbacks-56.txt"
cases = [block.splitlines()[:2] for block in source.read_text().split("=== ")[1:]]
rows = [(1,3),(2,None),(3,0),(4,3),(5,1),(6,None)]
schema = "id BIGINT, pieces BIGINT"
events = []


def native(x):
    events.append(x)
    return 1 if x is None else x


def arrow(batch):
    events.append(batch.to_pylist())
    return pc.fill_null(batch, 1)


print("DuckDB", duckdb.__version__, "PyArrow", pa.__version__)
for kind, callback in [("native", native), ("arrow", arrow)]:
    for policy in ["default", "special"]:
        with duckdb.connect() as db:
            db.execute(f"CREATE TABLE parcels ({schema})")
            db.executemany("INSERT INTO parcels VALUES (?,?)", rows)
            db.create_function("billable", callback, ["BIGINT"], "BIGINT", type=kind,
                               null_handling=policy, side_effects=True)
            for label, sql in cases:
                events.clear()
                print("===", kind, policy, label)
                print(sql, db.execute(sql).fetchall())
                print("inputs", events)
                print(db.execute("EXPLAIN " + sql).fetchone()[1])

with psycopg.connect("") as pg:
    print(pg.execute("SELECT version()").fetchone()[0])
    pg.execute(f"CREATE TEMP TABLE parcels ({schema})")
    pg.cursor().executemany("INSERT INTO parcels VALUES (%s, %s)", rows)
    pg.add_notice_handler(lambda msg: events.append(msg.message_primary))
    for policy in ["STRICT", "CALLED ON NULL INPUT"]:
        pg.execute(f"""CREATE OR REPLACE FUNCTION pg_temp.billable(bigint)
            RETURNS bigint VOLATILE {policy} LANGUAGE plpgsql AS $$
            BEGIN RAISE NOTICE '%', $1; RETURN COALESCE($1, 1); END $$""")
        for label, sql in cases:
            events.clear()
            sql = sql.replace("billable(", "pg_temp.billable(")
            print("===", policy, label)
            print(sql, pg.execute(sql).fetchall())
            print("inputs", events)
            for row in pg.execute("EXPLAIN (COSTS OFF, VERBOSE) " + sql):
                print(row[0])

spark = SparkSession.builder.master("local[1]").appName("Callbacks").getOrCreate()
print("Spark", spark.version)
spark.conf.set("spark.sql.adaptive.enabled", "false")
spark.conf.set("spark.sql.shuffle.partitions", "1")
spark.createDataFrame(rows, schema).createOrReplaceTempView("parcels")
calls = spark.sparkContext.accumulator(0)
missing = spark.sparkContext.accumulator(0)


def billable(x):
    calls.add(1)
    if x is None:
        missing.add(1)
        return 1
    return x


spark.udf.register("billable", udf(billable, "long", useArrow=False))
for label, sql in cases:
    print("===", label)
    before, empty = calls.value, missing.value
    frame = spark.sql(sql)
    print(sql, frame.collect())
    print("calls", calls.value - before, "missing", missing.value - empty)
    frame.explain("extended")
spark.stop()
