"""Article: Manifest-level pruning. Count what survives each stage of planning.
Run from lab/: python3 crates/m18-table-formats/python/prune.py
Add --fixture to refresh the metadata that the Rust planner reads.
"""
import datetime as dt
import re
import shutil
import sys

import pyarrow as pa
from pyiceberg.expressions import visitors
from pyiceberg.expressions.parser import parse
from pyiceberg.partitioning import PartitionField, PartitionSpec
from pyiceberg.schema import Schema
from pyiceberg.transforms import DayTransform
from pyiceberg.types import LongType, NestedField, StringType, TimestampType

from common import CRATE, duck, pretty, run, warehouse

SCHEMA = Schema(NestedField(1, "id", LongType(), required=False), NestedField(2, "ts", TimestampType(), required=False),
                NestedField(3, "city", StringType(), required=False), NestedField(4, "amount", LongType(), required=False))
SPEC = PartitionSpec(PartitionField(source_id=2, field_id=1000, transform=DayTransform(), name="ts_day"))
QUERIES = [
    ("One day", "ts >= '2026-03-05T00:00:00' and ts < '2026-03-06T00:00:00'",
     "The day is the partition key. Two manifests cover March 4 to 6, and one file in each is for March 5."),
    ("Day and amount", "ts >= '2026-03-05T00:00:00' and ts < '2026-03-06T00:00:00' and amount >= 150",
     "The first two stages match the case before. Column bounds then drop the file of small amounts."),
    ("Afternoon", "ts >= '2026-03-05T18:00:00' and ts < '2026-03-06T00:00:00'",
     "The partition only knows the day. Column bounds on ts show that no file has a row that late, so nothing is read."),
    ("Amount only", "amount >= 150",
     "No partition field mentions amount, so every manifest is opened. Column bounds still remove half of the files."),
    ("City only", "city = 'Pune'",
     "Every file holds several cities, and Pune falls between the lowest and highest in each. Nothing can be skipped."),
    ("Next month", "ts >= '2026-04-01T00:00:00'",
     "The manifest list alone answers this one. No manifest is opened."),
]


def rows(first_day, low):
    out = {"id": [], "ts": [], "city": [], "amount": []}
    for d in range(3):
        for i, city in enumerate(["Agra", "Pune", "Surat", "Delhi"]):
            out["id"].append(len(out["id"]) + 1)
            out["ts"].append(dt.datetime(2026, 3, first_day + d, 9 + i))
            out["city"].append(city)
            out["amount"].append(low + 25 * i)
    return pa.table(out, schema=SCHEMA.as_arrow())


def main(say, case):
    with warehouse() as (root, catalog):
        table = catalog.create_table("shop.orders", schema=SCHEMA, partition_spec=SPEC)
        for first_day in (1, 4, 7, 10):
            for low in (0, 100):
                table.append(rows(first_day, low))
        manifests = sorted(table.current_snapshot().manifests(table.io), key=lambda m: m.sequence_number)
        files = {m.manifest_path: [e.data_file for e in m.fetch_manifest_entry(table.io)] for m in manifests}
        db, path = duck(), table.metadata_location.removeprefix("file://")
        schema, spec = table.schema(), table.spec()
        say("manifests:", len(manifests), "| data files:", sum(map(len, files.values())))
        for name, text, note in QUERIES:
            on_partition = visitors.inclusive_projection(schema, spec)(parse(text))
            open_manifest = visitors.manifest_evaluator(spec, schema, on_partition)
            partition_ok = visitors.expression_evaluator(Schema(*spec.partition_type(schema).fields), on_partition, case_sensitive=True)
            bounds_ok = visitors._InclusiveMetricsEvaluator(schema, parse(text)).eval
            opened = [m for m in manifests if open_manifest(m)]
            listed = [f for m in opened for f in files[m.manifest_path]]
            by_partition = [f for f in listed if partition_ok(f.partition)]
            survivors = [f for f in by_partition if bounds_ok(f)]
            planned = [t.file.file_path for t in table.scan(row_filter=text).plan_files()]
            assert sorted(planned) == sorted(f.file_path for f in survivors)
            sql = re.sub(r"'(\d{4}-\d\d-\d\d)T([\d:]+)'", r"TIMESTAMP '\1 \2'", text)
            explain = db.execute(f"EXPLAIN ANALYZE SELECT id FROM iceberg_scan('{path}') WHERE {sql}").fetchall()[0][1]
            duck_files = re.search(r"Total Files Read: (\d+)", explain)
            result = table.scan(row_filter=text).to_arrow().num_rows
            trace = "\n".join([
                f"partition filter: {pretty(on_partition)}",
                f"manifests in the list:     {len(manifests)}",
                f"manifests opened:          {len(opened)}",
                f"file entries examined:     {len(listed)}",
                f"kept by partition value:   {len(by_partition)}",
                f"kept by column bounds:     {len(survivors)}",
                f"rows returned:             {result}",
                f"DuckDB files read:         {duck_files[1] if duck_files else 'none reported'}"])
            say(f"=== {name}\n{text}\nfilter on partitions: {pretty(on_partition)}\n{trace}")
            tiles = []
            for i, m in enumerate(manifests, 1):
                part = m.partitions[0]
                lo, hi = (int.from_bytes(b, "little") - 20512 for b in (part.lower_bound, part.upper_bound))
                kept = sum(f in survivors for f in files[m.manifest_path])
                tiles.append({"name": f"manifest-{i}", "sub": f"March {lo} to {hi}, keeps {kept} of 3 files",
                              "state": "read" if m in opened else "skipped"})
            case(name, code="WHERE " + sql, note=note, trace=trace, lanes=[{"title": "Manifests", "tiles": tiles}])
        sample = files[manifests[2].manifest_path][0]
        say("=== One entry\npartition:", sample.partition, "\nlower:", {k: v.hex() for k, v in sorted(sample.lower_bounds.items())},
            "\nupper:", {k: v.hex() for k, v in sorted(sample.upper_bounds.items())})
        if "--fixture" in sys.argv:
            target = CRATE / "fixtures/by_day"
            shutil.rmtree(target, ignore_errors=True)
            shutil.copytree(root / "shop/orders/metadata", target / "metadata", ignore=shutil.ignore_patterns("*.json"))
            for m in {s.manifest_list for s in table.metadata.snapshots[:-1]}:
                (target / "metadata" / m.rsplit("/", 1)[-1]).unlink()
            shutil.copy(path, target / "metadata/current.metadata.json")


run("prune", main)
