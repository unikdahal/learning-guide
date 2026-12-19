//! Article: "Hash functions for query engines" (programs from its "Worked example", "Costs" and "In real engines"
//! sections).
//! 1. Spread: 65,536 keys of four shapes (sequential, multiples of 1024, midnight timestamps, random) into 65,536
//!    buckets by the low bits of each hash function's output; empty buckets, fullest bucket and the average number
//!    of keys a lookup compares.
//! 2. Speed: nanoseconds per key to hash 64-bit integers and 8 to 24 byte strings, a batch of 8,192 at a time
//!    with the batch in cache, including DataFusion 56's own `create_hashes` on Arrow arrays.
//! 3. Consequence: a chained hash join (the layout of the hash join article) on keys that are multiples of 1024,
//!    with the bucket taken from the low bits of the key itself, from the high bits of a multiplicative hash, and
//!    from foldhash.
//! 4. Two-column keys: combining column hashes with XOR, against DataFusion's create_hashes.
//!
//! Run: cargo run --release -p m08-joins --example hash_functions
use std::hash::{BuildHasher, DefaultHasher, Hasher};
use std::hint::black_box;
use std::sync::Arc;
use std::time::{Duration, Instant};

use datafusion::arrow::array::{ArrayRef, Int64Array, StringArray};
use datafusion::common::hash_utils::{RandomState as DfRandomState, create_hashes};
use labkit::timing::Summary;

/// splitmix64 of (i, k), used only to make test data.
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

// ---------------------------------------------------------------- the functions

const FIB: u64 = 0x9E37_79B9_7F4A_7C15;

/// The key itself: a table that takes the low bits uses k mod 2^bits.
fn identity(k: u64) -> u64 {
    k
}

/// Multiplicative (Fibonacci) hashing. Its good bits are the HIGH ones, so a table of 2^b buckets takes the top b
/// bits: see `bucket`. As a plain hash it is just the product.
fn fibonacci_high(k: u64) -> u64 {
    k.wrapping_mul(FIB)
}

/// The same product, used the wrong way: the low bits of k * FIB depend only on the low bits of k.
fn fibonacci_low(k: u64) -> u64 {
    k.wrapping_mul(FIB)
}

/// DuckDB's integer hash (`MurmurHash64` in duckdb/common/types/hash.hpp).
fn duckdb_murmur64(mut x: u64) -> u64 {
    x ^= x >> 32;
    x = x.wrapping_mul(0xd6e8_feb8_6659_fd93);
    x ^= x >> 32;
    x = x.wrapping_mul(0xd6e8_feb8_6659_fd93);
    x ^= x >> 32;
    x
}

fn foldhash_fast(k: u64) -> u64 {
    // The same build hasher DataFusion 56's create_hashes uses for one column: foldhash::fast::FixedState.
    DfRandomState::default().hash_one(k)
}

fn siphash13(k: u64) -> u64 {
    // std's default hasher (SipHash-1-3) with fixed keys.
    let mut h = DefaultHasher::new();
    h.write_u64(k);
    h.finish()
}

type HashFn = fn(u64) -> u64;

/// The bucket of `k` in a table of 2^bits buckets: the top bits for multiplicative hashing, the low bits otherwise.
fn bucket(name: &str, f: HashFn, k: u64, bits: u32) -> usize {
    if name.starts_with("multiplicative, high") {
        (f(k) >> (64 - bits)) as usize
    } else {
        (f(k) as usize) & ((1usize << bits) - 1)
    }
}
const FUNCTIONS: [(&str, HashFn); 6] = [
    ("identity (low bits of the key)", identity),
    ("multiplicative, high bits", fibonacci_high),
    ("multiplicative, low bits", fibonacci_low),
    ("DuckDB MurmurHash64", duckdb_murmur64),
    ("foldhash fast (DataFusion 56)", foldhash_fast),
    ("SipHash-1-3 (Rust std)", siphash13),
];

// ---------------------------------------------------------------- 1. spread

const BITS: u32 = 16;
const N: usize = 1 << BITS;

fn shapes() -> Vec<(&'static str, Vec<u64>)> {
    vec![
        ("sequential", (0..N as u64).collect()),
        (
            "multiples of 1024",
            (0..N as u64).map(|i| i * 1024).collect(),
        ),
        // Midnight timestamps in seconds from 2020-01-01: 86,400 = 2^7 x 675, so the low 7 bits are always 0.
        (
            "midnight timestamps",
            (0..N as u64).map(|i| 1_577_836_800 + i * 86_400).collect(),
        ),
        ("random", (0..N as u64).map(|i| rand(i, 9)).collect()),
    ]
}

