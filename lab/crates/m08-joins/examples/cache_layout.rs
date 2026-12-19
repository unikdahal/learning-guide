//! Article: "Join hash table layout and cache behavior" (programs from its "Worked example", "Costs" and "In real
//! engines" sections).
//! 1. Probe cost against build size: 4,194,304 probes into tables built from 1,024 to 16,777,216 rows with unique
//!    keys, in three layouts: chained with the build columns in separate arrays (DataFusion's layout), chained with
//!    each build row's key and payload together, and open addressing with key and payload inline in the slot.
//! 2. DataFusion 56's HashJoinExec on the same build sizes: its join_time per probe row.
//!
//! Run: cargo run --release -p m08-joins --example cache_layout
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

fn bucket(k: u64, bits: u32) -> usize {
    (k.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> (64 - bits)) as usize
}

const PROBES: usize = 4 * 1024 * 1024;

/// Chained, columnar: heads per bucket, next per row, and the build side's key and payload columns as separate
/// arrays. One bucket per row. A probe reads heads[b], then keys[i], then (on a match) payload[i] and next[i]:
/// four arrays, four likely cache misses when the table is large.
struct Columnar {
    bits: u32,
    heads: Vec<u32>,
    next: Vec<u32>,
    keys: Vec<u64>,
    payload: Vec<u64>,
}

impl Columnar {
    fn build(keys: &[u64], payload: &[u64]) -> Self {
        let bits = keys.len().next_power_of_two().trailing_zeros().max(1);
        let mut t = Columnar {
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
    fn bytes(&self) -> usize {
        self.heads.len() * 4 + self.next.len() * 4 + self.keys.len() * 16
    }
    #[inline(never)]
    fn probe(&self, probes: &[u64]) -> u64 {
        let mut sum = 0u64;
        for &k in probes {
            let mut c = self.heads[bucket(k, self.bits)];
            while c != 0 {
                let i = c as usize - 1;
                if self.keys[i] == k {
                    sum = sum.wrapping_add(self.payload[i]);
                    break; // build keys are unique in this experiment
                }
                c = self.next[i];
            }
        }
        sum
    }
}

/// Chained, row-wise: each build row's key, payload and next pointer stored together (24 bytes).
#[derive(Clone, Copy)]
struct Row {
    key: u64,
    payload: u64,
    next: u32,
}

struct RowWise {
    bits: u32,
    heads: Vec<u32>,
    rows: Vec<Row>,
}

impl RowWise {
    fn build(keys: &[u64], payload: &[u64]) -> Self {
        let bits = keys.len().next_power_of_two().trailing_zeros().max(1);
        let mut t = RowWise {
            bits,
            heads: vec![0; 1 << bits],
            rows: Vec::with_capacity(keys.len()),
        };
        for (i, (&k, &p)) in keys.iter().zip(payload).enumerate() {
            let b = bucket(k, bits);
            t.rows.push(Row {
                key: k,
                payload: p,
                next: t.heads[b],
            });
            t.heads[b] = i as u32 + 1;
        }
        t
    }
    fn bytes(&self) -> usize {
        self.heads.len() * 4 + self.rows.len() * std::mem::size_of::<Row>()
    }
    #[inline(never)]
    fn probe(&self, probes: &[u64]) -> u64 {
        let mut sum = 0u64;
        for &k in probes {
            let mut c = self.heads[bucket(k, self.bits)];
            while c != 0 {
                let r = &self.rows[c as usize - 1];
                if r.key == k {
                    sum = sum.wrapping_add(r.payload);
                    break;
                }
                c = r.next;
            }
        }
        sum
    }
}

/// Open addressing, linear probing, key and payload inline in a 16-byte slot, at most 50% full.
/// Key u64::MAX marks an empty slot (test keys never take that value).
struct Inline {
    bits: u32,
    slots: Vec<(u64, u64)>,
}

const EMPTY: u64 = u64::MAX;

impl Inline {
    fn build(keys: &[u64], payload: &[u64]) -> Self {
        let bits = (keys.len() * 2).next_power_of_two().trailing_zeros().max(1);
        let mask = (1usize << bits) - 1;
        let mut t = Inline {
            bits,
            slots: vec![(EMPTY, 0); 1 << bits],
        };
        for (&k, &p) in keys.iter().zip(payload) {
            let mut s = bucket(k, bits);
            while t.slots[s].0 != EMPTY {
                s = (s + 1) & mask;
            }
            t.slots[s] = (k, p);
        }
        t
    }
    fn bytes(&self) -> usize {
        self.slots.len() * 16
    }
    #[inline(never)]
    fn probe(&self, probes: &[u64]) -> u64 {
        let mask = (1usize << self.bits) - 1;
        let mut sum = 0u64;
        for &k in probes {
            let mut s = bucket(k, self.bits);
            loop {
                let (key, p) = self.slots[s];
                if key == k {
                    sum = sum.wrapping_add(p);
                    break;
                }
                if key == EMPTY {
                    break;
                }
                s = (s + 1) & mask;
            }
        }
        sum
    }
}

fn sizes() -> Vec<usize> {
    (10..=24).step_by(2).map(|b| 1usize << b).collect()
}

fn layouts(runs: usize) {
    println!("== {PROBES} probes, all hits, into tables built on N rows with unique keys");
    for n in sizes() {
        let keys: Vec<u64> = (0..n as u64).map(|i| rand(i, 1) >> 1).collect();
        let payload: Vec<u64> = (0..n as u64).map(|i| rand(i, 2)).collect();
        let probes: Vec<u64> = (0..PROBES as u64)
            .map(|i| keys[(rand(i, 3) % n as u64) as usize])
            .collect();
        let c = Columnar::build(&keys, &payload);
        let r = RowWise::build(&keys, &payload);
        let o = Inline::build(&keys, &payload);
        let (mut s1, mut s2, mut s3) = (0, 0, 0);
        let t1 = time(runs, || s1 = black_box(c.probe(&probes)));
        let t2 = time(runs, || s2 = black_box(r.probe(&probes)));
        let t3 = time(runs, || s3 = black_box(o.probe(&probes)));
        assert_eq!(s1, s2);
        assert_eq!(s1, s3);
        let ns = |t: Duration| t.as_secs_f64() * 1e9 / PROBES as f64;
        println!(
            "LAYOUT n {n} | chained, columnar {:.2} ns, {} bytes | chained, row-wise {:.2} ns, {} bytes | open addressing, inline {:.2} ns, {} bytes",
            ns(t1),
            c.bytes(),
            ns(t2),
            r.bytes(),
            ns(t3),
            o.bytes()
        );
    }
}

fn find<'a>(plan: &'a Arc<dyn ExecutionPlan>, name: &str) -> Option<&'a Arc<dyn ExecutionPlan>> {
    if plan.name() == name {
        return Some(plan);
    }
    plan.children().into_iter().find_map(|c| find(c, name))
}

