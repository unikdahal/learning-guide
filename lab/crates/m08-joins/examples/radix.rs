//! Article: "Radix-partitioned hash join" (programs from its "Worked example" and "Measured" sections).
//! 1. Radix partitioning of 8 rows into 4 partitions, traced: a histogram of the partition bits, a prefix sum that turns
//!    counts into start offsets, and a scatter that writes each row at its partition's next free slot.
//! 2. At scale, in memory: 4,194,304 build rows and 16,777,216 probe rows (16 bytes each). One hash table for the whole
//!    build side, against radix partitioning both sides into 2^b partitions in one pass (b = 2 to 14) or two passes,
//!    and joining partition by partition. Partitioning time, join time, and the size of each partition's table.
//!
//! Run: cargo run --release -p m08-joins --example radix
use std::hint::black_box;
use std::time::{Duration, Instant};

use labkit::timing::Summary;

const BUILD_ROWS: usize = 4_194_304;
const PROBE_ROWS: usize = 16_777_216;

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

/// Bits [64 - shift - bits, 64 - shift) of the hash: the partition at one level of radix partitioning.
fn radix(k: i64, shift: u32, bits: u32) -> usize {
    ((hash(k) << shift) >> (64 - bits)) as usize
}

/// One pass of radix partitioning: histogram, prefix sum, scatter. Returns the rows reordered by partition and the
/// start offset of each partition (plus the end).
fn partition_pass(
    rows: &[Row],
    shift: u32,
    bits: u32,
    trace: Option<&[&str]>,
) -> (Vec<Row>, Vec<usize>) {
    let p = 1usize << bits;
    let mut hist = vec![0usize; p];
    for &(k, _) in rows {
        hist[radix(k, shift, bits)] += 1;
    }
    let mut start = vec![0usize; p + 1];
    for i in 0..p {
        start[i + 1] = start[i] + hist[i];
    }
    if trace.is_some() {
        println!("TRACE histogram | {:?}", hist);
        println!("TRACE offsets | {:?}", &start[..p]);
    }
    let mut next = start[..p].to_vec();
    let mut out = vec![(0i64, 0i64); rows.len()];
    for (i, &r) in rows.iter().enumerate() {
        let q = radix(r.0, shift, bits);
        out[next[q]] = r;
        if let Some(names) = trace {
            println!(
                "TRACE scatter | {} = {} is partition {q}: write at slot {}",
                names[i], r.0, next[q]
            );
        }
        next[q] += 1;
    }
    (out, start)
}

/// Partitions in `passes` passes of `bits / passes` bits each (the first pass takes any remainder). The second pass
/// partitions each first-level partition on its own, so every pass writes to at most 2^(bits per pass) places.
fn partition(rows: &[Row], bits: u32, passes: u32) -> (Vec<Row>, Vec<usize>) {
    if passes == 1 || bits < 2 {
        return partition_pass(rows, 0, bits, None);
    }
    let b2 = bits / 2;
    let b1 = bits - b2;
    let (first, starts) = partition_pass(rows, 0, b1, None);
    let mut out = Vec::with_capacity(rows.len());
    let mut all = vec![0usize];
    for w in starts.windows(2) {
        let (sub, s) = partition_pass(&first[w[0]..w[1]], b1, b2, None);
        let base = out.len();
        out.extend_from_slice(&sub);
        all.extend(s[1..].iter().map(|x| base + x));
    }
    (out, all)
}

/// A chained hash table over one partition's rows; buckets from the hash bits below the partition bits.
struct Table {
    bits: u32,
    shift: u32,
    heads: Vec<u32>,
    next: Vec<u32>,
}

impl Table {
    fn build(rows: &[Row], pbits: u32) -> Self {
        let bits = rows.len().next_power_of_two().trailing_zeros().max(2);
        let mut t = Table {
            bits,
            shift: 64 - pbits - bits,
            heads: vec![0; 1 << bits],
            next: vec![0; rows.len()],
        };
        for (i, r) in rows.iter().enumerate() {
            let b = t.bucket(r.0);
            t.next[i] = t.heads[b];
            t.heads[b] = i as u32 + 1;
        }
        t
    }
    fn bucket(&self, k: i64) -> usize {
        ((hash(k) >> self.shift) as usize) & ((1 << self.bits) - 1)
    }
    fn bytes(&self, rows: usize) -> usize {
        self.heads.len() * 4 + self.next.len() * 4 + rows * 16
    }
}

