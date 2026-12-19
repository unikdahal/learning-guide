"""Article: "Plan serialization with Substrait" (program from the "Worked example" section).
DataFusion produces a Substrait plan for each query; DataFusion reads it back, and Apache Arrow's
Acero engine (through pyarrow) tries to execute it. Run: python3 substrait_roundtrip.py
"""
import pyarrow as pa
import pyarrow.substrait as pas
from datafusion import SessionContext
from datafusion.substrait import Producer, Consumer

customers = pa.table({"id": pa.array([1, 2, 3], pa.int32()), "name": ["Asha", "Bo", "Cy"],
                      "region": ["east", "west", None]})
orders = pa.table({"id": pa.array([10, 11, 12, 13], pa.int32()), "customer_id": pa.array([1, 1, 2, 3], pa.int32()),
                   "amount": pa.array([25, 8, 40, 15], pa.int64())})
ctx = SessionContext()
ctx.register_record_batches("customers", [customers.to_batches()])
ctx.register_record_batches("orders", [orders.to_batches()])
tables = {"customers": customers, "orders": orders}

def provider(names, schema):
    return tables[names[-1]]

QUERIES = [
    ("Filter and project", "SELECT id, amount FROM orders WHERE amount > 10"),
    ("Arithmetic", "SELECT id, amount * 2 + 1 AS x FROM orders"),
    ("Aggregate", "SELECT customer_id, sum(amount) AS total, count(*) AS n FROM orders GROUP BY customer_id"),
    ("Join", "SELECT c.name, o.amount FROM customers c JOIN orders o ON o.customer_id = c.id"),
    ("Sort and limit", "SELECT id, amount FROM orders ORDER BY amount DESC LIMIT 2"),
    ("String function", "SELECT upper(name) AS u FROM customers"),
    ("CASE", "SELECT id, CASE WHEN amount > 20 THEN 'big' ELSE 'small' END AS size FROM orders"),
    ("IS NULL", "SELECT name FROM customers WHERE region IS NULL"),
    ("Window function", "SELECT id, rank() OVER (ORDER BY amount DESC) AS r FROM orders"),
]

for title, sql in QUERIES:
    df = ctx.sql(sql)
    expected = sorted(df.to_arrow_table().to_pylist(), key=str)
    plan = Producer.to_substrait_plan(df.logical_plan(), ctx)
    data = plan.encode()
    back = Consumer.from_substrait_plan(ctx, plan)
    roundtrip = sorted(ctx.create_dataframe_from_logical_plan(back).to_arrow_table().to_pylist(), key=str)
    try:
        reader = pas.run_query(pa.py_buffer(data), table_provider=provider)
        got = sorted(reader.read_all().to_pylist(), key=str)
        acero = "same rows" if [tuple(r.values()) for r in got] == [tuple(r.values()) for r in expected] else f"DIFFERENT: {got}"
    except Exception as e:
        acero = "ERROR: " + str(e).splitlines()[0][:150]
    print(f"{title:<17} | {len(data):>5} bytes | DataFusion round trip: {'same rows' if roundtrip == expected else 'DIFFERENT'} | Acero: {acero}")
