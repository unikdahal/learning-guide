//! Article: "Operator fusion and specialization" (programs from its "Worked example" and "In Rust" sections).
//! 1. Fusion: SELECT sum(x) WHERE x > K, with x = (a + b) * c - d, computed by separate primitives per
//!    operator, by one fused expression primitive, and by one fully fused loop; DataFusion 56 for reference.
//! 2. Specialization on the operator and operand: a + b with the operator chosen per value or per vector,
//!    and a + 5 with the constant broadcast into a vector or kept as a scalar.
//! 3. Specialization on nulls: a + b over Arrow-style validity bitmaps, branching per value, combining
//!    bitmaps word by word, or skipping the bitmaps when there are no nulls.
//!    Parts 2 and 3 repeat one cache-resident vector, so they measure computation rather than memory.
//! 4. Code size: the same add/sub/mul kernels instantiated for 10 types, 2 operand shapes and 2 null modes;
//!    python/fusion_code_size.py sums their machine code from the binary's symbol table.
//!
//! Run: cargo run --release -p m05-execution --example fusion
use std::hint::black_box;
use std::sync::Arc;
use std::time::{Duration, Instant};

use datafusion::arrow::array::{ArrayRef, Int64Array};
use datafusion::arrow::datatypes::{DataType, Field, Schema};
use datafusion::arrow::record_batch::RecordBatch;
use datafusion::datasource::MemTable;
use datafusion::error::Result;
use datafusion::prelude::*;
use labkit::timing::Summary;

const ROWS: usize = 1 << 24; // 16,777,216
const V: usize = 1024;
const K: i64 = 5_000_000_000;

fn columns() -> [Vec<i64>; 4] {
    let make = |m: u64, s: u32| {
        (0..ROWS as u64)
            .map(|i| ((i.wrapping_mul(m) >> s) % 100_000) as i64)
            .collect::<Vec<_>>()
    };
    [
        make(0x9E37_79B9_7F4A_7C15, 20),
        make(0xD6E8_FEB8_6659_FD93, 24),
        make(0xA076_1D64_78BD_642F, 28),
        make(0xE703_7ED1_A0B4_28DB, 16),
    ]
}

// ---------------------------------------------------------------- 1. fusion

#[inline(never)]
fn p_add(a: &[i64], b: &[i64], out: &mut [i64]) {
    for ((o, x), y) in out.iter_mut().zip(a).zip(b) {
        *o = x + y;
    }
}
#[inline(never)]
fn p_mul(a: &[i64], b: &[i64], out: &mut [i64]) {
    for ((o, x), y) in out.iter_mut().zip(a).zip(b) {
        *o = x * y;
    }
}
#[inline(never)]
fn p_sub(a: &[i64], b: &[i64], out: &mut [i64]) {
    for ((o, x), y) in out.iter_mut().zip(a).zip(b) {
        *o = x - y;
    }
}
/// x > k, as a selection vector of positions.
#[inline(never)]
fn p_gt(x: &[i64], k: i64, sel: &mut [u32]) -> usize {
    let mut n = 0;
    for (i, &v) in x.iter().enumerate() {
        sel[n] = i as u32;
        n += usize::from(v > k);
    }
    n
}
#[inline(never)]
fn p_sum_sel(x: &[i64], sel: &[u32]) -> i64 {
    sel.iter().map(|&i| x[i as usize]).sum()
}
/// (a + b) * c - d in one primitive.
#[inline(never)]
fn p_expr(a: &[i64], b: &[i64], c: &[i64], d: &[i64], out: &mut [i64]) {
    for i in 0..out.len() {
        out[i] = (a[i] + b[i]) * c[i] - d[i];
    }
}

fn unfused(cols: [&[i64]; 4]) -> i64 {
    let [a, b, c, d] = cols;
    let rows = a.len();
    let (mut t1, mut t2, mut t3) = (vec![0; V], vec![0; V], vec![0; V]);
    let mut sel = vec![0u32; V];
    let mut total = 0;
    for s in (0..rows).step_by(V) {
        let e = (s + V).min(rows);
        let n = e - s;
        p_add(&a[s..e], &b[s..e], &mut t1[..n]);
        p_mul(&t1[..n], &c[s..e], &mut t2[..n]);
        p_sub(&t2[..n], &d[s..e], &mut t3[..n]);
        let k = p_gt(&t3[..n], K, &mut sel);
        total += p_sum_sel(&t3[..n], &sel[..k]);
    }
    total
}

