"""Article: The Delta Lake transaction log. Write a table with delta-rs and read its log.
Run from lab/: python3 crates/m18-table-formats/python/delta_log.py
"""
import json

import pyarrow as pa
import pyarrow.parquet as pq
from deltalake import DeltaTable, write_deltalake

from common import CRATE, Names, run, warehouse


def main(say, case):
    with warehouse() as (root, _):
        path, names = root / "orders", Names()

        def batch(ids):
            return pa.table({"id": pa.array(ids, pa.int64()), "amount": pa.array([10 * i for i in ids], pa.int64())})

        def actions(version):
            lines = (path / "_delta_log" / f"{version:020}.json").read_text().splitlines()
            return [json.loads(line) for line in lines]

        def look(label, note, version):
            table = DeltaTable(path, version=version)
            lines = []
            for action in actions(version):
                (kind, body), = action.items()
                if kind == "add":
                    stats = json.loads(body["stats"])
                    lines.append(f"add     {names('data', body['path'])}  {body['size']} bytes, {stats['numRecords']} rows, id {stats['minValues']['id']} to {stats['maxValues']['id']}")
                elif kind == "remove":
                    lines.append(f"remove  {names('data', body['path'])}  dataChange={str(body['dataChange']).lower()}")
                elif kind == "protocol":
                    lines.append(f"protocol  reader version {body['minReaderVersion']}, writer version {body['minWriterVersion']}")
                elif kind == "metaData":
                    lines.append("metaData  schema with columns " + ", ".join(f["name"] for f in json.loads(body["schemaString"])["fields"]))
                else:
                    lines.append(f"{kind}  {body.get('operation', '')}")
            live = {names("data", f.rsplit("/", 1)[-1]) for f in table.file_uris()}
            ids = sorted(pa.table(table.to_pyarrow_table(engine="datafusion"))["id"].to_pylist())
            trace = "\n".join(lines + [f"ids at version {version}: {ids}"])
            say(f"=== {label}\n{version:020}.json\n{trace}")
            every = sorted((n for _, n in names.seen.values()), key=lambda n: int(n.split("-")[1]))
            case(label, note=note, trace=trace, lanes=[{"title": f"Data files at version {version}", "tiles": [
                {"name": n, "sub": "", "state": "read" if n in live else "ignored"} for n in every]}])

        write_deltalake(path, batch([1, 2, 3, 4]))
        look("Version 0", "The first commit also records the protocol version and the schema.", 0)
        write_deltalake(path, batch([5, 6]), mode="append")
        look("Version 1", "An append is one add action. The commit is the creation of the file ending in 1.json.", 1)
        DeltaTable(path).delete("id = 2")
        look("Version 2", "The file with order 2 is replaced. A reader that replays the log drops data-1 and picks up data-3.", 2)
        DeltaTable(path).optimize.compact()
        look("Version 3", "Compaction changes files but not rows, so its actions say dataChange=false. Streaming readers can skip them.", 3)
        for i in range(4, 10):
            write_deltalake(path, batch([10 * i]), mode="append")
        DeltaTable(path).create_checkpoint()
        log = path / "_delta_log"
        checkpoint = json.loads((log / "_last_checkpoint").read_text())
        rows = pq.read_table(log / f"{checkpoint['version']:020}.checkpoint.parquet").to_pylist()
        kinds = {k: sum(r.get(k) is not None for r in rows) for k in ("add", "remove", "protocol", "metaData")}
        write_deltalake(path, batch([110]), mode="append")
        listing = sorted(p.name for p in log.iterdir() if not p.name.startswith("."))
        lines = [f"files in _delta_log: {len(listing)}", f"_last_checkpoint: version {checkpoint['version']}, size {checkpoint['size']}",
                 "rows in the checkpoint: " + ", ".join(f"{v} {k}" for k, v in kinds.items()),
                 f"to read version {DeltaTable(path).version()}: 1 checkpoint and {DeltaTable(path).version() - checkpoint['version']} JSON file"]
        say("=== Checkpoint\n" + "\n".join(lines))
        case("Checkpoint", note="Version 9 was saved as one Parquet file. A reader of version 10 needs that file and one JSON file, not eleven JSON files.",
             trace="\n".join(lines), lanes=[{"title": "Files in _delta_log", "tiles": [
                 {"name": f"{int(n[:20])}{n[20:]}" if n[0].isdigit() else n, "sub": "", "state": "read" if n.startswith("_last") or "checkpoint" in n or n.startswith(f"{10:020}") else "skipped"} for n in listing]}])
        fixture = CRATE / "fixtures/delta_log"
        fixture.mkdir(parents=True, exist_ok=True)
        for v in range(5):
            (fixture / f"{v:020}.json").write_bytes((log / f"{v:020}.json").read_bytes())


run("delta_log", main)
