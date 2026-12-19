"""Article: Reading a file end to end. Compare batch boundaries and scan plans.
Run from lab/: python3 crates/m07-scans/python/scan_path.py
"""
import duckdb
import pyarrow as pa
import pyarrow.parquet as pq
from pyspark.sql import SparkSession

from fixture import fixture

with fixture("scan_path") as (path, cases):
    file = pq.ParquetFile(path)
    print("PyArrow", pa.__version__, file.metadata.created_by, file.metadata.serialized_size)
    print(file.read().to_pylist())
    print("DuckDB", duckdb.__version__)
    db = duckdb.connect()
    db.read_parquet(str(path)).create_view("orders")
    print(db.execute("SELECT row_group_id, row_group_num_rows, path_in_schema, "
                     "compression, encodings FROM parquet_metadata(?)", [str(path)]).fetchall())
    for label, sql in cases:
        size = int(label.split()[0])
        print(label, "PyArrow", [b.num_rows for b in file.iter_batches(batch_size=size)])
        print(label, "DuckDB relation", [b.num_rows for b in db.sql(sql).to_arrow_reader(size)])
        print(label, "DuckDB DB-API", [b.num_rows for b in db.execute(sql).to_arrow_reader(size)])
    print(db.sql(sql).fetchall())
    print(db.execute(sql).fetchall())
    print(db.execute("EXPLAIN " + sql).fetchone()[1])
    spark = SparkSession.builder.master("local[1]").appName("File scan").getOrCreate()
    print("Spark", spark.version)
    spark.read.parquet(str(path)).createOrReplaceTempView("orders")
    frame = spark.sql(sql)
    print(frame.collect())
    frame.explain("extended")
    spark.stop()
