"""Article: "Reading EXPLAIN output" (program from the "Worked example" section).
Runs one query over the same Parquet files in DuckDB, DataFusion, PostgreSQL and Spark, and prints each
engine's EXPLAIN and EXPLAIN ANALYZE output. Usage: python3 explain_compare.py OUT_DIR [--spark] [--pg]
"""
import os, subprocess, sys, duckdb
out = sys.argv[1]
os.makedirs(out, exist_ok=True)
data = os.path.join(out, "data")
os.makedirs(data, exist_ok=True)
QUERY = """SELECT c.region, count(*) AS n, sum(o.amount) AS total
FROM orders o JOIN customers c ON o.customer_id = c.id
WHERE o.amount > 50
GROUP BY c.region ORDER BY total DESC LIMIT 3"""

# The data: 10,000 customers in 5 regions, 1,000,000 orders with amounts 1..100.
d = duckdb.connect()
d.execute(f"""COPY (SELECT i AS id, 'c' || i AS name, ['north','south','east','west','central'][1 + i % 5] AS region
               FROM range(10000) t(i)) TO '{data}/customers.parquet'""")
d.execute(f"""COPY (SELECT i AS id, (i * 7919) % 10000 AS customer_id, 1 + (i * 31) % 100 AS amount
               FROM range(1000000) t(i)) TO '{data}/orders.parquet'""")

def save(name, text):
    open(os.path.join(out, name), "w").write(text)
    print(f"== {name}\n{text}\n")

# DuckDB
d.execute(f"CREATE VIEW customers AS SELECT * FROM '{data}/customers.parquet'")
d.execute(f"CREATE VIEW orders AS SELECT * FROM '{data}/orders.parquet'")
save("duckdb_explain.txt", d.execute("EXPLAIN " + QUERY).fetchall()[0][1])
save("duckdb_analyze.txt", d.execute("EXPLAIN ANALYZE " + QUERY).fetchall()[0][1])

# DataFusion (Python bindings)
from datafusion import SessionContext
ctx = SessionContext()
ctx.register_parquet("customers", f"{data}/customers.parquet")
ctx.register_parquet("orders", f"{data}/orders.parquet")
def df_text(sql):
    t = ctx.sql(sql).to_arrow_table()
    return "\n".join(f"{r['plan_type']}:\n{r['plan']}" for r in t.to_pylist())
save("datafusion_explain.txt", df_text("EXPLAIN " + QUERY))
save("datafusion_analyze.txt", df_text("EXPLAIN ANALYZE " + QUERY))
save("datafusion_tree.txt", df_text("EXPLAIN FORMAT TREE " + QUERY))

# DataFusion has row estimates too; EXPLAIN only prints them when asked.
from datafusion import SessionConfig
ctx = SessionContext(SessionConfig().set("datafusion.explain.show_statistics", "true"))
ctx.register_parquet("customers", f"{data}/customers.parquet")
ctx.register_parquet("orders", f"{data}/orders.parquet")
save("datafusion_stats.txt", df_text("EXPLAIN " + QUERY))

if "--pg" in sys.argv:
    d.execute(f"COPY (SELECT * FROM customers) TO '{data}/customers.csv' (HEADER false)")
    d.execute(f"COPY (SELECT * FROM orders) TO '{data}/orders.csv' (HEADER false)")
    psql = ["psql", "-h", "/tmp/pg", "-p", "5433", "-U", "postgres", "-d", "m04sq", "-X", "-q", "-At"]
    setup = f"""DROP TABLE IF EXISTS orders; DROP TABLE IF EXISTS customers;
CREATE TABLE customers (id bigint, name text, region text);
CREATE TABLE orders (id bigint, customer_id bigint, amount bigint);
\\copy customers FROM '{data}/customers.csv' CSV
\\copy orders FROM '{data}/orders.csv' CSV
ANALYZE customers; ANALYZE orders;"""
    subprocess.run(psql, input=setup, text=True, check=True)
    run = lambda q: subprocess.run(psql + ["-c", q], capture_output=True, text=True).stdout
    save("postgres_explain.txt", run("EXPLAIN " + QUERY))
    save("postgres_analyze.txt", run("EXPLAIN (ANALYZE, BUFFERS) " + QUERY))

if "--spark" in sys.argv:
    from pyspark.sql import SparkSession
    spark = (SparkSession.builder.master("local[2]").config("spark.ui.enabled", "false")
             .config("spark.sql.shuffle.partitions", "4").getOrCreate())
    spark.sparkContext.setLogLevel("OFF")
    spark.read.parquet(f"{data}/customers.parquet").createOrReplaceTempView("customers")
    spark.read.parquet(f"{data}/orders.parquet").createOrReplaceTempView("orders")
    df = spark.sql(QUERY)
    # The optimizer's own size and row estimates for each logical operator.
    save("spark_cost.txt", spark.sql("EXPLAIN COST " + QUERY).collect()[0][0])
    qe = df._jdf.queryExecution()
    save("spark_explain_formatted.txt", spark._jvm.PythonSQLUtils.explainString(qe, "formatted"))
    df.collect()  # run it, so adaptive execution settles on its final plan
    save("spark_final_plan.txt", qe.executedPlan().toString())
