//! Article: "Duplicate keys and skew in hash joins" (programs from its "Worked example", "Measured" and "In real
//! engines" sections).
//! 1. A probe whose matches overflow a 4-row output batch: the probe loop stops mid-chain, emits the batch, and
//!    resumes. Checked against DataFusion 56's HashJoinExec with batch_size = 4.
//! 2. Build-side duplicates: one key repeated D times among 1,048,576 build rows, stored in a chained table (one
//!    chain per key) and in a linear-probing table (one slot per row). Build time, and the cost of probing keys that
//!    are not there.
//! 3. Output explosion: 4,096 build rows and 4,096 probe rows share one key, all in the first probe batch, which makes
//!    16,777,216 output rows. Materializing a batch's matches at once against capping each output batch at 8,192 rows,
//!    and how big DataFusion 56's output batches get.
//! 4. Partition skew: probe rows per partition when both sides are hash-partitioned 8 ways and a fraction of the
//!    probe rows share one key; with salting; and in DataFusion 56's Partitioned and CollectLeft modes.
//!
//! Run: cargo run --release -p m08-joins --example skew
use std::hint::black_box;
use std::sync::Arc;
use std::time::{Duration, Instant};

use datafusion::arrow::array::{ArrayRef, Int64Array, StringArray};
use datafusion::arrow::datatypes::{DataType, Field, Schema};
use datafusion::arrow::record_batch::RecordBatch;
use datafusion::datasource::MemTable;
use datafusion::error::Result;
use datafusion::logical_expr::JoinType;
use datafusion::physical_expr::expressions::col as physical_col;
use datafusion::physical_plan::joins::{HashJoinExecBuilder, PartitionMode};
use datafusion::physical_plan::{ExecutionPlan, collect, execute_stream};
use datafusion::prelude::*;
use futures::StreamExt;
use labkit::timing::Summary;

const BUILD_ROWS: usize = 1_048_576;
const PROBE_ROWS: usize = 4_194_304;
const HOT: i64 = 7;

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

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