fn fused_expression(cols: [&[i64]; 4]) -> i64 {
    let [a, b, c, d] = cols;
    let rows = a.len();
    let mut x = vec![0; V];
    let mut sel = vec![0u32; V];
    let mut total = 0;
    for s in (0..rows).step_by(V) {
        let e = (s + V).min(rows);
        let n = e - s;
        p_expr(&a[s..e], &b[s..e], &c[s..e], &d[s..e], &mut x[..n]);
        let k = p_gt(&x[..n], K, &mut sel);
        total += p_sum_sel(&x[..n], &sel[..k]);
    }
    total
}

#[inline(never)]
fn fully_fused(cols: [&[i64]; 4]) -> i64 {
    let [a, b, c, d] = cols;
    let rows = a.len();
    let mut total = 0;
    for i in 0..rows {
        let x = (a[i] + b[i]) * c[i] - d[i];
        total += if x > K { x } else { 0 };
    }
    total
}

async fn datafusion(cols: &[Vec<i64>; 4]) -> Result<(i64, Duration)> {
    let schema = Arc::new(Schema::new(
        ["a", "b", "c", "d"]
            .map(|n| Field::new(n, DataType::Int64, false))
            .to_vec(),
    ));
    let batches: Vec<RecordBatch> = (0..ROWS)
        .step_by(8192)
        .map(|s| {
            let e = (s + 8192).min(ROWS);
            let arrays: Vec<ArrayRef> = cols
                .iter()
                .map(|c| Arc::new(Int64Array::from(c[s..e].to_vec())) as ArrayRef)
                .collect();
            RecordBatch::try_new(Arc::clone(&schema), arrays)
        })
        .collect::<std::result::Result<_, _>>()?;
    let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
    ctx.register_table("t", Arc::new(MemTable::try_new(schema, vec![batches])?))?;
    let sql = format!("SELECT sum((a + b) * c - d) AS s FROM t WHERE (a + b) * c - d > {K}");
    let df = ctx.sql(&sql).await?;
    let t = Instant::now();
    let out = df.collect().await?;
    let elapsed = t.elapsed();
    let s = out[0]
        .column(0)
        .as_any()
        .downcast_ref::<Int64Array>()
        .expect("sum")
        .value(0);
    Ok((s, elapsed))
}

// ---------------------------------------------------------------- 2. operator and operand specialization

#[derive(Clone, Copy)]
enum Op {
    Add,
    Sub,
    Mul,
}

/// The operator is looked up for every value.
#[inline(never)]
fn per_value_dispatch(op: Op, a: &[i64], b: &[i64], out: &mut [i64]) {
    for ((o, &x), &y) in out.iter_mut().zip(a).zip(b) {
        *o = match black_box(op) {
            Op::Add => x + y,
            Op::Sub => x - y,
            Op::Mul => x * y,
        };
    }
}

/// The operator is looked up once per vector; each arm is a specialized loop.
#[inline(never)]
fn per_vector_dispatch(op: Op, a: &[i64], b: &[i64], out: &mut [i64]) {
    match op {
        Op::Add => p_add(a, b, out),
        Op::Sub => p_sub(a, b, out),
        Op::Mul => p_mul(a, b, out),
    }
}

/// a + k with the constant kept as a scalar.
#[inline(never)]
fn add_scalar(a: &[i64], k: i64, out: &mut [i64]) {
    for (o, x) in out.iter_mut().zip(a) {
        *o = x + k;
    }
}

/// Calls `f` once per vector for ROWS rows in all, always on the first vector: the data stays in the
/// cache, as a vector produced by the previous operator would, so the timings measure computation.
fn run_vectors(f: &mut dyn FnMut(usize, usize)) {
    for _ in (0..ROWS).step_by(V) {
        f(0, V);
    }
}

// ---------------------------------------------------------------- 3. nulls

