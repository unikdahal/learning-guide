//! Article: "Hash join: build and probe" (programs from its "Worked example", "Costs" and "In real engines"
//! sections).
//! 1. A traced chained hash join: five customers inserted into a 4-bucket table, six orders probed against it,
//!    checked against DataFusion 56's HashJoinExec.
//! 2. 4,194,304 orders and 1,048,576 customers in plain Rust: build on the small side or on the large side,
//!    with build time, probe time, table memory and the time to the first output row.
//! 3. DataFusion 56 HashJoinExec on the same data in Parquet, built on each side, with its build and probe
//!    metrics; and which side DataFusion's planner builds on for either SQL order.
//!
//! Run: cargo run --release -p m08-joins --example hash_join
use std::fs::File;
use std::hint::black_box;
use std::sync::Arc;
use std::time::{Duration, Instant};

use datafusion::arrow::array::{ArrayRef, Int64Array, StringArray};
use datafusion::arrow::datatypes::{DataType, Field, Schema};
use datafusion::arrow::record_batch::RecordBatch;
use datafusion::error::Result;
use datafusion::logical_expr::JoinType;
use datafusion::parquet::arrow::ArrowWriter;
use datafusion::parquet::file::properties::WriterProperties;
use datafusion::physical_expr::expressions::col as physical_col;
use datafusion::physical_plan::joins::{HashJoinExecBuilder, PartitionMode};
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

// ---------------------------------------------------------------- 1. a traced hash join

const BUILD: [(&str, Option<i64>); 5] = [
    ("c1", Some(2)),
    ("c2", Some(6)),
    ("c3", Some(2)),
    ("c4", None),
    ("c5", Some(5)),
];
const PROBE: [(&str, Option<i64>); 6] = [
    ("o1", Some(2)),
    ("o2", Some(5)),
    ("o3", Some(6)),
    ("o4", Some(9)),
    ("o5", None),
    ("o6", Some(3)),
];
const BUCKETS: usize = 4;

/// The toy hash of the trace: key mod 4. Real engines hash the key to 64 bits and use some of those bits.
fn toy_bucket(k: i64) -> usize {
    k.rem_euclid(BUCKETS as i64) as usize
}

fn traced_join() -> Vec<(String, String)> {
    // heads[b]: 1-based index of the last build row inserted into bucket b (0 = empty).
    // next[r]: 1-based index of the build row inserted into the same bucket before row r (0 = end of chain).
    let mut heads = [0usize; BUCKETS];
    let mut next = vec![0usize; BUILD.len()];
    for (r, (id, key)) in BUILD.iter().enumerate() {
        let Some(k) = key else {
            println!("TRACE build | {id} | skip | NULL key can never match");
            continue;
        };
        let b = toy_bucket(*k);
        next[r] = heads[b];
        let prev = if heads[b] == 0 {
            "none".to_string()
        } else {
            BUILD[heads[b] - 1].0.to_string()
        };
        heads[b] = r + 1;
        println!("TRACE build | {id} | insert | key {k} bucket {b} next {prev}");
    }
    let mut out = Vec::new();
    for (id, key) in PROBE {
        let Some(k) = key else {
            println!("TRACE probe | {id} | skip | NULL key can never match");
            continue;
        };
        let b = toy_bucket(k);
        println!("TRACE probe | {id} | bucket | key {k} bucket {b}");
        let mut cur = heads[b];
        while cur != 0 {
            let (bid, bkey) = BUILD[cur - 1];
            let bk = bkey.expect("only non-NULL keys are inserted");
            if bk == k {
                println!("TRACE probe | {id} | match | {bid} key {bk}");
                out.push((id.to_string(), bid.to_string()));
            } else {
                println!("TRACE probe | {id} | mismatch | {bid} key {bk}");
            }
            cur = next[cur - 1];
        }
        println!("TRACE probe | {id} | end | bucket {b}");
    }
    out
}

