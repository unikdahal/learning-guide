//! Article: "Range, inequality and band joins" (programs from its "Worked example", "Measured" and "In real engines"
//! sections).
//! 1. A band join, b.t BETWEEN a.t - w AND a.t + w, by sorting both sides and sliding a window over b, traced on 6 and
//!    7 rows.
//! 2. At scale: the band join by nested loop and by sort and sliding window, from 8,192 to 4,194,304 rows a side, with
//!    about 10 matches per row; and an inequality semi join (a rows with some b.t > a.t) by nested loop and by one
//!    pass that only needs the largest b.t.
//! 3. DataFusion 56 on the same joins: the plan it picks (a nested loop join; for the single inequality, also its
//!    experimental piecewise merge join) and its time.
//!
//! Run: cargo run --release -p m08-joins --example band
use std::hint::black_box;
use std::sync::Arc;
use std::time::{Duration, Instant};

use datafusion::arrow::array::{ArrayRef, Int64Array};
use datafusion::arrow::datatypes::{DataType, Field, Schema};
use datafusion::arrow::record_batch::RecordBatch;
use datafusion::datasource::MemTable;
use datafusion::error::Result;
use datafusion::physical_plan::{ExecutionPlan, collect};
use datafusion::prelude::*;
use labkit::timing::Summary;

const W: i64 = 50;

