"""Commit data and delete files to an Iceberg table by writing its metadata directly.

PyIceberg 0.12.0 cannot write delete files, so the delete experiments build the manifests, the
manifest list and the table metadata themselves, field by field from the spec. DuckDB, PyIceberg and
iceberg-rust then read the result. Unpartitioned tables only.
"""
import json
import time
import uuid

import fastavro
import pyarrow.parquet as pq

DATA, POSITION, EQUALITY = 0, 1, 2


def _field(field_id, name, kind, optional=False):
    out = {"name": name, "type": ["null", kind] if optional else kind, "field-id": field_id}
    return out | {"default": None} if optional else out


MANIFEST = {"type": "record", "name": "manifest_entry", "fields": [
    _field(0, "status", "int"), _field(1, "snapshot_id", "long", True), _field(3, "sequence_number", "long", True),
    _field(4, "file_sequence_number", "long", True),
    _field(2, "data_file", {"type": "record", "name": "r2", "fields": [
        _field(134, "content", "int"), _field(100, "file_path", "string"), _field(101, "file_format", "string"),
        _field(102, "partition", {"type": "record", "name": "r102", "fields": []}),
        _field(103, "record_count", "long"), _field(104, "file_size_in_bytes", "long"),
        _field(135, "equality_ids", {"type": "array", "items": "int", "element-id": 136}, True),
        _field(143, "referenced_data_file", "string", True), _field(144, "content_offset", "long", True),
        _field(145, "content_size_in_bytes", "long", True)]})]}
MANIFEST_LIST = {"type": "record", "name": "manifest_file", "fields": [
    _field(500, "manifest_path", "string"), _field(501, "manifest_length", "long"), _field(502, "partition_spec_id", "int"),
    _field(517, "content", "int"), _field(515, "sequence_number", "long"), _field(516, "min_sequence_number", "long"),
    _field(503, "added_snapshot_id", "long"), _field(504, "added_files_count", "int"), _field(505, "existing_files_count", "int"),
    _field(506, "deleted_files_count", "int"), _field(512, "added_rows_count", "long"), _field(513, "existing_rows_count", "long"),
    _field(514, "deleted_rows_count", "long"),
    _field(507, "partitions", {"type": "array", "element-id": 508, "items": {"type": "record", "name": "r508", "fields": [
        _field(509, "contains_null", "boolean")]}}, True), _field(520, "first_row_id", "long", True)]}


