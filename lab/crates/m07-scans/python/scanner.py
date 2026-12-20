"""Lab: a Parquet scanner with pruning. Run the Rust release benchmark and check DuckDB.
Run from lab/: python3 crates/m07-scans/python/scanner.py
"""
from pathlib import Path
import platform
import subprocess
from tempfile import TemporaryDirectory

import duckdb
from fixture import fixture

crate = Path(__file__).resolve().parents[1]
with fixture("scanner") as (path, cases), TemporaryDirectory() as tmp:
    main = crate / "examples/common/scan_bench.rs"
    # Compile the same pruning source without linking an SQL engine into the benchmark.
    manifest = Path(tmp) / "Cargo.toml"
    manifest.write_text(f"""[package]
name="scanner-bench"
version="0.1.0"
edition="2024"
[dependencies]
arrow-array="=60.2.0"
bytes="=1.12.1"
parquet={{version="=60.2.0",default-features=false,features=["arrow"]}}
[[bin]]
name="scanner-bench"
path="{main}"
""")
    print(platform.machine(), subprocess.check_output(["rustc", "-V"], cwd=crate, text=True).strip())
    if Path("/proc/cpuinfo").exists():
        print(next((line for line in Path("/proc/cpuinfo").read_text().splitlines()
                    if line.startswith("model name")), "CPU unavailable"))
    output = subprocess.check_output(
        ["cargo", "run", "--release", "--manifest-path", str(manifest), "--", str(path)],
        cwd=crate, text=True)
    print(output)
    db = duckdb.connect()
    db.read_parquet(str(path)).create_view("orders")
    print("DuckDB", duckdb.__version__)
    for label, sql in cases:
        result = db.execute(sql).fetchall()[0]
        print(label, sql, result)
        block = output.split("=== " + label + "\n")[1].split("=== ")[0]
        assert f"Release count and sum: {result}\n" in block
        print(db.execute("EXPLAIN " + sql).fetchone()[1])
