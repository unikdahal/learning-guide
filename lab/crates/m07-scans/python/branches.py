"""Article: Branchless filter evaluation. Measure two release kernels and check DuckDB.
Run from lab/: python3 crates/m07-scans/python/branches.py
"""
import os
from pathlib import Path
import platform
import subprocess
from tempfile import TemporaryDirectory

import duckdb

crate = Path(__file__).resolve().parents[1]


def run(*args, **kwargs):
    return subprocess.check_output(args, text=True, **kwargs)


def benchmark():
    # Build the same source in isolation so the timed binary links only std.
    with TemporaryDirectory() as tmp:
        root = Path(tmp)
        main = crate / "examples/common/measure.rs"
        (root / "Cargo.toml").write_text(
            '[package]\nname="measure"\nversion="0.1.0"\nedition="2024"\n'
            f'[[bin]]\nname="measure"\npath="{main}"\n'
        )
        print(platform.machine(), run("rustc", "-V", cwd=crate).strip())
        if Path("/proc/cpuinfo").exists():
            print(next((line for line in Path("/proc/cpuinfo").read_text().splitlines()
                        if line.startswith("model name")), "CPU unavailable"))
        print(run("cargo", "run", "--quiet", "--release", "--offline", "--manifest-path",
                  str(root / "Cargo.toml"), cwd=crate, env=dict(os.environ, CARGO_TARGET_DIR=tmp)))
        executable = root / "release/measure"
        if platform.system() == "Linux":
            code = run("objdump", "-Cd", str(executable))
            for block in code.split("\n\n"):
                if "measure::compact::" in block.split("\n")[0]:
                    print(block)


if __name__ == "__main__":
    benchmark()
    print("DuckDB", duckdb.__version__)
    trace = run("cargo", "run", "-q", "--locked", "-p", "m07-scans", "--example", "branches", cwd=crate)
    for case in trace.split("=== ")[1:]:
        label, sql = case.splitlines()[:2]
        print("DuckDB", label, sql)
        print(duckdb.sql(sql).fetchall())
        print(duckdb.sql(sql).explain())