class CraftedTable:
    """An unpartitioned table whose schema is a list of (id, name, iceberg type, arrow type)."""

    def __init__(self, root, columns, version=2):
        self.root, self.columns, self.version = root, columns, version
        (root / "data").mkdir(parents=True)
        (root / "metadata").mkdir()
        self.sequence, self.rows_assigned, self.commits = 0, 0, 0
        self.live = []  # (sequence number, file entry) for every live data and delete file
        self.metadata = {
            "format-version": version, "table-uuid": str(uuid.uuid4()), "location": f"file://{root}", "last-sequence-number": 0,
            "last-updated-ms": int(time.time() * 1000), "last-column-id": max(c[0] for c in columns), "current-schema-id": 0,
            "schemas": [{"type": "struct", "schema-id": 0, "fields": [
                {"id": i, "name": n, "required": False, "type": t} for i, n, t, _ in columns]}],
            "default-spec-id": 0, "partition-specs": [{"spec-id": 0, "fields": []}], "last-partition-id": 999,
            "default-sort-order-id": 0, "sort-orders": [{"order-id": 0, "fields": []}], "properties": {}, "snapshots": [],
            "snapshot-log": [], "metadata-log": [], "refs": {}}
        if version == 3:
            self.metadata["next-row-id"] = 0

    def arrow_schema(self, only=None):
        import pyarrow as pa

        return pa.schema([pa.field(n, a, metadata={"PARQUET:field_id": str(i)}) for i, n, _, a in self.columns if only is None or i in only])

    def uri(self, name):
        return f"file://{self.root}/data/{name}"

    def _entry(self, name, content, rows, **extra):
        return {"content": content, "file_path": self.uri(name), "file_format": extra.pop("file_format", "PARQUET"), "partition": {},
                "record_count": rows, "file_size_in_bytes": (self.root / "data" / name).stat().st_size, "equality_ids": None,
                "referenced_data_file": None, "content_offset": None, "content_size_in_bytes": None} | extra

    def data(self, name, columns, **options):
        import pyarrow as pa

        rows = pa.table(columns, schema=self.arrow_schema())
        pq.write_table(rows, self.root / "data" / name, **options)
        return self._entry(name, DATA, rows.num_rows)

    def position_deletes(self, name, pairs, **options):
        """pairs is a list of (data file name, position), sorted by both."""
        import pyarrow as pa

        schema = pa.schema([pa.field("file_path", pa.string(), False, {"PARQUET:field_id": "2147483546"}),
                            pa.field("pos", pa.int64(), False, {"PARQUET:field_id": "2147483545"})])
        rows = pa.table({"file_path": [self.uri(f) for f, _ in pairs], "pos": [p for _, p in pairs]}, schema=schema)
        pq.write_table(rows, self.root / "data" / name, **options)
        return self._entry(name, POSITION, rows.num_rows)

    def equality_deletes(self, name, ids, columns):
        import pyarrow as pa

        rows = pa.table(columns, schema=self.arrow_schema(ids))
        pq.write_table(rows, self.root / "data" / name)
        return self._entry(name, EQUALITY, rows.num_rows, equality_ids=ids)

    def vector(self, name, target, blob, offset, count):
        return self._entry(name, POSITION, count, file_format="PUFFIN", referenced_data_file=self.uri(target),
                           content_offset=offset, content_size_in_bytes=len(blob))

    def _avro(self, name, schema, rows, extra):
        path = self.root / "metadata" / name
        with open(path, "wb") as f:
            fastavro.writer(f, schema, rows, codec="deflate", metadata={k: str(v) for k, v in extra.items()})
        return path

    def commit(self, add=(), remove=(), operation="append"):
        """Write one manifest for data and one for deletes, a manifest list, and new table metadata."""
        self.sequence += 1
        self.commits += 1
        snapshot_id = 1000 + self.commits
        gone = {self.uri(n) for n in remove}
        self.live = [(s, f) for s, f in self.live if f["file_path"] not in gone] + [(self.sequence, f) for f in add]
        spec = {"schema": json.dumps(self.metadata["schemas"][0]), "schema-id": 0, "partition-spec": "[]", "partition-spec-id": 0,
                "format-version": self.version}
        rows, first_row = [], self.rows_assigned
        for content, kind in ((0, "data"), (1, "deletes")):
            entries = [(s, f) for s, f in self.live if (f["content"] != DATA) == bool(content)]
            if not entries:
                continue
            new = [f for s, f in entries if s == self.sequence]
            path = self._avro(f"{kind}-{self.sequence}.avro", MANIFEST, [
                {"status": int(s == self.sequence), "snapshot_id": snapshot_id, "sequence_number": s, "file_sequence_number": s, "data_file": f}
                for s, f in entries], spec | {"content": kind})
            added = sum(f["record_count"] for f in new)
            existing = sum(f["record_count"] for _, f in entries) - added
            rows.append({"manifest_path": f"file://{path}", "manifest_length": path.stat().st_size, "partition_spec_id": 0, "content": content,
                         "sequence_number": self.sequence, "min_sequence_number": min(s for s, _ in entries), "added_snapshot_id": snapshot_id,
                         "added_files_count": len(new), "existing_files_count": len(entries) - len(new), "deleted_files_count": 0,
                         "added_rows_count": added, "existing_rows_count": existing, "deleted_rows_count": 0, "partitions": [],
                         "first_row_id": self.rows_assigned if self.version == 3 and content == 0 else None})
            if content == 0:
                self.rows_assigned += added + existing
        listing = self._avro(f"list-{self.sequence}.avro", MANIFEST_LIST, rows, {"snapshot-id": snapshot_id, "sequence-number": self.sequence, "format-version": self.version})
        now = max(int(time.time() * 1000), self.metadata["last-updated-ms"] + 1)
        snapshot = {"snapshot-id": snapshot_id, "sequence-number": self.sequence, "timestamp-ms": now, "manifest-list": f"file://{listing}",
                    "summary": {"operation": operation}, "schema-id": 0}
        if self.commits > 1:
            snapshot["parent-snapshot-id"] = snapshot_id - 1
        if self.version == 3:
            snapshot |= {"first-row-id": first_row, "added-rows": self.rows_assigned - first_row}
            self.metadata["next-row-id"] = self.rows_assigned
        self.metadata["snapshots"].append(snapshot)
        self.metadata["snapshot-log"].append({"snapshot-id": snapshot_id, "timestamp-ms": now})
        self.metadata |= {"last-sequence-number": self.sequence, "last-updated-ms": now, "current-snapshot-id": snapshot_id,
                          "refs": {"main": {"snapshot-id": snapshot_id, "type": "branch"}}}
        path = self.root / "metadata" / f"v{self.sequence}.metadata.json"
        path.write_text(json.dumps(self.metadata))
        return str(path)