async fn check_with_datafusion(expect: &[(String, String)]) -> Result<()> {
    let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
    for (name, rows) in [("c", &BUILD[..]), ("o", &PROBE[..])] {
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
    let df = ctx
        .sql("SELECT o.id, c.id FROM o JOIN c ON o.k = c.k")
        .await?;
    let plan = df.create_physical_plan().await?;
    assert!(
        displayable(plan.as_ref())
            .indent(true)
            .to_string()
            .contains("HashJoinExec")
    );
    let mut got = Vec::new();
    for b in collect(plan, ctx.task_ctx()).await? {
        let a = b
            .column(0)
            .as_any()
            .downcast_ref::<StringArray>()
            .expect("o");
        let c = b
            .column(1)
            .as_any()
            .downcast_ref::<StringArray>()
            .expect("c");
        for x in 0..b.num_rows() {
            got.push((a.value(x).to_string(), c.value(x).to_string()));
        }
    }
    got.sort();
    let mut want = expect.to_vec();
    want.sort();
    assert_eq!(got, want);
    println!(
        "CHECK DataFusion 56 HashJoinExec returns the same {} rows",
        got.len()
    );
    Ok(())
}

// ---------------------------------------------------------------- 2. which side to build on

const CUSTOMERS: usize = 1024 * 1024;
const ORDERS: usize = 4 * 1024 * 1024;

/// A chained hash table in the layout DataFusion uses: `heads` maps a bucket to the 1-based index of the last
/// row inserted there, and `next[i]` links row i to the previous row in the same bucket (0 ends the chain).
struct Table {
    shift: u32,
    heads: Vec<u32>,
    next: Vec<u32>,
    keys: Vec<i64>,
}

/// Multiplicative hashing: the top bits of key x a large odd constant pick the bucket.
fn bucket(k: i64, shift: u32) -> usize {
    ((k as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> shift) as usize
}

#[inline(never)]
fn build(keys: &[i64]) -> Table {
    let bits = (keys.len().next_power_of_two().trailing_zeros()).max(1);
    let mut t = Table {
        shift: 64 - bits,
        heads: vec![0; 1 << bits],
        next: vec![0; keys.len()],
        keys: keys.to_vec(),
    };
    for (i, &k) in keys.iter().enumerate() {
        let b = bucket(k, t.shift);
        t.next[i] = t.heads[b];
        t.heads[b] = i as u32 + 1;
    }
    t
}

impl Table {
    fn bytes(&self) -> usize {
        self.heads.len() * 4 + self.next.len() * 4 + self.keys.len() * 8
    }
}

/// Probe with every row of `keys`; `payload_build[i] * payload_probe[j]` summed over matching pairs.
/// Returns (matches, sum, time until the first match was found, counted from `start`).
#[inline(never)]
fn probe(
    t: &Table,
    keys: &[i64],
    pay_build: &[i64],
    pay_probe: &[i64],
    start: Instant,
) -> (u64, i64, Duration) {
    let (mut n, mut sum) = (0u64, 0i64);
    let mut first = None;
    for (j, &k) in keys.iter().enumerate() {
        let mut cur = t.heads[bucket(k, t.shift)];
        while cur != 0 {
            let i = cur as usize - 1;
            if t.keys[i] == k {
                if first.is_none() {
                    first = Some(start.elapsed());
                }
                n += 1;
                sum += pay_build[i] * pay_probe[j];
            }
            cur = t.next[i];
        }
    }
    (n, sum, first.unwrap_or_default())
}

struct Side {
    keys: Vec<i64>,
    payload: Vec<i64>,
}

fn data() -> (Side, Side) {
    let mut ids: Vec<i64> = (0..CUSTOMERS as i64).collect();
    for x in (1..ids.len()).rev() {
        ids.swap(x, (rand(x as u64, 4) % (x as u64 + 1)) as usize);
    }
    let customers = Side {
        payload: ids
            .iter()
            .map(|&i| (rand(i as u64, 1) % 100) as i64)
            .collect(),
        keys: ids,
    };
    let orders = Side {
        keys: (0..ORDERS as u64)
            .map(|i| (rand(i, 2) % CUSTOMERS as u64) as i64)
            .collect(),
        payload: (0..ORDERS as u64)
            .map(|i| (rand(i, 3) % 1000) as i64)
            .collect(),
    };
    (customers, orders)
}

fn build_side(runs: usize) -> (u64, i64) {
    let (customers, orders) = data();
    println!("\n== plain Rust: {ORDERS} orders JOIN {CUSTOMERS} customers ON customer_id = id");
    let mut result = None;
    for (label, b, p) in [
        ("customers", &customers, &orders),
        ("orders", &orders, &customers),
    ] {
        let mut builds = Vec::new();
        let mut probes = Vec::new();
        let mut firsts = Vec::new();
        let mut bytes = 0;
        for _ in 0..runs {
            let start = Instant::now();
            let t = black_box(build(&b.keys));
            builds.push(start.elapsed());
            bytes = t.bytes();
            let t0 = Instant::now();
            let (n, sum, first) = probe(&t, &p.keys, &b.payload, &p.payload, start);
            probes.push(t0.elapsed());
            firsts.push(first);
            assert_eq!(
                *result.get_or_insert((n, sum)),
                (n, sum),
                "build on {label}"
            );
        }
        let ms = |v: &[Duration]| Summary::of(v).median.as_secs_f64() * 1e3;
        println!(
            "BUILD on {label} | build rows {} | probe rows {} | build {:.2} ms | probe {:.2} ms | first match after {:.3} ms | table {} bytes",
            b.keys.len(),
            p.keys.len(),
            ms(&builds),
            ms(&probes),
            ms(&firsts),
            bytes
        );
    }
    let r = result.expect("ran");
    println!("RUST result | rows {} | sum {}", r.0, r.1);
    r
}

// ---------------------------------------------------------------- 3. DataFusion

const DIR: &str = "/tmp/m08-hash-join";

fn write(path: &str, names: [&str; 2], s: &Side) -> Result<()> {
    let schema = Arc::new(Schema::new(vec![
        Field::new(names[0], DataType::Int64, false),
        Field::new(names[1], DataType::Int64, false),
    ]));
    let props = WriterProperties::builder()
        .set_max_row_group_row_count(Some(64 * 1024))
        .build();
    let mut w = ArrowWriter::try_new(File::create(path)?, Arc::clone(&schema), Some(props))?;
    for start in (0..s.keys.len()).step_by(64 * 1024) {
        let end = (start + 64 * 1024).min(s.keys.len());
        w.write(&RecordBatch::try_new(
            Arc::clone(&schema),
            vec![
                Arc::new(Int64Array::from(s.keys[start..end].to_vec())) as ArrayRef,
                Arc::new(Int64Array::from(s.payload[start..end].to_vec())),
            ],
        )?)?;
    }
    w.close()?;
    Ok(())
}

fn find<'a>(plan: &'a Arc<dyn ExecutionPlan>, name: &str) -> Option<&'a Arc<dyn ExecutionPlan>> {
    if plan.name() == name {
        return Some(plan);
    }
    plan.children().into_iter().find_map(|c| find(c, name))
}

