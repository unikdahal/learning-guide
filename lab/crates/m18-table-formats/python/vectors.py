"""Article: Deletion vectors. Encode the same deletes as a position delete file and as a bitmap.
Run from lab/: python3 crates/m18-table-formats/python/vectors.py
Sizes are exact. Times are medians of 15 runs on one small machine and only show the order of magnitude.
"""
import json
import random
import statistics
import time
import zlib

import numpy as np
import pyarrow as pa
import pyarrow.parquet as pq
from pyiceberg.table import StaticTable
from pyroaring import BitMap

from common import duck, run, warehouse
from crafted import CraftedTable

ROWS = 1_000_000


def dv_blob(positions):
    """The deletion-vector-v1 blob: length, magic, one 32-bit roaring bitmap for key 0, CRC-32."""
    bitmap = BitMap(positions)
    bitmap.run_optimize()
    body = bytes.fromhex("D1D33964") + (1).to_bytes(8, "little") + (0).to_bytes(4, "little") + bitmap.serialize()
    return len(body).to_bytes(4, "big") + body + zlib.crc32(body).to_bytes(4, "big")


def puffin(path, blobs):
    """blobs is a list of (data file URI, blob, deleted rows). Returns each blob's offset."""
    out, offsets = bytearray(b"PFA1"), []
    for _, blob, _ in blobs:
        offsets.append(len(out))
        out += blob
    footer = json.dumps({"blobs": [
        {"type": "deletion-vector-v1", "fields": [2147483545], "snapshot-id": -1, "sequence-number": -1, "offset": o, "length": len(b),
         "properties": {"referenced-data-file": uri, "cardinality": str(n)}} for (uri, b, n), o in zip(blobs, offsets)]}).encode()
    out += b"PFA1" + footer + len(footer).to_bytes(4, "little") + bytes(4) + b"PFA1"
    path.write_bytes(out)
    return offsets


def median_ms(work):
    times = []
    for _ in range(15):
        start = time.perf_counter()
        work()
        times.append((time.perf_counter() - start) * 1000)
    return statistics.median(times)


def main(say, case):
    random.seed(18)
    db = duck()
    with warehouse() as (root, _):
        folder = root / "sizes"
        folder.mkdir()
        uri = "file:///warehouse/orders/data/00000-0-7fe8ca87-8615-4203-a434-c79bf98f0bbf.parquet"
        shapes = [("1 row", [123_456], "One deleted row. Most of the Parquet file is schema and footer. The blob is nearly all header too."),
                  ("100 random", sorted(random.sample(range(ROWS), 100)), "Each 65,536-row block that has deletes stores them as a short sorted list."),
                  ("10,000 random", sorted(random.sample(range(ROWS), 10_000)), "Still sorted lists: two bytes for each position, plus a few bytes for each block."),
                  ("300,000 random", sorted(random.sample(range(ROWS), 300_000)), "Lists would now cost more than plain bits, so each block becomes an 8 KB bitmap. The size stops growing."),
                  ("300,000 in a row", list(range(200_000, 500_000)), "A run stores only its start and length. This is what deleting one sorted range looks like.")]
        for name, positions, note in shapes:
            table = pa.table({"file_path": [uri] * len(positions), "pos": positions})
            pq.write_table(table, folder / "p.parquet", compression="zstd")
            pq.write_table(table, folder / "delta.parquet", compression="zstd", use_dictionary=["file_path"], column_encoding={"pos": "DELTA_BINARY_PACKED"})
            blob = dv_blob(positions)
            stats = BitMap(positions)
            stats.run_optimize()
            stats = stats.get_statistics()
            kinds = [f"{stats[k]} {label}" for k, label in (("n_array_containers", "list"), ("n_bitset_containers", "bitmap"), ("n_run_containers", "run")) if stats[k]]

            def from_parquet():
                mask = np.zeros(ROWS, bool)
                mask[pq.read_table(folder / "p.parquet", columns=["pos"], use_threads=False)["pos"].to_numpy()] = True
                return mask

            def from_blob():
                mask = np.zeros(ROWS, bool)
                mask[np.frombuffer(BitMap.deserialize(blob[20:-4]).to_array(), dtype=np.uint32)] = True
                return mask

            assert (from_parquet() == from_blob()).all()
            size = (folder / "p.parquet").stat().st_size
            trace = "\n".join([f"deleted rows: {len(positions):,} of {ROWS:,}", f"position delete file: {size:,} bytes", f"  the same with delta-encoded positions: {(folder / 'delta.parquet').stat().st_size:,} bytes", f"deletion vector blob: {len(blob):,} bytes",
                               f"roaring containers: {', '.join(kinds)}", f"load into a mask: {median_ms(from_parquet):.2f} ms from Parquet, {median_ms(from_blob):.2f} ms from the blob"])
            say(f"=== {name}\n{trace}")
            case(name, note=note, trace=trace, lanes=[{"title": "The same deletes, stored two ways", "tiles": [
                {"name": "position delete file", "sub": f"{size:,} bytes", "state": "read"}, {"name": "deletion vector", "sub": f"{len(blob):,} bytes", "state": "read"}]}])
        say("=== The smallest blob, byte by byte")
        say(dv_blob([1, 3]).hex(" "))

        columns = [(1, "id", "long", pa.int64())]
        table = CraftedTable(root / "orders", columns, version=3)
        table.commit([table.data("A.parquet", {"id": list(range(10))}), table.data("B.parquet", {"id": list(range(10, 20))})])

        def delete(name, targets, remove=()):
            blobs = [(table.uri(f), dv_blob(p), len(p)) for f, p in targets]
            offsets = puffin(root / "orders/data" / name, blobs)
            return table.commit([table.vector(name, f, b, o, n) for (f, _), (_, b, n), o in zip(targets, blobs, offsets)], remove=remove, operation="delete")

        def look(label, path):
            rows = [r[0] for r in db.execute(f"SELECT id FROM iceberg_scan('{path}') ORDER BY id").fetchall()]
            mine = sorted(StaticTable.from_metadata(path).scan().to_arrow()["id"].to_pylist())
            assert rows == mine
            vectors = [(f["file_path"].rsplit("/", 1)[-1], f["referenced_data_file"].rsplit("/", 1)[-1], f["content_offset"], f["content_size_in_bytes"], f["record_count"])
                       for _, f in table.live if f["content"]]
            say(f"=== {label}\nvector entries (file, data file, offset, length, deleted rows): {vectors}\nids, same in DuckDB and PyIceberg: {rows}")

        look("Two vectors in one Puffin file", delete("dv-1.puffin", [("A.parquet", [1, 3]), ("B.parquet", [0])]))
        look("Delete one more row of A", delete("dv-2.puffin", [("A.parquet", [1, 3, 7]), ("B.parquet", [0])], remove=["dv-1.puffin"]))


if __name__ == "__main__":
    run("vectors", main)
