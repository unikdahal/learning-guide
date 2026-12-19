//! Article: "Nested loop join" (programs from its "Worked example" and "In Rust" sections).
//! 1. A trace of a tuple and a block nested loop join on three rows each, comparison by comparison.
//! 2. Scaling: a nested loop and a hash join on the same equi-join, from 1,000 to 32,000 rows a side.
//! 3. Blocking: a 64 MiB inner input joined with 64 outer rows, one row at a time or in blocks.
//! 4. A band join, `o.amount >= b.lo AND o.amount < b.hi`, which no hash join can run: a nested loop
//!    written here against DataFusion 56's NestedLoopJoinExec, and the operators DataFusion picks.
//!
//! Run: cargo run --release -p m08-joins --example nested_loop
//! Set M08_PLANS=1 to print DataFusion's full physical plan for each of the four engine queries.
use std::collections::HashMap;

/// A HashMap with foldhash, a fast hasher; std's default SipHash would make every hash join here slower.
type FastMap<K, V> = HashMap<K, V, foldhash::fast::RandomState>;
use std::hint::black_box;
use std::sync::Arc;
use std::time::{Duration, Instant};

use datafusion::arrow::array::{ArrayRef, Int64Array};
use datafusion::arrow::datatypes::{DataType, Field, Schema};
use datafusion::arrow::record_batch::RecordBatch;
use datafusion::datasource::MemTable;
use datafusion::error::Result;
use datafusion::physical_plan::{ExecutionPlan, displayable};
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

// ---------------------------------------------------------------- 1. a trace

/// SQL equality on nullable keys: Some(true), Some(false), or None for unknown.
fn eq(a: Option<i64>, b: Option<i64>) -> Option<bool> {
    Some(a? == b?)
}

fn trace(block: usize) {
    let l = [("A", Some(2)), ("B", Some(1)), ("C", None)];
    let r = [("X", Some(2)), ("Y", Some(2)), ("Z", Some(3))];
    let mut step = 0;
    for (pass, chunk) in l.chunks(block).enumerate() {
        for rr in &r {
            for ll in chunk {
                step += 1;
                let res = match eq(ll.1, rr.1) {
                    Some(true) => "TRUE emit",
                    Some(false) => "FALSE",
                    None => "UNKNOWN",
                };
                println!(
                    "TRACE block {block} | step {step} | pass {} | {} {} | {res}",
                    pass + 1,
                    ll.0,
                    rr.0
                );
            }
        }
    }
}

// ---------------------------------------------------------------- 2. nested loop vs hash join

/// Tuple-at-a-time nested loop: for each outer row, scan the whole inner input.
#[inline(never)]
fn nested_loop(outer: &[i64], inner: &[i64], out: &mut Vec<(u32, u32)>) {
    out.clear();
    for (i, &l) in outer.iter().enumerate() {
        for (j, &r) in inner.iter().enumerate() {
            if l == r {
                out.push((i as u32, j as u32));
            }
        }
    }
}

