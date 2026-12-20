"""Article: Coalescing range reads. Log PyArrow reads with different gap limits.
Run from lab/: python3 crates/m07-scans/python/ranges.py
"""
import io
import pyarrow as pa
import pyarrow.dataset as ds
import pyarrow.parquet as pq
from fixture import fixture


class LoggedFile(io.BufferedReader):
    def read(self, size=-1):
        start = self.tell()
        data = super().read(size)
        print(f"Read [{start}, {start + len(data)})")
        return data


with fixture("ranges") as (path, cases):
    print("PyArrow", pa.__version__)
    meta = pq.read_metadata(path)
    gaps = sorted(meta.row_group(i).column(1).total_compressed_size for i in range(3))
    for name, gap, cap in [("Touch", 0, 4096), ("Below", gaps[0]-1, 4096),
                           ("First", gaps[0], 4096), ("Middle", gaps[2]-1, 4096), ("All", gaps[2], 4096),
                           ("Wide", 1024, 4096), ("Capped", 100, 200)]:
        print("===", name, gap, cap)
        options = ds.ParquetFragmentScanOptions(
            pre_buffer=True, cache_options=pa.CacheOptions(
                hole_size_limit=gap, range_size_limit=cap, lazy=False))
        with LoggedFile(io.FileIO(path)) as reader:
            fmt = ds.ParquetFileFormat()
            fragment = fmt.make_fragment(reader)
            result = fragment.to_table(columns=["city", "id"], fragment_scan_options=options)
            print(result.sort_by("id").to_pydict())
