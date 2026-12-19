//! Article: "Index nested loop join" (programs from its "Worked example", "Costs" and "In real engines" sections).
//! 1. A traced index nested loop join: five requests probe a sorted index on orders(customer_id) with a
//!    residual condition, as a LEFT JOIN, checked against DataFusion 56.
//! 2. The crossover: M outer keys against 4,194,304 orders, as an index nested loop (outer keys in random
//!    and in sorted order) and as a hash join that builds on the outer keys and scans the orders.
//! 3. The analytical engine's version of an index: DataFusion 56 joins the same M keys with the orders in a
//!    Parquet file, with and without the dynamic filter a hash join pushes into the scan, on a file sorted by
//!    customer_id and on one in random order.
//!
//! Run: cargo run --release -p m08-joins --example index_join
//! M08_METRICS=1 prints every Parquet scan metric for M = 10; M08_PLANS=1 prints each plan.
use std::collections::HashMap;

/// A HashMap with foldhash, a fast hasher; std's default SipHash would make every hash join here slower.
type FastMap<K, V> = HashMap<K, V, foldhash::fast::RandomState>;
use std::fs::File;
use std::hint::black_box;
use std::sync::Arc;
use std::time::{Duration, Instant};

use datafusion::arrow::array::{ArrayRef, Int64Array, StringArray};
use datafusion::arrow::datatypes::{DataType, Field, Schema};
use datafusion::arrow::record_batch::RecordBatch;
use datafusion::datasource::MemTable;
use datafusion::error::Result;
use datafusion::parquet::arrow::ArrowWriter;
use datafusion::parquet::file::properties::WriterProperties;
use datafusion::physical_plan::{ExecutionPlan, collect, displayable};
use datafusion::prelude::*;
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

// ---------------------------------------------------------------- 1. a traced lookup join

const REQUESTS: [(&str, Option<i64>); 5] = [
    ("O1", Some(20)),
    ("O2", Some(10)),
    ("O3", Some(30)),
    ("O4", None),
    ("O5", Some(40)),
];
const ORDERS: [(&str, Option<i64>, i64); 5] = [
    ("I1", Some(10), 90),
    ("I2", Some(20), 40),
    ("I3", Some(20), 70),
    ("I4", Some(40), 20),
    ("I5", None, 80),
];
const MIN_AMOUNT: i64 = 50;

