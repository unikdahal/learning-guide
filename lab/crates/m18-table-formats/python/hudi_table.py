"""Article: Apache Hudi. Upsert into copy-on-write and merge-on-read tables with hudi-rs.
Run from lab/: python3 crates/m18-table-formats/python/hudi_table.py
"""
import re

import pyarrow as pa
from hudi import HudiReadOptions, HudiTable

from common import run, warehouse


def main(say, case):
    schema = pa.schema([("id", pa.string()), ("city", pa.string()), ("amount", pa.int64()), ("ts", pa.int64())])

    def batch(ids, amount, ts):
        return pa.table({"id": [f"o{i}" for i in ids], "city": ["Pune"] * len(ids), "amount": [amount + i for i in ids], "ts": [ts] * len(ids)}, schema=schema)

    with warehouse() as (root, _):
        for kind, title in (("cow", "Copy-on-write"), ("mor", "Merge-on-read")):
            path, names, instants, before = root / kind, {}, {}, set()

            def short(p):
                name = p.name
                group = re.search(r"[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}", name)
                for stamp in re.findall(r"\d{17}", name):
                    instants.setdefault(stamp, f"t{len(instants) + 1}")
                stamp = re.findall(r"\d{17}", name)
                key = group[0] if group else name
                names.setdefault(key, f"group-{len(names) + 1}")
                what = "log" if ".log." in name else "base"
                return names[key], what, "/".join(instants[s] for s in dict.fromkeys(stamp))

            def look(label, note):
                nonlocal before
                table = HudiTable(str(path))
                timeline = [(i.timestamp, i.action, i.state) for i in table.get_timeline().get_completed_commits()] if hasattr(table.get_timeline(), "get_completed_commits") else []
                files = {p for p in path.rglob("*") if p.is_file() and ".hoodie" not in p.parts and (p.suffix == ".parquet" or ".log." in p.name)}
                current = set()
                for s in table.get_file_slices():
                    current.add(s.base_file_relative_path())
                    current |= set(s.log_files_relative_paths())
                rows = [r for b in table.read() for r in pa.Table.from_batches([pa.record_batch(b)]).to_pylist()]
                rows = sorted((int(r["id"][1:]), r["amount"]) for r in rows)
                lines, tiles = [], []
                for p in sorted(files, key=lambda p: p.stat().st_mtime_ns):
                    group, what, stamp = short(p)
                    live = str(p.relative_to(path)) in current
                    lines.append(f"{group} {what:<5}{stamp:<7}{p.stat().st_size:>7} bytes  {'in latest slice' if live else 'older slice'}{'  (new)' if p not in before else ''}")
                    tiles.append({"name": f"{group} {what}", "sub": f"{stamp}, {p.stat().st_size:,} bytes", "state": "read" if live else "skipped"})
                lines.append(f"rows (id, amount): {rows}")
                say(f"=== {title}: {label}\n" + "\n".join(lines))
                case(f"{title}: {label}", note=note, trace="\n".join(lines), lanes=[{"title": "Data files", "tiles": tiles}])
                before = files

            table = HudiTable.create(str(path), record_key="id", ordering_fields="ts", table_type=kind)
            result = table.append(batch([1, 2, 3, 4], 100, 1))
            look("insert", "One file group with one base file." if kind == "cow" else "The insert looks the same as copy-on-write: one group with one base file.")
            result = HudiTable(str(path)).upsert(batch([2, 5], 200, 2))
            say("write result:", {k: getattr(result, k) for k in dir(result) if k.startswith("num_")})
            look("upsert", "Order 2 changed, so the whole base file was written again with the same group ID and a later time." if kind == "cow"
                 else "Order 2 went to a log file beside the base file. A reader merges the two by record key.")
            HudiTable(str(path)).upsert(batch([2], 50, 1))
            look("late event", "This version of order 2 has ts = 1, older than the stored ts = 2. The ordering field keeps the newer one.")
            if kind == "mor":
                print("compaction:", HudiTable(str(path)).compact())
                look("compaction", "Base and logs were merged into a new base file. The older slice stays until a cleaner removes it.")
            hoodie = sorted(p.relative_to(path / ".hoodie") for p in (path / ".hoodie/timeline").rglob("*") if p.is_file()) if (path / ".hoodie/timeline").exists() else []
            stamps = {}
            text = []
            for p in hoodie:
                text.append(re.sub(r"\d{17}", lambda m: stamps.setdefault(m[0], f"T{len(stamps) + 1}"), p.name))
            say(f"--- {title} timeline files\n" + "\n".join(text))


run("hudi_table", main)
