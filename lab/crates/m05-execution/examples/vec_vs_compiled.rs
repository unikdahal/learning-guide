//! Article: "Vectorization vs compilation" (programs from its "Worked example" and "In Rust" sections).
//! Two workloads from the comparison by Kersten et al. (VLDB 2018), each written the way a data-centric compiler
//! would generate it (one fused loop, values in registers) and the way a vectorized engine runs it (simple
//! primitives over vectors of 1,024 values, intermediates in small buffers):
//!  1. compute-bound: the arithmetic of TPC-H query 1, several expressions and sums per row;
//!  2. memory-bound: probing a hash table, small enough for the cache or far larger than it, with and without
//!     software prefetching.
//!
//! Run: cargo run --release -p m05-execution --example vec_vs_compiled
use std::hint::black_box;
use std::time::{Duration, Instant};

use labkit::rng::Rng;
use labkit::timing::Summary;

const N: usize = 10_000_000;
const V: usize = 1024;

fn time<R>(runs: usize, mut f: impl FnMut() -> R) -> Duration {
    let s: Vec<Duration> = (0..runs)
        .map(|_| {
            let t = Instant::now();
            black_box(f());
            t.elapsed()
        })
        .collect();
    Summary::of(&s).median
}

fn report(workload: &str, style: &str, d: Duration, rows: usize) {
    println!(
        "{workload}|{style}|{:.1}|{:.2}",
        d.as_secs_f64() * 1e3,
        d.as_secs_f64() * 1e9 / rows as f64
    );
}

// ---------------------------------------------------------------- 1. TPC-H Q1 arithmetic

/// The four sums of TPC-H query 1 that need arithmetic: sum(qty), sum(price), sum(price * (1 - disc)),
/// sum(price * (1 - disc) * (1 + tax)).
type Sums = [f64; 4];

/// Data-centric: one loop, every intermediate in a register.
fn q1_compiled(qty: &[f64], price: &[f64], disc: &[f64], tax: &[f64]) -> Sums {
    let mut s = [0.0; 4];
    for i in 0..qty.len() {
        let disc_price = price[i] * (1.0 - disc[i]);
        s[0] += qty[i];
        s[1] += price[i];
        s[2] += disc_price;
        s[3] += disc_price * (1.0 + tax[i]);
    }
    s
}

/// Vectorized: each primitive reads its inputs from and writes its output to a vector-sized buffer.
fn q1_vectorized(qty: &[f64], price: &[f64], disc: &[f64], tax: &[f64]) -> Sums {
    let mut one_minus_disc = vec![0.0; V];
    let mut disc_price = vec![0.0; V];
    let mut one_plus_tax = vec![0.0; V];
    let mut charge = vec![0.0; V];
    let mut s = [0.0; 4];
    for start in (0..qty.len()).step_by(V) {
        let end = (start + V).min(qty.len());
        let n = end - start;
        let (q, p, d, t) = (
            &qty[start..end],
            &price[start..end],
            &disc[start..end],
            &tax[start..end],
        );
        sub_const_col(1.0, d, &mut one_minus_disc[..n]);
        mul_col_col(p, &one_minus_disc[..n], &mut disc_price[..n]);
        add_const_col(1.0, t, &mut one_plus_tax[..n]);
        mul_col_col(&disc_price[..n], &one_plus_tax[..n], &mut charge[..n]);
        s[0] += sum(q);
        s[1] += sum(p);
        s[2] += sum(&disc_price[..n]);
        s[3] += sum(&charge[..n]);
    }
    s
}

// Primitives are separate functions, as in a vectorized engine: the compiler can't fuse them.
#[inline(never)]
fn sub_const_col(k: f64, a: &[f64], out: &mut [f64]) {
    for (o, x) in out.iter_mut().zip(a) {
        *o = k - x;
    }
}
#[inline(never)]
fn add_const_col(k: f64, a: &[f64], out: &mut [f64]) {
    for (o, x) in out.iter_mut().zip(a) {
        *o = k + x;
    }
}
#[inline(never)]
fn mul_col_col(a: &[f64], b: &[f64], out: &mut [f64]) {
    for ((o, x), y) in out.iter_mut().zip(a).zip(b) {
        *o = x * y;
    }
}
#[inline(never)]
fn sum(a: &[f64]) -> f64 {
    a.iter().sum()
}

// ---------------------------------------------------------------- 2. hash table probes

/// Open addressing, linear probing, key and value side by side in one 16-byte slot.
struct Table {
    slots: Vec<(i64, i64)>,
    mask: usize,
}

