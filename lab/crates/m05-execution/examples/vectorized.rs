//! Article: "Vectorized execution" (programs from its "Worked example" and "In Rust" sections).
//! A small vectorized engine: the same iterator interface as volcano.rs, but next() returns a batch of rows,
//! filters produce selection vectors, and expressions are interpreted once per batch by tight primitives.
//! Part 1 traces a few batches through the plan. Part 2 runs the query of tuple_cost.rs on 10,000,000 rows at
//! batch sizes 1 and 1,024 and counts the calls. Part 3 times filter primitives: with a branch, without one,
//! and with SIMD instructions. Part 4 shows DataFusion 56's batches for the same query.
//! Run: cargo run --release -p m05-execution --example vectorized
use std::hint::black_box;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use datafusion::arrow::array::{Int64Array, RecordBatch};
use datafusion::arrow::datatypes::{DataType, Field, Schema};
use datafusion::arrow::util::pretty::pretty_format_batches;
use datafusion::datasource::MemTable;
use datafusion::prelude::*;
use labkit::rng::Rng;
use labkit::timing::Summary;

// ---------------------------------------------------------------- batches

/// A column in a batch: a slice of the table, or values an operator computed.
enum Col<'a> {
    Base(&'a [i64]),
    Owned(Vec<i64>),
}

impl Col<'_> {
    fn values(&self) -> &[i64] {
        match self {
            Col::Base(s) => s,
            Col::Owned(v) => v,
        }
    }
}

/// A batch of rows stored as columns. `sel`, if present, lists the positions of the rows still alive:
/// a filter marks rows dead without moving any data.
struct Batch<'a> {
    cols: Vec<Col<'a>>,
    sel: Option<Vec<u32>>,
    len: usize,
}

impl Batch<'_> {
    fn live(&self) -> usize {
        self.sel.as_ref().map_or(self.len, |s| s.len())
    }
}

/// How many times each operator's next_batch was called, for the call counts in part 2.
static SCAN_CALLS: AtomicUsize = AtomicUsize::new(0);
static FILTER_CALLS: AtomicUsize = AtomicUsize::new(0);
static PROJECT_CALLS: AtomicUsize = AtomicUsize::new(0);

trait VecOp<'a> {
    /// The next batch, or None at the end. One call moves up to batch_size rows.
    fn next_batch(&mut self) -> Option<Batch<'a>>;
}

// ---------------------------------------------------------------- expressions, interpreted per batch

enum Expr {
    Column(usize),
    Literal(i64),
    Gt(Box<Expr>, Box<Expr>),
    Mul(Box<Expr>, Box<Expr>),
}

/// Evaluates an expression for the live rows of a batch, returning one value per live row.
/// The interpreter decides what to do once per batch; the loops inside do the per-row work.
fn eval(e: &Expr, b: &Batch) -> Vec<i64> {
    // Specialized primitives for the common column-with-constant shapes, as vectorized engines have.
    match e {
        Expr::Gt(l, r) => {
            if let (Expr::Column(c), Expr::Literal(k)) = (l.as_ref(), r.as_ref()) {
                return map_col(b, *c, |x| (x > *k) as i64);
            }
            let (x, y) = (eval(l, b), eval(r, b));
            x.iter().zip(&y).map(|(a, c)| (a > c) as i64).collect()
        }
        Expr::Mul(l, r) => {
            if let (Expr::Column(c), Expr::Literal(k)) = (l.as_ref(), r.as_ref()) {
                return map_col(b, *c, |x| x * *k);
            }
            let (x, y) = (eval(l, b), eval(r, b));
            x.iter().zip(&y).map(|(a, c)| a * c).collect()
        }
        Expr::Column(c) => map_col(b, *c, |x| x),
        Expr::Literal(k) => vec![*k; b.live()],
    }
}

/// One tight loop over a column, over all rows or only the selected ones.
fn map_col(b: &Batch, c: usize, f: impl Fn(i64) -> i64) -> Vec<i64> {
    let v = b.cols[c].values();
    match &b.sel {
        None => v.iter().map(|&x| f(x)).collect(),
        Some(sel) => sel.iter().map(|&i| f(v[i as usize])).collect(),
    }
}

