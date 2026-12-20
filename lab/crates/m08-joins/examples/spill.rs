//! Article: "Spilling hash joins" (programs from its "Worked example" and "Measured" sections).
//! A partitioned hash join with a memory budget, in rows of build side that one partition's table may hold:
//!   - a partition within the budget is joined in memory;
//!   - a larger one is partitioned again with the next 4 bits of the hash (recursive partitioning);
//!   - if partitioning again makes no progress (every row lands in one sub-partition, as with a single key), the join
//!     swaps sides when the probe partition fits (role reversal), and otherwise joins the build partition in chunks
//!     that fit, reading the probe partition once per chunk.
//! 1. Traced on 14 build rows with a budget of 4.
//! 2. At scale: 4,194,304 build rows and 16,777,216 probe rows with a budget of 262,144 build rows (4 MiB of rows),
//!    uniform keys and with one key repeated 1,048,576 times on the build side. Partitioning happens in memory here;
//!    the rows each level copies are what a spilling join would write to disk.
//!
//! Run: cargo run --release -p m08-joins --example spill
use std::hint::black_box;
use std::time::{Duration, Instant};

use labkit::timing::Summary;

const BUILD_ROWS: usize = 4_194_304;
const PROBE_ROWS: usize = 16_777_216;
const BITS: u32 = 4;

