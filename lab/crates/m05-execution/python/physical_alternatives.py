"""Article: "From logical to physical plans" (the "In real engines" section).
Plans one join-and-aggregate query in PostgreSQL, DuckDB and Spark, with settings that push each engine to a
different physical algorithm, and prints the plans. The data matches physical_plans.rs: 2,000,000 orders and
100,000 customers in 5 regions.
Usage: python3 physical_alternatives.py OUT_DIR [--pg] [--spark]
(--pg expects a PostgreSQL server on socket /tmp/pg, port 5433, with a database m05; --spark needs Java and pyspark.)
"""
import os, subprocess, sys, duckdb

out = sys.argv[1]
data = os.path.join(out, "data")
os.makedirs(data, exist_ok=True)
QUERY = """SELECT c.region, count(*) AS n, sum(o.amount) AS total
FROM orders o JOIN customers c ON o.customer_id = c.id
GROUP BY c.region ORDER BY c.region"""
BY_CUSTOMER = "SELECT customer_id, sum(amount) AS total FROM orders GROUP BY customer_id ORDER BY customer_id LIMIT 5"
BY_AMOUNT = "SELECT amount, count(*) AS n FROM orders GROUP BY amount"

d = duckdb.connect()
regions = "['central','east','north','south','west'][1 + i % 5]"
d.execute(f"COPY (SELECT i AS id, {regions} AS region FROM range(100000) t(i)) TO '{data}/customers.parquet'")
d.execute(f"""COPY (SELECT i AS id, (i * 7919) % 100000 AS customer_id, 1 + (i * 31) % 100 AS amount
               FROM range(2000000) t(i)) TO '{data}/orders.parquet'""")


def save(name, text):
    open(os.path.join(out, name), "w").write(text.rstrip() + "\n")
    print(f"== {name}\n{text}\n")


# DuckDB: no switch for the join algorithm, but the group-by algorithm depends on what it knows about the keys.
d.execute(f"CREATE TABLE customers AS SELECT * FROM '{data}/customers.parquet'")
d.execute(f"CREATE TABLE orders AS SELECT * FROM '{data}/orders.parquet'")
plan = lambda q: d.execute("EXPLAIN " + q).fetchall()[0][1]
save("duckdb_query.txt", plan(QUERY))
save("duckdb_by_customer.txt", plan(BY_CUSTOMER))
save("duckdb_by_amount.txt", plan(BY_AMOUNT))

if "--pg" in sys.argv:
    d.execute(f"COPY customers TO '{data}/customers.csv' (HEADER false)")
    d.execute(f"COPY orders TO '{data}/orders.csv' (HEADER false)")
    psql = ["psql", "-h", "/tmp/pg", "-p", "5433", "-U", "postgres", "-d", "m05", "-X", "-q", "-At"]
    setup = f"""DROP TABLE IF EXISTS orders; DROP TABLE IF EXISTS customers;
CREATE TABLE customers (id bigint PRIMARY KEY, region text);
CREATE TABLE orders (id bigint, customer_id bigint, amount bigint);
\\copy customers FROM '{data}/customers.csv' CSV
\\copy orders FROM '{data}/orders.csv' CSV
ANALYZE customers; ANALYZE orders;"""
    subprocess.run(psql, input=setup, text=True, check=True)

    def pg(settings, q):
        sets = "".join(f"SET {s};\n" for s in settings)
        r = subprocess.run(psql, input=sets + "EXPLAIN (ANALYZE, TIMING OFF) " + q + ";",
                           capture_output=True, text=True, check=True)
        return r.stdout

    save("postgres_default.txt", pg([], QUERY))
    save("postgres_no_hashjoin.txt", pg(["enable_hashjoin = off"], QUERY))
    save("postgres_mergejoin.txt", pg(["enable_hashjoin = off", "enable_nestloop = off"], QUERY))
    save("postgres_no_hashagg.txt", pg(["enable_hashagg = off"], QUERY))
    save("postgres_by_customer.txt", pg([], BY_CUSTOMER))
    subprocess.run(psql + ["-c", "CREATE INDEX orders_customer ON orders (customer_id); ANALYZE orders;"], check=True)
    save("postgres_by_customer_index.txt", pg([], BY_CUSTOMER))
    subprocess.run(psql + ["-c", "DROP INDEX orders_customer;"], check=True)

if "--spark" in sys.argv:
    from pyspark.sql import SparkSession
    spark = (SparkSession.builder.master("local[2]").config("spark.ui.enabled", "false")
             .config("spark.sql.shuffle.partitions", "4").getOrCreate())
    spark.sparkContext.setLogLevel("OFF")
    spark.read.parquet(f"{data}/customers.parquet").createOrReplaceTempView("customers")
    spark.read.parquet(f"{data}/orders.parquet").createOrReplaceTempView("orders")
    phys = lambda q: spark._jvm.PythonSQLUtils.explainString(spark.sql(q)._jdf.queryExecution(), "simple")
    save("spark_default.txt", phys(QUERY))
    spark.conf.set("spark.sql.autoBroadcastJoinThreshold", "-1")
    save("spark_no_broadcast.txt", phys(QUERY))
