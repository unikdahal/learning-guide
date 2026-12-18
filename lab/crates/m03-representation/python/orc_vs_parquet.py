"""Article: "ORC compared with Parquet".

The same 1,000,000 rows written as ORC and as Parquet by pyarrow (Apache ORC's C++ writer and
Arrow's C++ Parquet writer), each with Zstd and with default layout settings, then the files'
sizes and how each is divided.

    python3 crates/m03-representation/python/orc_vs_parquet.py
"""
import os
import tempfile

import pyarrow as pa
import pyarrow.orc as orc
import pyarrow.parquet as pq

n = 1_000_000
regions = ["AFRICA", "AMERICA", "ASIA", "EUROPE", "MIDDLE EAST"]
table = pa.table({
    "id": pa.array(range(n), pa.int64()),
    "region": pa.array([regions[(i * 7) % 5] for i in range(n)]),
    "amount": pa.array([((i * 7919) % 100_000) / 100 for i in range(n)], pa.float64()),
})

d = tempfile.mkdtemp()
orc_path, pq_path = os.path.join(d, "t.orc"), os.path.join(d, "t.parquet")
orc.write_table(table, orc_path, compression="zstd")
pq.write_table(table, pq_path, compression="zstd")

print(f"pyarrow {pa.__version__}, {n:,} rows, Zstd, default layout\n")
of = orc.ORCFile(orc_path)
print(f"ORC      {os.path.getsize(orc_path):>10,} bytes  {of.nstripes} stripe(s), "
      f"row index every {10_000:,} rows by default")
pf = pq.ParquetFile(pq_path)
md = pf.metadata
print(f"Parquet  {os.path.getsize(pq_path):>10,} bytes  {md.num_row_groups} row group(s), "
      f"footer {md.serialized_size:,} bytes")
for i in range(md.num_columns):
    c = md.row_group(0).column(i)
    print(f"  {c.path_in_schema:<7} {c.total_compressed_size:>9,} bytes, encodings {c.encodings}")

# The id column again, written with the delta encoding Parquet has but doesn't use by default.
pq_delta = os.path.join(d, "t_delta.parquet")
pq.write_table(table, pq_delta, compression="zstd", use_dictionary=["region"],
               column_encoding={"id": "DELTA_BINARY_PACKED", "amount": "PLAIN"})
md2 = pq.ParquetFile(pq_delta).metadata
print(f"\nParquet, id as DELTA_BINARY_PACKED: {os.path.getsize(pq_delta):>10,} bytes")
for i in range(md2.num_columns):
    c = md2.row_group(0).column(i)
    print(f"  {c.path_in_schema:<7} {c.total_compressed_size:>9,} bytes, encodings {c.encodings}")

# Same answer from both files.
o = orc.read_table(orc_path, columns=["amount"]).column("amount")
p = pq.read_table(pq_path, columns=["amount"]).column("amount")
print(f"\nsum(amount): ORC {pa.compute.sum(o).as_py():,.2f}, Parquet {pa.compute.sum(p).as_py():,.2f}")
