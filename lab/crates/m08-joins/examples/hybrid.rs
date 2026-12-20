//! Article: "Hybrid hash join" (programs from its "Worked example" and "Measured" sections).
//! 1. A traced hybrid hash join of 8 build rows and 8 probe rows with 4 partitions, of which one stays in
//!    memory (partition 3 here, the busiest): its build rows go straight into a hash table and its probe rows are joined at once, while the other
//!    partitions go to files as in a Grace hash join. Checked against an in-memory join.
//! 2. At scale: 4,194,304 build rows and 16,777,216 probe rows, 64 partitions, under memory budgets from 6 MiB to
//!    128 MiB. Each budget keeps as many partitions in memory as fit; the rest are written out. Bytes written and time.
//! 3. Dynamic destaging: start with every partition in memory and, whenever the budget is exceeded, write the largest
//!    resident partition out. Compared with the static plan for the same budget.
//!
//! Run: cargo run --release -p m08-joins --example hybrid
use std::fs::File;
use std::hint::black_box;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use labkit::timing::Summary;

const BUILD_ROWS: usize = 4_194_304;
const PROBE_ROWS: usize = 16_777_216;
const BUF: usize = 64 * 1024;
const PBITS: u32 = 6;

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

fn partition_of(h: u64, pbits: u32) -> usize {
    (h >> (64 - pbits)) as usize
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

fn mib(b: u64) -> f64 {
    b as f64 / (1 << 20) as f64
}

/// Rows of (key, payload).
type Rows = Vec<(i64, i64)>;

/// An in-memory chained hash table over (key, payload) rows; buckets from the hash bits below the partition bits.
struct Table {
    bits: u32,
    shift: u32,
    heads: Vec<u32>,
    next: Vec<u32>,
    rows: Rows,
}

impl Table {
    fn build(rows: Rows, pbits: u32) -> Self {
        let bits = rows.len().next_power_of_two().trailing_zeros().max(2);
        let shift = 64 - pbits - bits;
        let mut t = Table {
            bits,
            shift,
            heads: vec![0; 1 << bits],
            next: vec![0; rows.len()],
            rows,
        };
        for i in 0..t.rows.len() {
            let b = t.bucket(t.rows[i].0);
            t.next[i] = t.heads[b];
            t.heads[b] = i as u32 + 1;
        }
        t
    }
    fn bucket(&self, k: i64) -> usize {
        ((hash(k) >> self.shift) as usize) & ((1 << self.bits) - 1)
    }
    fn probe(&self, k: i64, mut f: impl FnMut(i64)) {
        let mut c = self.heads[self.bucket(k)];
        while c != 0 {
            let i = c as usize - 1;
            if self.rows[i].0 == k {
                f(self.rows[i].1);
            }
            c = self.next[i];
        }
    }
}

/// Estimated memory of a partition's table: 16 bytes of row, 4 of `next`, about 6 of bucket heads per row.
fn table_bytes(rows: usize) -> u64 {
    rows as u64 * 26
}

type Digest = (u64, u64);

fn in_memory(build: &[(i64, i64)], probe: &[(i64, i64)]) -> Digest {
    let t = Table::build(build.to_vec(), 0);
    let (mut n, mut s) = (0u64, 0u64);
    for &(k, v) in probe {
        t.probe(k, |b| {
            n += 1;
            s = s.wrapping_add((b as u64).wrapping_mul(v as u64));
        });
    }
    (n, s)
}

/// Lazily opened partition files for one input.
struct Files {
    paths: Vec<PathBuf>,
    writers: Vec<Option<BufWriter<File>>>,
    written: u64,
}

impl Files {
    fn new(dir: &Path, tag: &str, p: usize) -> Self {
        Files {
            paths: (0..p).map(|i| dir.join(format!("{tag}-{i}.bin"))).collect(),
            writers: (0..p).map(|_| None).collect(),
            written: 0,
        }
    }
    fn write(&mut self, p: usize, (k, v): (i64, i64)) {
        let w = self.writers[p].get_or_insert_with(|| {
            BufWriter::with_capacity(BUF, File::create(&self.paths[p]).expect("create"))
        });
        w.write_all(&k.to_le_bytes()).expect("write");
        w.write_all(&v.to_le_bytes()).expect("write");
        self.written += 16;
    }
    fn finish(&mut self) {
        for w in self.writers.iter_mut().flatten() {
            w.flush().expect("flush");
        }
    }
    fn read(&self, p: usize) -> Rows {
        if self.writers[p].is_none() {
            return Vec::new();
        }
        let mut buf = Vec::new();
        BufReader::with_capacity(BUF, File::open(&self.paths[p]).expect("open"))
            .read_to_end(&mut buf)
            .expect("read");
        buf.chunks_exact(16)
            .map(|c| {
                (
                    i64::from_le_bytes(c[..8].try_into().expect("8 bytes")),
                    i64::from_le_bytes(c[8..].try_into().expect("8 bytes")),
                )
            })
            .collect()
    }
}

/// Which partitions stay in memory: fixed in advance, or decided while building under a budget.
enum Plan {
    Static(Vec<bool>),
    Dynamic { budget: u64 },
}

struct Run {
    digest: Digest,
    phase1: Duration,
    phase2: Duration,
    written: u64,
    resident: usize,
    peak: u64,
}

fn hybrid(
    build: &[(i64, i64)],
    probe: &[(i64, i64)],
    pbits: u32,
    plan: Plan,
    names: Option<(&[&str], &[&str])>,
) -> Run {
    let p = 1usize << pbits;
    let dir = std::env::temp_dir().join(format!("m08-hybrid-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let mut bf = Files::new(&dir, "build", p);
    let mut pf = Files::new(&dir, "probe", p);
    macro_rules! say {
        ($($a:tt)*) => { if names.is_some() { println!("TRACE {}", format!($($a)*)); } };
    }
    let t0 = Instant::now();
    let (mut resident, budget) = match plan {
        Plan::Static(r) => (r, u64::MAX),
        Plan::Dynamic { budget } => (vec![true; p], budget),
    };
    let mut mem: Vec<Rows> = vec![Vec::new(); p];
    let mut used = 0u64;
    let mut peak = 0u64;
    // Each partition written out holds one output buffer.
    let mut buffers = resident.iter().filter(|&&r| !r).count() as u64 * BUF as u64;
    for (i, &row) in build.iter().enumerate() {
        let q = partition_of(hash(row.0), pbits);
        if resident[q] {
            mem[q].push(row);
            used += table_bytes(1);
            say!(
                "build {} = {} is partition {q}: into its in-memory table",
                names.map_or("", |n| n.0[i]),
                row.0
            );
            // Dynamic destaging: over budget, so write the largest resident partition out and stop keeping it.
            while used + buffers > budget {
                let (victim, _) = mem
                    .iter()
                    .enumerate()
                    .filter(|(j, _)| resident[*j])
                    .max_by_key(|(_, m)| m.len())
                    .expect("a resident partition");
                resident[victim] = false;
                buffers += BUF as u64;
                for &r in &mem[victim] {
                    bf.write(victim, r);
                }
                used -= table_bytes(mem[victim].len());
                mem[victim] = Vec::new();
            }
        } else {
            bf.write(q, row);
            say!(
                "build {} = {} is partition {q}: to build file {q}",
                names.map_or("", |n| n.0[i]),
                row.0
            );
        }
        peak = peak.max(used + buffers);
    }
    bf.finish();
    let tables: Vec<Option<Table>> = mem
        .into_iter()
        .enumerate()
        .map(|(j, rows)| resident[j].then(|| Table::build(rows, pbits)))
        .collect();
    let (mut n, mut s) = (0u64, 0u64);
    for (i, &(k, v)) in probe.iter().enumerate() {
        let q = partition_of(hash(k), pbits);
        match &tables[q] {
            Some(t) => {
                let mut found = false;
                t.probe(k, |b| {
                    n += 1;
                    s = s.wrapping_add((b as u64).wrapping_mul(v as u64));
                    found = true;
                });
                say!(
                    "probe {} = {k} is partition {q}: joined at once, {}",
                    names.map_or("", |x| x.1[i]),
                    if found { "a match" } else { "no match" }
                );
            }
            None => {
                pf.write(q, (k, v));
                say!(
                    "probe {} = {k} is partition {q}: to probe file {q}",
                    names.map_or("", |x| x.1[i])
                );
            }
        }
    }
    pf.finish();
    let phase1 = t0.elapsed();
    let t1 = Instant::now();
    drop(tables);
    for (q, _) in resident.iter().enumerate().filter(|(_, r)| !**r) {
        let t = Table::build(bf.read(q), pbits);
        peak = peak.max(table_bytes(t.rows.len()));
        let rows = pf.read(q);
        say!(
            "partition {q} from its files: table of {} rows, {} probe rows",
            t.rows.len(),
            rows.len()
        );
        for (k, v) in rows {
            t.probe(k, |b| {
                n += 1;
                s = s.wrapping_add((b as u64).wrapping_mul(v as u64));
                say!("partition {q}: probe key {k} matches");
            });
        }
    }
    let phase2 = t1.elapsed();
    std::fs::remove_dir_all(&dir).expect("cleanup");
    Run {
        digest: (n, s),
        phase1,
        phase2,
        written: bf.written + pf.written,
        resident: resident.iter().filter(|&&r| r).count(),
        peak,
    }
}

fn traced() {
    let bn = ["b1", "b2", "b3", "b4", "b5", "b6", "b7", "b8"];
    let pn = ["p1", "p2", "p3", "p4", "p5", "p6", "p7", "p8"];
    let build: Rows = [11, 4, 23, 8, 15, 42, 16, 30]
        .iter()
        .enumerate()
        .map(|(i, &k)| (k, 100 + i as i64))
        .collect();
    let probe: Rows = [4, 42, 9, 15, 30, 11, 50, 8]
        .iter()
        .enumerate()
        .map(|(i, &k)| (k, i as i64 + 1))
        .collect();
    println!("== Hybrid hash join, 4 partitions, partition 3 kept in memory");
    let r = hybrid(
        &build,
        &probe,
        2,
        Plan::Static(vec![false, false, false, true]),
        Some((&bn, &pn)),
    );
    let m = in_memory(&build, &probe);
    assert_eq!(r.digest, m);
    println!(
        "RESULT hybrid {:?} | in memory {:?} | written {} bytes | agree",
        r.digest, m, r.written
    );
}

fn data() -> (Rows, Rows) {
    let build = (0..BUILD_ROWS as u64)
        .map(|i| {
            (
                (rand(i, 1) % (2 * BUILD_ROWS as u64)) as i64,
                (rand(i, 2) % 1000) as i64,
            )
        })
        .collect();
    let probe = (0..PROBE_ROWS as u64)
        .map(|i| {
            (
                (rand(i, 3) % (2 * BUILD_ROWS as u64)) as i64,
                (rand(i, 4) % 1000) as i64,
            )
        })
        .collect();
    (build, probe)
}

fn scale(runs: usize) {
    let (build, probe) = data();
    let digest = in_memory(&build, &probe);
    let p = 1usize << PBITS;
    let per_partition = table_bytes(BUILD_ROWS / p);
    println!(
        "\n== At scale: {BUILD_ROWS} build rows, {PROBE_ROWS} probe rows, {p} partitions; budgets in MiB"
    );
    for budget_mib in [6u64, 16, 32, 64, 96, 128] {
        let budget = budget_mib << 20;
        // As many resident partitions as fit beside the write buffers of the others.
        let k = (0..=p)
            .rev()
            .find(|&k| k as u64 * per_partition + (p - k) as u64 * BUF as u64 <= budget)
            .unwrap_or(0);
        let resident: Vec<bool> = (0..p).map(|j| j < k).collect();
        let mut t1 = Vec::new();
        let mut t2 = Vec::new();
        let mut last = None;
        for _ in 0..runs {
            let r = hybrid(&build, &probe, PBITS, Plan::Static(resident.clone()), None);
            assert_eq!(r.digest, digest);
            t1.push(r.phase1);
            t2.push(r.phase2);
            last = Some(r);
        }
        let r = last.expect("a run");
        println!(
            "STATIC budget {budget_mib} | resident {} | written {:.0} MiB | phase 1 {:.1} ms | phase 2 {:.1} ms | peak {:.1} MiB",
            r.resident,
            mib(r.written),
            ms(Summary::of(&t1).median),
            ms(Summary::of(&t2).median),
            mib(r.peak)
        );
        let mut t1 = Vec::new();
        let mut t2 = Vec::new();
        let mut last = None;
        for _ in 0..runs {
            let r = hybrid(&build, &probe, PBITS, Plan::Dynamic { budget }, None);
            assert_eq!(r.digest, digest);
            t1.push(r.phase1);
            t2.push(r.phase2);
            last = Some(r);
        }
        let r = last.expect("a run");
        println!(
            "DYNAMIC budget {budget_mib} | resident {} | written {:.0} MiB | phase 1 {:.1} ms | phase 2 {:.1} ms | peak {:.1} MiB",
            r.resident,
            mib(r.written),
            ms(Summary::of(&t1).median),
            ms(Summary::of(&t2).median),
            mib(r.peak)
        );
    }
    // A static plan made from an estimate four times too small keeps every partition in memory, whatever the budget.
    let budget = 32u64 << 20;
    let k = (0..=p)
        .rev()
        .find(|&k| k as u64 * per_partition / 4 + (p - k) as u64 * BUF as u64 <= budget)
        .unwrap_or(0);
    let r = hybrid(
        &build,
        &probe,
        PBITS,
        Plan::Static((0..p).map(|j| j < k).collect()),
        None,
    );
    assert_eq!(r.digest, digest);
    println!(
        "UNDERESTIMATE budget 32 | estimate {} rows | resident {} | written {:.0} MiB | peak {:.1} MiB",
        BUILD_ROWS / 4,
        r.resident,
        mib(r.written),
        mib(r.peak)
    );
    let mut times = Vec::new();
    for _ in 0..runs {
        let t = Instant::now();
        black_box(in_memory(black_box(&build), black_box(&probe)));
        times.push(t.elapsed());
    }
    println!(
        "INMEMORY one table | {:.1} ms",
        ms(Summary::of(&times).median)
    );
}

fn main() {
    traced();
    scale(3);
}
