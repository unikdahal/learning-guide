//! Article: "Early vs late materialization" (programs from its "Worked example" and "In Rust" sections).
//! A column store answers SELECT p0..p7 FROM t WHERE f < X, producing rows. Two ways:
//!   early: stitch every row's columns together first, then filter the rows;
//!   late:  filter on the f column alone, keep the positions that pass, and fetch the other columns only
//!          for those positions.
//! Part 1 runs both over in-memory columns at selectivities from 0.1% to 100%. Part 2 does the same in
//! DataFusion 56 over Parquet, where late materialization is the `pushdown_filters` setting: the filter
//! runs while decoding, and the other columns are decoded only for rows that pass, with the matching rows
//! either scattered over the file or clustered together.
//!
//! Run: cargo run --release -p m05-execution --example late_materialization
use std::hint::black_box;
use std::sync::Arc;
use std::time::{Duration, Instant};

use datafusion::error::Result;
use datafusion::physical_plan::{ExecutionPlan, collect};
use datafusion::prelude::*;
use labkit::timing::Summary;

// ---------------------------------------------------------------- part 1: in memory

const ROWS: usize = 4 * 1024 * 1024;
const PAYLOAD: usize = 8;
const VECTOR: usize = 1024;
/// f is uniform over [0, F_RANGE), so `f < s * F_RANGE` passes a fraction s of the rows.
const F_RANGE: u32 = 1_000_000;

struct Columns {
    f: Vec<u32>,
    p: Vec<Vec<i64>>,
}

fn columns() -> Columns {
    let f = (0..ROWS as u64)
        .map(|i| (i.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 32) as u32 % F_RANGE)
        .collect();
    let p = (0..PAYLOAD)
        .map(|c| (0..ROWS as i64).map(|i| i * 10 + c as i64).collect())
        .collect();
    Columns { f, p }
}

type Row = [i64; PAYLOAD];

/// Early: for each vector, build all rows (f and the payload, stitched), then keep the rows that pass.
fn early(cols: &Columns, threshold: u32, out: &mut Vec<Row>) {
    out.clear();
    let mut rows = vec![(0u32, [0i64; PAYLOAD]); VECTOR];
    for start in (0..ROWS).step_by(VECTOR) {
        let n = VECTOR.min(ROWS - start);
        for (i, row) in rows.iter_mut().enumerate().take(n) {
            row.0 = cols.f[start + i];
            for (v, col) in row.1.iter_mut().zip(&cols.p) {
                *v = col[start + i];
            }
        }
        for row in &rows[..n] {
            if row.0 < threshold {
                out.push(row.1);
            }
        }
    }
}

/// Late: for each vector, filter on f into a selection vector, then fetch the payload only at those positions.
fn late(cols: &Columns, threshold: u32, out: &mut Vec<Row>) {
    out.clear();
    let mut sel = vec![0u32; VECTOR];
    for start in (0..ROWS).step_by(VECTOR) {
        let n = VECTOR.min(ROWS - start);
        let mut k = 0;
        for (i, &f) in cols.f[start..start + n].iter().enumerate() {
            sel[k] = i as u32;
            k += usize::from(f < threshold); // branch-free selection vector
        }
        for &i in &sel[..k] {
            let pos = start + i as usize;
            let mut row = [0i64; PAYLOAD];
            for (v, col) in row.iter_mut().zip(&cols.p) {
                *v = col[pos];
            }
            out.push(row);
        }
    }
}

fn part1(runs: usize) {
    let cols = columns();
    let sels = [0.001, 0.01, 0.05, 0.125, 0.25, 0.5, 1.0];
    println!(
        "== in memory: {ROWS} rows, f (4 bytes) and {PAYLOAD} payload columns (8 bytes each); vectors of {VECTOR}"
    );
    let mut out = Vec::with_capacity(ROWS);
    let mut times = vec![(Vec::new(), Vec::new()); sels.len()];
    let mut counts = vec![0; sels.len()];
    for _ in 0..runs {
        for (i, &s) in sels.iter().enumerate() {
            let threshold = (s * F_RANGE as f64) as u32;
            let t = Instant::now();
            early(&cols, threshold, &mut out);
            times[i].0.push(t.elapsed());
            let (n_early, sum_early) = (out.len(), out.iter().map(|r| r[3]).sum::<i64>());
            let t = Instant::now();
            late(&cols, threshold, &mut out);
            times[i].1.push(t.elapsed());
            assert_eq!(
                (n_early, sum_early),
                (out.len(), out.iter().map(|r| r[3]).sum::<i64>()),
                "results differ"
            );
            counts[i] = black_box(out.len());
        }
    }
    for (i, &s) in sels.iter().enumerate() {
        let (e, l) = (Summary::of(&times[i].0), Summary::of(&times[i].1));
        let ns = |d: Duration| d.as_secs_f64() * 1e9 / ROWS as f64;
        // A 64-byte cache line holds 8 payload values. Late materialization still loads every line that
        // contains at least one passing row.
        let threshold = (s * F_RANGE as f64) as u32;
        let lines = cols
            .f
            .chunks(8)
            .filter(|c| c.iter().any(|&f| f < threshold))
            .count();
        println!(
            "MEM selectivity {s} | payload cache lines touched by late {:.1}% | rows out {} | early {:.2} ns/row (min {:.2}, max {:.2}) | late {:.2} ns/row (min {:.2}, max {:.2})",
            100.0 * lines as f64 / cols.f.chunks(8).count() as f64,
            counts[i],
            ns(e.median),
            ns(e.min),
            ns(e.max),
            ns(l.median),
            ns(l.min),
            ns(l.max)
        );
    }
}