/// A column with an Arrow-style validity bitmap: bit i set means value i is valid.
struct Nullable {
    values: Vec<i64>,
    valid: Vec<u64>,
    nulls: usize,
}

fn nullable(values: &[i64], null_every: Option<u64>) -> Nullable {
    let mut valid = vec![u64::MAX; values.len().div_ceil(64)];
    let mut nulls = 0;
    if let Some(m) = null_every {
        for i in 0..values.len() {
            if (i as u64)
                .wrapping_mul(0x9E37_79B9_7F4A_7C15)
                .is_multiple_of(m)
            {
                valid[i / 64] &= !(1 << (i % 64));
                nulls += 1;
            }
        }
    }
    Nullable {
        values: values.to_vec(),
        valid,
        nulls,
    }
}

/// Branch on each value's validity, as row-at-a-time code with NULL checks does.
#[inline(never)]
fn add_branchy(a: &Nullable, b: &Nullable, out: &mut [i64], valid: &mut [u64]) {
    valid.fill(0);
    for i in 0..out.len() {
        let (va, vb) = (
            (a.valid[i / 64] >> (i % 64)) & 1,
            (b.valid[i / 64] >> (i % 64)) & 1,
        );
        if va == 1 && vb == 1 {
            out[i] = a.values[i] + b.values[i];
            valid[i / 64] |= 1 << (i % 64);
        }
    }
}

/// Compute every slot, nulls included, and AND the bitmaps 64 values at a time (Arrow's approach).
#[inline(never)]
fn add_bitmap(a: &Nullable, b: &Nullable, out: &mut [i64], valid: &mut [u64]) {
    p_add(&a.values, &b.values, out);
    for ((v, x), y) in valid.iter_mut().zip(&a.valid).zip(&b.valid) {
        *v = x & y;
    }
}

/// If neither input has nulls, skip the bitmaps entirely.
#[inline(never)]
fn add_specialized(a: &Nullable, b: &Nullable, out: &mut [i64], valid: &mut [u64]) {
    if a.nulls == 0 && b.nulls == 0 {
        p_add(&a.values, &b.values, out);
        valid.fill(u64::MAX);
    } else {
        add_bitmap(a, b, out, valid);
    }
}

// ---------------------------------------------------------------- 4. code size: one kernel, many instances

pub mod spec {
    use std::ops::{Add, Mul, Sub};

    pub trait Num:
        Copy + Add<Output = Self> + Sub<Output = Self> + Mul<Output = Self> + Default
    {
    }
    impl<T: Copy + Add<Output = T> + Sub<Output = T> + Mul<Output = T> + Default> Num for T {}

    /// One generic kernel. The compiler emits a separate copy for every combination of
    /// element type, operator, operand shape and null mode it is used with.
    #[inline(never)]
    pub fn kernel<T: Num, const OP: u8, const SCALAR_B: bool, const NULLS: bool>(
        a: &[T],
        b: &[T],
        valid: &[u64],
        out: &mut [T],
    ) {
        for i in 0..out.len() {
            if NULLS && (valid[i / 64] >> (i % 64)) & 1 == 0 {
                out[i] = T::default();
                continue;
            }
            let y = if SCALAR_B { b[0] } else { b[i] };
            out[i] = match OP {
                0 => a[i] + y,
                1 => a[i] - y,
                _ => a[i] * y,
            };
        }
    }

    macro_rules! all_shapes {
        ($t:ty, $a:expr, $b:expr, $v:expr, $o:expr) => {{
            kernel::<$t, 0, false, false>($a, $b, $v, $o);
            kernel::<$t, 1, false, false>($a, $b, $v, $o);
            kernel::<$t, 2, false, false>($a, $b, $v, $o);
            kernel::<$t, 0, true, false>($a, $b, $v, $o);
            kernel::<$t, 1, true, false>($a, $b, $v, $o);
            kernel::<$t, 2, true, false>($a, $b, $v, $o);
            kernel::<$t, 0, false, true>($a, $b, $v, $o);
            kernel::<$t, 1, false, true>($a, $b, $v, $o);
            kernel::<$t, 2, false, true>($a, $b, $v, $o);
            kernel::<$t, 0, true, true>($a, $b, $v, $o);
            kernel::<$t, 1, true, true>($a, $b, $v, $o);
            kernel::<$t, 2, true, true>($a, $b, $v, $o);
        }};
    }