const EMPTY: i64 = i64::MIN;

#[inline(always)]
fn hash(k: i64) -> usize {
    (k as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) as usize
}

impl Table {
    fn build(keys: &[i64]) -> Table {
        let cap = (keys.len() * 2).next_power_of_two();
        let mut slots = vec![(EMPTY, 0); cap];
        let mask = cap - 1;
        for &k in keys {
            let mut s = (hash(k) >> 7) & mask;
            while slots[s].0 != EMPTY {
                s = (s + 1) & mask;
            }
            slots[s] = (k, k * 3);
        }
        Table { slots, mask }
    }

    #[inline(always)]
    fn slot(&self, k: i64) -> usize {
        (hash(k) >> 7) & self.mask
    }

    #[inline(always)]
    fn get_from(&self, mut s: usize, k: i64) -> i64 {
        loop {
            let (key, val) = self.slots[s];
            if key == k {
                return val;
            }
            if key == EMPTY {
                return 0;
            }
            s = (s + 1) & self.mask;
        }
    }
}

#[inline(always)]
fn prefetch(t: &Table, s: usize) {
    #[cfg(target_arch = "x86_64")]
    // SAFETY: prefetching is only a hint to the processor, and the address is inside the table.
    unsafe {
        std::arch::x86_64::_mm_prefetch(
            t.slots.as_ptr().add(s) as *const i8,
            std::arch::x86_64::_MM_HINT_T0,
        );
    }
}

/// Data-centric: hash, probe and add up, one row at a time.
fn probe_compiled(t: &Table, probes: &[i64]) -> i64 {
    let mut total = 0;
    for &k in probes {
        total += t.get_from(t.slot(k), k);
    }
    total
}

/// Data-centric with a prefetch a fixed distance ahead: while probing row i, ask for row i + 16's slot.
fn probe_compiled_prefetch(t: &Table, probes: &[i64]) -> i64 {
    const AHEAD: usize = 16;
    let mut total = 0;
    for i in 0..probes.len() {
        if let Some(&k) = probes.get(i + AHEAD) {
            prefetch(t, t.slot(k));
        }
        let k = probes[i];
        total += t.get_from(t.slot(k), k);
    }
    total
}

/// How a vectorized probe asks the memory system for its slots ahead of time.
#[derive(Clone, Copy, PartialEq)]
enum Prefetch {
    None,
    /// Prefetch every slot of the vector, then look them all up.
    WholeVector,
    /// While looking up slot i of the vector, prefetch slot i + 16.
    Ahead16,
}

/// Vectorized: one loop computes the slots for a whole vector, a second loop looks them all up.
fn probe_vectorized(t: &Table, probes: &[i64], mode: Prefetch) -> i64 {
    let mut slots = vec![0usize; V];
    let mut total = 0;
    for chunk in probes.chunks(V) {
        let n = chunk.len();
        for (s, &k) in slots.iter_mut().zip(chunk) {
            *s = t.slot(k);
        }
        if mode == Prefetch::WholeVector {
            for &s in &slots[..n] {
                prefetch(t, s);
            }
        }
        for i in 0..n {
            if mode == Prefetch::Ahead16 && i + 16 < n {
                prefetch(t, slots[i + 16]);
            }
            total += t.get_from(slots[i], chunk[i]);
        }
    }
    total
}

// ---------------------------------------------------------------- 3. a chained hash table

/// Chaining, as HyPer's and many engines' join tables do: a directory of bucket heads, and entries elsewhere
/// in memory, each pointing to the next entry in its bucket. A lookup makes two dependent memory accesses.
struct Chained {
    heads: Vec<u32>,
    entries: Vec<(i64, i64, u32)>,
    mask: usize,
}

const NIL: u32 = u32::MAX;

impl Chained {
    fn build(keys: &[i64]) -> Chained {
        let cap = keys.len().next_power_of_two();
        let mut heads = vec![NIL; cap];
        let mut entries = Vec::with_capacity(keys.len());
        for &k in keys {
            let b = (hash(k) >> 7) & (cap - 1);
            entries.push((k, k * 3, heads[b]));
            heads[b] = (entries.len() - 1) as u32;
        }
        Chained {
            heads,
            entries,
            mask: cap - 1,
        }
    }

    #[inline(always)]
    fn bucket(&self, k: i64) -> usize {
        (hash(k) >> 7) & self.mask
    }

