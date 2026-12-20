# Module 09 aggregation findings

Run these commands from `lab/`. The recorded outputs include versions and plans.

## 1. A partial aggregate can retain every non-NULL value

- Run `cargo run -p m09-aggregation --example states`. DataFusion 56.0.0 emits an exact median list including both eights in Uneven. A partition containing only NULLs emits an empty list, a standalone count of zero and two NULL fields for AVG.
- Run `python3 crates/m09-aggregation/python/states.py` with DuckDB 2.0.1 and Spark 4.3.0. Changing 3 to 90 in Separated leaves both local medians and counts unchanged, but moves the combined median from 6.5 to 10.5. All three engines agree.
- DuckDB displays division above an aggregate with no separate AVG. Spark displays a partial percentile. These are differences in representation. No wrong result observed. Tracker not checked.
- [DataFusion states](recordings/states-56.txt) · [Other engines](recordings/states-other.txt)

## 2. Three partial rows from no qualifying sales

- Run `cargo run -p m09-aggregation --example whole` and `python3 crates/m09-aggregation/python/whole.py`. DataFusion 56.0.0 produces three partial rows and one final row after an empty filter. Spark 4.3.0 shows an empty local relation. DuckDB 2.0.1 retains a filter over the values. All return (0, 0, NULL).
- The Rust trace executes each operator subtree separately. To reproduce a harness mistake, omit `reset_plan_states` around `node.clone()` in a scratch copy. The grouped case then tries to consume an already used repartition channel. DataFusion 56.0.0 panicked with `partition not used yet`. Resetting before reuse completes successfully. This is a plan lifecycle constraint, not evidence of a wrong SQL result. Tracker not checked.
- [Batch traces](recordings/whole-56.txt) · [Companion plans](recordings/whole-other.txt) · [Repartition channels](https://github.com/apache/datafusion/blob/56.0.0/datafusion/physical-plan/src/repartition/mod.rs)

## 3. A group can survive without a single qualifying amount

- Run `cargo run -p m09-aggregation --example hash_groups`. The example calls DataFusion 56.0.0 GroupValues separately and checks the states by key against SQL. Reversing two batches changes ID 0 from shop 9 to shop 2. Both sorted results agree.
- Shop 7 has only a NULL amount. Filtering SUM to positive prices retains that shop with one transaction and a NULL sum. Putting the test in WHERE removes it. DuckDB 2.0.1 uses Perfect Hash Group By for the original. Spark 4.3.0 exchanges by key. Both agree with DataFusion.
- Run `python3 crates/m09-aggregation/python/hash_groups.py`. [IDs and results](recordings/hash_groups-56.txt) · [Other engines](recordings/hash_groups-other.txt). No wrong result observed. Tracker not checked.

## 4. A false ordering declaration splits two groups

- Run `cargo run -p m09-aggregation --example runs`. DataFusion 56.0.0 returns five rows in Control and Prefix. Invalid advertises (shop, day) order even though the first shop has days 1, 2, 1, 2. The same input then produces seven rows. Both days appear twice. The [provider documentation](https://github.com/apache/datafusion/blob/56.0.0/datafusion/catalog/src/memory/table.rs) warns about incorrect results on this contract violation. This is a negative control. No bug inferred or tracker checked.
- Run `python3 crates/m09-aggregation/python/runs.py`. On an ordered subquery DuckDB 2.0.1 retains the inner sort and Spark 4.3.0 removes it. Both still use hash aggregation and return the same five correct rows.
- [Ordering and batches](recordings/runs-56.txt) · [Companion plans](recordings/runs-other.txt)

## 5. Twelve rows, four keys and three possible partial row counts

- Run `cargo run -p m09-aggregation --example phases`. Local and Split both use four source partitions. DataFusion 56.0.0 emits four and eight partial rows. Spread uses three partitions and produces twelve partials. Even an all-NULL group carries its key. The four final means agree in every case.
- Run `python3 crates/m09-aggregation/python/phases.py` for Spark 4.3.0 and DuckDB 2.0.1. Spark exposes sum then count in its partial output. DataFusion emits count then sum. No correctness discrepancy. Tracker not checked.
- [Per-partition states](recordings/phases-56.txt) · [Companion plans](recordings/phases-other.txt)

## 6. A selected NULL and a rejected amount take different paths

- Run `cargo run -p m09-aggregation --example scatter`. Two DataFusion 56.0.0 grouped SUM accumulators agree using a Boolean mask or compacted inputs. Mixed retains group IDs [2, 1] with amounts [NULL, 4] in the second batch. Cancel yields a valid zero only for shop 1.
- Run `python3 crates/m09-aggregation/python/scatter.py`. DuckDB 2.0.1 and Spark 4.3.0 agree on every result. The SQL plans alone do not identify the arrays consumed by a particular kernel. No discrepancy observed. Tracker not checked.
- [Updates](recordings/scatter-56.txt) · [Companion plans](recordings/scatter-other.txt)

## 7. Eight groups and a growing byte counter

- Run `cargo run -p m09-aggregation --example layout`. In Repeat, DataFusion 56.0.0 GroupValues reports 16952 bytes after eight rows and 20984 bytes after 1024. The group count remains eight. Capped feeds the same rows in slices of at most eight and ends at 16952 bytes. The difference matches the extra 504 u64 hashes in the [batch hash buffer](https://github.com/apache/datafusion/blob/56.0.0/datafusion/physical-expr-common/src/binary_map.rs). This is component accounting, not process memory.
- Run `python3 crates/m09-aggregation/python/layout.py`. DuckDB 2.0.1 uses Perfect Hash Group By for the integers and Hash Group By for the text. The totals agree. Tracker not checked.
- [Allocation checkpoints](recordings/layout-56.txt) · [DuckDB plans](recordings/layout-other.txt)

## 8. Low vs high cardinality grouping

Run `cargo run -p m09-aggregation --example domain` and `python3 crates/m09-aggregation/python/domain.py` from lab/.
In [DuckDB 2.0.1](recordings/domain-other.txt), changing the eighth desk from 4093 to 4094
switches Perfect Hash Group By to Hash Group By. Both tables have 512 tickets per desk.
The planner counts bits in max minus min plus two, so 4096 requires 13 bits against a threshold of 12.
[DataFusion 56.0.0](recordings/domain-56.txt) reports the same 5496 bytes for both key stores.
This is a planner boundary, with no result discrepancy. No tracker search or upstream report.

## 9. Spilling aggregation

Run `cargo run -p m09-aggregation --example overflow` and `python3 crates/m09-aggregation/python/overflow.py` from lab/.
With an 8 MiB pool, [DataFusion 56.0.0](recordings/overflow-56.txt) spilled half as many
state rows after pairing ledger entries. [DuckDB 2.0.1](recordings/overflow-other.txt)
reported a nonzero temporary directory peak for Split at 16 MiB and zero for Pairs.
The exact DuckDB peak varied between runs. These counters have different scopes.
All balance summaries agree. No suspected bug, tracker search or upstream report.

## 10. DISTINCT aggregates

From lab/, run `cargo run -p m09-aggregation --example receipts` and `python3 crates/m09-aggregation/python/receipts.py`.
[DataFusion 56.0.0](recordings/receipts-56.txt) changes from one grouped aggregate to two when
the mixed query casts buyer IDs to DOUBLE. The rule checks grouped accumulator support by type.
[DuckDB 2.0.1 and Spark 4.3.0](recordings/receipts-other.txt) agree on all seven results.
Count star and Triples are intentionally wrong SQL rewrites, not engine bugs. No tracker search or report.

## 11. Approximate distinct counts with HyperLogLog

Run `cargo run -p m09-aggregation --example visitors` and `python3 crates/m09-aggregation/python/visitors.py` from lab/.
[DataFusion 56.0.0](recordings/visitors-56.txt) returned exactly the same dense registers
for a combined pass and a register-wise maximum. The estimate can still differ from the true count.
[Spark 4.3.0](recordings/visitors-other.txt) with relativeSD 0.02 missed by more than the
default on Replay and Overlap. Precision controls statistical spread, not the ordering of
individual errors. DuckDB 2.0.1 estimates also differ. No suspected defect or tracker search.

## 12. Approximate quantiles

Run `cargo run -p m09-aggregation --example latency` and `python3 crates/m09-aggregation/python/latency.py` from lab/.
With 9900 observations of 10 ms and 101 of 1010 ms, [DataFusion 56.0.0](recordings/latency-56.txt)
returned 294.76744186046255 ms for p99 at setting 100, changing to 309.8333333333297 ms
with two partitions. The sorted reference is 1010 ms. [DuckDB 2.0.1](recordings/latency-other.txt)
also interpolated into the gap. Apache DataSketches 5.2.0 KLL selected both endpoints
across trials on the neighboring Below input. These are approximation effects.
No suspected bug or tracker search.

## 13. GROUPING SETS, ROLLUP and CUBE

Possible Spark 4.3.0 correctness issue. Run `python3 crates/m09-aggregation/python/subtotals.py`
and `cargo run -p m09-aggregation --example subtotals` from lab/.

```sql
SELECT count(*) AS n FROM (SELECT 1 AS k) t WHERE false GROUP BY ROLLUP(k)
```

[Spark's documented expansion](https://spark.apache.org/docs/4.3.0/sql-ref-syntax-qry-select-groupby.html)
includes the global aggregate, so expect one row with n = 0. [Spark local mode](recordings/subtotals-other.txt)
returned no rows and optimized to an empty LocalRelation. An explicit UNION ALL of
the keyed and global counts returned one zero. DuckDB 2.0.1 and
[DataFusion 56.0.0](recordings/subtotals-56.txt) returned one zero for both forms.
Also reproduced with the filtered sales table. Root cause unconfirmed. No tracker check or issue filed.

## 14. Aggregation pushdown below joins

From lab/ run `cargo run -p m09-aggregation --example routes` and `python3 crates/m09-aggregation/python/routes.py`.
[DataFusion 56.0.0](recordings/routes-56.txt) preserves duplicate matches when grouping parcels first.
The left join requires different defaults for COUNT(*) and COUNT(kg). Lost is an intentionally wrong rewrite.
[DuckDB 2.0.1 and Spark 4.3.0](recordings/routes-other.txt) agree. In a separate DuckDB test,
adding the route ID to the final grouping enables automatic partial aggregation below the join.
No suspected bug or tracker search.

## 15. Skipping partial aggregation adaptively

Run `cargo run -p m09-aggregation --example probe` and `python3 crates/m09-aggregation/python/probe.py` from lab/.
[DataFusion 56.0.0](recordings/probe-56.txt) emitted 80 vs 20 partial rows after reversing batch order
with a ten-row minimum. [Spark 4.3.0](recordings/probe-other.txt) local[2], adaptive execution off,
two shuffle partitions, two identical input partitions of sensor IDs 0 through 9 followed by 30 zeros.
Compare `SELECT sensor, count(*) FROM events GROUP BY sensor` with and without `ORDER BY sensor`.
Expected ten result rows, got ten in both. Final HashAggregate numOutputRows changed from 10 to 20.
Range partition sampling is a possible source of extra executions, not verified as the cause.
Metric observation only. No tracker check or report.

## 16. Lab: a vectorized hash aggregate in Rust

Run `cargo run -p m09-aggregation --example vector`, `cargo test -p m09-aggregation --example vector`
and `python3 crates/m09-aggregation/python/vector.py` from lab/. The custom kernel,
[DataFusion 56.0.0](recordings/vector-56.txt) and [DuckDB 2.0.1](recordings/vector-other.txt)
agree on all five cases. No suspected bug or tracker search.

Run `cargo run --release -p m09-aggregation --example vector -- --bench` for the
[measurement loop](examples/common/vector_kernel.rs). To fit the workspace disk budget,
the [recorded run](recordings/vector-bench.txt) used a temporary release binary with
arrow-array 60.2.0 importing that same source file and calling bench() directly.
Rust 1.97.0, AMD EPYC 9V74 VM, one thread. Times vary. Input creation, reference checks,
sorting and destruction of the returned table are outside the timed interval.