// ---------------------------------------------------------------- operators

struct Scan<'a> {
    cols: [&'a [i64]; 3],
    pos: usize,
    batch: usize,
}

impl<'a> VecOp<'a> for Scan<'a> {
    fn next_batch(&mut self) -> Option<Batch<'a>> {
        SCAN_CALLS.fetch_add(1, Ordering::Relaxed);
        let n = self.cols[0].len();
        if self.pos >= n {
            return None;
        }
        let end = (self.pos + self.batch).min(n);
        let cols = self
            .cols
            .iter()
            .map(|c| Col::Base(&c[self.pos..end]))
            .collect();
        let b = Batch {
            cols,
            sel: None,
            len: end - self.pos,
        };
        self.pos = end;
        Some(b)
    }
}

struct Filter<'a> {
    child: Box<dyn VecOp<'a> + 'a>,
    pred: Expr,
}

impl<'a> VecOp<'a> for Filter<'a> {
    fn next_batch(&mut self) -> Option<Batch<'a>> {
        FILTER_CALLS.fetch_add(1, Ordering::Relaxed);
        loop {
            let mut b = self.child.next_batch()?;
            let keep = eval(&self.pred, &b);
            // The new selection vector: positions of the live rows whose predicate is true.
            let old: Vec<u32> = b.sel.take().unwrap_or_else(|| (0..b.len as u32).collect());
            let sel: Vec<u32> = old
                .iter()
                .zip(&keep)
                .filter(|(_, k)| **k != 0)
                .map(|(i, _)| *i)
                .collect();
            if !sel.is_empty() {
                b.sel = Some(sel);
                return Some(b);
            }
        }
    }
}

struct Project<'a> {
    child: Box<dyn VecOp<'a> + 'a>,
    exprs: Vec<Expr>,
}

impl<'a> VecOp<'a> for Project<'a> {
    fn next_batch(&mut self) -> Option<Batch<'a>> {
        PROJECT_CALLS.fetch_add(1, Ordering::Relaxed);
        let b = self.child.next_batch()?;
        let live = b.live();
        let cols = self.exprs.iter().map(|e| Col::Owned(eval(e, &b))).collect();
        // The projected columns hold only live rows, so the output needs no selection vector.
        Some(Batch {
            cols,
            sel: None,
            len: live,
        })
    }
}

fn plan<'a>(c: &'a Columns, batch: usize) -> Box<dyn VecOp<'a> + 'a> {
    let scan = Box::new(Scan {
        cols: [&c.id, &c.customer_id, &c.amount],
        pos: 0,
        batch,
    });
    let pred = Expr::Gt(Box::new(Expr::Column(2)), Box::new(Expr::Literal(20)));
    let filter = Box::new(Filter { child: scan, pred });
    let exprs = vec![
        Expr::Column(0),
        Expr::Mul(Box::new(Expr::Column(2)), Box::new(Expr::Literal(2))),
    ];
    Box::new(Project {
        child: filter,
        exprs,
    })
}

fn run_sum(c: &Columns, batch: usize) -> (i64, usize) {
    let mut p = plan(c, batch);
    let (mut sum, mut batches) = (0, 0);
    while let Some(b) = p.next_batch() {
        batches += 1;
        sum += b.cols[1].values().iter().sum::<i64>();
    }
    (sum, batches)
}

// ---------------------------------------------------------------- data

struct Columns {
    id: Vec<i64>,
    customer_id: Vec<i64>,
    amount: Vec<i64>,
}

fn columns(n: usize) -> Columns {
    let n = n as i64;
    Columns {
        id: (0..n).collect(),
        customer_id: (0..n).map(|i| (i * 7919) % 100_000).collect(),
        amount: (0..n).map(|i| 1 + (i * 31) % 100).collect(),
    }
}

fn median(samples: &[Duration]) -> Duration {
    Summary::of(samples).median
}

