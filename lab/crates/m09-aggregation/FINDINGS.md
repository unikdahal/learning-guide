# Module 09 aggregation findings

Run these commands from `lab/`. The recorded outputs include versions and plans.

## 1. A partial aggregate can retain every non-NULL value

- Run `cargo run -p m09-aggregation --example states`. DataFusion 56.0.0 emits an exact median list including both eights in Uneven. A partition containing only NULLs emits an empty list, a standalone count of zero and two NULL fields for AVG.
- Run `python3 crates/m09-aggregation/python/states.py` with DuckDB 2.0.1 and Spark 4.3.0. Changing 3 to 90 in Separated leaves both local medians and counts unchanged, but moves the combined median from 6.5 to 10.5. All three engines agree.
- DuckDB displays division above an aggregate with no separate AVG. Spark displays a partial percentile. These are differences in representation. No wrong result observed. Tracker not checked.
- [DataFusion states](recordings/states-56.txt) · [Other engines](recordings/states-other.txt)
