"""Article: Hidden partitioning and partition evolution. Transforms, then two specs in one table.
Run from lab/: python3 crates/m18-table-formats/python/partitions.py
"""
import datetime as dt
import re

import pyarrow as pa
from pyiceberg.expressions import visitors
from pyiceberg.expressions.parser import parse
from pyiceberg.partitioning import PartitionField, PartitionSpec
from pyiceberg.schema import Schema
from pyiceberg.transforms import BucketTransform, DayTransform, HourTransform, MonthTransform, TruncateTransform
from pyiceberg.types import LongType, NestedField, StringType, TimestampType

from common import duck, pretty, run, warehouse

SCHEMA = Schema(NestedField(1, "id", LongType(), required=False), NestedField(2, "ts", TimestampType(), required=False),
                NestedField(3, "city", StringType(), required=False))


def main(say, case):
    ts = dt.datetime(2026, 3, 5, 18, 30)
    micros = int((ts - dt.datetime(1970, 1, 1)).total_seconds() * 1_000_000)
    kind = TimestampType()
    say("=== Transforms")
    for label, transform, type_, value in [
        ("month(ts)", MonthTransform(), kind, micros), ("day(ts)", DayTransform(), kind, micros),
        ("hour(ts)", HourTransform(), kind, micros), ("bucket[4](34)", BucketTransform(4), LongType(), 34),
        ("bucket[16](34)", BucketTransform(16), LongType(), 34), ("bucket[16]('iceberg')", BucketTransform(16), StringType(), "iceberg"),
        ("truncate[10](-1)", TruncateTransform(10), LongType(), -1), ("truncate[3]('iceberg')", TruncateTransform(3), StringType(), "iceberg")]:
        say(f"{label:<24}{transform.transform(type_)(value)!r}")
    with warehouse() as (root, catalog):
        spec = PartitionSpec(PartitionField(source_id=2, field_id=1000, transform=MonthTransform(), name="ts_month"))
        table = catalog.create_table("shop.orders", schema=SCHEMA, partition_spec=spec)

        def rows(month, days):
            stamps = [dt.datetime(2026, month, d, h) for d in days for h in (9, 18)]
            return pa.table({"id": [t.month * 10000 + t.day * 100 + t.hour for t in stamps], "ts": stamps,
                             "city": ["Pune", "Agra"] * len(days)}, schema=SCHEMA.as_arrow())

        table.append(rows(1, [5, 6, 7]))
        table.append(rows(2, [5, 6, 7]))
        files_before = {p.name for p in (root / "shop/orders/data").rglob("*.parquet")}
        with table.update_spec() as update:
            update.remove_field("ts_month")
            update.add_field("ts", DayTransform(), "ts_day")
        files_after = {p.name for p in (root / "shop/orders/data").rglob("*.parquet")}
        say("=== Evolving the spec from month(ts) to day(ts)")
        say("data files rewritten:", len(files_before - files_after))
        for s in table.specs().values():
            say(f"spec {s.spec_id}:", [f"{f.name} = {f.transform}(source {f.source_id}), field {f.field_id}" for f in s.fields])
        table.append(rows(3, [5, 6, 7]))
        snapshot = table.current_snapshot()
        listed = []
        for m in sorted(snapshot.manifests(table.io), key=lambda m: m.sequence_number):
            for e in m.fetch_manifest_entry(table.io):
                f = e.data_file
                listed.append((m.partition_spec_id, f.file_path.split("/data/")[1].split("/")[0], f.file_path, f.record_count))
        db, path = duck(), table.metadata_location.removeprefix("file://")
        for name, text, note in [
            ("All", "ts >= '2026-01-01T00:00:00'", "Two files were written under the monthly rule and three under the daily rule. One table holds both."),
            ("Mar 6", "ts >= '2026-03-06T00:00:00' and ts < '2026-03-07T00:00:00'", "New data is split by day, so one small file answers the query."),
            ("Feb 6", "ts >= '2026-02-06T00:00:00' and ts < '2026-02-07T00:00:00'", "February was written by month. The planner reads its whole file and filters the rows. Correct, but less selective."),
            ("Since Feb 7", "ts >= '2026-02-07T00:00:00'", "One condition becomes two partition filters: month at or after February, and day at or after February 7."),
        ]:
            planned = {t.file.file_path for t in table.scan(row_filter=text).plan_files()}
            result = table.scan(row_filter=text).to_arrow().num_rows
            projected = []
            for s in table.specs().values():
                projected.append(f"spec {s.spec_id}: {pretty(visitors.inclusive_projection(SCHEMA, s)(parse(text)))}")
            sql = re.sub(r"'(\d{4}-\d\d-\d\d)T([\d:]+)'", r"TIMESTAMP '\1 \2'", text)
            other = db.execute(f"SELECT count(*) FROM iceberg_scan('{path}') WHERE {sql}").fetchone()[0]
            trace = "\n".join(projected + [f"files read: {len(planned)} of {len(listed)}", f"rows returned: {result} (DuckDB: {other})"])
            say(f"=== {name}\n{trace}")
            case(name, code="WHERE " + sql, note=note, trace=trace, lanes=[
                {"title": f"Files written under spec {i}: {rule}", "tiles": [
                    {"name": d, "sub": f"{n} rows", "state": "read" if p in planned else "skipped"} for s, d, p, n in listed if s == i]}
                for i, rule in ((0, "month(ts)"), (1, "day(ts)"))])


run("partitions", main)
