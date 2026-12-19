"""Article: "DataFrame APIs as plan builders". The same query through Polars SQL and the Polars LazyFrame API.
Run: python3 polars_dataframes.py
"""
import polars as pl, warnings
warnings.simplefilter("ignore")
orders = pl.LazyFrame({"id":[10,11,12,13],"customer_id":[1,1,2,3],"amount":[25,8,40,15]})
api = (orders.filter(pl.col("amount") > 10).group_by("customer_id")
       .agg(pl.col("amount").sum().alias("total"), pl.len().alias("n")).sort("total", descending=True))
ctx = pl.SQLContext(orders=orders)
sql = ctx.execute("SELECT customer_id, sum(amount) AS total, count(*) AS n FROM orders WHERE amount > 10 GROUP BY customer_id ORDER BY total DESC", eager=False)
print("polars", pl.__version__)
print("== DataFrame API, unoptimized\n" + api.explain(optimized=False))
print("== SQL, unoptimized\n" + sql.explain(optimized=False))
print("== DataFrame API, optimized\n" + api.explain())
print("== SQL, optimized\n" + sql.explain())
print("optimized identical:", api.explain() == sql.explain())
print("results equal:", api.collect().equals(sql.collect()))
# When are mistakes caught?
bad = orders.select(pl.col("amout"))
print("typo: select() returned a", type(bad).__name__)
try: bad.collect()
except Exception as e: print("typo caught at collect():", type(e).__name__, str(e).splitlines()[0][:100])
# A Python function is opaque: no predicate pushdown through it.
udf = orders.with_columns(pl.col("amount").map_elements(lambda x: x + 1, return_dtype=pl.Int64).alias("a1")).filter(pl.col("customer_id") == 1)
print("== map_elements then filter, optimized\n" + udf.explain())
