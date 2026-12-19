//! Article: "The materialization model" (programs from its "Worked example" and "In Rust" sections).
//! Runs SELECT sum(amount * 2) FROM orders WHERE amount > T three ways: column at a time with every
//! intermediate result fully materialized (as MonetDB does), as one fused loop, and in vectors of 1,024
//! values. A counting allocator records the peak memory each way needs beyond its input.
//! Run: cargo run --release -p m05-execution --example materialize
use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use labkit::timing::Summary;

// ---------------------------------------------------------------- a counting allocator

/// Wraps the system allocator and keeps the number of bytes allocated now and at the peak.
struct Counting;

static CURRENT: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: forwards to the system allocator with the caller's layout.
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            let now = CURRENT.fetch_add(layout.size(), Ordering::Relaxed) + layout.size();
            PEAK.fetch_max(now, Ordering::Relaxed);
        }
        p
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: the pointer came from `alloc` above with this layout.
        unsafe { System.dealloc(ptr, layout) };
        CURRENT.fetch_sub(layout.size(), Ordering::Relaxed);
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// Runs `f` and returns its result and the most memory it had allocated at once, beyond what existed before.
fn peak_extra<R>(f: impl FnOnce() -> R) -> (R, usize) {
    let base = CURRENT.load(Ordering::Relaxed);
    PEAK.store(base, Ordering::Relaxed);
    let r = f();
    (r, PEAK.load(Ordering::Relaxed) - base)
}

// ---------------------------------------------------------------- column at a time

/// An object id: the position of a row in its table. MonetDB's oids are 8 bytes.
type Oid = u64;

/// algebra.thetaselect: the positions of the values that pass, as a new column.
fn select_gt(col: &[i64], v: i64) -> Vec<Oid> {
    let mut out = Vec::new();
    for (i, &x) in col.iter().enumerate() {
        if x > v {
            out.push(i as Oid);
        }
    }
    out
}

/// algebra.projection: fetch the values at those positions, as a new column.
fn projection(cands: &[Oid], col: &[i64]) -> Vec<i64> {
    cands.iter().map(|&i| col[i as usize]).collect()
}

/// batcalc.*: multiply a whole column by a constant, as a new column.
fn mul(col: &[i64], k: i64) -> Vec<i64> {
    col.iter().map(|&x| x * k).collect()
}

/// aggr.sum
fn sum(col: &[i64]) -> i64 {
    col.iter().sum()
}

/// The query as a sequence of column operators, each finishing before the next starts. Every intermediate
/// is dropped as soon as nothing needs it, as MonetDB frees intermediates when their last use is done.
fn column_at_a_time(amount: &[i64], t: i64) -> i64 {
    let cands = select_gt(amount, t);
    let values = projection(&cands, amount);
    drop(cands);
    let doubled = mul(&values, 2);
    drop(values);
    sum(&doubled)
}

// ---------------------------------------------------------------- the alternatives

/// One loop, no intermediates.
fn fused(amount: &[i64], t: i64) -> i64 {
    let mut s = 0;
    for &a in amount {
        if a > t {
            s += a * 2;
        }
    }
    s
}

/// The same column operators, applied to 1,024 values at a time with buffers reused between vectors.
fn vector_at_a_time(amount: &[i64], t: i64) -> i64 {
    const V: usize = 1024;
    let mut cands: Vec<u16> = Vec::with_capacity(V);
    let mut values: Vec<i64> = Vec::with_capacity(V);
    let mut s = 0;
    for chunk in amount.chunks(V) {
        cands.clear();
        for (i, &x) in chunk.iter().enumerate() {
            if x > t {
                cands.push(i as u16);
            }
        }
        values.clear();
        values.extend(cands.iter().map(|&i| chunk[i as usize] * 2));
        s += values.iter().sum::<i64>();
    }
    s
}

// ---------------------------------------------------------------- measuring

fn data(n: usize) -> Vec<i64> {
    (0..n as i64).map(|i| 1 + (i * 31) % 100).collect()
}

fn time(runs: usize, mut f: impl FnMut() -> i64) -> Duration {
    let samples: Vec<Duration> = (0..runs)
        .map(|_| {
            let t = Instant::now();
            black_box(f());
            t.elapsed()
        })
        .collect();
    Summary::of(&samples).median
}

/// One way of running the query: the column of amounts and the threshold in, the sum out.
type Strategy = fn(&[i64], i64) -> i64;

fn report(label: &str, n: usize, t: i64, amount: &[i64]) {
    let want = fused(amount, t);
    let runs = if n <= 1_000_000 { 31 } else { 7 };
    let ways: [(&str, Strategy); 3] = [
        ("column at a time", column_at_a_time),
        ("fused loop", fused),
        ("vectors of 1,024", vector_at_a_time),
    ];
    for (name, f) in ways {
        let (got, peak) = peak_extra(|| f(black_box(amount), black_box(t)));
        assert_eq!(got, want, "{name} gave a wrong answer");
        let d = time(runs, || f(black_box(amount), black_box(t)));
        println!(
            "{label}|{n}|{t}|{name}|{:.3}|{:.2}|{peak}",
            d.as_secs_f64() * 1e3,
            d.as_secs_f64() * 1e9 / n as f64
        );
    }
}

fn main() {
    println!("-- label|rows|threshold|strategy|median ms|ns per row|peak extra bytes");
    // How the cost changes with the size of the input, 80% of rows passing.
    for n in [10_000, 100_000, 1_000_000, 10_000_000, 20_000_000] {
        let amount = black_box(data(n));
        report("size", n, 20, &amount);
    }
    // How the intermediates change with selectivity, at 10,000,000 rows.
    let amount = black_box(data(10_000_000));
    for t in [99, 90, 50, 20, 0] {
        report("selectivity", 10_000_000, t, &amount);
    }
}
