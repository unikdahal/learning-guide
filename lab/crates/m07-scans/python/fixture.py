"""Run the Rust writer in a private directory for cross-reader comparisons."""
from contextlib import contextmanager
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory


@contextmanager
def fixture(example):
    with TemporaryDirectory() as directory:
        output = subprocess.check_output(
            ["cargo", "run", "-q", "--locked", "-p", "m07-scans", "--example", example],
            cwd=Path(__file__).resolve().parents[3],
            env=dict(os.environ, M07_DIR=directory), text=True,
        )
        cases = [part.splitlines()[:2] for part in output.split("=== ")[1:]]
        yield Path(directory) / "orders.parquet", cases
