"""Article: Why table formats exist. Read a directory of Parquet files while a job changes it.
Run from lab/: python3 crates/m18-table-formats/python/gap.py
"""
import pyarrow as pa
import pyarrow.compute as pc
import pyarrow.dataset as ds
import pyarrow.parquet as pq

from common import run, warehouse

DAY1 = {"id": [1, 2, 3, 4], "amount": [10, 20, 30, 40]}
DAY2 = [{"id": [5, 6], "amount": [50, 60]}, {"id": [7, 8], "amount": [70, 80]}]


def total(path):
    rows = ds.dataset(path, format="parquet").to_table()
    return rows.num_rows, pc.sum(rows["amount"]).as_py()


def main(say, case):
    with warehouse() as (root, catalog):
        folder = root / "orders"
        folder.mkdir()

        def put(name, data):
            pq.write_table(pa.table(data), folder / name)

        def look(label, note, states, code=None):
            rows, amount = total(folder)
            files = sorted(p.name for p in folder.iterdir())
            trace = f"files: {len(files)}\nrows: {rows}\nsum(amount): {amount}"
            say(f"=== {label}\n{chr(10).join(files)}\n{trace}")
            case(label, note=note, code=code, trace=trace, lanes=[{
                "title": "Files the reader lists",
                "tiles": [{"name": f, "sub": f"{pq.read_metadata(folder / f).num_rows} rows", "state": states.get(f, "read")}
                          for f in files]}])

        put("day1-a.parquet", DAY1)
        look("Before", "One finished file. Four orders worth 100.", {})
        put("day2-a.parquet", DAY2[0])
        look("Mid-load", "The job has written one of its two files. A query now sees half of day 2, with no sign that anything is missing.",
             {"day2-a.parquet": "wrong"})
        # The job dies here and is started again. It cannot know what the first attempt left behind.
        put("day2-retry-a.parquet", DAY2[0])
        put("day2-retry-b.parquet", DAY2[1])
        look("After retry", "The first attempt died. Its file is still in the folder, so orders 5 and 6 count twice.",
             {"day2-a.parquet": "wrong"})
        (folder / "day2-a.parquet").unlink()
        look("Cleaned up", "Someone found and removed the leftover file. This is the right answer.", {})
        # Give 10% back on day 1: the file is immutable, so write a new one and delete the old one.
        put("day1-fixed.parquet", {"id": [1, 2, 3, 4], "amount": [9, 18, 27, 36]})
        look("Mid-update", "The corrected file exists and the old one is not deleted yet. Day 1 counts twice.",
             {"day1-a.parquet": "wrong"})
        (folder / "day1-a.parquet").unlink()
        look("Updated", "Both steps are done. A reader that arrived in the middle has already reported 450.", {})

        # The same story with a table format. Same bytes on disk, but a reader follows metadata.
        table = catalog.create_table("shop.orders", schema=pa.table(DAY1).schema)
        table.append(pa.table(DAY1))
        data = root / "shop/orders/data"
        pq.write_table(pa.table(DAY2[0]), data / "crashed-job.parquet")
        table.append(pa.concat_tables([pa.table(d) for d in DAY2]))
        listed = sorted(p.name for p in data.iterdir())
        tracked = {t.file.file_path.rsplit("/", 1)[-1] for t in table.scan().plan_files()}
        rows = table.scan().to_arrow()
        folder_view = total(data)
        amount = pc.sum(rows["amount"]).as_py()
        trace = (f"files on disk: {len(listed)}\nfiles in the table: {len(tracked)}\n"
                 f"table scan: {rows.num_rows} rows, sum {amount}\n"
                 f"folder scan: {folder_view[0]} rows, sum {folder_view[1]}")
        say("=== Table format\n" + trace)
        tiles = []
        for name in listed:
            count = pq.read_metadata(data / name).num_rows
            short = name if name.startswith("crashed") else f"data file, {count} rows"
            tiles.append({"name": short, "sub": f"{count} rows", "state": "read" if name in tracked else "ignored"})
        case("Table format", note="The same crash and retry in an Iceberg table. The leftover file is on disk, but no committed metadata names it, so no reader sees it.",
             trace=trace, lanes=[{"title": "Files on disk", "tiles": tiles}])


run("gap", main)
