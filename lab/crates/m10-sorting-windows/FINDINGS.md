# Module 10 sorting and window findings

Run the commands from `lab/`. Both the complete plans and the recorded results are linked below.

## 1. Sorting in query engines

Run `cargo run -p m10-sorting-windows --example dispatch` and `python3 crates/m10-sorting-windows/python/dispatch.py`.
[DataFusion 56.0.0](recordings/dispatch-56.txt) and [DuckDB 2.0.1 and Spark 4.3.0](recordings/dispatch-other.txt)
apply three different default NULL policies. The explicit queue agrees across all three.
Filtering to priority 2 removes priority from the DataFusion physical ordering even though
its optimized logical plan retains it. Spark retains it in the physical plan in this run.
No suspected bug, tracker check or upstream report.
