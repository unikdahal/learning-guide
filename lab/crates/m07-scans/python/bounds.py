"""Article: Zone maps and min/max statistics. Check PyArrow candidates and DuckDB results.
Run from lab/: python3 crates/m07-scans/python/bounds.py
"""
import duckdb
import pyarrow as pa
import pyarrow.dataset as ds
from fixture import fixture

with fixture("bounds") as (path, cases):
    print("DuckDB", duckdb.__version__, "PyArrow", pa.__version__)
    db = duckdb.connect()
    db.read_parquet(str(path)).create_view("orders")
    dataset = ds.dataset(str(path), format="parquet")
    fragment, = dataset.get_fragments()
    print(dataset.to_table().to_pydict())
    for name, sql in cases:
        col, op, val = sql.split(" WHERE ")[1].split()
        field = ds.field(col)
        predicate = field.is_null() if op == "IS" else {
            "=": field == int(val), "<": field < int(val), "<=": field <= int(val)
        }[op]
        groups = fragment.split_by_row_group(filter=predicate)
        print("===", name, sql)
        print("PyArrow groups", [g.id for part in groups for g in part.row_groups])
        result = dataset.to_table(columns=[col], filter=predicate)[0].to_pylist()
        rows = db.execute(sql).fetchall()
        print("PyArrow", result, "DuckDB", rows)
        assert result == [r[0] for r in rows]
        print(db.execute("EXPLAIN " + sql).fetchone()[1])
