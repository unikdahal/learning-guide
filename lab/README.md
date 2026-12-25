# Query Execution lab

The Rust code behind the guide at <https://unikdahal.github.io/learning-guide/>. Every number and every
query output quoted in an article comes from one of the programs here, so you can rerun it and check.

The full setup walkthrough is the article
[Setting up the Rust lab](https://unikdahal.github.io/learning-guide/orientation/setting-up-the-rust-lab/).
The short version:

```sh
cd lab
cargo run --release -p labkit --bin gen-data                 # writes data/ (customer, orders, trips)
cargo run --release -p m01-relational --example nulls        # run any example below
cargo test --locked --workspace --lib --tests                 # law and SQL regression tests
```

`rust-toolchain.toml` pins the compiler, and rustup installs it on first use. The workspace default is
DataFusion 55.2. Modules 05, 06 and 12 select DataFusion 56 in their own manifests. Use `--locked` to run the recorded version.

## Layout

| Crate | What it holds |
| --- | --- |
| `labkit` | Shared helpers: a deterministic RNG, the data generator, timing with summary statistics |
| `m00-orientation` | Module 00: embedding DataFusion, query stages, row vs column, honest measurement |
| `m01-relational` | Module 01: a tiny relational algebra engine (`Relation`), a bag engine (`Bag`), three-valued logic (`Truth`), and DataFusion comparisons |
| `m02-hardware` | Module 02: kernels that expose the machine: pointer chasing, scans, strides, gathers, branchy and branch-free filters, huge pages, direct disk reads, loopback TCP, perf_event_open, a roofline sweep |
| `m03-representation` | Module 03: row and column layouts of the same table, Arrow buffers and IPC, nested types, dictionary and run-end encoding, string views, selection vectors, lightweight encodings (`src/encodings.rs`), codecs, Parquet internals, and a pyarrow reader in `python/` |
| `m04-frontend` | Module 04: parsing, binding, coercion, the catalog, logical plans, subqueries and DataFrames compared across engines; `examples/mini_frontend.rs`, a complete SQL-to-logical-plan front end with tests; Substrait and EXPLAIN scripts in `python/` |
| `m05-execution` | Module 05: physical plans, iterator and vectorized execution, pipelines, parallelism and materialization, measured with DataFusion 56 (newer than the rest of the lab) and small engines written from scratch; scripts for PostgreSQL, DuckDB and Spark in `python/` |
| `m06-expressions` | Module 06: expression evaluation, Rust kernels and DataFusion 56 plans with cross-engine comparisons |
| `m07-scans` | Module 07: DataFusion 56 Parquet scans and cross-reader checks. See [recorded findings](crates/m07-scans/FINDINGS.md). |
| `m08-joins` | Module 08: every join type and join algorithm, checked against nested-loop definitions and measured with DataFusion 56; scripts for DuckDB and PostgreSQL in `python/` |
| `m09-aggregation` | Module 09: DataFusion 56 aggregate states and cross-engine comparisons. See [recorded findings](crates/m09-aggregation/FINDINGS.md). |
| `m10-sorting-windows` | Module 10: recorded sorting and window plans in DataFusion 56 and other engines. See [findings](crates/m10-sorting-windows/FINDINGS.md). |
| `m12-logical-opt` | Module 12: logical optimization, DataFusion 56 plans and cross-engine comparisons |
| `m18-table-formats` | Module 18: tables written by PyIceberg, delta-rs and hudi-rs, checked with DuckDB, and a small Iceberg metadata reader from scratch. See [findings](crates/m18-table-formats/FINDINGS.md). |
| `iceberg-native` | Module 18, article 16: a scan with iceberg-rust. It is its own Cargo workspace, because it needs a different Arrow version. |

Each article's code is an example in its module crate's `examples/` folder. Shared code lives in the crate's
`src/`. Benchmarks use Criterion and live in `benches/`.

## Examples by article

| Article | Command |
| --- | --- |
| What a query engine actually does | `cargo run --release -p m00-orientation --example query_stages` |
| OLTP vs OLAP workloads | `cargo run --release -p m00-orientation --example row_vs_column` |
| A tour of real engines | `cargo run --release -p m00-orientation --example embed_datafusion` |
| Measuring things honestly | `cargo run --release -p m00-orientation --example measure_query` and `cargo bench -p m00-orientation` |
| Relations, tuples and attributes | `cargo run --release -p m01-relational --example relations` |
| Relational algebra: selection, projection, rename | `cargo run --release -p m01-relational --example algebra_ops` |
| Joins in relational algebra | `cargo run --release -p m01-relational --example joins` |
| Set operations and bag semantics | `cargo run --release -p m01-relational --example set_ops` |
| Grouping and aggregation semantics | `cargo run --release -p m01-relational --example grouping` |
| NULL and three-valued logic | `cargo run --release -p m01-relational --example nulls` |
| Logical processing order of a query | `cargo run --release -p m01-relational --example clause_order` |
| ORDER BY, LIMIT and determinism | `cargo run --release -p m01-relational --example order_limit` |
| Data types and their traps | `cargo run --release -p m01-relational --example types` |
| Subqueries | `cargo run --release -p m01-relational --example subqueries` |
| Window function semantics | `cargo run --release -p m01-relational --example windows` |
| CTEs and recursive queries | `cargo run --release -p m01-relational --example recursive` |
| From SQL to relational algebra by hand | `cargo run --release -p m01-relational --example sql_to_algebra` |
| Equivalence rules of relational algebra | `cargo run --release -p m01-relational --example equivalences` |
| Duplicate-sensitive and order-sensitive operators | `cargo run --release -p m01-relational --example dup_order` |
| The memory hierarchy, from registers to object storage | `cargo run --release -p m02-hardware --example latency`, then `--example tlb` and `--example storage` |
| CPU caches, cache lines and locality | `cargo run --release -p m02-hardware --example caches` |
| Branch prediction and why branches hurt | `cargo run --release -p m02-hardware --example branches` |
| Instruction-level parallelism | `cargo run --release -p m02-hardware --example ilp` |
| SIMD: one instruction, many values | `cargo run --release -p m02-hardware --example simd` |
| SIMD in Rust | `cargo run --release -p m02-hardware --example simd`, then `objdump -d --no-show-raw-insn target/release/examples/simd` |
| TLBs, pages and huge pages | `cargo run --release -p m02-hardware --example pages` (and `--example tlb`) |
| Prefetching and memory bandwidth | `cargo run --release -p m02-hardware --example prefetch` |
| Multicore, threads and false sharing | `cargo run --release -p m02-hardware --example multicore` |
| Atomics and memory ordering for engine developers | `cargo run --release -p m02-hardware --example atomics` |
| Disks and SSDs | `cargo run --release -p m02-hardware --example disk` (writes and deletes a 1 GiB file) |
| Networks for data movement | `cargo run --release -p m02-hardware --example network` (loopback TCP only) |
| Measuring hardware with perf counters | `cargo run --release -p m02-hardware --example perfcounters` (Linux; hardware events need a PMU) |
| The roofline model for query operators | `cargo run --release -p m02-hardware --example roofline` (x86-64 with AVX-512 and FMA) |
| Row vs column layout | `cargo run --release -p m03-representation --example layout` |
| Apache Arrow: the columnar in-memory standard | `cargo run --release -p m03-representation --example arrow_ipc`, then `pip install pyarrow` and `python3 crates/m03-representation/python/read_arrow.py` |
| Arrow physical layout | `cargo run --release -p m03-representation --example physical_layout` |
| Arrow nested types | `cargo run --release -p m03-representation --example nested` |
| Dictionary and run-end encoded arrays | `cargo run --release -p m03-representation --example dict_ree` |
| String layouts: offsets vs views | `cargo run --release -p m03-representation --example string_views` |
| Selection vectors vs filtered copies | `cargo run --release -p m03-representation --example selection` |
| Lightweight encodings | `cargo run --release -p m03-representation --example encodings` |
| Dictionary encoding in storage | `cargo run --release -p m03-representation --example parquet_dict` |
| General-purpose compression | `cargo run --release -p m03-representation --example compression` |
| Anatomy of an Apache Parquet file | `cargo run --release -p m03-representation --example parquet_anatomy` |
| Parquet row groups, pages and statistics | `cargo run --release -p m03-representation --example parquet_stats` |
| Lexing and parsing SQL | `cargo run --release -p m04-frontend --example precedence` |
| The AST is not a plan | `cargo run --release -p m04-frontend --example ast_vs_plan` |
| Name resolution and binding | `cargo run --release -p m04-frontend --example binding` |
| Type checking, coercion and function resolution | `cargo run --release -p m04-frontend --example coercion` |
| The catalog | `cargo run --release -p m04-frontend --example catalog` |
| Logical plan operators | `cargo run --release -p m04-frontend --example operators` |
| Building logical plans from the AST | `cargo run --release -p m04-frontend --example lowering` |
| Expression trees and canonical form | `cargo run --release -p m04-frontend --example canonical` |
| Representing subqueries | `cargo run --release -p m04-frontend --example subqueries` |
| Decorrelating subqueries | `cargo run --release -p m04-frontend --example subqueries` and `--example subquery_timing` |
| DataFrame APIs as plan builders | `cargo run --release -p m04-frontend --example dataframes`, then `python3 crates/m04-frontend/python/spark_dataframes.py` and `polars_dataframes.py` |
| Plan serialization with Substrait | `pip install datafusion pyarrow substrait`, then `python3 crates/m04-frontend/python/substrait_roundtrip.py` |
| Reading EXPLAIN output | `pip install duckdb datafusion`, then `python3 crates/m04-frontend/python/explain_compare.py /tmp/explain` (add `--spark`, `--pg`) |
| Lab: a SQL-to-logical-plan frontend | `cargo run -p m04-frontend --example mini_frontend` and `cargo test -p m04-frontend --example mini_frontend` |
| From logical to physical plans | `cargo run --release -p m05-execution --example physical_plans`, then `python3 crates/m05-execution/python/physical_alternatives.py /tmp/m05 --pg --spark` |
| The iterator (Volcano) model | `cargo run -p m05-execution --example volcano` and `cargo test -p m05-execution --example volcano`, then `python3 crates/m05-execution/python/volcano_postgres.py /tmp/volcano` |
| The cost of tuple-at-a-time execution | `cargo run --release -p m05-execution --example tuple_cost`, then `python3 crates/m05-execution/python/tuple_cost_engines.py /tmp/tuple_cost.txt` |
| The materialization model | `cargo run --release -p m05-execution --example materialize`, then `python3 crates/m05-execution/python/materialization_numpy.py /tmp/numpy.txt`; MonetDB: see the header of `python/materialization_monetdb.py` |
| Vectorized execution | `cargo run --release -p m05-execution --example vectorized` |
| Choosing a batch size | `cargo run --release -p m05-execution --example batch_size` (run `physical_plans` first: it writes the Parquet file) |
| Query compilation with produce/consume | `cargo run --release -p m05-execution --example codegen` (needs a C compiler), then `python3 crates/m05-execution/python/codegen_spark.py /tmp/spark_codegen` |
| Vectorization vs compilation | `cargo run --release -p m05-execution --example vec_vs_compiled` |
| Pipelines and pipeline breakers | `cargo run --release -p m05-execution --example pipelines` |
| Push vs pull execution | `cargo run --release -p m05-execution --example push_pull` |
| Morsel-driven parallelism | `cargo run --release -p m05-execution --example morsels` |
| Exchange-based parallelism | `cargo run --release -p m05-execution --example exchange` |
| Async streams as an execution model | `cargo run --release -p m05-execution --example async_streams` |
| Early vs late materialization | `cargo run --release -p m05-execution --example late_materialization` |
| Operator fusion and specialization | `cargo run --release -p m05-execution --example fusion`, then `python3 crates/m05-execution/python/fusion_code_size.py target/release/examples/fusion` |
| Lab: a tiny vectorized engine in Rust | `cargo run --release -p m05-execution --example tiny_engine`; tests: `cargo test -p m05-execution --example tiny_engine` |
| Interpreting expression trees | `cargo run -p m06-expressions --example tree` and `python3 crates/m06-expressions/python/tree.py` |
| Vectorized expression kernels | `cargo run -p m06-expressions --example kernels` and `python3 crates/m06-expressions/python/kernels.py` |
| Null handling in kernels | `cargo run -p m06-expressions --example validity` and `python3 crates/m06-expressions/python/validity.py` |
| Conditional expressions: CASE, AND, OR | `cargo run -p m06-expressions --example branches` and `python3 crates/m06-expressions/python/branches.py` |
| Constant folding and simplification | `cargo run -p m06-expressions --example constants` and `python3 crates/m06-expressions/python/constants.py` |
| Common subexpression elimination | `cargo run -p m06-expressions --example reuse` and `python3 crates/m06-expressions/python/reuse.py` |
| Casts and type conversion | `cargo run -p m06-expressions --example casts` and `python3 crates/m06-expressions/python/casts.py` |
| String functions at speed | `cargo run -p m06-expressions --example strings` and `python3 crates/m06-expressions/python/strings.py` |
| Decimal arithmetic | `cargo run -p m06-expressions --example money` and `python3 crates/m06-expressions/python/money.py` |
| Date and timestamp arithmetic | `cargo run -p m06-expressions --example calendar_ops` and `python3 crates/m06-expressions/python/calendar_ops.py` |
| JIT-compiling expressions | `cargo run -p m06-expressions --example compilation` and `python3 crates/m06-expressions/python/compilation.py` |
| User-defined functions | `cargo run -p m06-expressions --example callbacks` and `python3 crates/m06-expressions/python/callbacks.py` |
| Reading a file end to end | `cargo run -p m07-scans --example scan_path` and `python3 crates/m07-scans/python/scan_path.py` |
| Projection pushdown | `cargo run -p m07-scans --example columns` and `python3 crates/m07-scans/python/columns.py` |
| Predicate pushdown | `cargo run -p m07-scans --example predicates` and `python3 crates/m07-scans/python/predicates.py` |
| Zone maps and min/max statistics | `cargo run -p m07-scans --example bounds` and `python3 crates/m07-scans/python/bounds.py` |
| Bloom filters for pruning | `cargo run -p m07-scans --example bloom` and `python3 crates/m07-scans/python/bloom.py` |
| Partition pruning | `cargo run -p m07-scans --example shops` and `python3 crates/m07-scans/python/shops.py` |
| Late materialization in scans | `cargo run -p m07-scans --example defer` and `python3 crates/m07-scans/python/defer.py` |
| Branchless filter evaluation | `cargo run -p m07-scans --example branches` and `python3 crates/m07-scans/python/branches.py` |
| Bitmaps and selection vectors in filters | `cargo run -p m07-scans --example masks` and `python3 crates/m07-scans/python/masks.py` |
| Async I/O and prefetching | `cargo run -p m07-scans --example ahead` and `python3 crates/m07-scans/python/ahead.py` |
| Coalescing range reads | `cargo run -p m07-scans --example ranges` and `python3 crates/m07-scans/python/ranges.py` |
| Caching metadata and data | `cargo run -p m07-scans --example reuse` and `python3 crates/m07-scans/python/reuse.py` |
| Limit pushdown and early termination | `cargo run -p m07-scans --example stop` and `python3 crates/m07-scans/python/stop.py` |
| Lab: a Parquet scanner with pruning | `cargo run -p m07-scans --example scanner` and `python3 crates/m07-scans/python/scanner.py` |
| Join types: inner, outer, semi, anti, mark | `cargo run -p m08-joins --example join_types`, then `python3 crates/m08-joins/python/join_types_engines.py` |
| Nested loop join | `cargo run --release -p m08-joins --example nested_loop`, then `python3 crates/m08-joins/python/nested_loop_engines.py` |
| Index nested loop join | `cargo run --release -p m08-joins --example index_join`, then `python3 crates/m08-joins/python/index_join_engines.py` |
| Sort-merge join | `cargo run --release -p m08-joins --example sort_merge`, then `python3 crates/m08-joins/python/sort_merge_engines.py` |
| Hash join: build and probe | `cargo run --release -p m08-joins --example hash_join`, then `python3 crates/m08-joins/python/hash_join_engines.py` |
| Hash tables for joins: chaining vs open addressing | `cargo run --release -p m08-joins --example hash_tables` |
| Hash functions for query engines | `cargo run --release -p m08-joins --example hash_functions`, then `python3 crates/m08-joins/python/hash_functions_engines.py` |
| Join hash table layout and cache behavior | `cargo run --release -p m08-joins --example cache_layout`, then `python3 crates/m08-joins/python/cache_layout_engines.py` |
| Vectorized hash join probing | `cargo run --release -p m08-joins --example vectorized_probe` |
| Outer, semi and anti joins in a hash join | `cargo run --release -p m08-joins --example hash_join_types` |
| Null-aware anti join | `cargo run --release -p m08-joins --example null_aware_anti`, then `python3 crates/m08-joins/python/null_aware_anti_engines.py` |
| Duplicate keys and skew in hash joins | `cargo run --release -p m08-joins --example skew`, then `python3 crates/m08-joins/python/skew_engines.py` |
| Grace hash join | `cargo run --release -p m08-joins --example grace`, then `python3 crates/m08-joins/python/grace_engines.py` |
| Hybrid hash join | `cargo run --release -p m08-joins --example hybrid`, then `python3 crates/m08-joins/python/hybrid_engines.py` |
| Radix-partitioned hash join | `cargo run --release -p m08-joins --example radix` |
| Spilling hash joins | `cargo run --release -p m08-joins --example spill`, then `python3 crates/m08-joins/python/spill_engines.py` |
| Join ordering basics | `cargo run --release -p m08-joins --example join_order`, then `python3 crates/m08-joins/python/join_order_engines.py` |
| Range, inequality and band joins | `cargo run --release -p m08-joins --example band`, then `python3 crates/m08-joins/python/band_engines.py` |
| As-of joins | `cargo run --release -p m08-joins --example asof`, then `python3 crates/m08-joins/python/asof_engines.py` |
| Worst-case optimal joins | `cargo run --release -p m08-joins --example wcoj`, then `python3 crates/m08-joins/python/wcoj_engines.py` |
| Decomposable and holistic aggregates | `cargo run -p m09-aggregation --example states` and `python3 crates/m09-aggregation/python/states.py` |
| Ungrouped aggregation | `cargo run -p m09-aggregation --example whole` and `python3 crates/m09-aggregation/python/whole.py` |
| Hash aggregation | `cargo run -p m09-aggregation --example hash_groups` and `python3 crates/m09-aggregation/python/hash_groups.py` |
| Sort-based aggregation | `cargo run -p m09-aggregation --example runs` and `python3 crates/m09-aggregation/python/runs.py` |
| Partial and final aggregation | `cargo run -p m09-aggregation --example phases` and `python3 crates/m09-aggregation/python/phases.py` |
| Vectorized aggregate updates | `cargo run -p m09-aggregation --example scatter` and `python3 crates/m09-aggregation/python/scatter.py` |
| Designing the aggregation hash table | `cargo run -p m09-aggregation --example layout` and `python3 crates/m09-aggregation/python/layout.py` |
| Low vs high cardinality grouping | `cargo run -p m09-aggregation --example domain` and `python3 crates/m09-aggregation/python/domain.py` |
| Spilling aggregation | `cargo run -p m09-aggregation --example overflow` and `python3 crates/m09-aggregation/python/overflow.py` |
| DISTINCT aggregates | `cargo run -p m09-aggregation --example receipts` and `python3 crates/m09-aggregation/python/receipts.py` |
| Approximate distinct counts with HyperLogLog | `cargo run -p m09-aggregation --example visitors` and `python3 crates/m09-aggregation/python/visitors.py` |
| Approximate quantiles | `cargo run -p m09-aggregation --example latency` and `python3 crates/m09-aggregation/python/latency.py` |
| GROUPING SETS, ROLLUP and CUBE | `cargo run -p m09-aggregation --example subtotals` and `python3 crates/m09-aggregation/python/subtotals.py` |
| Aggregation pushdown below joins | `cargo run -p m09-aggregation --example routes` and `python3 crates/m09-aggregation/python/routes.py` |
| Skipping partial aggregation adaptively | `cargo run -p m09-aggregation --example probe` and `python3 crates/m09-aggregation/python/probe.py` |
| Lab: a vectorized hash aggregate in Rust | `cargo run -p m09-aggregation --example vector` and `python3 crates/m09-aggregation/python/vector.py` and `cargo run --release -p m09-aggregation --example vector -- --bench` |
| Sorting in query engines | `cargo run -p m10-sorting-windows --example dispatch` and `python3 crates/m10-sorting-windows/python/dispatch.py` |
| Comparison sorts vs radix sort | `cargo run -p m10-sorting-windows --example digits` and `python3 crates/m10-sorting-windows/python/digits.py` and `cargo run --release -p m10-sorting-windows --example digits -- --bench` |
| Normalized keys and row formats for sorting | `cargo run -p m10-sorting-windows --example keys` and `python3 crates/m10-sorting-windows/python/keys.py` |
| External merge sort | `cargo run -p m10-sorting-windows --example spill` and `python3 crates/m10-sorting-windows/python/spill.py` |
| K-way merge with tournament trees | `cargo run -p m10-sorting-windows --example tournament` and `python3 crates/m10-sorting-windows/python/tournament.py` |
| Top-K with heaps | `cargo run -p m10-sorting-windows --example bids` and `python3 crates/m10-sorting-windows/python/bids.py` |
| Dynamic filters from top-K | `cargo run -p m10-sorting-windows --example frontier` and `python3 crates/m10-sorting-windows/python/frontier.py` |
| What an optimizer is for | `cargo run -p m12-logical-opt --example empty_input` and `python3 crates/m12-logical-opt/python/empty_input.py` |
| Rule-based rewriting | `cargo run -p m12-logical-opt --example one_rule` and `python3 crates/m12-logical-opt/python/one_rule.py` |
| Pushing predicates through joins | `cargo run -p m12-logical-opt --example join_filters` and `python3 crates/m12-logical-opt/python/join_filters.py` |
| Projection pruning | `cargo run -p m12-logical-opt --example columns` and `python3 crates/m12-logical-opt/python/columns.py` |
| Simplifying expressions in plans | `cargo run -p m12-logical-opt --example folding` and `python3 crates/m12-logical-opt/python/folding.py` |
| Simplifying outer joins | `cargo run -p m12-logical-opt --example outer` and `python3 crates/m12-logical-opt/python/outer.py` |
| Join elimination | `cargo run -p m12-logical-opt --example remove_join` and `python3 crates/m12-logical-opt/python/remove_join.py` |
| Unnesting subqueries in the optimizer | `cargo run -p m12-logical-opt --example membership` and `python3 crates/m12-logical-opt/python/membership.py` |
| CTEs: inline or materialize | `cargo run -p m12-logical-opt --example reuse` and `python3 crates/m12-logical-opt/python/reuse.py` |
| Inferring filters and transitive predicates | `cargo run -p m12-logical-opt --example infer` and `python3 crates/m12-logical-opt/python/infer.py` |
| Pushing down limits and top-K | `cargo run -p m12-logical-opt --example topk` and `python3 crates/m12-logical-opt/python/topk.py` |
| Eager aggregation | `cargo run -p m12-logical-opt --example eager` and `python3 crates/m12-logical-opt/python/eager.py` |
| Rule ordering and fixpoints | `cargo run -p m12-logical-opt --example passes` and `python3 crates/m12-logical-opt/python/passes.py` |
| Lab: writing optimizer rules in DataFusion | `cargo run -p m12-logical-opt --example self_filter` and `python3 crates/m12-logical-opt/python/self_filter.py` |
| Why table formats exist | `cargo run -p m18-table-formats --example gap` and `python3 crates/m18-table-formats/python/gap.py` |
| The Apache Iceberg metadata tree | `cargo run -p m18-table-formats --example tree` and `python3 crates/m18-table-formats/python/tree.py` |
| Snapshots and time travel | `cargo run -p m18-table-formats --example history` and `python3 crates/m18-table-formats/python/history.py` |
| Manifest-level pruning | `cargo run -p m18-table-formats --example prune` and `python3 crates/m18-table-formats/python/prune.py` |
| Hidden partitioning and partition evolution | `cargo run -p m18-table-formats --example partitions` and `python3 crates/m18-table-formats/python/partitions.py` |
| Schema evolution | `cargo run -p m18-table-formats --example schema` and `python3 crates/m18-table-formats/python/schema.py` |
| Row-level deletes: position and equality deletes | `cargo run -p m18-table-formats --example deletes` and `python3 crates/m18-table-formats/python/deletes.py` |
| Deletion vectors | `cargo run -p m18-table-formats --example vectors` and `python3 crates/m18-table-formats/python/vectors.py` |
| Copy-on-write vs merge-on-read | `cargo run -p m18-table-formats --example updates` and `python3 crates/m18-table-formats/python/updates.py` |
| Commits and optimistic concurrency | `cargo run -p m18-table-formats --example races` and `python3 crates/m18-table-formats/python/races.py` |
| Catalogs: REST, Polaris, Glue and Hive | `cargo run -p m18-table-formats --example catalogs` and `python3 crates/m18-table-formats/python/catalogs.py` |
| The Delta Lake transaction log | `cargo run -p m18-table-formats --example delta_log` and `python3 crates/m18-table-formats/python/delta_log.py` |
| Apache Hudi | `cargo run -p m18-table-formats --example hudi_merge` and `python3 crates/m18-table-formats/python/hudi_table.py` |
| Compaction and table maintenance | `cargo run -p m18-table-formats --example compact` and `python3 crates/m18-table-formats/python/compact.py` |
| Sorting, clustering and Z-order | `cargo run -p m18-table-formats --example layout` and `python3 crates/m18-table-formats/python/layout.py` |
| Reading Iceberg from a native engine | `python3 crates/m18-table-formats/python/native.py` (builds `iceberg-native`) |

The Module 02 examples measure the hardware, so run them one at a time on an otherwise idle machine; `storage` writes a 1 GiB file under `data/`. Timings depend on your machine. The articles say what hardware produced theirs; compare shapes and
ratios, not absolute numbers.

## Quick checks and exact evidence

`cargo test --locked -p m01-relational --no-default-features --lib` tests the pure relational/bag/logic
code without compiling DataFusion. `cargo test --locked -p labkit --no-default-features --lib` tests
RNG/timing without engine-backed data generation. The default feature set keeps all documented SQL
examples available. `cargo test --locked --workspace --lib --tests` includes version-pinned SQL regression
checks. Known 55.2.0 ALL bugs are explicit expectations; nullable numbered-copy workarounds must match
correct SQL bag results.

Generator version 2 validates scales before touching existing data, stages complete files before
replacement, and writes `data/generator.json`. Customers/orders scale; trips remains 200,000 rows.
Customer/order logical rows are unchanged from v1. The fare formula is now 2.50 + 1.80 per kilometer,
rounded to cents. See [benchmark evidence](../benchmarks/README.md) for capture instructions and the
historical-evidence boundary. Revenue examples verify exact scale-1 decimal totals outside timing.