fn spread() {
    println!("== {N} keys into {N} buckets by the low {BITS} bits of the hash");
    for (shape, keys) in shapes() {
        for (name, f) in FUNCTIONS {
            let mut counts = vec![0u32; N];
            for &k in &keys {
                counts[bucket(name, f, k, BITS)] += 1;
            }
            let empty = counts.iter().filter(|&&c| c == 0).count();
            let max = *counts.iter().max().expect("buckets");
            // Average keys compared by a lookup of a present key that walks its whole chain: sum(c^2) / n.
            let cmp: f64 = counts.iter().map(|&c| (c as f64) * (c as f64)).sum::<f64>() / N as f64;
            // How many buckets hold 0, 1, ..., 7 keys, and 8 or more.
            let mut hist = [0usize; 9];
            for &c in &counts {
                hist[(c as usize).min(8)] += 1;
            }
            let hist: Vec<String> = hist.iter().map(|h| h.to_string()).collect();
            println!(
                "SPREAD {shape} | {name} | empty {:.1}% | fullest {max} | compared per hit {cmp:.2} | buckets by size {}",
                100.0 * empty as f64 / N as f64,
                hist.join(" ")
            );
        }
    }
}

// ---------------------------------------------------------------- 2. speed

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// Hashing speed with the keys in cache: one batch of 8,192 keys (as a vectorized engine would hash one batch),
/// hashed again and again until `TOTAL` keys have been hashed.
const BATCH: usize = 8192;
const TOTAL: usize = 16 * 1024 * 1024;

fn speed(runs: usize) {
    println!("\n== speed: batches of {BATCH} keys in cache, {TOTAL} hashes in all");
    let keys: Vec<u64> = (0..BATCH as u64).map(|i| rand(i, 5)).collect();
    let mut out = vec![0u64; BATCH];
    let per = |t: Duration| t.as_secs_f64() * 1e9 / TOTAL as f64;
    // A macro rather than a loop over FUNCTIONS, so that each function is inlined into its own loop instead of
    // being called through a function pointer for every key.
    macro_rules! int_speed {
        ($name:expr, $f:path) => {{
            let t = time(runs, || {
                for _ in 0..TOTAL / BATCH {
                    for (o, &k) in out.iter_mut().zip(black_box(&keys)) {
                        *o = $f(k);
                    }
                    black_box(&out);
                }
            });
            println!("SPEED int | {} | {:.3} ns per key", $name, per(t));
        }};
    }
    int_speed!(FUNCTIONS[0].0, identity);
    int_speed!(FUNCTIONS[1].0, fibonacci_high);
    int_speed!(FUNCTIONS[2].0, fibonacci_low);
    int_speed!(FUNCTIONS[3].0, duckdb_murmur64);
    int_speed!(FUNCTIONS[4].0, foldhash_fast);
    int_speed!(FUNCTIONS[5].0, siphash13);
    let arr: ArrayRef = Arc::new(Int64Array::from_iter_values(keys.iter().map(|&k| k as i64)));
    let t = time(runs, || {
        for _ in 0..TOTAL / BATCH {
            create_hashes([black_box(&arr)], &DfRandomState::default(), &mut out).expect("hashes");
            black_box(&out);
        }
    });
    println!(
        "SPEED int | DataFusion create_hashes on an Int64Array | {:.3} ns per key",
        per(t)
    );
    // A check that create_hashes on one Int64 column is foldhash fast of the value.
    assert_eq!(out[7], DfRandomState::default().hash_one(keys[7] as i64));

    const ALNUM: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    let strings: Vec<String> = (0..BATCH as u64)
        .map(|i| {
            let len = 8 + (rand(i, 6) % 17) as usize;
            (0..len)
                .map(|j| ALNUM[(rand(i * 32 + j as u64, 7) % 36) as usize] as char)
                .collect()
        })
        .collect();
    macro_rules! string_speed {
        ($name:expr, $f:expr) => {{
            let f = $f;
            let t = time(runs, || {
                for _ in 0..TOTAL / BATCH {
                    for (o, s) in out.iter_mut().zip(black_box(&strings)) {
                        *o = f(s.as_bytes());
                    }
                    black_box(&out);
                }
            });
            println!("SPEED string | {} | {:.3} ns per key", $name, per(t));
        }};
    }
    string_speed!("FNV-1a (byte at a time)", fnv1a);
    string_speed!("foldhash fast", |b: &[u8]| DfRandomState::default()
        .hash_one(b));
    string_speed!("SipHash-1-3", |b: &[u8]| {
        let mut h = DefaultHasher::new();
        h.write(b);
        h.finish()
    });
    let sarr: ArrayRef = Arc::new(StringArray::from_iter_values(strings.iter()));
    let t = time(runs, || {
        for _ in 0..TOTAL / BATCH {
            create_hashes([black_box(&sarr)], &DfRandomState::default(), &mut out).expect("hashes");
            black_box(&out);
        }
    });
    println!(
        "SPEED string | DataFusion create_hashes on a StringArray | {:.3} ns per key",
        per(t)
    );
}

