# Module 10 sorting and window findings

Run the commands from `lab/`. Both the complete plans and the recorded results are linked below.

## 1. Sorting in query engines

Run `cargo run -p m10-sorting-windows --example dispatch` and `python3 crates/m10-sorting-windows/python/dispatch.py`.
[DataFusion 56.0.0](recordings/dispatch-56.txt) and [DuckDB 2.0.1 and Spark 4.3.0](recordings/dispatch-other.txt)
apply three different default NULL policies. The explicit queue agrees across all three.
Filtering to priority 2 removes priority from the DataFusion physical ordering even though
its optimized logical plan retains it. Spark retains it in the physical plan in this run.
No suspected bug, tracker check or upstream report.

## 2. Comparison sorts vs radix sort

Run `cargo run -p m10-sorting-windows --example digits` for the [byte trace](recordings/digits-56.txt),
`cargo run --release -p m10-sorting-windows --example digits -- --bench` for the [medians](recordings/digits-bench.txt)
and `python3 crates/m10-sorting-windows/python/digits.py` for [Spark 4.3.0](recordings/digits-other.txt).
The recorded release run used a temporary manifest importing the same common/digits.rs and calling bench()
directly to fit the disk budget. Rust 1.97.0, AMD EPYC 9V74 VM. One equal neighbor breaks
the strictly decreasing run recognized by Rust's sort_unstable. Both algorithms agree on every key.
Spark's plan does not prove which kernel ran. No suspected bug, tracker check or report.

## 3. Normalized keys and row formats for sorting

From lab/ run `cargo run -p m10-sorting-windows --example keys` and
`python3 crates/m10-sorting-windows/python/keys.py`.
[Arrow Rust 60.2.0 and DataFusion 56.0.0](recordings/keys-56.txt)
and [DuckDB 2.0.1](recordings/keys-other.txt) agree on all nine IDs in
each case. Compare IDs 4 and 1 at the eight-byte boundary. Different end
markers preserve the same order. Expected format difference. No tracker search.

## 4. External merge sort

From lab/ run `cargo run -p m10-sorting-windows --example spill` and
`python3 crates/m10-sorting-windows/python/spill.py`. [DataFusion 56.0.0](recordings/spill-56.txt)
spills the final buffered rows too. Increasing the merge reserve from 2 to 4 MiB
in the same 8 MiB pool increased files from 6 to 8. [DuckDB 2.0.1](recordings/spill-other.txt)
and [repeat](recordings/spill-repeat.txt) both failed to pin a 256.0 KiB block
at 8 MiB on one thread. Reproduce with the script's 8 MiB case, sorting
1,048,576 generated rows by slot. Both 16 MiB executions completed with different
peaks. Spilling still needs working memory. No indication of wrong rows or an
engine defect, no tracker search.

## 5. K-way merge with tournament trees

Run `cargo run -p m10-sorting-windows --example tournament` from lab/.
[DataFusion 56.0.0](recordings/tournament-56.txt), Ties case. Give four
partitions 3, 2, 2 and 1 copies of tick 2 respectively and order by tick.
A literal rotation would visit all four before repeating. Actual lanes
0,2,0,2,0,1,3,1. In sorts/merge.rs only the final match invokes handle_tie.
The earlier matches prefer lower partition numbers. This limits fairness
across inputs but respects SQL. No claim about starvation on unbounded
data. No tracker search. [DuckDB 2.0.1](recordings/tournament-other.txt)
returned lane order on this grouped input with one thread. Reproduce with
`python3 crates/m10-sorting-windows/python/tournament.py`.

## 6. Top-K with heaps

From lab/ run `cargo run -p m10-sorting-windows --example bids` and
`python3 crates/m10-sorting-windows/python/bids.py`. Ordering eight bids by
amount DESC, id ASC with LIMIT 5000 versus 5001 switches [DuckDB 2.0.1](recordings/bids-other.txt)
from Top N to a separate Limit and Order By. [DataFusion 56.0.0](recordings/bids-56.txt)
keeps TopK. The rows agree. Expected optimizer heuristic, no tracker search.

## 7. Dynamic filters from top-K

Run `cargo run -p m10-sorting-windows --example frontier` and
`python3 crates/m10-sorting-windows/python/frontier.py` from lab/.
[DataFusion 56.0.0](recordings/frontier-56.txt) skipped 31 of 32 groups even
with the winners physically last. [DuckDB 2.0.1](recordings/frontier-other.txt)
reported all rows scanned in Late. In Early its one-thread profile reports
4 groups scanned alongside 8192 rows scanned, although each group contains
8192 rows. The same counters appeared on repeat. ScheduleIO accounts for
groups when registering reads. Do not infer that four complete groups were
decoded. Setting read_ahead_depth=0 changed 4 to 1 while rows and bytes stayed fixed. Correct answers, no tracker search.
