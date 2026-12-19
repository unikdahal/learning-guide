//! Article: "Sort-merge join" (programs from its "Worked example", "Costs" and "In real engines" sections).
//! 1. A traced merge join of two sorted inputs with duplicate keys on both sides and a NULL, checked against
//!    DataFusion 56's SortMergeJoinExec.
//! 2. 4,194,304 orders joined with 1,048,576 customers in plain Rust: a merge join of inputs that are already
//!    sorted, sort-then-merge of unsorted inputs (with the sort and merge timed separately), and a hash join.
//! 3. DataFusion 56 over Parquet: HashJoinExec against SortMergeJoinExec, on files in random order and on
//!    files sorted by the join key whose order is declared to DataFusion (so no SortExec is needed).
//!
//! Run: cargo run --release -p m08-joins --example sort_merge
//! M08_PLANS=1 also prints DataFusion's physical plans. DataFusion's planner only picks a sort-merge join
//! when prefer_hash_join is false and target_partitions > 1, so part 3 builds both join operators directly
//! to compare them on one partition, and prints the planner's own choices at the end.
use std::collections::HashMap;

/// A HashMap with foldhash, a fast hasher; std's default SipHash would make every hash join here slower.
type FastMap<K, V> = HashMap<K, V, foldhash::fast::RandomState>;
use std::fs::File;
use std::hint::black_box;
use std::sync::Arc;
use std::time::{Duration, Instant};

use datafusion::arrow::array::{ArrayRef, Int64Array, StringArray};
use datafusion::arrow::compute::SortOptions;
use datafusion::arrow::datatypes::{DataType, Field, Schema};
use datafusion::arrow::record_batch::RecordBatch;
use datafusion::common::NullEquality;
use datafusion::error::Result;
use datafusion::logical_expr::JoinType;
use datafusion::parquet::arrow::ArrowWriter;
use datafusion::parquet::file::properties::WriterProperties;
use datafusion::physical_expr::expressions::col as physical_col;
use datafusion::physical_expr::{LexOrdering, PhysicalSortExpr};
use datafusion::physical_plan::joins::{HashJoinExecBuilder, PartitionMode, SortMergeJoinExec};
use datafusion::physical_plan::sorts::sort::SortExec;
use datafusion::physical_plan::{ExecutionPlan, collect, displayable};
use datafusion::prelude::*;
use futures::StreamExt;
use labkit::timing::Summary;

