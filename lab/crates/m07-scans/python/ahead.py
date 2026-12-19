"""Article: Async I/O and prefetching. Observe overlapping PyArrow file reads.
Run from lab/: python3 crates/m07-scans/python/ahead.py
"""
from contextlib import ExitStack
import io
import threading
import time
import pyarrow as pa
import pyarrow.dataset as ds
import pyarrow.parquet as pq
from fixture import fixture


class Trace:
    def __init__(self):
        self.lock = threading.Lock()
        self.events = []
        self.active = 0
        self.peak = 0

    def change(self, filename, delta):
        with self.lock:
            self.active += delta
            self.peak = max(self.peak, self.active)
            self.events.append((filename, delta, self.active))


class LoggedFile(io.BufferedReader):
    def __init__(self, path, trace):
        super().__init__(io.FileIO(path))
        self.trace = trace
        self.label = path.stem

    def read(self, size=-1):
        self.trace.change(self.label, 1)
        try:
            # Keep the callback outstanding while other worker threads can run.
            time.sleep(0.010)
            return super().read(size)
        finally:
            self.trace.change(self.label, -1)


def scan(paths, schema, window):
    trace = Trace()
    fmt = ds.ParquetFileFormat()
    with ExitStack() as stack:
        files = [stack.enter_context(LoggedFile(p, trace)) for p in paths]
        parts = [fmt.make_fragment(f) for f in files]
        dataset = ds.FileSystemDataset(parts, schema, fmt)
        result = dataset.to_table(columns=["id", "city"], fragment_readahead=window,
                                  batch_readahead=1, use_threads=True).sort_by("id")
        print("Fragment readahead:", window)
        print("Peak outstanding reads:", trace.peak)
        print("Read calls:", len(trace.events) // 2)
        assert trace.active == 0 and trace.peak > 0
        for name, delta, active in trace.events:
            print("start" if delta > 0 else "end", name, "active", active)
        print(result.to_pydict())
        return result


pa.set_io_thread_count(8)
pa.set_cpu_count(8)
with fixture("ahead") as (path, cases):
    print("PyArrow", pa.__version__)
    paths = sorted(path.parent.glob("batch*.parquet"))
    schema = pq.read_schema(paths[0])
    baseline = None
    for (label, _), window in zip(cases, [1, 2, 4, 8], strict=True):
        print("===", label)
        table = scan(paths, schema, window)
        if baseline is not None:
            assert baseline.equals(table)
        baseline = table