/// splitmix64 of (i, k): a well-mixed 64-bit value for row i of stream k.
fn rand(i: u64, k: u64) -> u64 {
    let mut z = i
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(k.wrapping_mul(0xD1B5_4A32_D192_ED03));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

fn time<F: FnMut() -> u64>(runs: usize, mut f: F) -> (u64, Duration) {
    let mut out = 0;
    let v: Vec<Duration> = (0..runs)
        .map(|_| {
            let t = Instant::now();
            out = black_box(f());
            t.elapsed()
        })
        .collect();
    (out, Summary::of(&v).median)
}

/// Band join by nested loop: every pair is compared.
fn band_nested(a: &[i64], b: &[i64], w: i64) -> u64 {
    let mut n = 0u64;
    for &x in a {
        for &y in b {
            n += (y >= x - w && y <= x + w) as u64;
        }
    }
    n
}

/// Band join by sorting both sides and sliding a window [lo, hi) over b as a advances. Returns the number of pairs.
fn band_sorted(a: &[i64], b: &[i64], w: i64, trace: Option<(&[&str], &[&str])>) -> u64 {
    let mut a: Vec<(i64, usize)> = a.iter().copied().zip(0..).collect();
    let mut b: Vec<(i64, usize)> = b.iter().copied().zip(0..).collect();
    a.sort_unstable();
    b.sort_unstable();
    let (mut lo, mut hi, mut n) = (0usize, 0usize, 0u64);
    for &(x, ai) in &a {
        while lo < b.len() && b[lo].0 < x - w {
            lo += 1;
        }
        if hi < lo {
            hi = lo;
        }
        while hi < b.len() && b[hi].0 <= x + w {
            hi += 1;
        }
        n += (hi - lo) as u64;
        if let Some((an, bn)) = trace {
            let names: Vec<&str> = b[lo..hi].iter().map(|r| bn[r.1]).collect();
            println!(
                "TRACE {} = {x}: window {} <= t <= {} holds {} | {}",
                an[ai],
                x - w,
                x + w,
                if names.is_empty() {
                    "nothing".to_string()
                } else {
                    names.join(" ")
                },
                hi - lo
            );
        }
    }
    n
}

/// a rows for which some b.t > a.t, by nested loop with early exit.
fn semi_nested(a: &[i64], b: &[i64]) -> u64 {
    a.iter().filter(|&&x| b.iter().any(|&y| y > x)).count() as u64
}

/// The same, with one pass over b: a row qualifies exactly when a.t is below the largest b.t.
fn semi_max(a: &[i64], b: &[i64]) -> u64 {
    let m = b.iter().copied().max().unwrap_or(i64::MIN);
    a.iter().filter(|&&x| x < m).count() as u64
}

fn traced() {
    let an = ["a1", "a2", "a3", "a4", "a5", "a6"];
    let bn = ["b1", "b2", "b3", "b4", "b5", "b6", "b7"];
    let a = [10, 3, 25, 11, 40, 18];
    let b = [9, 12, 1, 27, 20, 8, 13];
    println!("== Band join b.t BETWEEN a.t - 2 AND a.t + 2, sorted with a sliding window");
    let n = band_sorted(&a, &b, 2, Some((&an, &bn)));
    assert_eq!(n, band_nested(&a, &b, 2));
    println!("RESULT pairs {n} | agrees with a nested loop");
}

fn data(n: usize, k: u64, range: u64) -> Vec<i64> {
    (0..n as u64).map(|i| (rand(i, k) % range) as i64).collect()
}

fn scale(runs: usize) {
    println!("\n== Band join, w = {W}, keys in [0, 10n): about 10 matches per row");
    for n in [8_192usize, 32_768, 1_048_576, 4_194_304] {
        let (a, b) = (data(n, 1, 10 * n as u64), data(n, 2, 10 * n as u64));
        let (pairs, ts) = time(runs, || band_sorted(&a, &b, W, None));
        let nested = if n <= 32_768 {
            let (p, t) = time(runs, || band_nested(&a, &b, W));
            assert_eq!(p, pairs);
            format!("{:.1} ms", ms(t))
        } else {
            "-".to_string()
        };
        println!(
            "BAND rows {n} | pairs {pairs} | nested loop {nested} | sort and window {:.1} ms",
            ms(ts)
        );
    }
    println!("\n== Inequality semi join: a rows with some b.t > a.t; a in [0, n), b in [0, n/2)");
    for n in [8_192usize, 32_768, 1_048_576] {
        let (a, b) = (data(n, 3, n as u64), data(n, 4, n as u64 / 2));
        let (rows, tm) = time(runs, || semi_max(&a, &b));
        let nested = if n <= 32_768 {
            let (r, t) = time(runs, || semi_nested(&a, &b));
            assert_eq!(r, rows);
            format!("{:.1} ms", ms(t))
        } else {
            "-".to_string()
        };
        println!(
            "SEMI rows {n} | qualifying {rows} | nested loop {nested} | one pass {:.2} ms",
            ms(tm)
        );
    }
}

fn find(plan: &Arc<dyn ExecutionPlan>, names: &[&'static str]) -> Option<&'static str> {
    if let Some(n) = names.iter().find(|n| plan.name() == **n) {
        return Some(n);
    }
    plan.children().into_iter().find_map(|c| find(c, names))
}

async fn datafusion(runs: usize) -> Result<()> {
    println!("\n== DataFusion 56, one partition");
    let table = |v: Vec<i64>| -> Result<Arc<MemTable>> {
        let schema = Arc::new(Schema::new(vec![Field::new("t", DataType::Int64, false)]));
        let batches = v
            .chunks(8192)
            .map(|c| {
                RecordBatch::try_new(
                    Arc::clone(&schema),
                    vec![Arc::new(Int64Array::from(c.to_vec())) as ArrayRef],
                )
            })
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(Arc::new(MemTable::try_new(schema, vec![batches])?))
    };
    let joins = [
        "NestedLoopJoinExec",
        "PiecewiseMergeJoinExec",
        "HashJoinExec",
        "SortMergeJoinExec",
    ];
    let run = |ctx: SessionContext, sql: String, expect: u64| async move {
        let mut times = Vec::new();
        let mut op = String::new();
        for _ in 0..runs {
            let plan = ctx.sql(&sql).await?.create_physical_plan().await?;
            op = find(&plan, &joins).unwrap_or("?").to_string();
            let t = Instant::now();
            let out = collect(Arc::clone(&plan), ctx.task_ctx()).await?;
            times.push(t.elapsed());
            let n = out[0]
                .column(0)
                .as_any()
                .downcast_ref::<Int64Array>()
                .expect("count")
                .value(0);
            assert_eq!(n as u64, expect, "{sql}");
        }
        Ok::<_, datafusion::error::DataFusionError>((op, Summary::of(&times).median))
    };
    for n in [8_192usize, 32_768] {
        let (a, b) = (data(n, 1, 10 * n as u64), data(n, 2, 10 * n as u64));
        let expect = band_sorted(&a, &b, W, None);
        let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
        ctx.register_table("a", table(a)?)?;
        ctx.register_table("b", table(b)?)?;
        let sql = format!("SELECT count(*) FROM a JOIN b ON b.t BETWEEN a.t - {W} AND a.t + {W}");
        let (op, t) = run(ctx, sql, expect).await?;
        println!("DATAFUSION band | rows {n} | {op} | {:.1} ms", ms(t));
    }
    for n in [8_192usize, 32_768] {
        for pwmj in [false, true] {
            let (a, b) = (data(n, 3, n as u64), data(n, 4, n as u64 / 2));
            let expect = semi_max(&a, &b);
            let mut config = SessionConfig::new().with_target_partitions(1);
            config.options_mut().optimizer.enable_piecewise_merge_join = pwmj;
            let ctx = SessionContext::new_with_config(config);
            ctx.register_table("a", table(a)?)?;
            ctx.register_table("b", table(b)?)?;
            let sql =
                "SELECT count(*) FROM a WHERE EXISTS (SELECT 1 FROM b WHERE b.t > a.t)".to_string();
            let (op, t) = run(ctx, sql, expect).await?;
            println!(
                "DATAFUSION semi | rows {n} | piecewise merge join {} | {op} | {:.1} ms",
                if pwmj { "enabled" } else { "disabled" },
                ms(t)
            );
        }
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    traced();
    scale(3);
    datafusion(3).await?;
    Ok(())
}
