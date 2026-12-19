"""Article: "The materialization model" (the "In real engines" section).
NumPy evaluates (amount[amount > 20] * 2).sum() the way MonetDB runs a query: every operation produces a whole new
array before the next starts. This prints each intermediate, its size, the peak memory the expression needed
(NumPy reports its allocations to tracemalloc) and the time, for the same 10,000,000 values as materialize.rs.
Usage: python3 materialization_numpy.py OUT_FILE
"""
import statistics, sys, time, tracemalloc
import numpy as np

N = 10_000_000
out = open(sys.argv[1], "w")
amount = 1 + (np.arange(N, dtype=np.int64) * 31) % 100
mask = amount > 20
picked = amount[mask]
doubled = picked * 2
total = int(doubled.sum())
assert total == 968_000_000
lines = [f"NumPy {np.__version__}, {N} rows",
         f"amount > 20     -> {mask.dtype} array of {mask.size:,} values, {mask.nbytes / 2**20:.1f} MiB",
         f"amount[mask]    -> {picked.dtype} array of {picked.size:,} values, {picked.nbytes / 2**20:.1f} MiB",
         f"picked * 2      -> {doubled.dtype} array of {doubled.size:,} values, {doubled.nbytes / 2**20:.1f} MiB"]
del mask, picked, doubled

tracemalloc.start()
(amount[amount > 20] * 2).sum()
_, peak = tracemalloc.get_traced_memory()
tracemalloc.stop()
lines.append(f"peak extra memory for the whole expression: {peak / 2**20:.1f} MiB")

times = []
for _ in range(7):
    t = time.perf_counter()
    (amount[amount > 20] * 2).sum()
    times.append((time.perf_counter() - t) * 1e3)
lines.append(f"median of 7 runs: {statistics.median(times):.1f} ms ({statistics.median(times) * 1e6 / N:.2f} ns per row)")
out.write("\n".join(lines) + "\n")
print("\n".join(lines))