    /// Instantiates and runs every combination once, so that none is optimized away.
    pub fn instantiate_all() -> usize {
        macro_rules! ty {
            ($t:ty) => {{
                let a = vec![<$t>::default(); 128];
                let b = vec![<$t>::default(); 128];
                let v = vec![u64::MAX; 2];
                let mut o = vec![<$t>::default(); 128];
                all_shapes!($t, &a, &b, &v, &mut o);
                std::hint::black_box(&o);
            }};
        }
        ty!(i8);
        ty!(i16);
        ty!(i32);
        ty!(i64);
        ty!(u8);
        ty!(u16);
        ty!(u32);
        ty!(u64);
        ty!(f32);
        ty!(f64);
        10 * 3 * 2 * 2
    }
}

// ---------------------------------------------------------------- main

fn time(runs: usize, mut f: impl FnMut() -> i64) -> (i64, Vec<Duration>) {
    let mut out = 0;
    let times = (0..runs)
        .map(|_| {
            let t = Instant::now();
            out = black_box(f());
            t.elapsed()
        })
        .collect();
    (out, times)
}

fn ns(d: &[Duration]) -> String {
    let s = Summary::of(d);
    let per = |x: Duration| x.as_secs_f64() * 1e9 / ROWS as f64;
    format!(
        "{:.2} ns/row (min {:.2}, max {:.2})",
        per(s.median),
        per(s.min),
        per(s.max)
    )
}