type Digest = (u64, u64);

/// Joins partition i of the build side with partition i of the probe side, for every i.
fn join_partitions(
    build: &[Row],
    bs: &[usize],
    probe: &[Row],
    ps: &[usize],
    pbits: u32,
) -> (Digest, usize) {
    let (mut n, mut s) = (0u64, 0u64);
    let mut largest = 0;
    for i in 0..bs.len() - 1 {
        let b = &build[bs[i]..bs[i + 1]];
        let t = Table::build(b, pbits);
        largest = largest.max(t.bytes(b.len()));
        for &(k, v) in &probe[ps[i]..ps[i + 1]] {
            let mut c = t.heads[t.bucket(k)];
            while c != 0 {
                let j = c as usize - 1;
                if b[j].0 == k {
                    n += 1;
                    s = s.wrapping_add((b[j].1 as u64).wrapping_mul(v as u64));
                }
                c = t.next[j];
            }
        }
    }
    ((n, s), largest)
}

fn traced() {
    let names = ["r1", "r2", "r3", "r4", "r5", "r6", "r7", "r8"];
    let rows: Vec<Row> = [11, 4, 23, 8, 15, 42, 16, 30]
        .iter()
        .enumerate()
        .map(|(i, &k)| (k, i as i64))
        .collect();
    println!("== Radix partitioning, 8 rows, 4 partitions (the top 2 bits of the hash)");
    let (out, start) = partition_pass(&rows, 0, 2, Some(&names));
    let order: Vec<String> = out
        .iter()
        .map(|r| names[r.1 as usize].to_string())
        .collect();
    println!("RESULT order | {} | starts {:?}", order.join(" "), start);
}

fn scale(runs: usize) {
    let build: Vec<Row> = (0..BUILD_ROWS as u64)
        .map(|i| {
            (
                (rand(i, 1) % (2 * BUILD_ROWS as u64)) as i64,
                (rand(i, 2) % 1000) as i64,
            )
        })
        .collect();
    let probe: Vec<Row> = (0..PROBE_ROWS as u64)
        .map(|i| {
            (
                (rand(i, 3) % (2 * BUILD_ROWS as u64)) as i64,
                (rand(i, 4) % 1000) as i64,
            )
        })
        .collect();
    println!("\n== At scale, in memory: {BUILD_ROWS} build rows, {PROBE_ROWS} probe rows");
    let whole = [0usize, BUILD_ROWS];
    let whole_p = [0usize, PROBE_ROWS];
    let mut digest = (0, 0);
    let mut times = Vec::new();
    let mut largest = 0;
    for _ in 0..runs {
        let t = Instant::now();
        (digest, largest) =
            join_partitions(black_box(&build), &whole, black_box(&probe), &whole_p, 0);
        times.push(t.elapsed());
    }
    println!(
        "RADIX bits 0 | passes 0 | partitions 1 | partition 0.0 ms | join {:.1} ms | largest table {:.2} MiB",
        ms(Summary::of(&times).median),
        largest as f64 / (1 << 20) as f64
    );
    for (bits, passes) in [
        (2u32, 1u32),
        (4, 1),
        (6, 1),
        (8, 1),
        (10, 1),
        (12, 1),
        (14, 1),
        (12, 2),
        (14, 2),
    ] {
        let mut part = Vec::new();
        let mut join = Vec::new();
        for _ in 0..runs {
            let t = Instant::now();
            let (b, bs) = partition(&build, bits, passes);
            let (p, ps) = partition(&probe, bits, passes);
            part.push(t.elapsed());
            let t = Instant::now();
            let (d, l) = join_partitions(&b, &bs, &p, &ps, bits);
            join.push(t.elapsed());
            assert_eq!(d, digest);
            largest = l;
        }
        println!(
            "RADIX bits {bits} | passes {passes} | partitions {} | partition {:.1} ms | join {:.1} ms | largest table {:.2} MiB",
            1usize << bits,
            ms(Summary::of(&part).median),
            ms(Summary::of(&join).median),
            largest as f64 / (1 << 20) as f64
        );
    }
}

fn main() {
    traced();
    scale(3);
}
