# Module 07 scan findings

Run the commands from `lab/`. Each entry links to the recorded evidence. These are observations for review. No upstream reports have been filed.

## 1. A batch target larger than the file still produced three batches

- Reproduce with `cargo run -p m07-scans --example scan_path` and `python3 crates/m07-scans/python/scan_path.py`. The Python programs need the engines they import and run the Rust fixture in a temporary directory.
- The ten rows fit in a single batch at a target of 16. DataFusion 56.0.0 returned batches of 4, 4 and 2 rows. PyArrow 26.0.1 and DuckDB 2.0.1's DB-API Arrow export each returned one batch of 10.
- In DuckDB 2.0.1, compare `db.execute(sql).to_arrow_reader(16)` with `db.sql(sql).to_arrow_reader(16)` on the same file. The latter delivered 4, 4 and 2 rows despite the same requested size.
- The delivered rows agreed. A caller must handle short batches before the end of the stream. The export boundary does not establish the internal read size. This is a behavior difference, with no evidence of incorrect results. Tracker not checked.
- [Rust trace](recordings/scan_path-56.txt) · [Companion runs](recordings/scan_path-other.txt)

## 2. Counting a nullable column removed the file scan

- Run `cargo run -p m07-scans --example columns` and `python3 crates/m07-scans/python/columns.py`. Inspect Present and Constant.
- The logical plan for `SELECT COUNT(units) AS n FROM orders` requests units. DataFusion 56.0.0 replaces the physical scan with a literal 8 using exact statistics. DuckDB 2.0.1 and Spark 4.3.0 retain units in their Parquet plans.
- Conversely, `SELECT 1 AS marker FROM orders` retains a scan with zero counted bytes and ten rows. A missing counter and a measured zero answer different questions. No evidence of a bug. Tracker not checked.
- [Rust trace](recordings/columns-56.txt) · [Companion runs](recordings/columns-other.txt)