/// splitmix64 of (i, k): a well-mixed 64-bit value for row i of stream k.
fn rand(i: u64, k: u64) -> u64 {
    let mut z = i
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(k.wrapping_mul(0xD1B5_4A32_D192_ED03));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn time<F: FnMut()>(runs: usize, mut f: F) -> Duration {
    let v: Vec<Duration> = (0..runs)
        .map(|_| {
            let t = Instant::now();
            f();
            t.elapsed()
        })
        .collect();
    Summary::of(&v).median
}

// ---------------------------------------------------------------- 1. a traced merge

/// Both inputs sorted by key, NULLs last. L is the streamed side, R the buffered side.
const L: [(&str, Option<i64>); 6] = [
    ("A", Some(1)),
    ("B", Some(2)),
    ("C", Some(2)),
    ("D", Some(4)),
    ("E", Some(5)),
    ("F", None),
];
const R: [(&str, Option<i64>); 6] = [
    ("V", Some(2)),
    ("W", Some(2)),
    ("X", Some(3)),
    ("Y", Some(5)),
    ("Z", Some(5)),
    ("N", None),
];

/// Inner merge join. The buffered side's rows with the current key are held as a group, so every streamed
/// row with that key can be joined with all of them without moving the buffered cursor back.
fn traced_merge() -> Vec<(String, String)> {
    let (mut i, mut j) = (0, 0);
    let mut group: Option<(i64, usize, usize)> = None; // key, first row, one past the last row
    let mut out = Vec::new();
    loop {
        let Some((lid, Some(lk))) = L.get(i).copied() else {
            match L.get(i) {
                None => println!("TRACE stop | L exhausted"),
                Some((lid, _)) => println!(
                    "TRACE stop | L row {lid} has a NULL key; NULLs sort last and match nothing"
                ),
            }
            break;
        };
        if let Some((gk, g0, g1)) = group {
            if gk == lk {
                let names: Vec<&str> = (g0..g1).map(|x| R[x].0).collect();
                println!(
                    "TRACE reuse | {lid} {lk} | group {} rows {}",
                    gk,
                    names.join(" ")
                );
                for (rid, _) in &R[g0..g1] {
                    println!("TRACE emit | {lid} {rid}");
                    out.push((lid.to_string(), rid.to_string()));
                }
                i += 1;
                continue;
            }
            println!("TRACE release | group {gk} | {lid} has key {lk}");
            group = None;
        }
        let Some((rid, Some(rk))) = R.get(j).copied() else {
            match R.get(j) {
                None => println!("TRACE stop | R exhausted"),
                Some((rid, _)) => {
                    println!("TRACE stop | R row {rid} has a NULL key; nothing after it can match")
                }
            }
            break;
        };
        if lk < rk {
            println!("TRACE compare | {lid} {lk} | {rid} {rk} | < | advance L");
            i += 1;
        } else if lk > rk {
            println!("TRACE compare | {lid} {lk} | {rid} {rk} | > | advance R");
            j += 1;
        } else {
            let mut end = j;
            while end < R.len() && R[end].1 == Some(lk) {
                end += 1;
            }
            let names: Vec<&str> = (j..end).map(|x| R[x].0).collect();
            println!(
                "TRACE compare | {lid} {lk} | {rid} {rk} | = | buffer group {}",
                names.join(" ")
            );
            group = Some((lk, j, end));
            j = end;
        }
    }
    out
}

async fn check_with_datafusion(expect: &[(String, String)]) -> Result<()> {
    let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
    for (name, rows) in [("l", &L), ("r", &R)] {
        let batch = RecordBatch::try_new(
            Arc::new(Schema::new(vec![
                Field::new("id", DataType::Utf8, false),
                Field::new("k", DataType::Int64, true),
            ])),
            vec![
                Arc::new(StringArray::from(
                    rows.iter().map(|r| r.0).collect::<Vec<_>>(),
                )) as ArrayRef,
                Arc::new(Int64Array::from(
                    rows.iter().map(|r| r.1).collect::<Vec<_>>(),
                )),
            ],
        )?;
        ctx.register_batch(name, batch)?;
    }
    let l = ctx
        .sql("SELECT id AS lid, k AS lk FROM l")
        .await?
        .create_physical_plan()
        .await?;
    let r = ctx
        .sql("SELECT id AS rid, k AS rk FROM r")
        .await?
        .create_physical_plan()
        .await?;
    let plan = sort_merge_plan(l, "lk", r, "rk")?;
    let mut got = Vec::new();
    for b in collect(plan, ctx.task_ctx()).await? {
        let a = b
            .column(0)
            .as_any()
            .downcast_ref::<StringArray>()
            .expect("lid");
        let c = b
            .column(2)
            .as_any()
            .downcast_ref::<StringArray>()
            .expect("rid");
        for x in 0..b.num_rows() {
            got.push((a.value(x).to_string(), c.value(x).to_string()));
        }
    }
    got.sort();
    let mut want = expect.to_vec();
    want.sort();
    assert_eq!(got, want);
    println!(
        "CHECK DataFusion 56 SortMergeJoinExec returns the same {} rows",
        got.len()
    );
    Ok(())
}

/// `input` sorted by `key` ascending, NULLs last: the input itself if it already declares that order,
/// otherwise a SortExec over it.
fn sorted_by(input: Arc<dyn ExecutionPlan>, key: &str) -> Result<Arc<dyn ExecutionPlan>> {
    let expr = PhysicalSortExpr::new(
        physical_col(key, &input.schema())?,
        SortOptions::new(false, false),
    );
    let already = input.properties().output_ordering().is_some_and(|o| {
        o.first().expr.to_string() == expr.expr.to_string() && o.first().options == expr.options
    });
    if already {
        return Ok(input);
    }
    let order = LexOrdering::new(vec![expr]).expect("one sort key");
    Ok(Arc::new(SortExec::new(order, input)))
}

/// An inner SortMergeJoinExec on `lkey = rkey`, sorting whichever input is not already sorted.
fn sort_merge_plan(
    left: Arc<dyn ExecutionPlan>,
    lkey: &str,
    right: Arc<dyn ExecutionPlan>,
    rkey: &str,
) -> Result<Arc<dyn ExecutionPlan>> {
    let on = vec![(
        physical_col(lkey, &left.schema())?,
        physical_col(rkey, &right.schema())?,
    )];
    Ok(Arc::new(SortMergeJoinExec::try_new(
        sorted_by(left, lkey)?,
        sorted_by(right, rkey)?,
        on,
        None,
        JoinType::Inner,
        vec![SortOptions::new(false, false)],
        NullEquality::NullEqualsNothing,
    )?))
}

/// An inner HashJoinExec that builds on `left` (collected into one hash table) and probes with `right`.
fn hash_plan(
    left: Arc<dyn ExecutionPlan>,
    lkey: &str,
    right: Arc<dyn ExecutionPlan>,
    rkey: &str,
) -> Result<Arc<dyn ExecutionPlan>> {
    let on = vec![(
        physical_col(lkey, &left.schema())?,
        physical_col(rkey, &right.schema())?,
    )];
    HashJoinExecBuilder::new(left, right, on, JoinType::Inner)
        .with_partition_mode(PartitionMode::CollectLeft)
        .build_exec()
}

// ---------------------------------------------------------------- 2. plain Rust at scale

const CUSTOMERS: usize = 1024 * 1024;
const ORDERS: usize = 4 * 1024 * 1024;

/// (key, payload) rows.
type Rows = Vec<(i64, i64)>;

/// Customers: id 0..CUSTOMERS, region 0..100. Orders: random customer_id, amount 0..1000. Unsorted copies are
/// shuffled; sorted copies are sorted by key.
fn data() -> (Rows, Rows, Rows, Rows) {
    let customers_sorted: Rows = (0..CUSTOMERS as i64)
        .map(|i| (i, (rand(i as u64, 1) % 100) as i64))
        .collect();
    let orders: Rows = (0..ORDERS as u64)
        .map(|i| {
            (
                (rand(i, 2) % CUSTOMERS as u64) as i64,
                (rand(i, 3) % 1000) as i64,
            )
        })
        .collect();
    let mut customers = customers_sorted.clone();
    // Fisher-Yates with the same generator, so the unsorted order is fixed.
    for x in (1..customers.len()).rev() {
        customers.swap(x, (rand(x as u64, 4) % (x as u64 + 1)) as usize);
    }
    let mut orders_sorted = orders.clone();
    orders_sorted.sort_unstable();
    (customers, orders, customers_sorted, orders_sorted)
}

/// Merge join of two inputs sorted by key. Customers' keys are unique here, but the loop handles runs of
/// equal keys on both sides.
#[inline(never)]
fn merge_join(c: &[(i64, i64)], o: &[(i64, i64)]) -> (u64, i64) {
    let (mut i, mut j) = (0, 0);
    let (mut n, mut sum) = (0u64, 0i64);
    while i < c.len() && j < o.len() {
        let (ck, ok) = (c[i].0, o[j].0);
        if ck < ok {
            i += 1;
        } else if ck > ok {
            j += 1;
        } else {
            let mut i2 = i;
            while i2 < c.len() && c[i2].0 == ck {
                i2 += 1;
            }
            let mut j2 = j;
            while j2 < o.len() && o[j2].0 == ck {
                j2 += 1;
            }
            for cr in &c[i..i2] {
                for or in &o[j..j2] {
                    n += 1;
                    sum += cr.1 * or.1;
                }
            }
            i = i2;
            j = j2;
        }
    }
    (n, sum)
}

#[inline(never)]
fn sort_rows(rows: &mut [(i64, i64)]) {
    rows.sort_unstable();
}

/// Hash join: build on customers, probe with orders.
#[inline(never)]
fn hash_join(c: &[(i64, i64)], o: &[(i64, i64)]) -> (u64, i64) {
    let mut table: FastMap<i64, i64> =
        FastMap::with_capacity_and_hasher(c.len(), Default::default());
    table.extend(c.iter().copied());
    let (mut n, mut sum) = (0u64, 0i64);
    for &(k, amount) in o {
        if let Some(&region) = table.get(&k) {
            n += 1;
            sum += region * amount;
        }
    }
    (n, sum)
}

fn plain_rust(runs: usize) -> (u64, i64) {
    let (customers, orders, customers_sorted, orders_sorted) = data();
    println!("\n== plain Rust: {ORDERS} orders JOIN {CUSTOMERS} customers ON customer_id = id");
    let mut r = [(0, 0); 4];
    let t_merge = time(runs, || {
        r[0] = black_box(merge_join(&customers_sorted, &orders_sorted))
    });
    // Sort copies of the unsorted inputs, then merge; time the two phases separately.
    let mut sort_c = Vec::new();
    let mut sort_o = Vec::new();
    let mut merge_after = Vec::new();
    for _ in 0..runs {
        let mut c = customers.clone();
        let mut o = orders.clone();
        let t = Instant::now();
        sort_rows(&mut c);
        sort_c.push(t.elapsed());
        let t = Instant::now();
        sort_rows(&mut o);
        sort_o.push(t.elapsed());
        let t = Instant::now();
        r[1] = black_box(merge_join(&c, &o));
        merge_after.push(t.elapsed());
    }
    let t_hash = time(runs, || r[2] = black_box(hash_join(&customers, &orders)));
    let t_hash_sorted = time(runs, || {
        r[3] = black_box(hash_join(&customers_sorted, &orders_sorted))
    });
    for x in &r[1..] {
        assert_eq!(*x, r[0]);
    }
    let ms = |d: Duration| d.as_secs_f64() * 1e3;
    let med = |v: &[Duration]| Summary::of(v).median;
    println!("RUST result | rows {} | sum {}", r[0].0, r[0].1);
    println!("RUST merge, inputs already sorted | {:.2} ms", ms(t_merge));
    println!(
        "RUST sort then merge | sort customers {:.2} ms | sort orders {:.2} ms | merge {:.2} ms",
        ms(med(&sort_c)),
        ms(med(&sort_o)),
        ms(med(&merge_after))
    );
    println!("RUST hash join, unsorted inputs | {:.2} ms", ms(t_hash));
    println!(
        "RUST hash join, sorted inputs | {:.2} ms",
        ms(t_hash_sorted)
    );
    r[0]
}

// ---------------------------------------------------------------- 3. DataFusion over Parquet

const DIR: &str = "/tmp/m08-sort-merge";

fn write(path: &str, names: [&str; 2], rows: &[(i64, i64)]) -> Result<()> {
    let schema = Arc::new(Schema::new(vec![
        Field::new(names[0], DataType::Int64, false),
        Field::new(names[1], DataType::Int64, false),
    ]));
    let props = WriterProperties::builder()
        .set_max_row_group_row_count(Some(64 * 1024))
        .build();
    let mut w = ArrowWriter::try_new(File::create(path)?, Arc::clone(&schema), Some(props))?;
    for chunk in rows.chunks(64 * 1024) {
        w.write(&RecordBatch::try_new(
            Arc::clone(&schema),
            vec![
                Arc::new(Int64Array::from_iter_values(chunk.iter().map(|r| r.0))) as ArrayRef,
                Arc::new(Int64Array::from_iter_values(chunk.iter().map(|r| r.1))),
            ],
        )?)?;
    }
    w.close()?;
    Ok(())
}

fn operators(plan: &Arc<dyn ExecutionPlan>, out: &mut Vec<String>) {
    out.push(plan.name().to_string());
    for c in plan.children() {
        operators(c, out);
    }
}

/// Run a join plan, folding its output into (rows, sum(region * amount)) batch by batch.
async fn run_join(plan: Arc<dyn ExecutionPlan>, ctx: &SessionContext) -> Result<(u64, i64)> {
    let schema = plan.schema();
    let (ri, ai) = (schema.index_of("region")?, schema.index_of("amount")?);
    let mut stream = plan.execute(0, ctx.task_ctx())?;
    let (mut n, mut sum) = (0u64, 0i64);
    while let Some(b) = stream.next().await {
        let b = b?;
        let r = b
            .column(ri)
            .as_any()
            .downcast_ref::<Int64Array>()
            .expect("region");
        let a = b
            .column(ai)
            .as_any()
            .downcast_ref::<Int64Array>()
            .expect("amount");
        n += b.num_rows() as u64;
        sum += r
            .values()
            .iter()
            .zip(a.values())
            .map(|(x, y)| x * y)
            .sum::<i64>();
    }
    Ok((n, sum))
}

async fn datafusion(expect: (u64, i64), runs: usize) -> Result<()> {
    std::fs::create_dir_all(DIR)?;
    if !std::path::Path::new(&format!("{DIR}/orders-sorted.parquet")).exists() {
        let (customers, orders, customers_sorted, orders_sorted) = data();
        write(
            &format!("{DIR}/customers-random.parquet"),
            ["id", "region"],
            &customers,
        )?;
        write(
            &format!("{DIR}/orders-random.parquet"),
            ["customer_id", "amount"],
            &orders,
        )?;
        write(
            &format!("{DIR}/customers-sorted.parquet"),
            ["id", "region"],
            &customers_sorted,
        )?;
        write(
            &format!("{DIR}/orders-sorted.parquet"),
            ["customer_id", "amount"],
            &orders_sorted,
        )?;
    }
    println!("\n== DataFusion 56 over Parquet, one partition, join operators built directly");
    for (files, declared) in [("random", false), ("sorted", true)] {
        let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
        for (table, key) in [("orders", "customer_id"), ("customers", "id")] {
            let mut opts = ParquetReadOptions::default();
            if declared {
                opts = opts.file_sort_order(vec![vec![col(key).sort(true, false)]]);
            }
            ctx.register_parquet(table, &format!("{DIR}/{table}-{files}.parquet"), opts)
                .await?;
        }
        for op in ["HashJoinExec", "SortMergeJoinExec"] {
            let mut times = Vec::new();
            let mut last = None;
            for _ in 0..runs {
                let c = ctx
                    .sql("SELECT id, region FROM customers")
                    .await?
                    .create_physical_plan()
                    .await?;
                let o = ctx
                    .sql("SELECT customer_id, amount FROM orders")
                    .await?
                    .create_physical_plan()
                    .await?;
                let plan = if op == "HashJoinExec" {
                    hash_plan(c, "id", o, "customer_id")?
                } else {
                    sort_merge_plan(c, "id", o, "customer_id")?
                };
                let t = Instant::now();
                let got = run_join(Arc::clone(&plan), &ctx).await?;
                times.push(t.elapsed());
                assert_eq!(got, expect, "{files} {op}");
                last = Some(plan);
            }
            let plan = last.expect("a run");
            let mut ops = Vec::new();
            operators(&plan, &mut ops);
            let sorts = ops.iter().filter(|o| *o == "SortExec").count();
            println!(
                "DATAFUSION files {files}{} | {op} | {:.1} ms | SortExec nodes {sorts}",
                if declared {
                    ", sort order declared"
                } else {
                    ""
                },
                Summary::of(&times).median.as_secs_f64() * 1e3
            );
            if std::env::var_os("M08_PLANS").is_some() {
                println!("{}", displayable(plan.as_ref()).indent(true));
            }
        }
    }
    // What the planner itself does: it only plans a SortMergeJoinExec when prefer_hash_join is false and
    // the join is repartitioned (target_partitions > 1).
    for (partitions, prefer_hash) in [(1, true), (1, false), (2, true), (2, false)] {
        let mut config = SessionConfig::new().with_target_partitions(partitions);
        config.options_mut().optimizer.prefer_hash_join = prefer_hash;
        let ctx = SessionContext::new_with_config(config);
        for table in ["orders", "customers"] {
            ctx.register_parquet(
                table,
                &format!("{DIR}/{table}-random.parquet"),
                ParquetReadOptions::default(),
            )
            .await?;
        }
        let plan = ctx
            .sql("SELECT count(*), sum(c.region * o.amount) FROM orders o JOIN customers c ON o.customer_id = c.id")
            .await?
            .create_physical_plan()
            .await?;
        let mut ops = Vec::new();
        operators(&plan, &mut ops);
        let join = ops
            .iter()
            .find(|o| o.contains("Join"))
            .cloned()
            .unwrap_or_default();
        println!(
            "CHOICE target_partitions {partitions} | prefer_hash_join {prefer_hash} | {join} | SortExec nodes {} | RepartitionExec nodes {}",
            ops.iter().filter(|o| *o == "SortExec").count(),
            ops.iter().filter(|o| *o == "RepartitionExec").count()
        );
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let out = traced_merge();
    check_with_datafusion(&out).await?;
    let expect = plain_rust(5);
    datafusion(expect, 5).await
}