/// Hash join: build a table on the inner input, probe it with each outer row.
#[inline(never)]
fn hash_join(outer: &[i64], inner: &[i64], out: &mut Vec<(u32, u32)>) {
    out.clear();
    let mut table: FastMap<i64, Vec<u32>> =
        FastMap::with_capacity_and_hasher(inner.len(), Default::default());
    for (j, &r) in inner.iter().enumerate() {
        table.entry(r).or_default().push(j as u32);
    }
    for (i, &l) in outer.iter().enumerate() {
        if let Some(js) = table.get(&l) {
            out.extend(js.iter().map(|&j| (i as u32, j)));
        }
    }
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

fn scaling() {
    println!("== nested loop vs hash join, equi-join, keys uniform over [0, n)");
    for n in [1_000usize, 2_000, 4_000, 8_000, 16_000, 32_000] {
        let outer: Vec<i64> = (0..n as u64)
            .map(|i| (rand(i, 3) % n as u64) as i64)
            .collect();
        let inner: Vec<i64> = (0..n as u64)
            .map(|i| (rand(i, 5) % n as u64) as i64)
            .collect();
        let (mut a, mut b) = (Vec::new(), Vec::new());
        let runs = if n <= 8_000 { 7 } else { 3 };
        let t_nl = time(runs, || nested_loop(&outer, &inner, &mut a));
        let t_h = time(runs, || hash_join(&outer, &inner, &mut b));
        a.sort_unstable();
        b.sort_unstable();
        assert_eq!(a, b, "results differ at n = {n}");
        let pairs = (n * n) as f64;
        println!(
            "SCALE n {n} | output {} | nested loop {:.3} ms, {:.3} ns per comparison | hash join {:.3} ms",
            a.len(),
            t_nl.as_secs_f64() * 1e3,
            t_nl.as_secs_f64() * 1e9 / pairs,
            t_h.as_secs_f64() * 1e3
        );
    }
}

// ---------------------------------------------------------------- 3. blocking

/// Block nested loop: hold `block` outer rows, scan the inner input once per block, and compare each
/// inner row with every row of the block while it is in a register.
#[inline(never)]
fn block_nested_loop(outer: &[i64], inner: &[i64], block: usize) -> (usize, usize) {
    let mut matches = 0;
    let mut passes = 0;
    for chunk in outer.chunks(block) {
        passes += 1;
        for &r in inner {
            for &l in chunk {
                matches += usize::from(l == r);
            }
        }
    }
    (matches, passes)
}

fn blocking() {
    let inner_rows = 8 * 1024 * 1024; // 64 MiB of i64
    let inner: Vec<i64> = (0..inner_rows as u64)
        .map(|i| (rand(i, 7) % 1_000_000_000) as i64)
        .collect();
    // 64 outer keys, a few of which occur in the inner input.
    let outer: Vec<i64> = (0..64u64)
        .map(|i| {
            if i % 8 == 0 {
                inner[(i * 1000) as usize]
            } else {
                (rand(i, 11) % 1_000_000_000) as i64
            }
        })
        .collect();
    println!("\n== blocking: 64 outer rows x {inner_rows} inner rows (64 MiB)");
    let mut expect = None;
    for block in [1usize, 2, 4, 8, 16, 32, 64] {
        let mut res = (0, 0);
        let t = time(3, || {
            res = black_box(block_nested_loop(&outer, &inner, block))
        });
        assert_eq!(*expect.get_or_insert(res.0), res.0);
        let comparisons = 64.0 * inner_rows as f64;
        println!(
            "BLOCK size {block} | inner passes {} | {:.1} ms | {:.3} ns per comparison | {} MiB read from the inner input | matches {}",
            res.1,
            t.as_secs_f64() * 1e3,
            t.as_secs_f64() * 1e9 / comparisons,
            res.1 * inner_rows * 8 / (1 << 20),
            res.0
        );
    }
}

/// The same number of comparisons with an inner input that fits in the L2 cache: 4,096 outer rows x
/// 131,072 inner rows (1 MiB). If blocking only saved memory traffic, block size would matter little here.
fn blocking_in_cache() {
    let inner_rows = 128 * 1024;
    let inner: Vec<i64> = (0..inner_rows as u64)
        .map(|i| (rand(i, 7) % 1_000_000_000) as i64)
        .collect();
    let outer: Vec<i64> = (0..4096u64)
        .map(|i| (rand(i, 11) % 1_000_000_000) as i64)
        .collect();
    println!(
        "\n== control: 4096 outer rows x {inner_rows} inner rows (1 MiB, cache resident), same comparison count"
    );
    for block in [1usize, 8, 64] {
        let mut res = (0, 0);
        let t = time(3, || {
            res = black_box(block_nested_loop(&outer, &inner, block))
        });
        println!(
            "CACHE size {block} | inner passes {} | {:.1} ms | {:.3} ns per comparison",
            res.1,
            t.as_secs_f64() * 1e3,
            t.as_secs_f64() * 1e9 / (4096.0 * inner_rows as f64)
        );
    }
}

// ---------------------------------------------------------------- 4. a band join, and DataFusion's choices

const ORDERS: usize = 1_000_000;
const BANDS: usize = 100;

/// Each order matches exactly one band: bands are [100 * k, 100 * (k + 1)) and amounts lie in [0, 10000).
#[inline(never)]
fn band_join(amounts: &[i64], lo: &[i64], hi: &[i64], rate: &[i64]) -> (usize, i64) {
    let (mut n, mut sum) = (0, 0);
    for &a in amounts {
        for k in 0..lo.len() {
            if a >= lo[k] && a < hi[k] {
                n += 1;
                sum += rate[k];
            }
        }
    }
    (n, sum)
}

/// The same band join, but writing every matching (order, band) pair out as DataFusion must.
#[inline(never)]
fn band_join_pairs(amounts: &[i64], lo: &[i64], hi: &[i64], out: &mut Vec<(u32, u32)>) {
    out.clear();
    for (i, &a) in amounts.iter().enumerate() {
        for k in 0..lo.len() {
            if a >= lo[k] && a < hi[k] {
                out.push((i as u32, k as u32));
            }
        }
    }
}

fn joins(plan: &Arc<dyn ExecutionPlan>, out: &mut Vec<String>) {
    if plan.name().contains("Join") {
        out.push(
            displayable(plan.as_ref())
                .one_line()
                .to_string()
                .trim()
                .to_string(),
        );
    }
    for c in plan.children() {
        joins(c, out);
    }
}

async fn band(runs: usize) -> Result<()> {
    let amounts: Vec<i64> = (0..ORDERS as u64)
        .map(|i| (i * 7919 % (BANDS as u64 * 100)) as i64)
        .collect();
    let lo: Vec<i64> = (0..BANDS as i64).map(|k| k * 100).collect();
    let hi: Vec<i64> = (0..BANDS as i64).map(|k| (k + 1) * 100).collect();
    let rate: Vec<i64> = (0..BANDS as i64).map(|k| k % 7 + 1).collect();

    let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
    let o_schema = Arc::new(Schema::new(vec![Field::new(
        "amount",
        DataType::Int64,
        false,
    )]));
    let o_batches: Vec<RecordBatch> = amounts
        .chunks(8192)
        .map(|c| {
            RecordBatch::try_new(
                Arc::clone(&o_schema),
                vec![Arc::new(Int64Array::from(c.to_vec())) as ArrayRef],
            )
        })
        .collect::<std::result::Result<_, _>>()?;
    ctx.register_table(
        "orders",
        Arc::new(MemTable::try_new(o_schema, vec![o_batches])?),
    )?;
    let b_schema = Arc::new(Schema::new(
        ["lo", "hi", "rate"]
            .map(|n| Field::new(n, DataType::Int64, false))
            .to_vec(),
    ));
    let b_batch = RecordBatch::try_new(
        Arc::clone(&b_schema),
        vec![
            Arc::new(Int64Array::from(lo.clone())) as ArrayRef,
            Arc::new(Int64Array::from(hi.clone())),
            Arc::new(Int64Array::from(rate.clone())),
        ],
    )?;
    ctx.register_table(
        "bands",
        Arc::new(MemTable::try_new(b_schema, vec![vec![b_batch]])?),
    )?;

    println!(
        "\n== band join: {ORDERS} orders x {BANDS} price bands; each order falls in exactly one band"
    );
    let mut res = (0, 0);
    let t_ours = time(runs, || {
        res = black_box(band_join(&amounts, &lo, &hi, &rate))
    });
    let mut pairs_out = Vec::new();
    let t_pairs = time(runs, || band_join_pairs(&amounts, &lo, &hi, &mut pairs_out));
    assert_eq!(pairs_out.len(), res.0);
    let pairs = (ORDERS * BANDS) as f64;
    println!(
        "BAND ours | {:.1} ms | {:.2} ns per pair | rows {} | sum {}",
        t_ours.as_secs_f64() * 1e3,
        t_ours.as_secs_f64() * 1e9 / pairs,
        res.0,
        res.1
    );
    println!(
        "BAND ours, writing pairs | {:.1} ms | {:.2} ns per pair",
        t_pairs.as_secs_f64() * 1e3,
        t_pairs.as_secs_f64() * 1e9 / pairs
    );

    // The same four queries as python/nested_loop_engines.py runs in DuckDB and PostgreSQL.
    for (label, q) in [
        (
            "equality",
            "SELECT count(*), sum(b.rate) FROM orders o JOIN bands b ON o.amount = b.lo",
        ),
        (
            "band",
            "SELECT count(*), sum(b.rate) FROM orders o JOIN bands b ON o.amount >= b.lo AND o.amount < b.hi",
        ),
        (
            "inequality",
            "SELECT count(*), sum(b.rate) FROM orders o JOIN bands b ON o.amount < b.lo",
        ),
        (
            "or of equalities",
            "SELECT count(*), sum(b.rate) FROM orders o JOIN bands b ON o.amount = b.lo OR o.amount = b.hi",
        ),
    ] {
        let mut times = Vec::new();
        let mut got = (0, 0);
        for _ in 0..runs {
            let df = ctx.sql(q).await?;
            let t = Instant::now();
            let out = df.collect().await?;
            times.push(t.elapsed());
            let col = |i: usize| {
                out[0]
                    .column(i)
                    .as_any()
                    .downcast_ref::<Int64Array>()
                    .expect("i64")
                    .value(0)
            };
            got = (col(0) as usize, col(1));
        }
        if label == "band" {
            assert_eq!(res, got, "band join results differ");
        }
        let plan = ctx.sql(q).await?.create_physical_plan().await?;
        if std::env::var_os("M08_PLANS").is_some() {
            println!("{}", displayable(plan.as_ref()).indent(true));
        }
        let mut j = Vec::new();
        joins(&plan, &mut j);
        println!(
            "DATAFUSION {label} | rows {} sum {} | {:.1} ms | plan: {}",
            got.0,
            got.1,
            Summary::of(&times).median.as_secs_f64() * 1e3,
            j.join(" <- ")
        );
    }
    for (label, q) in [
        (
            "no condition",
            "SELECT o.amount, b.lo FROM orders o CROSS JOIN bands b",
        ),
        (
            "equality and inequality",
            "SELECT count(*) FROM orders o JOIN bands b ON o.amount = b.lo AND o.amount < b.hi",
        ),
    ] {
        let plan = ctx.sql(q).await?.create_physical_plan().await?;
        let mut j = Vec::new();
        joins(&plan, &mut j);
        println!("CHOICE {label} | {q} | {}", j.join(" <- "));
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    trace(1);
    trace(2);
    scaling();
    blocking();
    blocking_in_cache();
    band(7).await
}
