//! Article: "Vectorized hash join probing" (programs from its "Worked example", "Costs" and "In real engines"
//! sections).
//! 1. A traced vectorized probe of one batch of eight keys against a chained table: hash every key, look up every
//!    bucket, compare every candidate, follow `next` for the rows still active, then gather the payloads.
//! 2. The same probe as one compiled loop, as a generic row-at-a-time loop calling the key column through a
//!    trait for every row, and a batch at a time in stages, with and without software prefetching, for a build side that fits in cache (16,384 rows) and one that doesn't (4,194,304 rows);
//!    4,194,304 probes, half of them hits.
//! 3. A pipeline of three joins (each probe's payload is the next join's key), row at a time and a stage at a
//!    time per batch.
//! 4. DataFusion 56's HashJoinExec on the large single-join case, with batch sizes from 256 to 65,536 rows.
//!
//! Run: cargo run --release -p m08-joins --example vectorized_probe
use std::hint::black_box;
use std::sync::Arc;
use std::time::{Duration, Instant};

use datafusion::arrow::array::{ArrayRef, Int64Array};
use datafusion::arrow::datatypes::{DataType, Field, Schema};
use datafusion::arrow::record_batch::RecordBatch;
use datafusion::datasource::MemTable;
use datafusion::error::Result;
use datafusion::physical_plan::{ExecutionPlan, collect};
use datafusion::prelude::*;
use labkit::timing::Summary;

/// splitmix64 of (i, k): a well-mixed 64-bit value for row i of stream k.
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

/// A chained table in DataFusion's layout: heads per bucket, next per row, build columns in their own arrays.
struct Table {
    bits: u32,
    heads: Vec<u32>,
    next: Vec<u32>,
    keys: Vec<u64>,
    payload: Vec<u64>,
}

fn bucket(k: u64, bits: u32) -> usize {
    (k.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> (64 - bits)) as usize
}

impl Table {
    fn build(keys: &[u64], payload: &[u64], bits: u32) -> Self {
        let mut t = Table {
            bits,
            heads: vec![0; 1 << bits],
            next: vec![0; keys.len()],
            keys: keys.to_vec(),
            payload: payload.to_vec(),
        };
        for (i, &k) in keys.iter().enumerate() {
            let b = bucket(k, bits);
            t.next[i] = t.heads[b];
            t.heads[b] = i as u32 + 1;
        }
        t
    }
}

// ---------------------------------------------------------------- 1. the trace

