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

## 3. Turning off reader filtering still prunes groups

- Run `cargo run -p m07-scans --example predicates` and `python3 crates/m07-scans/python/predicates.py`. Compare Off and On for `SELECT id FROM orders WHERE units >= 5`.
- One might expect disabling pushdown to send all ten rows to the parent. DataFusion 56.0.0 still drops the first group. The scan emits six rows with filtering off and three with it on. Both count 238 bytes and return IDs 5, 8 and 9.
- Add `AND id % 2 = 0`. DuckDB 2.0.1 leaves the remainder test outside the reader. DataFusion with reader filtering on takes both terms. Spark 4.3.0 retains both above the scan. The engines agree on ID 8. Expected behavior per the distinct filtering contracts. Tracker not checked.
- [Rust trace](recordings/predicates-56.txt) · [Companion runs](recordings/predicates-other.txt)

## 4. A pruning predicate can exist without any statistics

- Run `cargo run -p m07-scans --example bounds` and `python3 crates/m07-scans/python/bounds.py`. Compare Packed with Blind. Each stores 1 through 12 followed by four NULLs.
- For equality to 6, DataFusion 56.0.0 prints a pruning predicate for both columns. With statistics it retains one group. With statistics disabled it retains all four. PyArrow 26.0.1 returns the same candidate counts. DuckDB 2.0.1 returns the same value in both cases.
- A planned test alone cannot demonstrate successful skipping. This conservative fallback is correct. Tracker not checked.
- [Rust trace](recordings/bounds-56.txt) · [Companion runs](recordings/bounds-other.txt)

## 5. Wrong result with signed zero and Parquet Bloom pruning

**DataFusion 56.0.0, Arrow Rust 60.2.0.** Reproduced on a single local file and a single row group. Upstream tracker not checked. No issue filed.