fn main() -> Result<()> {
    let runs = 9;
    let cols = columns();
    println!("{ROWS} rows of four i64 columns; vectors of {V}; medians of {runs} runs\n");

    // 1. Fusion.
    let all = [&cols[0][..], &cols[1][..], &cols[2][..], &cols[3][..]];
    let (r1, t1) = time(runs, || unfused(all));
    let (r2, t2) = time(runs, || fused_expression(all));
    let (r3, t3) = time(runs, || fully_fused(all));
    // The same on one cache-resident vector, ROWS / V times: computation without memory traffic.
    let one = [&cols[0][..V], &cols[1][..V], &cols[2][..V], &cols[3][..V]];
    let repeat =
        |f: fn([&[i64]; 4]) -> i64| move || (0..ROWS / V).map(|_| f(black_box(one))).sum::<i64>();
    let (q1, c1) = time(runs, repeat(unfused));
    let (q2, c2) = time(runs, repeat(fused_expression));
    let (q3, c3) = time(runs, repeat(fully_fused));
    assert!(q1 == q2 && q2 == q3, "fusion results differ in cache");
    assert!(r1 == r2 && r2 == r3, "fusion results differ");
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("runtime");
    let mut tdf = Vec::new();
    let mut rdf = 0;
    for _ in 0..runs {
        let (s, t) = rt.block_on(datafusion(&cols))?;
        rdf = s;
        tdf.push(t);
    }
    assert_eq!(rdf, r1, "DataFusion result differs");
    println!("FUSION separate primitives (5 per vector) | {}", ns(&t1));
    println!(
        "FUSION one expression primitive (3 per vector) | {}",
        ns(&t2)
    );
    println!("FUSION one loop | {}", ns(&t3));
    println!("FUSION in cache, separate primitives | {}", ns(&c1));
    println!("FUSION in cache, one expression primitive | {}", ns(&c2));
    println!("FUSION in cache, one loop | {}", ns(&c3));
    println!("FUSION DataFusion 56, one partition | {}", ns(&tdf));
    println!();

    // 2. Operator and operand specialization. First check both dispatch styles agree for every operator.
    let [a, b, ..] = &cols;
    for op in [Op::Add, Op::Sub, Op::Mul] {
        let (mut x, mut y) = (vec![0i64; V], vec![0i64; V]);
        per_value_dispatch(op, &a[..V], &b[..V], &mut x);
        per_vector_dispatch(op, &a[..V], &b[..V], &mut y);
        assert_eq!(x, y);
    }
    let mut out = vec![0i64; ROWS];
    let mut times = [vec![], vec![], vec![], vec![], vec![]];
    let mut check = [0i64; 5];
    for _ in 0..runs {
        let t = Instant::now();
        run_vectors(&mut |s, e| per_value_dispatch(Op::Add, &a[s..e], &b[s..e], &mut out[s..e]));
        times[0].push(t.elapsed());
        check[0] = out.iter().sum();
        let t = Instant::now();
        run_vectors(&mut |s, e| per_vector_dispatch(Op::Add, &a[s..e], &b[s..e], &mut out[s..e]));
        times[1].push(t.elapsed());
        check[1] = out.iter().sum();
        // a + 5: broadcast the constant into a vector, or keep it as a scalar.
        let t = Instant::now();
        let mut five = vec![0i64; V];
        run_vectors(&mut |s, e| {
            five[..e - s].fill(5);
            p_add(&a[s..e], &five[..e - s], &mut out[s..e]);
        });
        times[2].push(t.elapsed());
        check[2] = out.iter().sum();
        let t = Instant::now();
        run_vectors(&mut |s, e| add_scalar(&a[s..e], 5, &mut out[s..e]));
        times[3].push(t.elapsed());
        check[3] = out.iter().sum();
        let t = Instant::now();
        run_vectors(&mut |s, e| {
            spec::kernel::<i64, 0, true, false>(&a[s..e], &[5], &[], &mut out[s..e])
        });
        times[4].push(t.elapsed());
        check[4] = out.iter().sum();
    }
    assert!(
        check[0] == check[1] && check[2] == check[3] && check[3] == check[4],
        "specialization results differ"
    );
    println!("SPEC a + b, operator chosen per value | {}", ns(&times[0]));
    println!("SPEC a + b, operator chosen per vector | {}", ns(&times[1]));
    println!(
        "SPEC a + 5, constant broadcast into a vector | {}",
        ns(&times[2])
    );
    println!("SPEC a + 5, constant kept as a scalar | {}", ns(&times[3]));
    println!(
        "SPEC a + 5, generic kernel instance for a scalar | {}",
        ns(&times[4])
    );
    println!();

    // 3. Nulls, on one cache-resident vector of V rows, ROWS / V times.
    let mut valid = vec![0u64; V / 64];
    let mut vout = vec![0i64; V];
    for (label, every) in [("no nulls", None), ("10% nulls", Some(10))] {
        let (na, nb) = (
            nullable(&a[..V], every),
            nullable(&b[..V], every.map(|m| m + 1)),
        );
        let mut t = [vec![], vec![], vec![]];
        let mut sums = [0i64; 3];
        for _ in 0..runs {
            for (k, f) in [
                add_branchy as fn(&Nullable, &Nullable, &mut [i64], &mut [u64]),
                add_bitmap,
                add_specialized,
            ]
            .iter()
            .enumerate()
            {
                vout.fill(0);
                let s = Instant::now();
                for _ in 0..ROWS / V {
                    f(&na, &nb, &mut vout, &mut valid);
                    black_box(&vout);
                }
                t[k].push(s.elapsed());
                // Sum of the valid results, to check that all three agree.
                sums[k] = (0..V)
                    .filter(|&i| (valid[i / 64] >> (i % 64)) & 1 == 1)
                    .map(|i| vout[i])
                    .sum();
            }
        }
        assert!(
            sums[0] == sums[1] && sums[1] == sums[2],
            "null handling differs"
        );
        println!(
            "NULLS {label} ({} and {} nulls) | branch per value {} | AND the bitmaps {} | skip bitmaps when none {}",
            na.nulls,
            nb.nulls,
            ns(&t[0]),
            ns(&t[1]),
            ns(&t[2])
        );
    }
    println!();

    // 4. Code size.
    println!(
        "CODE {} instances of spec::kernel (10 types x 3 operators x 2 operand shapes x 2 null modes)",
        spec::instantiate_all()
    );
    println!(
        "     run: python3 crates/m05-execution/python/fusion_code_size.py target/release/examples/fusion"
    );
    Ok(())
}
