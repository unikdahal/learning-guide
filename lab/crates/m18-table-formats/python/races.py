"""Article: Commits and optimistic concurrency. Two writers start from the same version.
Run from lab/: python3 crates/m18-table-formats/python/races.py
"""
import logging

import pyarrow as pa
from pyiceberg.types import StringType

from common import run, warehouse


class Retries(logging.Handler):
    count = 0

    def emit(self, record):
        self.count += "retrying" in record.getMessage()


def main(say, case):
    schema = pa.schema([("id", pa.int64()), ("amount", pa.int64())])

    def batch(ids):
        return pa.table({"id": ids, "amount": [10 * i for i in ids]}, schema=schema)

    def race(label, note, first, second, properties=None):
        with warehouse() as (root, catalog):
            retries = Retries()
            log = logging.getLogger("pyiceberg")
            log.addHandler(retries)
            log.propagate = False
            table = catalog.create_table("shop.orders", schema=schema, properties={"commit.retry.min-wait-ms": "1", **(properties or {})})
            table.append(batch([1, 2, 3]))
            table.append(batch([4, 5, 6]))
            # Both writers load the table now, before either commits.
            one, two = catalog.load_table("shop.orders"), catalog.load_table("shop.orders")
            first[1](one)
            try:
                second[1](two)
                outcome, detail = "committed", ""
            except Exception as error:
                outcome, detail = "failed", f"{type(error).__name__}: {str(error).splitlines()[0]}"
            log.removeHandler(retries)
            final = catalog.load_table("shop.orders")
            ids = sorted(final.scan().to_arrow()["id"].to_pylist())
            lines = [f"writer 1: {first[0]} -> committed", f"writer 2: {second[0]} -> {outcome}, retries: {retries.count}"]
            lines += [detail] * bool(detail) + [f"snapshots: {len(final.metadata.snapshots)}, ids: {ids}"]
            say(f"=== {label}\n" + "\n".join(lines))
            case(label, note=note, trace="\n".join(lines), lanes=[{"title": "Both started from version 2", "tiles": [
                {"name": "writer 1", "sub": first[0], "state": "won"}, {"name": "writer 2", "sub": first and second[0], "state": "won" if outcome == "committed" else "lost"}]}])

    def evolve(t):
        with t.update_schema() as u:
            u.add_column("city", StringType())

    race("Two appends", "Writer 2 loses the swap, builds a new manifest list on top of version 3, and succeeds. Its data file and manifest are reused.",
         ("append 7", lambda t: t.append(batch([7]))), ("append 8", lambda t: t.append(batch([8]))))
    race("No retries", "The same race with retries turned off shows the bare result of the lost swap.",
         ("append 7", lambda t: t.append(batch([7]))), ("append 8", lambda t: t.append(batch([8]))), {"commit.retry.num-retries": "0"})
    race("Deletes, same file", "Both rewrote the file that holds 1 to 3. Replaying writer 2 would bring order 1 back, so the commit must fail.",
         ("delete 1", lambda t: t.delete("id = 1")), ("delete 2", lambda t: t.delete("id = 2")))
    race("Deletes, two files", "The writers touched different files. Column bounds show that writer 1's new file cannot contain order 5, so writer 2 retries and commits.",
         ("delete 1", lambda t: t.delete("id = 1")), ("delete 5", lambda t: t.delete("id = 5")))
    race("Append, then delete", "Order 9 cannot match the condition id = 2, so the delete is still valid on top of version 3.",
         ("append 9", lambda t: t.append(batch([9]))), ("delete 2", lambda t: t.delete("id = 2")))
    race("Append a match", "Writer 1 added a row that writer 2's condition covers. Committing would leave order 9 behind, as if the delete had missed it.",
         ("append 9", lambda t: t.append(batch([9]))), ("delete ids >= 5", lambda t: t.delete("id >= 5")))
    race("Schema change", "The schema changed but the branch did not move, so writer 2's requirements still hold and no retry is needed.",
         ("add column city", evolve), ("append 8", lambda t: t.append(batch([8]))))


run("races", main)
