//! Module 05, "Execution models": the programs behind the module's articles.
//!
//! Everything lives in `examples/`, one program per article, each self-contained and run with
//! `cargo run --release -p m05-execution --example <name>`:
//!
//! | Article | Example |
//! | --- | --- |
//! | From logical to physical plans | `physical_plans` |
//! | The iterator (Volcano) model | `volcano` |
//! | The cost of tuple-at-a-time execution | `tuple_cost` |
//! | The materialization model | `materialize` |
//! | Vectorized execution | `vectorized` |
//! | Choosing a batch size | `batch_size` |
//! | Query compilation with produce/consume | `codegen` |
//! | Vectorization vs compilation | `vec_vs_compiled` |
//! | Pipelines and pipeline breakers | `pipelines` |
//! | Push vs pull execution | `push_pull` |
//! | Morsel-driven parallelism | `morsels` |
//! | Exchange-based parallelism | `exchange` |
//! | Async streams as an execution model | `async_streams` |
//! | Early vs late materialization | `late_materialization` |
//! | Operator fusion and specialization | `fusion` |
//! | Lab: a tiny vectorized engine in Rust | `tiny_engine` |
//!
//! Scripts that run the same experiments in other engines (PostgreSQL, Spark, MonetDB, NumPy) are in
//! `python/`. The library itself is empty.
