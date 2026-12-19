"""Article: Common subexpression elimination. Observe expression reuse in DuckDB and PostgreSQL.
Run from lab/: python3 crates/m06-expressions/python/reuse.py
"""
from pathlib import Path
from tempfile import TemporaryDirectory

import duckdb
import pgserver
import psycopg
from pyspark.sql import SparkSession

source = Path(__file__).resolve().parents[1] / "recordings/reuse-56.txt"
cases = [block.splitlines()[:2] for block in source.read_text().split("=== ")[1:]]
setup = ["CREATE TABLE jobs (id BIGINT, units BIGINT)",
         "INSERT INTO jobs VALUES (1,1),(2,0),(3,NULL),(4,2),(5,0),(6,NULL)"]
functions = ["known", "changing"]
events = []


def probe(name):
    def identity(values):
        events.append((name, values.to_pylist()))
        return values
    return identity


db = duckdb.connect()
print("DuckDB", duckdb.__version__)
for sql in setup:
    db.execute(sql)
for name in functions:
    db.create_function(name, probe(name), ["BIGINT"], "BIGINT", type="arrow", null_handling="special", side_effects=name == "changing")
db.execute("SET explain_output='all'")
for label, sql in cases:
    events.clear()
    print("===", label)
    print(sql, db.execute(sql).fetchall())
    print("calls", events)
    for stage, plan in db.execute("EXPLAIN " + sql).fetchall():
        print(stage, plan, sep="\n")

with TemporaryDirectory() as directory:
    server = pgserver.get_server(Path(directory))
    with psycopg.connect(server.get_uri()) as pg:
        print(pg.execute("SELECT version()").fetchone()[0])
        for sql in setup:
            pg.execute(sql)
        pg.add_notice_handler(lambda msg: events.append(msg.message_primary))
        for name in functions:
            policy = "IMMUTABLE" if name == "known" else "VOLATILE"
            pg.execute(f"""CREATE FUNCTION {name}(bigint) RETURNS bigint {policy}
                LANGUAGE plpgsql AS $$ BEGIN RAISE NOTICE '{name} %', $1; RETURN $1; END $$""")
        for label, sql in cases:
            events.clear()
            print("===", label)
            print(sql, pg.execute(sql).fetchall())
            print("calls", events)
            for row in pg.execute("EXPLAIN (VERBOSE, COSTS OFF) " + sql):
                print(row[0])
    server.cleanup()

# Spark comparison is the uninstrumented expression, without a Python UDF boundary.
spark = SparkSession.builder.master("local[1]").appName("Reuse").getOrCreate()
print("Spark", spark.version)
spark.createDataFrame([(1,1),(2,0),(3,None),(4,2),(5,0),(6,None)],
                      "id BIGINT, units BIGINT").createOrReplaceTempView("jobs")
for label, sql in cases:
    for name in functions:
        sql = sql.replace(name + "(id)", "id").replace(name + "(units)", "units")
    print("===", label)
    frame = spark.sql(sql)
    print(sql, frame.collect())
    frame.explain("extended")
spark.stop()
