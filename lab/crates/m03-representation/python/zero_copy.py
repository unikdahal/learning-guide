"""Article: "What zero-copy really means".

Which boundaries copy and which don't, measured two ways: pyarrow's count of bytes allocated
by its memory pool, and whether two arrays' buffers sit at the same address.

    python3 crates/m03-representation/python/zero_copy.py
"""
import os
import tempfile

import numpy as np
import pyarrow as pa
import pyarrow.compute as pc
import pyarrow.ipc as ipc
import pyarrow.parquet as pq

n = 10_000_000
d = tempfile.mkdtemp()
table = pa.table({"v": pa.array(np.arange(n, dtype=np.int64))})  # 80 MB


def mb(x):
    return f"{x / 1e6:7.1f} MB"


def allocated_by(fn):
    """Runs fn and reports how many bytes pyarrow allocated while its result is alive."""
    before = pa.total_allocated_bytes()
    result = fn()
    return result, pa.total_allocated_bytes() - before


def write_ipc(path, compression=None):
    opts = ipc.IpcWriteOptions(compression=compression)
    with ipc.new_file(path, table.schema, options=opts) as w:
        w.write_table(table)


plain, lz4 = os.path.join(d, "plain.arrow"), os.path.join(d, "lz4.arrow")
write_ipc(plain)
write_ipc(lz4, "lz4")
pq.write_table(table, os.path.join(d, "t.parquet"))

print("== Reading 80 MB of Int64 into Arrow ==")
for name, fn in [
    ("IPC file, memory-mapped", lambda: ipc.open_file(pa.memory_map(plain)).read_all()),
    ("IPC file + LZ4, memory-mapped", lambda: ipc.open_file(pa.memory_map(lz4)).read_all()),
    ("Parquet file", lambda: pq.read_table(os.path.join(d, "t.parquet"))),
]:
    t, alloc = allocated_by(fn)
    print(f"  {name:<32} allocated {mb(alloc)}")
    del t

print("\n== Handing a column to NumPy ==")
col = table.column("v").chunk(0)
view = col.to_numpy(zero_copy_only=True)
print(f"  no nulls: zero-copy view, same address: {view.ctypes.data == col.buffers()[1].address}")
with_nulls = pa.array([1, None, 3], pa.int64())
try:
    with_nulls.to_numpy(zero_copy_only=True)
except pa.ArrowInvalid as e:
    print(f"  one null, zero_copy_only=True: refused ({str(e).splitlines()[0][:60]}...)")
print(f"  one null, allowed to copy: {with_nulls.to_numpy(zero_copy_only=False)} (dtype float64, NaN for null)")

print("\n== A small slice of a big array ==")
pool = pa.proxy_memory_pool(pa.default_memory_pool())  # counts only what this section allocates
big = pc.add(col, 0, memory_pool=pool)
print(f"  big array computed:                   pool holds {mb(pool.bytes_allocated())}")
small = big.slice(5_000_000, 10)
del big
print(f"  10-row slice kept, big array dropped: pool holds {mb(pool.bytes_allocated())}")
copy = pc.take(small, pa.array(range(10)), memory_pool=pool)
del small
print(f"  10 rows copied out, slice dropped:    pool holds {pool.bytes_allocated()} bytes")
del copy


class Producer:
    """Any library exposing the Arrow PyCapsule interface: two C structs, no data."""

    def __init__(self, arr):
        self.arr = arr

    def __arrow_c_array__(self, requested_schema=None):
        return self.arr.__arrow_c_array__(requested_schema)


print("\n== Across the C Data Interface ==")
received, alloc = allocated_by(lambda: pa.array(Producer(col)))
same = received.buffers()[1].address == col.buffers()[1].address
print(f"  imported 80 MB through ArrowArray/ArrowSchema: same buffer {same}, allocated {mb(alloc)}")