fn time<R>(runs: usize, mut f: impl FnMut() -> R) -> Duration {
    let s: Vec<Duration> = (0..runs)
        .map(|_| {
            let t = Instant::now();
            black_box(f());
            t.elapsed()
        })
        .collect();
    median(&s)
}

// ---------------------------------------------------------------- part 3: filter primitives

/// With a branch: fast when the outcome is predictable, slow when it isn't.
fn select_branchy(v: &[i64], k: i64, out: &mut Vec<u32>) {
    out.clear();
    for (i, &x) in v.iter().enumerate() {
        if x > k {
            out.push(i as u32);
        }
    }
}

/// Without a branch: always write the position, advance the output only if the row passed.
fn select_branchless(v: &[i64], k: i64, out: &mut [u32]) -> usize {
    let mut n = 0;
    for (i, &x) in v.iter().enumerate() {
        out[n] = i as u32;
        n += (x > k) as usize;
    }
    n
}

/// No selection at all: compute for every row and multiply the result by the predicate, a loop the
/// compiler can turn into SIMD instructions.
#[inline(always)]
fn masked_sum(v: &[i64], k: i64) -> i64 {
    let mut s = 0i64;
    for &x in v {
        s += (x > k) as i64 * (x * 2);
    }
    s
}

fn masked_sum_baseline(v: &[i64], k: i64) -> i64 {
    masked_sum(v, k)
}

#[target_feature(enable = "avx2")]
fn masked_sum_avx2(v: &[i64], k: i64) -> i64 {
    masked_sum(v, k)
}

#[target_feature(enable = "avx512f")]
fn masked_sum_avx512(v: &[i64], k: i64) -> i64 {
    masked_sum(v, k)
}

fn primitives() {
    const N: usize = 10_000_000;
    const V: usize = 1024;
    let mut rng = Rng::new(42);
    let random: Vec<i64> = (0..N).map(|_| 1 + rng.below(100) as i64).collect();
    let mut sorted = random.clone();
    sorted.sort_unstable();
    println!(
        "=== Filter primitives: 10,000,000 values in vectors of 1,024, keep x > 50 (half the rows)"
    );
    println!("-- name|data|ns per value");
    let mut sel = Vec::with_capacity(V);
    let mut buf = vec![0u32; V];
    for (data_name, data) in [("random order", &random), ("sorted", &sorted)] {
        let d = time(9, || {
            let mut kept = 0;
            for chunk in data.chunks(V) {
                select_branchy(chunk, 50, &mut sel);
                kept += sel.len();
            }
            kept
        });
        println!(
            "with a branch|{data_name}|{:.2}",
            d.as_secs_f64() * 1e9 / N as f64
        );
        let d = time(9, || {
            let mut kept = 0;
            for chunk in data.chunks(V) {
                kept += select_branchless(chunk, 50, &mut buf);
            }
            kept
        });
        println!(
            "without a branch|{data_name}|{:.2}",
            d.as_secs_f64() * 1e9 / N as f64
        );
    }
    // The same masked loop compiled for three instruction sets.
    let want: i64 = random.iter().filter(|&&x| x > 50).map(|x| x * 2).sum();
    let base = time(9, || masked_sum_baseline(black_box(&random), 50));
    assert_eq!(masked_sum_baseline(&random, 50), want);
    println!(
        "compute all, mask: SSE2 (default target)|random order|{:.2}",
        base.as_secs_f64() * 1e9 / N as f64
    );
    if is_x86_feature_detected!("avx2") {
        // SAFETY: the CPU supports AVX2, checked above.
        let d = time(9, || unsafe { masked_sum_avx2(black_box(&random), 50) });
        assert_eq!(unsafe { masked_sum_avx2(&random, 50) }, want);
        println!(
            "compute all, mask: AVX2|random order|{:.2}",
            d.as_secs_f64() * 1e9 / N as f64
        );
    }
    if is_x86_feature_detected!("avx512f") {
        // SAFETY: the CPU supports AVX-512F, checked above.
        let d = time(9, || unsafe { masked_sum_avx512(black_box(&random), 50) });
        assert_eq!(unsafe { masked_sum_avx512(&random, 50) }, want);
        println!(
            "compute all, mask: AVX-512|random order|{:.2}",
            d.as_secs_f64() * 1e9 / N as f64
        );
    }
}

