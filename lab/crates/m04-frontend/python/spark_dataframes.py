"""Article: "DataFrame APIs as plan builders". The same query through Spark SQL and the Spark DataFrame API.
Needs Java 17+ and pyspark. Run: python3 spark_dataframes.py 2>/dev/null
"""
import re
from pyspark.sql import SparkSession, functions as F
spark = (SparkSession.builder.master("local[2]").config("spark.ui.enabled","false")
         .config("spark.sql.shuffle.partitions","4").getOrCreate())
spark.sparkContext.setLogLevel("OFF")
orders = spark.createDataFrame([(10,1,25),(11,1,8),(12,2,40),(13,3,15)], "id int, customer_id int, amount int")
orders.createOrReplaceTempView("orders")
sql = spark.sql("SELECT customer_id, sum(amount) AS total, count(*) AS n FROM orders WHERE amount > 10 GROUP BY customer_id ORDER BY total DESC")
api = (orders.filter(F.col("amount") > 10).groupBy("customer_id")
       .agg(F.sum("amount").alias("total"), F.count(F.lit(1)).alias("n")).orderBy(F.col("total").desc()))
def plan(df, kind):
    qe = df._jdf.queryExecution()
    return {"parsed": qe.logical(), "analyzed": qe.analyzed(), "optimized": qe.optimizedPlan()}[kind].toString()
strip = lambda s: re.sub(r"#\d+L?", "", s)
print("== SQL parsed (unresolved)\n" + plan(sql, "parsed"))
print("== DataFrame parsed\n" + plan(api, "parsed"))
print("== SQL optimized\n" + plan(sql, "optimized"))
print("== DataFrame optimized\n" + plan(api, "optimized"))
print("optimized identical ignoring expression ids:", strip(plan(sql,"optimized")) == strip(plan(api,"optimized")))
try:
    orders.select("amout"); print("typo accepted at select()")
except Exception as e:
    print("typo caught at select():", str(e).splitlines()[0][:140])
# A Python UDF is opaque to the optimizer.
plus = F.udf(lambda x: x + 1, "int")
print("== Python UDF in a filter, physical plan")
print(orders.filter(plus("amount") > 20)._jdf.queryExecution().executedPlan().toString())
print("== Same filter as a built-in expression, physical plan")
print(orders.filter(F.col("amount") + 1 > 20)._jdf.queryExecution().executedPlan().toString())