// ---------------------------------------------------------------- part 2: DataFusion over Parquet

const DIR: &str = "/tmp/m05-late";
const PQ_ROWS: u64 = 4_000_000;

async fn write_parquet() -> Result<()> {
    std::fs::create_dir_all(DIR)?;
    let ctx = SessionContext::new();
    // f is a hash of the row number, so no row group or page can be skipped by its statistics.
    let sql = format!(
        "COPY (SELECT value AS id, \
           (value * 2654435761) % 1000000 AS f, \
           concat('customer-', (value * 7919) % 1000003, '-', value % 97) AS name, \
           concat('street ', (value * 31) % 100003, ', city ', value % 1009) AS address, \
           concat('note ', value * 13, ' ', md5(CAST(value AS VARCHAR))) AS note, \
           (value * 17) % 100000 AS amount \
         FROM generate_series(0, {})) TO '{DIR}/t.parquet' STORED AS PARQUET",
        PQ_ROWS - 1
    );
    ctx.sql(&sql).await?.collect().await?;
    Ok(())
}

async fn df_run(
    pushdown: bool,
    predicate: &str,
) -> Result<(Duration, usize, Arc<dyn ExecutionPlan>)> {
    let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
    ctx.sql(&format!(
        "SET datafusion.execution.parquet.pushdown_filters = {pushdown}"
    ))
    .await?;
    ctx.register_parquet(
        "t",
        &format!("{DIR}/t.parquet"),
        ParquetReadOptions::default(),
    )
    .await?;
    let sql = format!("SELECT id, name, address, note, amount FROM t WHERE {predicate}");
    let plan = ctx.sql(&sql).await?.create_physical_plan().await?;
    let t = Instant::now();
    let out = collect(Arc::clone(&plan), ctx.task_ctx()).await?;
    let elapsed = t.elapsed();
    Ok((elapsed, out.iter().map(|b| b.num_rows()).sum(), plan))
}

/// A named counter from the scan's metrics.
fn scan_metric(plan: &Arc<dyn ExecutionPlan>, name: &str) -> Option<usize> {
    if plan.name() == "DataSourceExec" {
        return plan.metrics()?.sum_by_name(name).map(|v| v.as_usize());
    }
    plan.children()
        .into_iter()
        .find_map(|c| scan_metric(c, name))
}

async fn part2(runs: usize) -> Result<()> {
    if !std::path::Path::new(&format!("{DIR}/t.parquet")).exists() {
        write_parquet().await?;
    }
    let bytes = std::fs::metadata(format!("{DIR}/t.parquet"))?.len();
    println!(
        "\n== DataFusion 56 over Parquet: {PQ_ROWS} rows, {:.1} MiB file, one partition",
        bytes as f64 / 1048576.0
    );
    println!("SELECT id, name, address, note, amount FROM t WHERE <predicate>");
    // Scattered: f is a hash of the row number, so matching rows are spread evenly over every page.
    // Clustered: each block of 1,000,000 rows starts with its matching rows. The planner can't use statistics
    // for `id % 1000000`, so no page is skipped before the filter runs.
    let sels = [0.001, 0.01, 0.125, 0.5];
    let mut cases = Vec::new();
    for &s in &sels {
        let x = (s * 1_000_000.0) as u64;
        cases.push((format!("scattered {s}"), format!("f < {x}")));
        cases.push((format!("clustered {s}"), format!("id % 1000000 < {x}")));
    }
    let mut times = vec![(Vec::new(), Vec::new()); cases.len()];
    let mut info = vec![String::new(); cases.len()];
    for _ in 0..runs {
        for (i, (_, predicate)) in cases.iter().enumerate() {
            let (t_off, rows_off, plan_off) = df_run(false, predicate).await?;
            let (t_on, rows_on, plan_on) = df_run(true, predicate).await?;
            assert_eq!(rows_off, rows_on);
            times[i].0.push(t_off);
            times[i].1.push(t_on);
            let mib = |p: &Arc<dyn ExecutionPlan>| {
                scan_metric(p, "bytes_scanned").unwrap_or(0) as f64 / 1048576.0
            };
            info[i] = format!(
                "rows out {rows_on} | pushdown pruned {} matched {} | bytes read {:.1} MiB after, {:.1} MiB while",
                scan_metric(&plan_on, "pushdown_rows_pruned").unwrap_or(0),
                scan_metric(&plan_on, "pushdown_rows_matched").unwrap_or(0),
                mib(&plan_off),
                mib(&plan_on)
            );
        }
    }
    for (i, (label, predicate)) in cases.iter().enumerate() {
        let (a, b) = (Summary::of(&times[i].0), Summary::of(&times[i].1));
        let ms = |d: Duration| d.as_secs_f64() * 1e3;
        println!(
            "PARQUET {label} | {predicate} | {} | filter after decoding {:.1} ms (min {:.1}, max {:.1}) | filter while decoding {:.1} ms (min {:.1}, max {:.1})",
            info[i],
            ms(a.median),
            ms(a.min),
            ms(a.max),
            ms(b.median),
            ms(b.min),
            ms(b.max)
        );
    }
    Ok(())
}

#[tokio::main(flavor = "multi_thread", worker_threads = 2)]
async fn main() -> Result<()> {
    part1(9);
    part2(7).await
}
