"""Shared helpers for the Module 18 companions.

Every script creates its tables in a fresh temporary warehouse with a SQLite catalog, prints what
the engines report and, with --record, saves the output under recordings/ and the replay data for
the page's lab. Tested with PyIceberg 0.12.0, DuckDB 2.0.0 with its iceberg extension, delta-rs
1.7.0 and hudi-rs 0.7.0 on Python 3.13.
"""
import contextlib
import io
import json
import re
import shutil
import sys
import tempfile
from pathlib import Path

CRATE = Path(__file__).resolve().parents[1]
VISUALS = CRATE.parents[2] / "src/components/visuals/table-formats"


@contextlib.contextmanager
def warehouse():
    from pyiceberg.catalog.sql import SqlCatalog

    root = Path(tempfile.mkdtemp(prefix="m18-"))
    try:
        catalog = SqlCatalog("lab", uri=f"sqlite:///{root}/catalog.db", warehouse=f"file://{root}")
        catalog.create_namespace("shop")
        yield root, catalog
    finally:
        shutil.rmtree(root, ignore_errors=True)


def duck():
    import duckdb

    db = duckdb.connect()
    with contextlib.suppress(Exception):
        from duckdb_extensions import import_extension

        import_extension("avro")
        import_extension("iceberg")
    db.execute("LOAD iceberg")
    return db


def pretty(expression):
    """Print a PyIceberg filter the way a person would write it."""
    text = re.sub(r"term=Reference\(name='(\w+)'\), literal=\w+\(([^)]*)\)", r"\1 ? \2", str(expression))
    for cls, op in (("GreaterThanOrEqual", ">="), ("LessThanOrEqual", "<="), ("GreaterThan", ">"), ("LessThan", "<"), ("EqualTo", "=")):
        text = re.sub(rf"\b{cls}\((\w+) \? ([^)]*)\)", rf"\1 {op} \2", text)
    return re.sub(r"And\(left=(.*), right=(.*)\)", r"\1 and \2", text).replace("AlwaysTrue()", "true (nothing to check)")


class Names:
    """Replace random file names with short stable ones, in order of first use."""

    def __init__(self):
        self.seen = {}

    def __call__(self, kind, path):
        key = str(path).rsplit("/", 1)[-1]
        if key not in self.seen:
            n = sum(k == kind for k, _ in self.seen.values()) + 1
            self.seen[key] = (kind, f"{kind}-{n}")
        return self.seen[key][1]


def run(name, main):
    """Run main(emit). Print its text, and save text and lab cases when --record is given."""
    cases = []
    out = io.StringIO()

    def say(*parts):
        print(*parts)
        print(*parts, file=out)

    def case(label, **fields):
        cases.append({"name": label, **fields})

    main(say, case)
    if "--record" in sys.argv:
        (CRATE / "recordings").mkdir(exist_ok=True)
        text = re.sub(r"/tmp/m18-\w+", "/warehouse", out.getvalue())
        (CRATE / "recordings" / f"{name}.txt").write_text(text)
        if cases:
            body = re.sub(r"/tmp/m18-\w+", "/warehouse", json.dumps(cases, indent=2, ensure_ascii=False))
            (VISUALS / f"{name}-data.mjs").write_text(
                f"// Recorded by lab/crates/m18-table-formats/python/{name}.py --record. Do not edit.\n"
                f"export const cases = {body};\n")