fn slot(k: i64, bits: u32) -> usize {
    ((k as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> (64 - bits)) as usize
}

/// Chained: one head per bucket, rows linked through `next` (row i stored as i + 1). Duplicates of a key form one
/// stretch of one chain, and keys in other buckets never see them.
struct Chained {
    bits: u32,
    heads: Vec<u32>,
    next: Vec<u32>,
    keys: Vec<i64>,
}

impl Chained {
    fn build(keys: &[i64]) -> Self {
        let bits = keys.len().next_power_of_two().trailing_zeros().max(2);
        let mut t = Chained {
            bits,
            heads: vec![0; 1 << bits],
            next: vec![0; keys.len()],
            keys: keys.to_vec(),
        };
        for (i, &k) in keys.iter().enumerate() {
            let b = slot(k, bits);
            t.next[i] = t.heads[b];
            t.heads[b] = i as u32 + 1;
        }
        t
    }
    fn count(&self, k: i64) -> usize {
        let (mut c, mut n) = (self.heads[slot(k, self.bits)], 0);
        while c != 0 {
            let i = c as usize - 1;
            n += (self.keys[i] == k) as usize;
            c = self.next[i];
        }
        n
    }
}

/// Linear probing with one slot per build row, at load factor 0.5: duplicates of a key occupy a run of slots.
struct Linear {
    bits: u32,
    keys: Vec<i64>,
    used: Vec<bool>,
}

impl Linear {
    fn build(keys: &[i64]) -> Self {
        let bits = (2 * keys.len()).next_power_of_two().trailing_zeros();
        let mask = (1usize << bits) - 1;
        let mut t = Linear {
            bits,
            keys: vec![0; 1 << bits],
            used: vec![false; 1 << bits],
        };
        for &k in keys {
            let mut s = slot(k, bits);
            while t.used[s] {
                s = (s + 1) & mask;
            }
            t.used[s] = true;
            t.keys[s] = k;
        }
        t
    }
    fn count(&self, k: i64) -> usize {
        let mask = (1usize << self.bits) - 1;
        let (mut s, mut n) = (slot(k, self.bits), 0);
        while self.used[s] {
            n += (self.keys[s] == k) as usize;
            s = (s + 1) & mask;
        }
        n
    }
}

// ---------------------------------------------------------------- 1. the traced overflow

const T_BUILD: [(&str, i64); 6] = [
    ("c1", 7),
    ("c2", 3),
    ("c3", 7),
    ("c4", 7),
    ("c5", 5),
    ("c6", 7),
];
const T_PROBE: [(&str, i64); 4] = [("p1", 7), ("p2", 5), ("p3", 7), ("p4", 9)];
const T_CAP: usize = 4;

/// The probe loop with a cap on output rows per batch. Its state between calls is (probe row, chain position).
fn capped_probe(
    t: &Chained,
    probe: &[i64],
    cap: usize,
    mut on_batch: impl FnMut(&[(u32, u32)]),
    trace: bool,
) {
    let name_p = |j: usize| T_PROBE.get(j).map_or("", |p| p.0);
    let name_b = |i: usize| T_BUILD.get(i).map_or("", |b| b.0);
    macro_rules! say {
        ($($a:tt)*) => { if trace { println!("TRACE {}", format!($($a)*)); } };
    }
    let mut out: Vec<(u32, u32)> = Vec::with_capacity(cap);
    let mut batches = 0;
    let mut j = 0;
    let mut resume: Option<u32> = None;
    while j < probe.len() {
        let k = probe[j];
        let mut c = match resume.take() {
            Some(c) => {
                say!("resume {} at {}", name_p(j), name_b(c as usize - 1));
                c
            }
            None => t.heads[slot(k, t.bits)],
        };
        let mut found = false;
        while c != 0 {
            let i = c as usize - 1;
            if t.keys[i] == k {
                found = true;
                out.push((j as u32, i as u32));
                say!(
                    "{} matches {}: output row {} of {cap}",
                    name_p(j),
                    name_b(i),
                    out.len()
                );
                if out.len() == cap {
                    batches += 1;
                    let next = t.next[i];
                    if next != 0 {
                        say!(
                            "batch {batches} is full: emit it, and remember ({}, at {})",
                            name_p(j),
                            name_b(next as usize - 1)
                        );
                        resume = Some(next);
                    } else {
                        say!(
                            "batch {batches} is full: emit it; {} has no more chain",
                            name_p(j)
                        );
                    }
                    on_batch(&out);
                    out.clear();
                    if resume.is_some() {
                        break;
                    }
                }
            }
            c = t.next[i];
        }
        if resume.is_none() {
            if !found {
                say!("{} matches nothing", name_p(j));
            }
            j += 1;
        }
    }
    if !out.is_empty() {
        batches += 1;
        say!(
            "probe input exhausted: emit batch {batches} with {} row{}",
            out.len(),
            if out.len() == 1 { "" } else { "s" }
        );
        on_batch(&out);
    }
}

/// The same join, materializing every match of a probe batch before emitting it.
fn uncapped_probe(
    t: &Chained,
    probe: &[i64],
    batch: usize,
    mut on_batch: impl FnMut(&[(u32, u32)]),
) {
    let mut out: Vec<(u32, u32)> = Vec::new();
    for (b, chunk) in probe.chunks(batch).enumerate() {
        out.clear();
        for (o, &k) in chunk.iter().enumerate() {
            let mut c = t.heads[slot(k, t.bits)];
            while c != 0 {
                let i = c as usize - 1;
                if t.keys[i] == k {
                    out.push(((b * batch + o) as u32, i as u32));
                }
                c = t.next[i];
            }
        }
        on_batch(&out);
    }
}

async fn traced() -> Result<()> {
    let keys: Vec<i64> = T_BUILD.iter().map(|b| b.1).collect();
    let probe: Vec<i64> = T_PROBE.iter().map(|p| p.1).collect();
    let t = Chained::build(&keys);
    println!("== One probe batch, output capped at {T_CAP} rows");
    let mut ours = Vec::new();
    capped_probe(&t, &probe, T_CAP, |b| ours.push(b.len()), true);
    let total: usize = ours.iter().sum();
    println!("OURS batches {:?} | rows {total}", ours);

    let ctx = SessionContext::new_with_config(
        SessionConfig::new()
            .with_target_partitions(1)
            .with_batch_size(T_CAP),
    );
    let batch = |rows: &[(&str, i64)], id: &str, k: &str| -> Result<RecordBatch> {
        Ok(RecordBatch::try_new(
            Arc::new(Schema::new(vec![
                Field::new(id, DataType::Utf8, false),
                Field::new(k, DataType::Int64, false),
            ])),
            vec![
                Arc::new(StringArray::from(
                    rows.iter().map(|r| r.0).collect::<Vec<_>>(),
                )) as ArrayRef,
                Arc::new(Int64Array::from(
                    rows.iter().map(|r| r.1).collect::<Vec<_>>(),
                )),
            ],
        )?)
    };
    ctx.register_batch("b", batch(&T_BUILD, "bid", "bk")?)?;
    ctx.register_batch("p", batch(&T_PROBE, "pid", "pk")?)?;
    let bp = ctx
        .sql("SELECT bid, bk FROM b")
        .await?
        .create_physical_plan()
        .await?;
    let pp = ctx
        .sql("SELECT pid, pk FROM p")
        .await?
        .create_physical_plan()
        .await?;
    let on = vec![(
        physical_col("bk", &bp.schema())?,
        physical_col("pk", &pp.schema())?,
    )];
    let plan = HashJoinExecBuilder::new(bp, pp, on, JoinType::Inner)
        .with_partition_mode(PartitionMode::CollectLeft)
        .build_exec()?;
    let sizes: Vec<usize> = collect(plan, ctx.task_ctx())
        .await?
        .iter()
        .map(|b| b.num_rows())
        .collect();
    assert_eq!(sizes.iter().sum::<usize>(), total);
    assert!(sizes.iter().all(|&s| s <= T_CAP));
    println!(
        "DATAFUSION batch_size {T_CAP} | batches {:?} | rows {}",
        sizes,
        sizes.iter().sum::<usize>()
    );
    Ok(())
}

// ---------------------------------------------------------------- 2. duplicates in the table

fn duplicates(runs: usize) {
    println!("\n== Build-side duplicates: one key repeated D times among {BUILD_ROWS} build rows");
    // Unique build keys are even, probe keys odd: every probe misses, so its cost is the walk alone.
    let probe: Vec<i64> = (0..PROBE_ROWS as u64)
        .map(|i| ((rand(i, 2) >> 1) | 1) as i64)
        .collect();
    for d in [1usize, 64, 1024, 16_384, 65_536] {
        let keys: Vec<i64> = (0..BUILD_ROWS as u64)
            .map(|i| {
                if (i as usize) < d {
                    HOT
                } else {
                    (rand(i, 1) >> 1 << 1) as i64
                }
            })
            .collect();
        let tc = time(runs, || {
            black_box(Chained::build(black_box(&keys)));
        });
        let tl = time(if d >= 16_384 { 1 } else { runs }, || {
            black_box(Linear::build(black_box(&keys)));
        });
        let (c, l) = (Chained::build(&keys), Linear::build(&keys));
        assert_eq!(c.count(HOT), d.max(1));
        assert_eq!(l.count(HOT), d.max(1));
        let pc = time(runs, || {
            black_box(probe.iter().map(|&k| c.count(k)).sum::<usize>());
        });
        let pl = time(if d >= 16_384 { 1 } else { runs }, || {
            black_box(probe.iter().map(|&k| l.count(k)).sum::<usize>());
        });
        let hc = time(runs, || {
            black_box((0..1000).map(|_| c.count(black_box(HOT))).sum::<usize>());
        });
        let hl = time(runs, || {
            black_box((0..1000).map(|_| l.count(black_box(HOT))).sum::<usize>());
        });
        println!(
            "DUPS D {d} | chained build {:.1} ms | linear build {:.1} ms | chained miss probes {:.1} ms | linear miss probes {:.1} ms | chained hot lookup {:.0} ns | linear hot lookup {:.0} ns",
            ms(tc),
            ms(tl),
            ms(pc),
            ms(pl),
            hc.as_secs_f64() * 1e9 / 1000.0,
            hl.as_secs_f64() * 1e9 / 1000.0,
        );
    }
}

// ---------------------------------------------------------------- 3. output explosion

const HOT_BUILD: usize = 4096;
const HOT_PROBE: usize = 4096;
const BATCH: usize = 8192;

fn explosion_data() -> (Vec<i64>, Vec<i64>) {
    let build: Vec<i64> = (0..BUILD_ROWS as u64)
        .map(|i| {
            if (i as usize) < HOT_BUILD {
                HOT
            } else {
                ((rand(i, 1) >> 1 << 1) as i64).wrapping_add(1_000)
            }
        })
        .collect();
    // The hot probe rows are the first 4,096: all inside the first 8,192-row probe batch.
    let probe: Vec<i64> = (0..PROBE_ROWS as u64)
        .map(|i| {
            if (i as usize) < HOT_PROBE {
                HOT
            } else {
                ((rand(i, 2) >> 1) | 1) as i64
            }
        })
        .collect();
    (build, probe)
}

async fn explosion(runs: usize) -> Result<()> {
    let (build, probe) = explosion_data();
    let t = Chained::build(&build);
    let expect = HOT_BUILD * HOT_PROBE;
    println!(
        "\n== Output explosion: {HOT_BUILD} x {HOT_PROBE} rows share one key, in the first {BATCH}-row probe batch"
    );
    for (label, capped) in [
        ("materialize each probe batch", false),
        ("cap output batches", true),
    ] {
        let mut biggest = 0;
        let mut rows = 0;
        let mut batches = 0;
        let mut consume = |b: &[(u32, u32)]| {
            biggest = biggest.max(b.len());
            rows += b.len();
            batches += 1;
            black_box(b.iter().map(|p| p.1 as u64).sum::<u64>());
        };
        if capped {
            capped_probe(&t, &probe, BATCH, &mut consume, false);
        } else {
            uncapped_probe(&t, &probe, BATCH, &mut consume);
        }
        assert_eq!(rows, expect);
        let d = time(runs, || {
            let f = |b: &[(u32, u32)]| {
                black_box(b.iter().map(|p| p.1 as u64).sum::<u64>());
            };
            if capped {
                capped_probe(&t, &probe, BATCH, f, false);
            } else {
                uncapped_probe(&t, &probe, BATCH, f);
            }
        });
        println!(
            "EXPLODE {label} | rows {rows} | batches {batches} | biggest batch {biggest} rows | index buffer {:.1} MiB | {:.1} ms",
            (biggest * 8) as f64 / (1 << 20) as f64,
            ms(d)
        );
    }
    // DataFusion: the join alone, streamed, so that its output batches can be measured.
    let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
    let table = |name: &str, v: &[i64]| -> Result<Arc<MemTable>> {
        let schema = Arc::new(Schema::new(vec![Field::new(name, DataType::Int64, false)]));
        let batches = v
            .chunks(BATCH)
            .map(|c| {
                RecordBatch::try_new(
                    Arc::clone(&schema),
                    vec![Arc::new(Int64Array::from(c.to_vec())) as ArrayRef],
                )
            })
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(Arc::new(MemTable::try_new(schema, vec![batches])?))
    };
    ctx.register_table("b", table("bk", &build)?)?;
    ctx.register_table("p", table("pk", &probe)?)?;
    let mut times = Vec::new();
    let (mut biggest, mut batches, mut rows) = (0, 0, 0);
    for _ in 0..runs {
        let plan = ctx
            .sql("SELECT bk FROM p JOIN b ON b.bk = p.pk")
            .await?
            .create_physical_plan()
            .await?;
        let t0 = Instant::now();
        let mut s = execute_stream(plan, ctx.task_ctx())?;
        (biggest, batches, rows) = (0, 0, 0);
        while let Some(b) = s.next().await {
            let n = b?.num_rows();
            biggest = biggest.max(n);
            batches += 1;
            rows += n;
        }
        times.push(t0.elapsed());
    }
    assert_eq!(rows, expect);
    println!(
        "DATAFUSION explosion | rows {rows} | batches {batches} | biggest batch {biggest} rows | {:.1} ms",
        ms(Summary::of(&times).median)
    );
    Ok(())
}

// ---------------------------------------------------------------- 4. partition skew

const PARTS: usize = 8;
const SALTS: u64 = 8;

fn part(k: i64) -> usize {
    (((k as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93) >> 32) % PARTS as u64) as usize
}

fn skew_probe(frac: f64) -> Vec<i64> {
    let hot = (PROBE_ROWS as f64 * frac) as u64;
    (0..PROBE_ROWS as u64)
        .map(|i| {
            if rand(i, 3) % PROBE_ROWS as u64 >= hot {
                (rand(i, 2) % BUILD_ROWS as u64) as i64
            } else {
                HOT
            }
        })
        .collect()
}

fn spread(counts: &[usize]) -> String {
    let mean = counts.iter().sum::<usize>() as f64 / counts.len() as f64;
    let max = *counts.iter().max().unwrap_or(&0);
    format!("max/mean {:.2} | {:?}", max as f64 / mean, counts)
}

async fn partitions() -> Result<()> {
    println!(
        "\n== Partition skew: {PROBE_ROWS} probe rows hash-partitioned {PARTS} ways, a fraction sharing one key"
    );
    let build: Vec<i64> = (0..BUILD_ROWS as i64).collect();
    for frac in [0.0, 0.1, 0.3] {
        let probe = skew_probe(frac);
        let mut plain = vec![0usize; PARTS];
        for &k in &probe {
            plain[part(k)] += 1;
        }
        println!("PARTS hash | hot {frac} | {}", spread(&plain));
        // Salting: the hot key's probe rows are spread over SALTS partitions by a per-row salt, and its build row is
        // copied to all of them, so every salted pair still meets.
        let mut salted = vec![0usize; PARTS];
        for (i, &k) in probe.iter().enumerate() {
            let p = if k == HOT {
                (part(k) + (rand(i as u64, 9) % SALTS) as usize) % PARTS
            } else {
                part(k)
            };
            salted[p] += 1;
        }
        println!(
            "PARTS salted | hot {frac} | {} | build rows copied {}",
            spread(&salted),
            SALTS - 1
        );
    }

    // DataFusion: the same join with 8 partitions, in both modes; per-partition probe rows from its metrics.
    let probe = skew_probe(0.3);
    let expect = probe.len();
    for (label, mode) in [
        ("Partitioned", PartitionMode::Partitioned),
        ("CollectLeft", PartitionMode::CollectLeft),
    ] {
        let mut config = SessionConfig::new().with_target_partitions(PARTS);
        let o = &mut config.options_mut().optimizer;
        if mode == PartitionMode::Partitioned {
            o.hash_join_single_partition_threshold = 0;
            o.hash_join_single_partition_threshold_rows = 0;
        } else {
            o.hash_join_single_partition_threshold = usize::MAX;
            o.hash_join_single_partition_threshold_rows = usize::MAX;
        }
        let ctx = SessionContext::new_with_config(config);
        let table = |name: &str, v: &[i64]| -> Result<Arc<MemTable>> {
            let schema = Arc::new(Schema::new(vec![Field::new(name, DataType::Int64, false)]));
            let batches = v
                .chunks(BATCH)
                .map(|c| {
                    RecordBatch::try_new(
                        Arc::clone(&schema),
                        vec![Arc::new(Int64Array::from(c.to_vec())) as ArrayRef],
                    )
                })
                .collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(Arc::new(MemTable::try_new(schema, vec![batches])?))
        };
        ctx.register_table("b", table("bk", &build)?)?;
        ctx.register_table("p", table("pk", &probe)?)?;
        let plan = ctx
            .sql("SELECT count(*) FROM p JOIN b ON b.bk = p.pk")
            .await?
            .create_physical_plan()
            .await?;
        let out = collect(Arc::clone(&plan), ctx.task_ctx()).await?;
        let n = out[0]
            .column(0)
            .as_any()
            .downcast_ref::<Int64Array>()
            .expect("count")
            .value(0);
        assert_eq!(n as usize, expect);
        let hj = find(&plan, "HashJoinExec").expect("a hash join");
        let line = datafusion::physical_plan::displayable(hj.as_ref())
            .one_line()
            .to_string();
        assert!(line.contains(&format!("mode={label}")), "{line}");
        let mut per = vec![0usize; PARTS];
        if let Some(m) = hj.metrics() {
            for x in m.iter() {
                if x.value().name() == "input_rows"
                    && let Some(p) = x.partition()
                {
                    per[p] += x.value().as_usize();
                }
            }
        }
        assert_eq!(per.iter().sum::<usize>(), expect);
        println!("DATAFUSION mode {label} | hot 0.3 | {}", spread(&per));
    }
    Ok(())
}

fn find<'a>(plan: &'a Arc<dyn ExecutionPlan>, name: &str) -> Option<&'a Arc<dyn ExecutionPlan>> {
    if plan.name() == name {
        return Some(plan);
    }
    plan.children().into_iter().find_map(|c| find(c, name))
}

#[tokio::main]
async fn main() -> Result<()> {
    traced().await?;
    let runs = 5;
    duplicates(runs);
    explosion(runs).await?;
    partitions().await?;
    Ok(())
}