/// `SELECT r.rid, o.oid FROM requests r LEFT JOIN orders o ON r.customer_id = o.customer_id AND o.amount >= 50`
/// as an index nested loop. The index holds (key, row) for every order with a non-NULL key, sorted by key.
fn traced_join() -> Vec<(String, String)> {
    let mut index: Vec<(i64, usize)> = ORDERS
        .iter()
        .enumerate()
        .filter_map(|(row, o)| o.1.map(|k| (k, row)))
        .collect();
    index.sort_unstable();
    let entries: Vec<String> = index
        .iter()
        .map(|(k, row)| format!("{k}:{}", ORDERS[*row].0))
        .collect();
    println!("INDEX {}", entries.join(" "));
    let mut out = Vec::new();
    for (rid, key) in REQUESTS {
        let Some(key) = key else {
            println!("TRACE {rid} | skip | NULL key: no probe, NULL = anything is never TRUE");
            println!("TRACE {rid} | pad | {rid} NULL");
            out.push((rid.to_string(), "NULL".to_string()));
            continue;
        };
        // Binary search for the first entry with entry.key >= key, printing each step.
        let (mut lo, mut hi) = (0, index.len());
        while lo < hi {
            let mid = (lo + hi) / 2;
            let go_right = index[mid].0 < key;
            println!(
                "TRACE {rid} | seek | lo {lo} hi {hi} mid {mid} key {} {} {key}",
                index[mid].0,
                if go_right { "<" } else { ">=" }
            );
            if go_right {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        let mut matched = false;
        let mut slot = lo;
        loop {
            if slot == index.len() {
                println!("TRACE {rid} | end | slot {slot} end of index");
                break;
            }
            let (k, row) = index[slot];
            if k != key {
                println!("TRACE {rid} | end | slot {slot} key {k} != {key}");
                break;
            }
            let (oid, _, amount) = ORDERS[row];
            let pass = amount >= MIN_AMOUNT;
            println!(
                "TRACE {rid} | fetch | slot {slot} {oid} amount {amount} {}",
                if pass { "pass" } else { "reject" }
            );
            if pass {
                matched = true;
                println!("TRACE {rid} | emit | {rid} {oid}");
                out.push((rid.to_string(), oid.to_string()));
            }
            slot += 1;
        }
        if !matched {
            println!("TRACE {rid} | pad | {rid} NULL");
            out.push((rid.to_string(), "NULL".to_string()));
        }
    }
    out
}

async fn check_with_datafusion(expect: &[(String, String)]) -> Result<()> {
    let ctx = SessionContext::new();
    let r = RecordBatch::try_new(
        Arc::new(Schema::new(vec![
            Field::new("rid", DataType::Utf8, false),
            Field::new("customer_id", DataType::Int64, true),
        ])),
        vec![
            Arc::new(StringArray::from(
                REQUESTS.iter().map(|r| r.0).collect::<Vec<_>>(),
            )) as ArrayRef,
            Arc::new(Int64Array::from(
                REQUESTS.iter().map(|r| r.1).collect::<Vec<_>>(),
            )),
        ],
    )?;
    let o = RecordBatch::try_new(
        Arc::new(Schema::new(vec![
            Field::new("oid", DataType::Utf8, false),
            Field::new("customer_id", DataType::Int64, true),
            Field::new("amount", DataType::Int64, false),
        ])),
        vec![
            Arc::new(StringArray::from(
                ORDERS.iter().map(|o| o.0).collect::<Vec<_>>(),
            )) as ArrayRef,
            Arc::new(Int64Array::from(
                ORDERS.iter().map(|o| o.1).collect::<Vec<_>>(),
            )),
            Arc::new(Int64Array::from(
                ORDERS.iter().map(|o| o.2).collect::<Vec<_>>(),
            )),
        ],
    )?;
    ctx.register_batch("requests", r)?;
    ctx.register_batch("orders", o)?;
    let sql = format!(
        "SELECT r.rid, coalesce(o.oid, 'NULL') FROM requests r LEFT JOIN orders o \
         ON r.customer_id = o.customer_id AND o.amount >= {MIN_AMOUNT}"
    );
    let df = ctx.sql(&sql).await?;
    let mut got = Vec::new();
    for b in df.collect().await? {
        let a = b
            .column(0)
            .as_any()
            .downcast_ref::<StringArray>()
            .expect("rid");
        let c = b
            .column(1)
            .as_any()
            .downcast_ref::<StringArray>()
            .expect("oid");
        for i in 0..b.num_rows() {
            got.push((a.value(i).to_string(), c.value(i).to_string()));
        }
    }
    got.sort();
    let mut want = expect.to_vec();
    want.sort();
    assert_eq!(got, want, "DataFusion disagrees with the traced join");
    println!("CHECK DataFusion 56 returns the same {} rows", got.len());
    Ok(())
}

// ---------------------------------------------------------------- 2. the crossover, in plain Rust

const N: usize = 4 * 1024 * 1024; // orders
const CUSTOMERS: u64 = 1024 * 1024; // customer ids are 0..CUSTOMERS, about 4 orders each

struct Orders {
    customer: Vec<i64>,
    amount: Vec<i64>,
    /// The index on customer: (customer, row), sorted. Built once, before any join runs.
    index: Vec<(i64, u32)>,
}

fn orders() -> Orders {
    let customer: Vec<i64> = (0..N as u64)
        .map(|i| (rand(i, 3) % CUSTOMERS) as i64)
        .collect();
    let amount: Vec<i64> = (0..N as u64).map(|i| (rand(i, 5) % 1000) as i64).collect();
    let mut index: Vec<(i64, u32)> = customer
        .iter()
        .enumerate()
        .map(|(row, &c)| (c, row as u32))
        .collect();
    index.sort_unstable();
    Orders {
        customer,
        amount,
        index,
    }
}

/// Index nested loop: for each outer key, binary-search the index, walk the equal keys, fetch each amount.
#[inline(never)]
fn index_join(o: &Orders, keys: &[i64]) -> (u64, i64) {
    let (mut n, mut sum) = (0, 0);
    for &k in keys {
        let mut slot = o.index.partition_point(|e| e.0 < k);
        while slot < o.index.len() && o.index[slot].0 == k {
            n += 1;
            sum += o.amount[o.index[slot].1 as usize];
            slot += 1;
        }
    }
    (n, sum)
}

/// The same, after sorting the outer keys so that successive probes touch nearby index entries and rows.
#[inline(never)]
fn index_join_sorted(o: &Orders, keys: &[i64]) -> (u64, i64) {
    let mut k = keys.to_vec();
    k.sort_unstable();
    index_join(o, &k)
}

/// Hash join: build a table of the outer keys (with their multiplicity), then scan every order once.
#[inline(never)]
fn hash_join(o: &Orders, keys: &[i64]) -> (u64, i64) {
    let mut table: FastMap<i64, u64> =
        FastMap::with_capacity_and_hasher(keys.len(), Default::default());
    for &k in keys {
        *table.entry(k).or_default() += 1;
    }
    let (mut n, mut sum) = (0, 0);
    for (c, a) in o.customer.iter().zip(&o.amount) {
        if let Some(&m) = table.get(c) {
            n += m;
            sum += a * m as i64;
        }
    }
    (n, sum)
}

fn outer_keys(m: usize) -> Vec<i64> {
    (0..m as u64)
        .map(|i| (rand(i, 7) % CUSTOMERS) as i64)
        .collect()
}

fn crossover(o: &Orders) {
    println!(
        "\n== crossover: M outer keys against {N} orders ({CUSTOMERS} customers), index on orders(customer) already built"
    );
    for m in [1usize, 10, 100, 1_000, 10_000, 100_000, 1_000_000] {
        let keys = outer_keys(m);
        let runs = if m <= 10_000 { 15 } else { 5 };
        let mut r = [(0, 0); 3];
        let t_idx = time(runs, || r[0] = black_box(index_join(o, &keys)));
        let t_sorted = time(runs, || r[1] = black_box(index_join_sorted(o, &keys)));
        let t_hash = time(runs, || r[2] = black_box(hash_join(o, &keys)));
        assert_eq!(r[0], r[1]);
        assert_eq!(r[0], r[2]);
        println!(
            "CROSS m {m} | matches {} | index {:.4} ms | index, sorted probes {:.4} ms | hash join {:.4} ms",
            r[0].0,
            t_idx.as_secs_f64() * 1e3,
            t_sorted.as_secs_f64() * 1e3,
            t_hash.as_secs_f64() * 1e3
        );
    }
}

// ---------------------------------------------------------------- 3. DataFusion over Parquet

const DIR: &str = "/tmp/m08-index-join";
const ROW_GROUP: usize = 64 * 1024;

fn write_parquet(o: &Orders, sorted: bool, path: &str) -> Result<()> {
    let rows: Vec<u32> = if sorted {
        o.index.iter().map(|e| e.1).collect()
    } else {
        (0..N as u32).collect()
    };
    let customer: Vec<i64> = rows.iter().map(|&r| o.customer[r as usize]).collect();
    let amount: Vec<i64> = rows.iter().map(|&r| o.amount[r as usize]).collect();
    let schema = Arc::new(Schema::new(vec![
        Field::new("customer_id", DataType::Int64, false),
        Field::new("amount", DataType::Int64, false),
    ]));
    let props = WriterProperties::builder()
        .set_max_row_group_row_count(Some(ROW_GROUP))
        .build();
    let mut w = ArrowWriter::try_new(File::create(path)?, Arc::clone(&schema), Some(props))?;
    for start in (0..N).step_by(ROW_GROUP) {
        let end = (start + ROW_GROUP).min(N);
        w.write(&RecordBatch::try_new(
            Arc::clone(&schema),
            vec![
                Arc::new(Int64Array::from(customer[start..end].to_vec())) as ArrayRef,
                Arc::new(Int64Array::from(amount[start..end].to_vec())),
            ],
        )?)?;
    }
    w.close()?;
    Ok(())
}

/// The Parquet scan's metrics, summed over files and partitions, by name. Pruning metrics print as
/// "<total> total → <matched> matched"; this returns (total, matched) for those and (value, value) for counters.
fn scan_metrics(plan: &Arc<dyn ExecutionPlan>) -> Option<HashMap<String, (usize, usize)>> {
    if plan.name() == "DataSourceExec" {
        let m = plan.metrics()?.aggregate_by_name();
        if m.sum_by_name("files_opened").is_some() {
            let mut out = HashMap::new();
            for x in m.iter() {
                let v = x.value();
                let text = v.to_string();
                let parsed = match text.split_once(" total → ") {
                    Some((t, rest)) => {
                        let n = |s: &str| s.trim().parse::<usize>().ok();
                        n(t).zip(n(rest.trim_end_matches(" matched")))
                    }
                    None => Some((v.as_usize(), v.as_usize())),
                };
                if let Some(p) = parsed {
                    out.insert(v.name().to_string(), p);
                }
            }
            return Some(out);
        }
    }
    plan.children().into_iter().find_map(scan_metrics)
}

fn print_scan_metrics(plan: &Arc<dyn ExecutionPlan>) {
    if plan.name() == "DataSourceExec"
        && let Some(m) = plan.metrics()
    {
        for x in m.iter() {
            println!("METRIC {} = {}", x.value().name(), x.value());
        }
    }
    for c in plan.children() {
        print_scan_metrics(c);
    }
}

fn join_line(plan: &Arc<dyn ExecutionPlan>) -> Option<String> {
    if plan.name().contains("Join") {
        return Some(
            displayable(plan.as_ref())
                .one_line()
                .to_string()
                .trim()
                .to_string(),
        );
    }
    plan.children().into_iter().find_map(join_line)
}

async fn parquet(o: &Orders, runs: usize) -> Result<()> {
    std::fs::create_dir_all(DIR)?;
    for (name, sorted) in [("sorted", true), ("random", false)] {
        let path = format!("{DIR}/orders-{name}.parquet");
        if !std::path::Path::new(&path).exists() {
            write_parquet(o, sorted, &path)?;
        }
    }
    println!(
        "\n== DataFusion 56: M keys JOIN orders in Parquet ({N} rows, row groups of {ROW_GROUP}, one partition)"
    );
    let sql = "SELECT count(*), sum(o.amount) FROM wanted w JOIN orders o ON o.customer_id = w.id";
    let ms: Vec<usize> = if std::env::var_os("M08_METRICS").is_some() {
        vec![10]
    } else {
        vec![10, 100, 1_000, 100_000]
    };
    for m in ms {
        let keys = outer_keys(m);
        let expect = index_join(o, &keys);
        for file in ["sorted", "random"] {
            for (cfg, dynamic, pushdown) in [
                ("no dynamic filter", false, false),
                ("dynamic filter (default)", true, false),
                ("dynamic filter + pushdown_filters", true, true),
            ] {
                let mut config = SessionConfig::new().with_target_partitions(1);
                config
                    .options_mut()
                    .optimizer
                    .enable_join_dynamic_filter_pushdown = dynamic;
                config.options_mut().execution.parquet.pushdown_filters = pushdown;
                let ctx = SessionContext::new_with_config(config);
                ctx.register_parquet(
                    "orders",
                    &format!("{DIR}/orders-{file}.parquet"),
                    ParquetReadOptions::default(),
                )
                .await?;
                let schema = Arc::new(Schema::new(vec![Field::new("id", DataType::Int64, false)]));
                let batch = RecordBatch::try_new(
                    Arc::clone(&schema),
                    vec![Arc::new(Int64Array::from(keys.clone())) as ArrayRef],
                )?;
                ctx.register_table(
                    "wanted",
                    Arc::new(MemTable::try_new(schema, vec![vec![batch]])?),
                )?;
                let mut times = Vec::new();
                let mut last = None;
                for _ in 0..runs {
                    let plan = ctx.sql(sql).await?.create_physical_plan().await?;
                    let t = Instant::now();
                    let out = collect(Arc::clone(&plan), ctx.task_ctx()).await?;
                    times.push(t.elapsed());
                    let col = |i: usize| {
                        out[0]
                            .column(i)
                            .as_any()
                            .downcast_ref::<Int64Array>()
                            .expect("i64")
                            .value(0)
                    };
                    assert_eq!((col(0) as u64, col(1)), expect, "{file} {cfg} m {m}");
                    last = Some(plan);
                }
                let plan = last.expect("at least one run");
                let sm = scan_metrics(&plan).expect("parquet scan metrics");
                let get = |k: &str| *sm.get(k).unwrap_or_else(|| panic!("metric {k}"));
                println!(
                    "PARQUET m {m} | file {file} | {cfg} | {:.2} ms | row groups read {} of {} | pages read {} of {} | rows decoded {} | bytes read {} | join {}",
                    Summary::of(&times).median.as_secs_f64() * 1e3,
                    get("row_groups_pruned_statistics").1,
                    N.div_ceil(ROW_GROUP),
                    get("page_index_pages_pruned").1,
                    get("page_index_pages_pruned").0,
                    get("output_rows").0,
                    get("bytes_scanned").0,
                    join_line(&plan).unwrap_or_default()
                );
                if std::env::var_os("M08_METRICS").is_some() {
                    println!("{}", displayable(plan.as_ref()).indent(true));
                    print_scan_metrics(&plan);
                }
                if std::env::var_os("M08_PLANS").is_some() {
                    println!("{}", displayable(plan.as_ref()).indent(true));
                }
            }
        }
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let out = traced_join();
    check_with_datafusion(&out).await?;
    let o = orders();
    crossover(&o);
    parquet(&o, 5).await
}