async fn datafusion(runs: usize) -> Result<()> {
    println!(
        "\n== DataFusion 56 HashJoinExec: {PROBES} probe rows against a build side of N rows (one partition)"
    );
    let schema = Arc::new(Schema::new(vec![
        Field::new("k", DataType::Int64, false),
        Field::new("v", DataType::Int64, false),
    ]));
    // Up to N = PROBES: beyond that, DataFusion (rightly) builds on the probe rows instead.
    for n in sizes().into_iter().filter(|&n| n <= PROBES) {
        let keys: Vec<i64> = (0..n as u64).map(|i| (rand(i, 1) >> 1) as i64).collect();
        let payload: Vec<i64> = (0..n as u64).map(|i| (rand(i, 2) >> 1) as i64).collect();
        let probes: Vec<i64> = (0..PROBES as u64)
            .map(|i| keys[(rand(i, 3) % n as u64) as usize])
            .collect();
        let batches = |cols: [&[i64]; 2]| -> Result<Vec<RecordBatch>> {
            (0..cols[0].len())
                .step_by(8192)
                .map(|s| {
                    let e = (s + 8192).min(cols[0].len());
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
        let zeros = vec![0i64; PROBES];
        let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
        ctx.register_table(
            "b",
            Arc::new(MemTable::try_new(
                Arc::clone(&schema),
                vec![batches([&keys, &payload])?],
            )?),
        )?;
        ctx.register_table(
            "p",
            Arc::new(MemTable::try_new(
                Arc::clone(&schema),
                vec![batches([&probes, &zeros])?],
            )?),
        )?;
        let sql = "SELECT count(*), sum(b.v % 1000) FROM p JOIN b ON p.k = b.k";
        let mut join_times = Vec::new();
        let mut totals = Vec::new();
        for _ in 0..runs {
            let plan = ctx.sql(sql).await?.create_physical_plan().await?;
            let t = Instant::now();
            let out = collect(Arc::clone(&plan), ctx.task_ctx()).await?;
            totals.push(t.elapsed());
            let c = out[0]
                .column(0)
                .as_any()
                .downcast_ref::<Int64Array>()
                .expect("count")
                .value(0);
            assert_eq!(c as usize, PROBES);
            let hj = find(&plan, "HashJoinExec").expect("hash join");
            let m = hj.metrics().expect("metrics");
            let build_rows = m
                .sum_by_name("build_input_rows")
                .map(|v| v.as_usize())
                .unwrap_or(0);
            assert_eq!(build_rows, n, "builds on the smaller side");
            join_times.push(Duration::from_nanos(
                m.sum_by_name("join_time")
                    .map(|v| v.as_usize())
                    .unwrap_or(0) as u64,
            ));
        }
        println!(
            "DATAFUSION n {n} | join_time {:.2} ns per probe row | total {:.1} ms",
            Summary::of(&join_times).median.as_secs_f64() * 1e9 / PROBES as f64,
            Summary::of(&totals).median.as_secs_f64() * 1e3
        );
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    layouts(5);
    datafusion(5).await
}
