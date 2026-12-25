# Module 18 table format findings

Run commands from `lab/`. Python needs `pyiceberg[sql-sqlite,pyiceberg-core]` 0.12.0, `duckdb` 2.0.0 with its Iceberg and Avro
extensions, `deltalake` 1.7.0, `hudi` 0.7.0, `pyarrow` 27.0.0, `fastavro`, `pyroaring` and `numpy`. Times come from one small
machine with local files. Counts, sizes and rows are exact.

## Behaviour worth knowing

1. **PyIceberg 0.12.0 expiry changes metadata only.** After expiring three of four snapshots, an unreferenced data file is still
   on disk. After 200 appends, a rewrite and expiry, 200 unreferenced files remain. See `python/history.py`, `python/compact.py`,
   and [recording](recordings/compact.txt).
2. **PyIceberg 0.12.0 refuses equality deletes** with a `ValueError`. That is the safe choice. An early version returned
   deleted rows instead, [issue 6568](https://github.com/apache/iceberg/issues/6568). See `python/deletes.py`.
3. **Committing a new row before its equality delete loses the row.** Both engines are right and the files are valid. The writer
   used the wrong order. See the last case of [recordings/deletes.txt](recordings/deletes.txt).
4. **A deletion vector is not always the smallest form.** For 10,000 random rows of 1,000,000, delta-encoded Parquet takes 12,509
   bytes and the vector 20,160. The vector still loads faster. See [recordings/vectors.txt](recordings/vectors.txt).
5. **iceberg-rust 0.11.0 attaches a position delete file to every task in scope** when the manifest entry has no
   `referenced_data_file`. The rows are correct, and some tasks open a file they do not need. See
   [recordings/native.txt](recordings/native.txt).
6. **A PyIceberg validation message is hard to read.** A failed delete reports "Added data files were found matching the filter for
   snapshots set()!" with an empty set. The outcome is correct. Tracker not checked.
7. **hudi-rs 0.7.0 copy-on-write rewrites the base file for a late event** that changes no value. Result correct.

## Limits of these experiments

- Spark with Iceberg was not run. Statements about Spark and Flink come from their documentation.
- The delete files and vectors in `deletes`, `vectors` and `native` are written by `python/crafted.py`, not by an engine.
- The REST catalog in `catalogs.py` is a stub without authentication. Credential vending was not tested.
- All data files are tiny and have one row group, so position tracking across skipped row groups is not tested.