// ---------------------------------------------------------------- 3. consequence for a join

const JOIN_BITS: u32 = 20;
const BUILD: usize = 1 << 18;
const PROBE: usize = 1 << 20;

fn join(runs: usize) {
    println!(
        "\n== chained hash join, {} buckets: {BUILD} build keys that are multiples of 1024, {PROBE} probes",
        1 << JOIN_BITS
    );
    let build: Vec<u64> = (0..BUILD as u64).map(|i| i * 1024).collect();
    let probe: Vec<u64> = (0..PROBE as u64)
        .map(|i| build[(rand(i, 8) % BUILD as u64) as usize])
        .collect();
    let bucket_fns: [(&str, HashFn); 3] = [
        ("identity (low bits of the key)", identity),
        ("multiplicative, high bits", fibonacci_high),
        ("foldhash fast", foldhash_fast),
    ];
    for (name, f) in bucket_fns {
        let mut heads = vec![0u32; 1 << JOIN_BITS];
        let mut next = vec![0u32; BUILD];
        for (i, &k) in build.iter().enumerate() {
            let b = bucket(name, f, k, JOIN_BITS);
            next[i] = heads[b];
            heads[b] = i as u32 + 1;
        }
        let used = heads.iter().filter(|&&h| h != 0).count();
        let (mut hits, mut compared) = (0u64, 0u64);
        let t = time(runs, || {
            let (mut h, mut c) = (0u64, 0u64);
            for &k in &probe {
                let mut cur = heads[bucket(name, f, k, JOIN_BITS)];
                while cur != 0 {
                    let i = cur as usize - 1;
                    c += 1;
                    h += u64::from(build[i] == k);
                    cur = next[i];
                }
            }
            hits = black_box(h);
            compared = c;
        });
        assert_eq!(hits, PROBE as u64);
        println!(
            "JOIN {name} | buckets used {used} | compared per probe {:.2} | {:.1} ms | {:.1} ns per probe",
            compared as f64 / PROBE as f64,
            t.as_secs_f64() * 1e3,
            t.as_secs_f64() * 1e9 / PROBE as f64
        );
    }
}

// ---------------------------------------------------------------- 4. two-column keys

/// Two-column keys hashed by combining the two columns' hashes with XOR, and by DataFusion's create_hashes, which
/// hashes the second column with a hasher seeded by the first column's hash.
fn multi_column() {
    println!("\n== {N} two-column keys: distinct hash values out of {N}");
    let n = N as u64;
    let shapes: [(&str, Vec<(u64, u64)>); 3] = [
        (
            "(a, a): both columns equal",
            (0..n).map(|i| (i, i)).collect(),
        ),
        (
            "(a, b) and (b, a): swapped pairs",
            (0..n / 2).flat_map(|i| [(i, i + n), (i + n, i)]).collect(),
        ),
        (
            "(a, b): independent",
            (0..n).map(|i| (rand(i, 10), rand(i, 11))).collect(),
        ),
    ];
    for (shape, keys) in shapes {
        let f = |k: u64| DfRandomState::default().hash_one(k);
        let mut xor: Vec<u64> = keys.iter().map(|&(a, b)| f(a) ^ f(b)).collect();
        let a: ArrayRef = Arc::new(Int64Array::from_iter_values(
            keys.iter().map(|k| k.0 as i64),
        ));
        let b: ArrayRef = Arc::new(Int64Array::from_iter_values(
            keys.iter().map(|k| k.1 as i64),
        ));
        let mut df = vec![0u64; keys.len()];
        create_hashes([&a, &b], &DfRandomState::default(), &mut df).expect("hashes");
        xor.sort_unstable();
        xor.dedup();
        df.sort_unstable();
        df.dedup();
        println!(
            "MULTI {shape} | xor of column hashes {} | DataFusion create_hashes {}",
            xor.len(),
            df.len()
        );
    }
}

fn main() {
    spread();
    speed(5);
    join(5);
    multi_column();
}