- Run `cargo run -p m07-scans --example bloom -- --zero`. The writer creates one DOUBLE column named amount containing `[-0.0, 1.0]`, disables dictionary encoding and enables Bloom filters.
- Execute `SELECT amount FROM orders WHERE amount = CAST(0 AS DOUBLE)` twice. Change only `datafusion.execution.parquet.bloom_filter_on_read`.
- Expected the same row in both executions. With false the filter returns -0.0. With true the statistics retain the group, then the Bloom check discards it and the query returns zero rows.
- In the larger `cargo run -p m07-scans --example bloom` run all three raw filters answer true for -0.0 and false for +0.0. DataFusion returns SKUs 0, 1 and 2 with Bloom reads off and none with them on. `python3 crates/m07-scans/python/bloom.py` returns all three in DuckDB 2.0.1 and PyArrow 26.0.1.
- Inspect [BloomFilterStatistics::check_scalar](https://github.com/apache/datafusion/blob/56.0.0/datafusion/datasource-parquet/src/bloom_filter.rs) and [Sbbf::check](https://github.com/apache/arrow-rs/blob/60.2.0/parquet/src/bloom_filter/mod.rs). The floating-point arm passes a scalar to a byte-based probe. This is a likely explanation. The integer false positive for SKU 3 is expected and does not lose rows.
- [Two-row reproduction](recordings/bloom-zero.txt) · [Rust trace](recordings/bloom-56.txt) · [Companion runs](recordings/bloom-other.txt)

## 6. Integer partition equality omits a zero-padded directory

**DataFusion 56.0.0, local Parquet listing table.** Upstream tracker not checked. No issue filed.

- Run `cargo run -p m07-scans --example shops -- --single`. Register a directory containing just `shop=01/orders.parquet` with one row and an Int64 partition column named shop.
- `SELECT id, shop FROM orders ORDER BY id` gives (1, 1). Expect that same row with `WHERE shop = 1`. Instead the plan contains EmptyExec and returns no rows. With `WHERE shop <= 1` the row reappears.
- Run `cargo run -p m07-scans --example shops` and `python3 crates/m07-scans/python/shops.py` for the larger case. With shop=01, shop=1 and shop=2, equality returns only IDs 2–4 in DataFusion. DuckDB 2.0.1 and Spark 4.3.0 return IDs 1–4.
- [Listing helpers](https://github.com/apache/datafusion/blob/56.0.0/datafusion/catalog-listing/src/helpers.rs) construct a prefix from the literal's string form. This is consistent with the missing path. The plans establish which files survived, without tracing individual directory requests.
- [One-row reproduction](recordings/shops-single.txt) · [Rust trace](recordings/shops-56.txt) · [Companion runs](recordings/shops-other.txt)

## 7. Disabling page pruning differs from removing the index

- Run `cargo run -p m07-scans --example defer` and repeat with `-- --bare`. Compare Late, SettingOff and Bare. The query selects the first eight rows by a remainder test.
- DataFusion 56.0.0 counted 41654 bytes with reader filtering on, even with enable_page_index set to false. Rewriting without page indexes raised that to 274768 bytes for the same eight tags. An option value alone cannot prove what metadata was available to the decoder. No incorrect output observed. Tracker not checked.
- `python3 crates/m07-scans/python/defer.py` also shows DuckDB 2.0.1 planning Empty Result for id % 128 = 129. DataFusion reads the ID chunk. Spark 4.3.0 shows a scan in its initial plan. All return zero rows.
- [Rust trace](recordings/defer-56.txt) · [No indexes](recordings/defer-bare.txt) · [Companion runs](recordings/defer-other.txt)

## 8. The same pass count reversed the faster loop

- Run `cargo run -p m07-scans --example branches` and `python3 crates/m07-scans/python/branches.py`. The latter builds the shared Rust kernels with Cargo release in a temporary package. DuckDB 2.0.1 and DataFusion 56.0.0 supply the small SQL checks.
- Rust 1.97.0 on AMD EPYC 9V74, 31 timed passes per loop, 4194304 flags. With exactly half passing, the conditional loop had the smaller median for grouped and alternating flags. Predication had the smaller median for shuffled flags. Timings are machine dependent. No branch miss counters were measured. No evidence of a bug. Tracker not checked.
- [SQL and small traces](recordings/branches-56.txt) · [Samples, assembly and DuckDB](recordings/branches-other.txt)

## 9. A NULL mask can produce extra output slots

- Run `cargo run -p m07-scans --example masks` and `python3 crates/m07-scans/python/masks.py`. The Rust fixture has a three-bit slice offset and set value bits at all three invalid positions.
- DataFusion 56.0.0, Arrow Rust 60.2.0, DuckDB 2.0.1 and PyArrow 26.0.1 in drop mode keep four true positions. PyArrow emit_null returns seven slots including three NULLs. For flag AND NOT flag it emits three NULLs while SQL returns nothing.
- The difference follows the explicit null selection policy. No evidence of a bug. Tracker not checked.
- [Rust trace](recordings/masks-56.txt) · [Companion runs](recordings/masks-other.txt)

## 10. A file scan that emits rows with zero counted bytes

- Run `cargo run -p m07-scans --example ahead` and repeat with `-- --plain`. Six one-row files make each projected column constant within its file. DataFusion 56.0.0 emits six rows with zero counted bytes. Without writer statistics it counts 492 bytes. Both return the same IDs and cities.
- `python3 crates/m07-scans/python/ahead.py` records actual PyArrow 26.0.1 callbacks with an intentional sleep. Readahead values 1, 2, 4 and 8 gave peaks of 1, 2, 4 and 6 outstanding reads. This measures callback overlap, not disk parallelism or speedup. No evidence of a bug. Tracker not checked.
- [File groups](recordings/ahead-56.txt) · [No statistics](recordings/ahead-plain.txt) · [Read events](recordings/ahead-other.txt)

## 11. Six slices, four requests even with zero gap allowance

- Run `cargo run -p m07-scans --example ranges` and `python3 crates/m07-scans/python/ranges.py`. DataFusion 56.0.0 counts 352 scan bytes. A separate object_store 0.14.3 experiment verifies each slice byte for byte.
- Two adjacent pairs merge without extra bytes. Moving the gap threshold from 55 to 56 bytes reduces four reads to two. At 65 bytes one read fetches 529 bytes. PyArrow 26.0.1 agrees on data ranges and also issues a full-file callback on this small input before those reads.
- Reader callbacks and scan counters have different scopes. No evidence of a bug. Tracker not checked.
- [Rust trace](recordings/ranges-56.txt) · [PyArrow trace](recordings/ranges-other.txt)

## 12. Replacing a file while preserving both validation fields can return stale results

**DataFusion 56.0.0 on local storage.** Validation limitation under deliberately preserved metadata. Upstream tracker not checked. No issue filed.

- Run `cargo run -p m07-scans --example reuse`. Register a two-row Parquet file with IDs 1 and 2, read it and query for ID 3. Atomically replace it with IDs 3 and 4, keeping the same path, 474-byte size and modification time. Repeat `SELECT id FROM orders WHERE id = 3`.
- A direct reader and fresh session see the new ID 3. The original session still returns no rows. Moving the modification time forward by 60 seconds without rewriting the bytes restores the row.
- [Validation code](https://github.com/apache/datafusion/blob/56.0.0/datafusion/execution/src/cache/cache_manager.rs) compares size and mtime for file metadata, plus schema identity for statistics. This test intentionally defeats those signals. It does not isolate one cache or imply normal timestamp-changing updates fail.
- Run `python3 crates/m07-scans/python/reuse.py` for DuckDB 2.0.1 with VALIDATE_ALL. PyArrow 26.0.1 writes two 490-byte generations. DuckDB returns 3 with local caching off and on.
- [Rust trace](recordings/reuse-56.txt) · [DuckDB controls](recordings/reuse-other.txt)

## 13. Two legal answers for the same unordered LIMIT

- Run `cargo run -p m07-scans --example stop` and `python3 crates/m07-scans/python/stop.py`. The query is `SELECT id FROM orders WHERE id >= 3 LIMIT 2`, with IDs 1 through 10 in groups of four, four and two.
- DataFusion 56.0.0 returns 3 and 4 with reader filtering off, then 5 and 6 with it on. The latter plan can satisfy the limit entirely from a fully matching group. DuckDB 2.0.1 and Spark 4.3.0 return 3 and 4 in the recordings. All three return 3 and 4 with ORDER BY id.
- The unordered query permits either pair. This is a behavior difference without a correctness failure. Tracker not checked.
- [Rust trace](recordings/stop-56.txt) · [Companion runs](recordings/stop-other.txt)

## 14. An empty equality probe reads as much as eight hits

- From lab/ run `cargo run -p m07-scans --example scanner`, `cargo test -p m07-scans --example scanner --locked` and `python3 crates/m07-scans/python/scanner.py`. The companion uses a temporary Cargo manifest to build the same scanner in release mode without linking DataFusion.
- Arrow Rust 60.2.0 delivers 65414 reader bytes and 2048 candidates for both the inclusive range 71000–71006 and the absent key 71001. The lookup falls inside a page of even keys. Results have eight and zero IDs respectively. The boundary case crosses two groups and excludes ID 65536 because its key is NULL.
- DataFusion 56.0.0 agrees on every ID. DuckDB 2.0.1 agrees on counts and sums. Rust 1.97.0 medians cover 21 warm local passes per case, excluding SQL and fixture creation. No evidence of a bug. Tracker not checked.
- [Plans and IDs](recordings/scanner-56.txt) · [Release samples and DuckDB](recordings/scanner-other.txt)