    #[inline(always)]
    fn walk(&self, mut e: u32, k: i64) -> i64 {
        while e != NIL {
            let (key, val, next) = self.entries[e as usize];
            if key == k {
                return val;
            }
            e = next;
        }
        0
    }
}

/// Data-centric: for each row, read its bucket head, then walk the chain.
fn chained_compiled(t: &Chained, probes: &[i64]) -> i64 {
    let mut total = 0;
    for &k in probes {
        total += t.walk(t.heads[t.bucket(k)], k);
    }
    total
}

/// Vectorized: read the bucket heads for a whole vector first, then walk all the chains.
fn chained_vectorized(t: &Chained, probes: &[i64]) -> i64 {
    let mut heads = vec![0u32; V];
    let mut total = 0;
    for chunk in probes.chunks(V) {
        for (h, &k) in heads.iter_mut().zip(chunk) {
            *h = t.heads[t.bucket(k)];
        }
        for (&h, &k) in heads.iter().zip(chunk) {
            total += t.walk(h, k);
        }
    }
    total
}

fn main() {
    let mut rng = Rng::new(7);
    // 1. TPC-H Q1 arithmetic over 10,000,000 rows.
    let qty: Vec<f64> = (0..N).map(|_| 1.0 + rng.below(50) as f64).collect();
    let price: Vec<f64> = (0..N)
        .map(|_| 900.0 + rng.below(100_000) as f64 / 100.0)
        .collect();
    let disc: Vec<f64> = (0..N).map(|_| rng.below(11) as f64 / 100.0).collect();
    let tax: Vec<f64> = (0..N).map(|_| rng.below(9) as f64 / 100.0).collect();
    let a = q1_compiled(&qty, &price, &disc, &tax);
    let b = q1_vectorized(&qty, &price, &disc, &tax);
    for k in 0..4 {
        assert!(
            (a[k] - b[k]).abs() / a[k] < 1e-9,
            "the two Q1 versions disagree"
        );
    }
    println!("-- workload|style|median ms|ns per row");
    let d = time(9, || q1_compiled(black_box(&qty), &price, &disc, &tax));
    report("TPC-H Q1 arithmetic", "compiled (fused loop)", d, N);
    let d = time(9, || q1_vectorized(black_box(&qty), &price, &disc, &tax));
    report("TPC-H Q1 arithmetic", "vectorized (primitives)", d, N);
    drop((qty, price, disc, tax));

    // 2. Probing: 10,000,000 lookups of keys that are all in the table, in random order.
    let tables = [("65,536 keys", 65_536usize), ("8,388,608 keys", 8_388_608)];
    for (label, keys) in tables {
        let build: Vec<i64> = (0..keys as i64).collect();
        let table = Table::build(&build);
        let probes: Vec<i64> = (0..N).map(|_| rng.below(keys as u64) as i64).collect();
        let want = probe_compiled(&table, &probes);
        let workload = format!("hash probe, {label}");
        let d = time(7, || probe_compiled(&table, black_box(&probes)));
        report(&workload, "compiled (fused loop)", d, N);
        assert_eq!(probe_compiled_prefetch(&table, &probes), want);
        let d = time(7, || probe_compiled_prefetch(&table, black_box(&probes)));
        report(&workload, "compiled, prefetch 16 ahead", d, N);
        let styles = [
            ("vectorized (primitives)", Prefetch::None),
            ("vectorized, prefetch whole vector", Prefetch::WholeVector),
            ("vectorized, prefetch 16 ahead", Prefetch::Ahead16),
        ];
        for (style, mode) in styles {
            assert_eq!(probe_vectorized(&table, &probes, mode), want);
            let d = time(7, || probe_vectorized(&table, black_box(&probes), mode));
            report(&workload, style, d, N);
        }
        // The same keys in a chained table, entries inserted in random order.
        let mut shuffled = build.clone();
        for i in (1..shuffled.len()).rev() {
            shuffled.swap(i, rng.below(i as u64 + 1) as usize);
        }
        drop(table);
        let chained = Chained::build(&shuffled);
        assert_eq!(chained_compiled(&chained, &probes), want);
        assert_eq!(chained_vectorized(&chained, &probes), want);
        let workload = format!("chained hash probe, {label}");
        let d = time(7, || chained_compiled(&chained, black_box(&probes)));
        report(&workload, "compiled (fused loop)", d, N);
        let d = time(7, || chained_vectorized(&chained, black_box(&probes)));
        report(&workload, "vectorized (two stages)", d, N);
    }
}
