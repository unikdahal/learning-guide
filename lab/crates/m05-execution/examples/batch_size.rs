//! Article: "Choosing a batch size" (programs from its "Worked example" and "In Rust" sections).
//! Part 1 runs SELECT sum(amount * 2) FROM orders WHERE amount > 20 over 10,000,000 rows in a vectorized
//! pipeline (scan, filter, project, sum) whose operators are called through pointers once per batch, with
//! buffers reused between batches, at batch sizes from 1 to all 10,000,000 rows.
//! Part 2 runs the same query in DataFusion 56 over a 2,000,000-row Parquet file, varying
//! datafusion.execution.batch_size. Run physical_plans first: it writes the file.
//! Run: cargo run --release -p m05-execution --example batch_size
use std::hint::black_box;
use std::time::{Duration, Instant};

use datafusion::prelude::*;
use labkit::timing::Summary;

const N: usize = 10_000_000;

/// The state one batch occupies while it moves through the pipeline: the input slice, the selection vector,
/// the computed column. Bytes per row: 8 (amount) + 4 (selection) + 8 (amount * 2).
const BYTES_PER_ROW: usize = 20;

/// Each stage of the pipeline, called through a pointer once per batch.
trait Stage {
    /// Process one batch: `input` is the amount column for this batch.
    fn run(&mut self, input: &[i64]) -> i64;
}

/// Filter amount > 20 into a reused selection vector, project amount * 2 into a reused column, add it up.
struct Pipeline {
    sel: Vec<u32>,
    doubled: Vec<i64>,
}

impl Stage for Pipeline {
    fn run(&mut self, input: &[i64]) -> i64 {
        // Filter: branch-free selection vector.
        self.sel.resize(input.len(), 0);
        let mut n = 0;
        for (i, &x) in input.iter().enumerate() {
            self.sel[n] = i as u32;
            n += (x > 20) as usize;
        }
        // Project: gather the selected values and double them.
        self.doubled.clear();
        self.doubled
            .extend(self.sel[..n].iter().map(|&i| input[i as usize] * 2));
        // Sum.
        self.doubled.iter().sum()
    }
}

/// Buffers for one batch, allocated and touched once, then reused by every run: the timings measure moving
/// data through the cache, not the operating system mapping fresh memory.
fn pipeline(batch: usize) -> Box<dyn Stage> {
    Box::new(Pipeline {
        sel: vec![0; batch],
        doubled: vec![0; batch],
    })
}

fn run(stage: &mut Box<dyn Stage>, amount: &[i64], batch: usize) -> i64 {
    let mut total = 0;
    for chunk in amount.chunks(batch) {
        total += black_box(&mut *stage).run(chunk);
    }
    total
}

fn median_ms(runs: usize, mut f: impl FnMut() -> i64) -> Duration {
    let s: Vec<Duration> = (0..runs)
        .map(|_| {
            let t = Instant::now();
            black_box(f());
            t.elapsed()
        })
        .collect();
    Summary::of(&s).median
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> datafusion::error::Result<()> {
    let amount: Vec<i64> = black_box((0..N as i64).map(|i| 1 + (i * 31) % 100).collect());
    let want: i64 = amount.iter().filter(|&&a| a > 20).map(|a| a * 2).sum();
    println!("=== Lab pipeline: {N} rows, one thread");
    println!("-- batch size|working set per batch (bytes)|median ms|ns per row");
    let sizes = [
        1, 4, 16, 64, 256, 1_024, 2_048, 4_096, 8_192, 16_384, 65_536, 262_144, 1_048_576,
        4_194_304, N,
    ];
    for b in sizes {
        let mut stage = pipeline(b);
        assert_eq!(run(&mut stage, &amount, b), want);
        let runs = if b < 64 { 3 } else { 9 };
        let d = median_ms(runs, || run(&mut stage, &amount, b));
        println!(
            "{b}|{}|{:.1}|{:.2}",
            b * BYTES_PER_ROW,
            d.as_secs_f64() * 1e3,
            d.as_secs_f64() * 1e9 / N as f64
        );
    }

    // DataFusion: the same query over Parquet, one partition, at different batch sizes.
    let file = "/tmp/m05-physical/orders.parquet";
    println!("\n=== DataFusion 56: {file}, 2,000,000 rows, one partition");
    println!("-- batch_size|median ms|ns per row|output batches of the filter");
    for b in [
        64, 256, 1_024, 4_096, 8_192, 32_768, 131_072, 524_288, 2_000_000,
    ] {
        let config = SessionConfig::new()
            .with_target_partitions(1)
            .with_batch_size(b);
        let ctx = SessionContext::new_with_config(config);
        ctx.register_parquet("orders", file, ParquetReadOptions::default())
            .await?;
        let sql = "SELECT sum(amount * 2) AS s FROM orders WHERE amount > 20";
        let check = ctx.sql(sql).await?.collect().await?;
        let got = datafusion::arrow::util::pretty::pretty_format_batches(&check)?.to_string();
        assert!(got.contains("193600000"), "unexpected result {got}");
        let mut samples = Vec::new();
        for _ in 0..7 {
            let t = Instant::now();
            black_box(ctx.sql(sql).await?.collect().await?);
            samples.push(t.elapsed());
        }
        let d = Summary::of(&samples).median;
        let analyzed = ctx
            .sql(&format!("EXPLAIN ANALYZE {sql}"))
            .await?
            .collect()
            .await?;
        let text = datafusion::arrow::util::pretty::pretty_format_batches(&analyzed)?.to_string();
        let batches = text
            .lines()
            .find(|l| l.contains("FilterExec"))
            .and_then(|l| l.split("output_batches=").nth(1))
            .and_then(|s| s.split([',', ']']).next())
            .unwrap_or("?")
            .to_string();
        println!(
            "{b}|{:.1}|{:.2}|{batches}",
            d.as_secs_f64() * 1e3,
            d.as_secs_f64() * 1e9 / 2_000_000.0
        );
    }
    Ok(())
}