// ---------------------------------------------------------------- main

#[tokio::main(flavor = "current_thread")]
async fn main() -> datafusion::error::Result<()> {
    // Part 1: a trace of the first batches, batch size 4, on 12 rows.
    let small = columns(12);
    println!("=== Trace: batch size 4, 12 rows");
    let mut scan = Scan {
        cols: [&small.id, &small.customer_id, &small.amount],
        pos: 0,
        batch: 4,
    };
    let pred = Expr::Gt(Box::new(Expr::Column(2)), Box::new(Expr::Literal(20)));
    while let Some(b) = scan.next_batch() {
        let ids = b.cols[0].values().to_vec();
        let amounts = b.cols[2].values().to_vec();
        let keep = eval(&pred, &b);
        let sel: Vec<u32> = (0..b.len as u32)
            .filter(|&i| keep[i as usize] != 0)
            .collect();
        let doubled: Vec<i64> = sel.iter().map(|&i| amounts[i as usize] * 2).collect();
        println!("scan|id={ids:?}|amount={amounts:?}");
        println!("filter|sel={sel:?}");
        println!(
            "project|id={:?}|amount*2={doubled:?}",
            sel.iter().map(|&i| ids[i as usize]).collect::<Vec<_>>()
        );
    }

    // Part 2: the whole query, batch size 1 against 1,024.
    const N: usize = 10_000_000;
    let c = black_box(columns(N));
    let want: i64 = c.amount.iter().filter(|&&a| a > 20).map(|a| a * 2).sum();
    println!(
        "\n=== Whole query: SELECT sum(amount * 2) FROM orders WHERE amount > 20, 10,000,000 rows"
    );
    println!(
        "-- batch size|median ms|ns per row|next_batch calls per operator (scan, filter, project)"
    );
    for batch in [1, 16, 1024] {
        for c in [&SCAN_CALLS, &FILTER_CALLS, &PROJECT_CALLS] {
            c.store(0, Ordering::Relaxed);
        }
        let (sum, _) = run_sum(&c, batch);
        assert_eq!(sum, want);
        let calls = [&SCAN_CALLS, &FILTER_CALLS, &PROJECT_CALLS].map(|c| c.load(Ordering::Relaxed));
        let d = time(5, || run_sum(&c, batch));
        println!(
            "{batch}|{:.1}|{:.2}|{} {} {}",
            d.as_secs_f64() * 1e3,
            d.as_secs_f64() * 1e9 / N as f64,
            calls[0],
            calls[1],
            calls[2]
        );
    }

    // Part 3: primitives.
    println!();
    primitives();

    // Part 4: DataFusion's batches for the same query.
    let schema = Arc::new(Schema::new(vec![
        Field::new("id", DataType::Int64, false),
        Field::new("customer_id", DataType::Int64, false),
        Field::new("amount", DataType::Int64, false),
    ]));
    let batches: Vec<RecordBatch> = (0..N)
        .step_by(8192)
        .map(|s| {
            let e = (s + 8192).min(N);
            RecordBatch::try_new(
                schema.clone(),
                vec![
                    Arc::new(Int64Array::from(c.id[s..e].to_vec())),
                    Arc::new(Int64Array::from(c.customer_id[s..e].to_vec())),
                    Arc::new(Int64Array::from(c.amount[s..e].to_vec())),
                ],
            )
            .unwrap()
        })
        .collect();
    let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
    ctx.register_table(
        "orders",
        Arc::new(MemTable::try_new(schema, vec![batches])?),
    )?;
    let analyzed = ctx
        .sql("EXPLAIN ANALYZE SELECT sum(amount * 2) FROM orders WHERE amount > 20")
        .await?
        .collect()
        .await?;
    println!("\n=== DataFusion 56, one partition: EXPLAIN ANALYZE");
    println!("{}", pretty_format_batches(&analyzed)?);
    Ok(())
}