/// splitmix64 of (i, k): a well-mixed 64-bit value for row i of stream k.
fn rand(i: u64, k: u64) -> u64 {
    let mut z = i
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(k.wrapping_mul(0xD1B5_4A32_D192_ED03));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn hash(k: i64) -> u64 {
    (k as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

type Row = (i64, i64);

/// The partition of a key at recursion depth `depth`: 4 bits of the hash, taken further down at each level.
fn part(k: i64, depth: u32) -> usize {
    ((hash(k) << (BITS * depth)) >> (64 - BITS)) as usize
}

#[derive(Default)]
struct Stats {
    depth: u32,
    in_memory: usize,
    reversed: usize,
    chunked: usize,
    chunks: usize,
    probe_rescans: u64,
    copied_rows: u64,
    largest_table: usize,
    rows: u64,
    sum: u64,
}

/// An in-memory join of one partition, with the table on `build`. `swap` says whether `build` is the original probe
/// side, so that the digest multiplies the same payloads.
fn join_in_memory(build: &[Row], probe: &[Row], st: &mut Stats) {
    let bits = build.len().next_power_of_two().trailing_zeros().max(2);
    let mut heads = vec![0u32; 1 << bits];
    let mut next = vec![0u32; build.len()];
    // Buckets from the low bits of the hash: the high bits chose the partitions.
    let bucket = |k: i64| (hash(k) as usize) & ((1 << bits) - 1);
    for (i, r) in build.iter().enumerate() {
        let b = bucket(r.0);
        next[i] = heads[b];
        heads[b] = i as u32 + 1;
    }
    st.largest_table = st.largest_table.max(build.len());
    for &(k, v) in probe {
        let mut c = heads[bucket(k)];
        while c != 0 {
            let i = c as usize - 1;
            if build[i].0 == k {
                st.rows += 1;
                st.sum = st
                    .sum
                    .wrapping_add((build[i].1 as u64).wrapping_mul(v as u64));
            }
            c = next[i];
        }
    }
}

fn n_rows(n: usize, what: &str) -> String {
    format!("{n} {what} row{}", if n == 1 { "" } else { "s" })
}

fn split(rows: &[Row], depth: u32) -> Vec<Vec<Row>> {
    let mut out: Vec<Vec<Row>> = (0..1 << BITS).map(|_| Vec::new()).collect();
    for &r in rows {
        out[part(r.0, depth)].push(r);
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn spill_join(
    build: &[Row],
    probe: &[Row],
    depth: u32,
    max_depth: u32,
    budget: usize,
    st: &mut Stats,
    path: &str,
    trace: bool,
) {
    macro_rules! say {
        ($($a:tt)*) => { if trace { println!("TRACE {}", format!($($a)*)); } };
    }
    st.depth = st.depth.max(depth);
    if build.len() <= budget {
        say!(
            "{path}: {}, within the budget of {budget}: join in memory against {}",
            n_rows(build.len(), "build"),
            n_rows(probe.len(), "probe")
        );
        st.in_memory += 1;
        join_in_memory(build, probe, st);
        return;
    }
    let single_key = build.iter().all(|r| r.0 == build[0].0);
    if depth < max_depth && !single_key {
        say!(
            "{path}: {} build rows exceed the budget of {budget}: partition both sides again, 16 ways",
            build.len()
        );
        st.copied_rows += (build.len() + probe.len()) as u64;
        let (bs, ps) = (split(build, depth), split(probe, depth));
        for (i, (b, p)) in bs.iter().zip(&ps).enumerate() {
            if !b.is_empty() || !p.is_empty() {
                spill_join(
                    b,
                    p,
                    depth + 1,
                    max_depth,
                    budget,
                    st,
                    &format!("{path}.{i}"),
                    trace,
                );
            }
        }
        return;
    }
    let why = if single_key {
        "all one key, so no hash can split them"
    } else {
        "the recursion limit is reached"
    };
    if probe.len() <= budget {
        say!(
            "{path}: {}, {why}; the probe side has only {}: swap sides and build on it",
            n_rows(build.len(), "build"),
            n_rows(probe.len(), "probe")
        );
        st.reversed += 1;
        // The digest multiplies build payload by probe payload; swapping the arguments keeps the product the same.
        join_in_memory(probe, build, st);
        return;
    }
    let chunks = build.len().div_ceil(budget);
    say!(
        "{path}: {} build rows, {why}, and {} probe rows: join {chunks} chunks of up to {budget} build rows, reading the probe rows once per chunk",
        build.len(),
        probe.len()
    );
    st.chunked += 1;
    st.chunks += chunks;
    st.probe_rescans += (chunks * probe.len()) as u64;
    for c in build.chunks(budget) {
        join_in_memory(c, probe, st);
    }
}

fn traced() {
    // Keys chosen by their partitions: five keys that share a partition (split again at depth 1), key 7 six times
    // with five probe rows (too many to swap sides: joined in chunks), key 2 five times with one probe row (sides
    // swapped), and two keys alone in their partitions.
    let p7 = part(7, 0);
    let p2 = part(2, 0);
    let target = (0..16)
        .find(|&q| q != p7 && q != p2)
        .expect("a free partition");
    let shared: Vec<i64> = (100..).filter(|&k| part(k, 0) == target).take(5).collect();
    let loners: Vec<i64> = (100..)
        .filter(|&k| ![p7, p2, target].contains(&part(k, 0)))
        .take(2)
        .collect();
    let mut bkeys = vec![7; 6];
    bkeys.extend([2; 5]);
    bkeys.extend(&shared);
    bkeys.extend(&loners);
    let mut pkeys = vec![7; 5];
    pkeys.extend([2, shared[0], shared[3], loners[1]]);
    let build: Vec<Row> = bkeys
        .iter()
        .enumerate()
        .map(|(i, &k)| (k, i as i64))
        .collect();
    let probe: Vec<Row> = pkeys
        .iter()
        .enumerate()
        .map(|(i, &k)| (k, 10 + i as i64))
        .collect();
    println!("== A spilling hash join, budget 4 build rows per table");
    println!("TRACE build keys {:?}", bkeys);
    println!("TRACE probe keys {:?}", pkeys);
    let mut st = Stats::default();
    spill_join(&build, &probe, 0, 3, 4, &mut st, "all", true);
    // Check against a plain nested loop.
    let (mut n, mut s) = (0u64, 0u64);
    for &(pk, pv) in &probe {
        for &(bk, bv) in &build {
            if pk == bk {
                n += 1;
                s = s.wrapping_add((bv as u64).wrapping_mul(pv as u64));
            }
        }
    }
    assert_eq!((st.rows, st.sum), (n, s));
    println!("RESULT rows {} | agrees with a nested loop", st.rows);
}

fn scale(runs: usize) {
    let probe: Vec<Row> = (0..PROBE_ROWS as u64)
        .map(|i| {
            if i < 16 {
                7
            } else {
                (rand(i, 3) % (2 * BUILD_ROWS as u64)) as i64 * 2 + 1
            }
        })
        .zip((0..PROBE_ROWS as u64).map(|i| (rand(i, 4) % 1000) as i64))
        .collect();
    let budget = 262_144;
    println!(
        "\n== At scale: {BUILD_ROWS} build rows, {PROBE_ROWS} probe rows, budget {budget} build rows per table"
    );
    for (label, hot, max_depth) in [
        ("uniform", 0usize, 4u32),
        ("one key 1048576 times", 1_048_576, 4),
        (
            "one key 1048576 times, one level of recursion",
            1_048_576,
            1,
        ),
    ] {
        let build: Vec<Row> = (0..BUILD_ROWS as u64)
            .map(|i| {
                if (i as usize) < hot {
                    7
                } else {
                    (rand(i, 1) % (2 * BUILD_ROWS as u64)) as i64 * 2 + 1
                }
            })
            .zip((0..BUILD_ROWS as u64).map(|i| (rand(i, 2) % 1000) as i64))
            .collect();
        let mut times = Vec::new();
        let mut st = Stats::default();
        for _ in 0..runs {
            st = Stats::default();
            let t = Instant::now();
            spill_join(
                black_box(&build),
                black_box(&probe),
                0,
                max_depth,
                budget,
                &mut st,
                "all",
                false,
            );
            times.push(t.elapsed());
        }
        let mut mem = Stats::default();
        let mut mt = Vec::new();
        for _ in 0..runs {
            mem = Stats::default();
            let t = Instant::now();
            join_in_memory(black_box(&build), black_box(&probe), &mut mem);
            mt.push(t.elapsed());
        }
        assert_eq!((st.rows, st.sum), (mem.rows, mem.sum));
        println!(
            "SPILL {label} | rows {} | depth {} | in memory {} | reversed {} | chunked {} | chunks {} | probe rows re-read {} | rows copied {} | largest table {} rows | {:.1} ms | without a budget {:.1} ms, table {} rows",
            st.rows,
            st.depth,
            st.in_memory,
            st.reversed,
            st.chunked,
            st.chunks,
            st.probe_rescans,
            st.copied_rows,
            st.largest_table,
            ms(Summary::of(&times).median),
            ms(Summary::of(&mt).median),
            mem.largest_table
        );
    }
}

fn main() {
    traced();
    scale(3);
}