fn trace() {
    // Build: six rows, 8 buckets, the toy hash key mod 8 so that the trace is easy to follow.
    let build_keys = [12u64, 5, 20, 7, 4, 13];
    let probe_keys = [5u64, 9, 20, 12, 3, 4, 13, 28];
    let toy = |k: u64| (k % 8) as usize;
    let mut heads = [0u32; 8];
    let mut next = [0u32; 6];
    for (i, &k) in build_keys.iter().enumerate() {
        next[i] = heads[toy(k)];
        heads[toy(k)] = i as u32 + 1;
    }
    println!("BUILD keys {}", build_keys.map(|k| k.to_string()).join(" "));
    println!("PROBE keys {}", probe_keys.map(|k| k.to_string()).join(" "));
    let buckets: Vec<usize> = probe_keys.iter().map(|&k| toy(k)).collect();
    println!(
        "STAGE hash | {}",
        buckets
            .iter()
            .map(|b| b.to_string())
            .collect::<Vec<_>>()
            .join(" ")
    );
    let mut cur: Vec<u32> = buckets.iter().map(|&b| heads[b]).collect();
    let show = |v: &[u32]| {
        v.iter()
            .map(|&c| {
                if c == 0 {
                    "-".to_string()
                } else {
                    format!("b{}", c - 1)
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    };
    println!("STAGE lookup | {}", show(&cur));
    let mut matches: Vec<(usize, usize)> = Vec::new();
    let mut round = 0;
    loop {
        let active: Vec<usize> = (0..probe_keys.len()).filter(|&i| cur[i] != 0).collect();
        if active.is_empty() {
            break;
        }
        round += 1;
        let mut cmp = Vec::new();
        for &i in &active {
            let r = cur[i] as usize - 1;
            let hit = build_keys[r] == probe_keys[i];
            cmp.push(format!("{i}:b{r}:{}", if hit { "match" } else { "no" }));
            if hit {
                matches.push((i, r));
            }
        }
        println!("STAGE compare {round} | {}", cmp.join(" "));
        for &i in &active {
            cur[i] = next[cur[i] as usize - 1];
        }
        println!("STAGE next {round} | {}", show(&cur));
    }
    println!(
        "STAGE matches | {}",
        matches
            .iter()
            .map(|(p, b)| format!("{p}:b{b}"))
            .collect::<Vec<_>>()
            .join(" ")
    );
}

// ---------------------------------------------------------------- 2. row at a time vs batch at a time

const PROBES: usize = 4 * 1024 * 1024;

/// A key column as a generic row-at-a-time executor sees it: through a trait object, so that one probe loop
/// works for any key type, at the price of a call per row.
trait KeyColumn {
    fn hash_one(&self, i: usize) -> u64;
    fn eq_one(&self, i: usize, other: &dyn KeyColumn, j: usize) -> bool;
    fn values(&self) -> &[u64];
}

struct U64Column(Vec<u64>);

fn mix(k: u64) -> u64 {
    k.wrapping_mul(0x9E37_79B9_7F4A_7C15)
}

impl KeyColumn for U64Column {
    fn hash_one(&self, i: usize) -> u64 {
        mix(self.0[i])
    }
    fn eq_one(&self, i: usize, other: &dyn KeyColumn, j: usize) -> bool {
        self.0[i] == other.values()[j]
    }
    fn values(&self) -> &[u64] {
        &self.0
    }
}

/// Compiled row at a time: the whole probe is one monomorphic loop, as a query compiler or a hand-written
/// operator for one key type would produce. Each probe hashes, walks its chain and adds its payloads.
#[inline(never)]
fn probe_compiled(t: &Table, keys: &[u64]) -> (u64, u64) {
    let (mut n, mut sum) = (0u64, 0u64);
    for &k in keys {
        let mut c = t.heads[bucket(k, t.bits)];
        while c != 0 {
            let i = c as usize - 1;
            if t.keys[i] == k {
                n += 1;
                sum = sum.wrapping_add(t.payload[i]);
            }
            c = t.next[i];
        }
    }
    (n, sum)
}

/// Interpreted row at a time: the same loop, but hashing and comparing through the KeyColumn trait for each
/// row, as a generic row-oriented executor does.
#[inline(never)]
fn probe_interpreted(t: &Table, build: &dyn KeyColumn, probe: &dyn KeyColumn) -> (u64, u64) {
    let (mut n, mut sum) = (0u64, 0u64);
    for j in 0..probe.values().len() {
        let h = probe.hash_one(j);
        let mut c = t.heads[(h >> (64 - t.bits)) as usize];
        while c != 0 {
            let i = c as usize - 1;
            if build.eq_one(i, probe, j) {
                n += 1;
                sum = sum.wrapping_add(t.payload[i]);
            }
            c = t.next[i];
        }
    }
    (n, sum)
}

#[cfg(target_arch = "x86_64")]
#[inline(always)]
fn prefetch<T>(p: &T) {
    // SAFETY: a prefetch is only a hint; it never faults, and `p` is a valid reference anyway.
    unsafe {
        std::arch::x86_64::_mm_prefetch(p as *const T as *const i8, std::arch::x86_64::_MM_HINT_T0)
    }
}
#[cfg(not(target_arch = "x86_64"))]
#[inline(always)]
fn prefetch<T>(_p: &T) {}

/// Batch at a time, in stages, for one key type: hash the whole batch, look up every bucket, then repeatedly
/// compare all active candidates and follow their `next`, collecting matching build rows; finally gather the
/// payloads. With `pf`, each stage first prefetches the addresses the next stage will read ("group prefetching"),
/// so that many cache misses are in flight at once.
#[inline(never)]
fn probe_batches(t: &Table, keys: &[u64], batch: usize, pf: bool) -> (u64, u64) {
    let (mut n, mut sum) = (0u64, 0u64);
    let mut buckets = vec![0usize; batch];
    let mut cur = vec![0u32; batch];
    let mut active: Vec<u32> = Vec::with_capacity(batch);
    let mut matched: Vec<u32> = Vec::with_capacity(batch * 2);
    for chunk in keys.chunks(batch) {
        let m = chunk.len();
        for (b, &k) in buckets[..m].iter_mut().zip(chunk) {
            *b = bucket(k, t.bits);
        }
        if pf {
            for &b in &buckets[..m] {
                prefetch(&t.heads[b]);
            }
        }
        active.clear();
        for i in 0..m {
            cur[i] = t.heads[buckets[i]];
            if cur[i] != 0 {
                active.push(i as u32);
            }
        }
        matched.clear();
        while !active.is_empty() {
            if pf {
                for &i in &active {
                    prefetch(&t.keys[cur[i as usize] as usize - 1]);
                }
            }
            let mut w = 0;
            for x in 0..active.len() {
                let i = active[x] as usize;
                let row = cur[i] as usize - 1;
                if t.keys[row] == chunk[i] {
                    matched.push(row as u32);
                }
                cur[i] = t.next[row];
                if cur[i] != 0 {
                    active[w] = i as u32;
                    w += 1;
                }
            }
            active.truncate(w);
        }
        for &r in &matched {
            n += 1;
            sum = sum.wrapping_add(t.payload[r as usize]);
        }
    }
    (n, sum)
}

fn compare(runs: usize) {
    for build_n in [16 * 1024usize, 4 * 1024 * 1024] {
        let bits = build_n.next_power_of_two().trailing_zeros();
        let keys: Vec<u64> = (0..build_n as u64).map(|i| rand(i, 1) >> 1).collect();
        let payload: Vec<u64> = (0..build_n as u64).map(|i| rand(i, 2) >> 16).collect();
        let t = Table::build(&keys, &payload, bits);
        // Half the probes hit a build key, half miss.
        let probes: Vec<u64> = (0..PROBES as u64)
            .map(|i| {
                if i % 2 == 0 {
                    keys[(rand(i, 3) % build_n as u64) as usize]
                } else {
                    rand(i, 4) >> 1
                }
            })
            .collect();
        let build_col = U64Column(keys.clone());
        let probe_col = U64Column(probes.clone());
        println!(
            "\n== {PROBES} probes (half hits) into a chained table built on {build_n} rows ({} bytes)",
            t.heads.len() * 4 + build_n * 20
        );
        let ns = |d: Duration| d.as_secs_f64() * 1e9 / PROBES as f64;
        let mut expect = (0, 0);
        let tc = time(runs, || expect = black_box(probe_compiled(&t, &probes)));
        println!(
            "PROBE build {build_n} | compiled, row at a time | 1 | {:.2} ns per probe | matches {}",
            ns(tc),
            expect.0
        );
        let mut got = (0, 0);
        let ti = time(runs, || {
            got = black_box(probe_interpreted(&t, &build_col, &probe_col))
        });
        assert_eq!(got, expect);
        println!(
            "PROBE build {build_n} | interpreted, row at a time | 1 | {:.2} ns per probe | matches {}",
            ns(ti),
            got.0
        );
        for pf in [false, true] {
            for batch in [64usize, 1024, 8192] {
                let tb = time(runs, || {
                    got = black_box(probe_batches(&t, &probes, batch, pf))
                });
                assert_eq!(got, expect, "batch {batch} prefetch {pf}");
                println!(
                    "PROBE build {build_n} | batch at a time{} | {batch} | {:.2} ns per probe | matches {}",
                    if pf { ", prefetching" } else { "" },
                    ns(tb),
                    got.0
                );
            }
        }
    }
}

// ---------------------------------------------------------------- 2b. a pipeline of three probes

/// The payload of `k` in `t`, if present (build keys are unique here).
#[inline(always)]
fn lookup(t: &Table, k: u64) -> Option<u64> {
    let mut c = t.heads[bucket(k, t.bits)];
    while c != 0 {
        let i = c as usize - 1;
        if t.keys[i] == k {
            return Some(t.payload[i]);
        }
        c = t.next[i];
    }
    None
}

/// Compiled row at a time through a pipeline of three joins: each probe row looks up t1, uses the payload to
/// look up t2, then t3, before the next probe row starts. The three lookups of one row depend on each other.
#[inline(never)]
fn pipeline_rows(t: [&Table; 3], keys: &[u64]) -> (u64, u64) {
    let (mut n, mut sum) = (0u64, 0u64);
    for &k in keys {
        if let Some(a) = lookup(t[0], k)
            && let Some(b) = lookup(t[1], a)
            && let Some(c) = lookup(t[2], b)
        {
            n += 1;
            sum = sum.wrapping_add(c);
        }
    }
    (n, sum)
}

/// The same pipeline a batch at a time: all of a batch's t1 lookups, then all t2 lookups of the survivors, then
/// all t3 lookups. Within a stage the lookups are independent, so their cache misses can overlap. With `pf`, each
/// stage first prefetches the bucket heads it is about to read.
#[inline(never)]
fn pipeline_batches(t: [&Table; 3], keys: &[u64], batch: usize, pf: bool) -> (u64, u64) {
    let (mut n, mut sum) = (0u64, 0u64);
    let mut cur: Vec<u64> = Vec::with_capacity(batch);
    let mut nxt: Vec<u64> = Vec::with_capacity(batch);
    for chunk in keys.chunks(batch) {
        cur.clear();
        cur.extend_from_slice(chunk);
        for (stage, table) in t.iter().enumerate() {
            if pf {
                for &k in &cur {
                    prefetch(&table.heads[bucket(k, table.bits)]);
                }
            }
            nxt.clear();
            for &k in &cur {
                if let Some(v) = lookup(table, k) {
                    nxt.push(v);
                }
            }
            std::mem::swap(&mut cur, &mut nxt);
            if stage == 2 {
                for &v in &cur {
                    n += 1;
                    sum = sum.wrapping_add(v);
                }
            }
        }
    }
    (n, sum)
}

fn pipeline(runs: usize) {
    let n = 4 * 1024 * 1024usize;
    let bits = n.trailing_zeros();
    println!(
        "\n== a pipeline of three joins, each against {n} build rows: {PROBES} probes, all matching all three"
    );
    let k1: Vec<u64> = (0..n as u64).map(|i| rand(i, 11) >> 1).collect();
    let k2: Vec<u64> = (0..n as u64).map(|i| rand(i, 12) >> 1).collect();
    let k3: Vec<u64> = (0..n as u64).map(|i| rand(i, 13) >> 1).collect();
    let v: Vec<u64> = (0..n as u64).collect();
    // t1 maps k1 -> k2, t2 maps k2 -> k3, t3 maps k3 -> v: every probe of t1 leads to a hit in t2 and t3.
    let t1 = Table::build(&k1, &k2, bits);
    let t2 = Table::build(&k2, &k3, bits);
    let t3 = Table::build(&k3, &v, bits);
    let probes: Vec<u64> = (0..PROBES as u64)
        .map(|i| k1[(rand(i, 14) % n as u64) as usize])
        .collect();
    let tables = [&t1, &t2, &t3];
    let ns = |d: Duration| d.as_secs_f64() * 1e9 / PROBES as f64;
    let mut expect = (0, 0);
    let tr = time(runs, || expect = black_box(pipeline_rows(tables, &probes)));
    assert_eq!(expect.0, PROBES as u64);
    println!(
        "PIPELINE compiled, row at a time | 1 | {:.2} ns per probe row",
        ns(tr)
    );
    for pf in [false, true] {
        for batch in [64usize, 1024, 8192] {
            let mut got = (0, 0);
            let tb = time(runs, || {
                got = black_box(pipeline_batches(tables, &probes, batch, pf))
            });
            assert_eq!(got, expect);
            println!(
                "PIPELINE batch at a time{} | {batch} | {:.2} ns per probe row",
                if pf { ", prefetching" } else { "" },
                ns(tb)
            );
        }
    }
}

// ---------------------------------------------------------------- 3. DataFusion's batch size

fn find<'a>(plan: &'a Arc<dyn ExecutionPlan>, name: &str) -> Option<&'a Arc<dyn ExecutionPlan>> {
    if plan.name() == name {
        return Some(plan);
    }
    plan.children().into_iter().find_map(|c| find(c, name))
}

async fn datafusion(runs: usize) -> Result<()> {
    let build_n = 4 * 1024 * 1024usize;
    println!(
        "\n== DataFusion 56 HashJoinExec: {PROBES} probe rows (half hits) against {build_n} build rows, one partition"
    );
    let schema = Arc::new(Schema::new(vec![
        Field::new("k", DataType::Int64, false),
        Field::new("v", DataType::Int64, false),
    ]));
    let keys: Vec<i64> = (0..build_n as u64)
        .map(|i| (rand(i, 1) >> 1) as i64)
        .collect();
    let payload: Vec<i64> = (0..build_n as u64)
        .map(|i| (rand(i, 2) >> 16) as i64)
        .collect();
    let probes: Vec<i64> = (0..PROBES as u64)
        .map(|i| {
            if i % 2 == 0 {
                keys[(rand(i, 3) % build_n as u64) as usize]
            } else {
                (rand(i, 4) >> 1) as i64
            }
        })
        .collect();
    let zeros = vec![0i64; PROBES];
    let batches = |cols: [&[i64]; 2], size: usize| -> Result<Vec<RecordBatch>> {
        (0..cols[0].len())
            .step_by(size)
            .map(|s| {
                let e = (s + size).min(cols[0].len());
                Ok(RecordBatch::try_new(
                    Arc::clone(&schema),
                    vec![
                        Arc::new(Int64Array::from(cols[0][s..e].to_vec())) as ArrayRef,
                        Arc::new(Int64Array::from(cols[1][s..e].to_vec())),
                    ],
                )?)
            })
            .collect()
    };
    for size in [256usize, 1024, 8192, 65536] {
        let ctx = SessionContext::new_with_config(
            SessionConfig::new()
                .with_target_partitions(1)
                .with_batch_size(size),
        );
        ctx.register_table(
            "b",
            Arc::new(MemTable::try_new(
                Arc::clone(&schema),
                vec![batches([&keys, &payload], 8192)?],
            )?),
        )?;
        ctx.register_table(
            "p",
            Arc::new(MemTable::try_new(
                Arc::clone(&schema),
                vec![batches([&probes, &zeros], size)?],
            )?),
        )?;
        let mut join_times = Vec::new();
        let mut totals = Vec::new();
        for _ in 0..runs {
            let plan = ctx
                .sql("SELECT count(*), sum(b.v % 1000) FROM p JOIN b ON p.k = b.k")
                .await?
                .create_physical_plan()
                .await?;
            let t = Instant::now();
            let out = collect(Arc::clone(&plan), ctx.task_ctx()).await?;
            totals.push(t.elapsed());
            let c = out[0]
                .column(0)
                .as_any()
                .downcast_ref::<Int64Array>()
                .expect("count")
                .value(0);
            assert_eq!(c as usize, PROBES / 2);
            let m = find(&plan, "HashJoinExec")
                .expect("join")
                .metrics()
                .expect("metrics");
            join_times.push(Duration::from_nanos(
                m.sum_by_name("join_time")
                    .map(|v| v.as_usize())
                    .unwrap_or(0) as u64,
            ));
        }
        println!(
            "DATAFUSION batch_size {size} | join_time {:.2} ns per probe row | total {:.1} ms",
            Summary::of(&join_times).median.as_secs_f64() * 1e9 / PROBES as f64,
            Summary::of(&totals).median.as_secs_f64() * 1e3
        );
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    trace();
    compare(5);
    pipeline(5);
    datafusion(5).await
}