async fn datafusion(expect: (u64, i64), runs: usize) -> Result<()> {
    std::fs::create_dir_all(DIR)?;
    if !std::path::Path::new(&format!("{DIR}/orders.parquet")).exists() {
        let (customers, orders) = data();
        write(
            &format!("{DIR}/customers.parquet"),
            ["id", "region"],
            &customers,
        )?;
        write(
            &format!("{DIR}/orders.parquet"),
            ["customer_id", "amount"],
            &orders,
        )?;
    }
    println!("\n== DataFusion 56: HashJoinExec (CollectLeft, one partition) built on each side");
    // Customer ids are dense integers, so by default DataFusion 56 replaces the hash table with a perfect hash join
    // (an array indexed by key). Run each build side with its general hash table too: raising the density threshold
    // to its maximum (and the small-range threshold to 0) turns the perfect hash join off.
    for table_kind in ["hash table", "default"] {
        let mut config = SessionConfig::new().with_target_partitions(1);
        if table_kind == "hash table" {
            config
                .options_mut()
                .execution
                .perfect_hash_join_min_key_density = f64::MAX;
            config
                .options_mut()
                .execution
                .perfect_hash_join_small_build_threshold = 0;
        }
        let ctx = SessionContext::new_with_config(config);
        ctx.register_parquet(
            "customers",
            &format!("{DIR}/customers.parquet"),
            ParquetReadOptions::default(),
        )
        .await?;
        ctx.register_parquet(
            "orders",
            &format!("{DIR}/orders.parquet"),
            ParquetReadOptions::default(),
        )
        .await?;
        for build_on in ["customers", "orders"] {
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
                let (l, lk, r, rk) = if build_on == "customers" {
                    (c, "id", o, "customer_id")
                } else {
                    (o, "customer_id", c, "id")
                };
                let on = vec![(
                    physical_col(lk, &l.schema())?,
                    physical_col(rk, &r.schema())?,
                )];
                let plan = HashJoinExecBuilder::new(l, r, on, JoinType::Inner)
                    .with_partition_mode(PartitionMode::CollectLeft)
                    .build_exec()?;
                let schema = plan.schema();
                let (ri, ai) = (schema.index_of("region")?, schema.index_of("amount")?);
                let t = Instant::now();
                let mut stream = plan.execute(0, ctx.task_ctx())?;
                let (mut n, mut sum) = (0u64, 0i64);
                let mut first = None;
                while let Some(b) = stream.next().await {
                    let b = b?;
                    if first.is_none() && b.num_rows() > 0 {
                        first = Some(t.elapsed());
                    }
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
                times.push((t.elapsed(), first.unwrap_or_default()));
                assert_eq!((n, sum), expect, "DataFusion built on {build_on}");
                last = Some(plan);
            }
            let plan = last.expect("a run");
            let m = plan.metrics().expect("metrics");
            let metric = |name: &str| m.sum_by_name(name).map(|v| v.as_usize()).unwrap_or(0);
            let total = Summary::of(&times.iter().map(|t| t.0).collect::<Vec<_>>()).median;
            let first = Summary::of(&times.iter().map(|t| t.1).collect::<Vec<_>>()).median;
            println!(
                "DATAFUSION build on {build_on} | {:.1} ms | first batch after {:.1} ms | build_input_rows {} | build_mem_used {} | build_time {:.1} ms | join_time {:.1} ms | {table_kind} | array maps {}",
                total.as_secs_f64() * 1e3,
                first.as_secs_f64() * 1e3,
                metric("build_input_rows"),
                metric("build_mem_used"),
                metric("build_time") as f64 / 1e6,
                metric("join_time") as f64 / 1e6,
                metric("array_map_created_count")
            );
        }
        if table_kind == "hash table" {
            continue;
        }
        // The planner's choice: whichever way round the SQL names the tables, the build side is the smaller input.
        for sql in [
            "SELECT count(*) FROM orders o JOIN customers c ON o.customer_id = c.id",
            "SELECT count(*) FROM customers c JOIN orders o ON o.customer_id = c.id",
        ] {
            let plan = ctx.sql(sql).await?.create_physical_plan().await?;
            let hj = find(&plan, "HashJoinExec").expect("a hash join");
            let build = displayable(hj.children()[0].as_ref())
                .one_line()
                .to_string();
            let side = if build.contains("customers") {
                "customers"
            } else {
                "orders"
            };
            println!(
                "CHOICE {sql} | build side {side} | {}",
                displayable(hj.as_ref()).one_line().to_string().trim()
            );
        }
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let out = traced_join();
    check_with_datafusion(&out).await?;
    let expect = build_side(5);
    datafusion(expect, 5).await
}
