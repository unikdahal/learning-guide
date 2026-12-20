//! Article: "Grace hash join" (programs from its "Worked example", "Measured" and "In real engines" sections).
//! 1. A traced Grace hash join of 8 build rows and 8 probe rows with 4 partitions: both sides are split by hash into
//!    partition files, then each pair of files is joined in memory. Checked against an in-memory hash join.
//! 2. At scale: 4,194,304 build rows (64 MiB) and 16,777,216 probe rows (256 MiB) of (key, payload), joined in memory
//!    and by a Grace hash join that writes its partitions to temporary files, for 4 to 1,024 partitions. Time of each
//!    phase, bytes written, and the memory each phase needs.
//! 3. DataFusion 56 with a memory limit: its HashJoinExec does not spill, so it fails; its sort-merge join spills its
//!    sorts and finishes.
//!
//! Run: cargo run --release -p m08-joins --example grace
use std::fs::File;
use std::hint::black_box;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use datafusion::arrow::array::{ArrayRef, Int64Array};
use datafusion::arrow::datatypes::{DataType, Field, Schema};
use datafusion::arrow::record_batch::RecordBatch;
use datafusion::datasource::MemTable;
use datafusion::error::Result;
use datafusion::execution::memory_pool::FairSpillPool;
use datafusion::execution::runtime_env::RuntimeEnvBuilder;
use datafusion::physical_plan::{ExecutionPlan, collect};
use datafusion::prelude::*;
use labkit::timing::Summary;

const BUILD_ROWS: usize = 4_194_304;
const PROBE_ROWS: usize = 16_777_216;
const BUF: usize = 64 * 1024;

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

/// The partition is chosen from the hash's top bits, and the bucket inside a partition's table from the bits below
/// them, so that the two choices are independent.
fn partition_of(h: u64, pbits: u32) -> usize {
    if pbits == 0 {
        0
    } else {
        (h >> (64 - pbits)) as usize
    }
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

/// An in-memory chained hash table over (key, payload) rows.
struct Table {
    bits: u32,
    shift: u32,
    heads: Vec<u32>,
    next: Vec<u32>,
    rows: Vec<(i64, i64)>,
}

impl Table {
    fn build(rows: Vec<(i64, i64)>, pbits: u32) -> Self {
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
    fn bytes(&self) -> usize {
        self.heads.len() * 4 + self.next.len() * 4 + self.rows.len() * 16
    }
    /// Calls `f(probe payload, build payload)` for every match.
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

/// (count, sum of build payload * probe payload mod 2^64): the join's result, compared across implementations.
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

struct Spill {
    files: Vec<PathBuf>,
    bytes: u64,
}

fn tmpdir() -> PathBuf {
    let d = std::env::temp_dir().join(format!("m08-grace-{}", std::process::id()));
    std::fs::create_dir_all(&d).expect("temp dir");
    d
}

/// Phase 1 for one input: one buffered file per partition.
fn partition(rows: &[(i64, i64)], pbits: u32, tag: &str, dir: &std::path::Path) -> Spill {
    let p = 1usize << pbits;
    let files: Vec<PathBuf> = (0..p).map(|i| dir.join(format!("{tag}-{i}.bin"))).collect();
    let mut w: Vec<BufWriter<File>> = files
        .iter()
        .map(|f| BufWriter::with_capacity(BUF, File::create(f).expect("create")))
        .collect();
    for &(k, v) in rows {
        let out = &mut w[partition_of(hash(k), pbits)];
        out.write_all(&k.to_le_bytes()).expect("write");
        out.write_all(&v.to_le_bytes()).expect("write");
    }
    for mut x in w {
        x.flush().expect("flush");
    }
    Spill {
        files,
        bytes: rows.len() as u64 * 16,
    }
}

fn read_rows(path: &PathBuf) -> Vec<(i64, i64)> {
    let mut buf = Vec::new();
    BufReader::with_capacity(BUF, File::open(path).expect("open"))
        .read_to_end(&mut buf)
        .expect("read");
    buf.chunks_exact(16)
        .map(|c| {
            let k = i64::from_le_bytes(c[..8].try_into().expect("8 bytes"));
            let v = i64::from_le_bytes(c[8..].try_into().expect("8 bytes"));
            (k, v)
        })
        .collect()
}

struct GraceRun {
    digest: Digest,
    partition: Duration,
    join: Duration,
    written: u64,
    largest_table: usize,
    smallest_rows: usize,
    largest_rows: usize,
}

/// Phase 2: for each partition, build a table from its build file and stream its probe file through it.
fn grace(
    build: &[(i64, i64)],
    probe: &[(i64, i64)],
    pbits: u32,
    trace: Option<(&[&str], &[&str])>,
) -> GraceRun {
    let dir = tmpdir();
    let t0 = Instant::now();
    let b = partition(build, pbits, "build", &dir);
    let p = partition(probe, pbits, "probe", &dir);
    let t_part = t0.elapsed();
    if let Some((bn, pn)) = trace {
        for (i, &(k, _)) in build.iter().enumerate() {
            println!(
                "TRACE partition | {} = {k} goes to build file {}",
                bn[i],
                partition_of(hash(k), pbits)
            );
        }
        for (i, &(k, _)) in probe.iter().enumerate() {
            println!(
                "TRACE partition | {} = {k} goes to probe file {}",
                pn[i],
                partition_of(hash(k), pbits)
            );
        }
    }
    let t1 = Instant::now();
    let (mut n, mut s) = (0u64, 0u64);
    let (mut largest, mut smallest_rows, mut largest_rows) = (0, usize::MAX, 0);
    for i in 0..b.files.len() {
        let rows = read_rows(&b.files[i]);
        smallest_rows = smallest_rows.min(rows.len());
        largest_rows = largest_rows.max(rows.len());
        let t = Table::build(rows, pbits);
        largest = largest.max(t.bytes());
        let probe_rows = read_rows(&p.files[i]);
        if trace.is_some() {
            println!(
                "TRACE join | partition {i}: build table of {} rows, probe file of {} rows",
                t.rows.len(),
                probe_rows.len()
            );
        }
        for &(k, v) in &probe_rows {
            t.probe(k, |bv| {
                n += 1;
                s = s.wrapping_add((bv as u64).wrapping_mul(v as u64));
                if trace.is_some() {
                    println!(
                        "TRACE join | partition {i}: probe key {k} matches build payload {bv}"
                    );
                }
            });
        }
    }
    let t_join = t1.elapsed();
    std::fs::remove_dir_all(&dir).expect("cleanup");
    GraceRun {
        digest: (n, s),
        partition: t_part,
        join: t_join,
        written: b.bytes + p.bytes,
        largest_table: largest,
        smallest_rows,
        largest_rows,
    }
}

// ---------------------------------------------------------------- 1. traced

fn traced() {
    let bn = ["b1", "b2", "b3", "b4", "b5", "b6", "b7", "b8"];
    let pn = ["p1", "p2", "p3", "p4", "p5", "p6", "p7", "p8"];
    let build: Vec<(i64, i64)> = [11, 4, 23, 8, 15, 42, 16, 30]
        .iter()
        .enumerate()
        .map(|(i, &k)| (k, 100 + i as i64))
        .collect();
    let probe: Vec<(i64, i64)> = [4, 42, 9, 15, 30, 11, 50, 8]
        .iter()
        .enumerate()
        .map(|(i, &k)| (k, i as i64 + 1))
        .collect();
    println!("== Grace hash join, 4 partitions");
    let r = grace(&build, &probe, 2, Some((&bn, &pn)));
    let m = in_memory(&build, &probe);
    assert_eq!(r.digest, m);
    println!("RESULT grace {:?} | in memory {:?} | agree", r.digest, m);
}

// ---------------------------------------------------------------- 2. at scale

/// Rows of (key, payload).
type Rows = Vec<(i64, i64)>;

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
    println!("\n== At scale: {BUILD_ROWS} build rows, {PROBE_ROWS} probe rows, 16 bytes each");
    let mut times = Vec::new();
    let mut digest = (0, 0);
    let mut table_bytes = 0;
    for _ in 0..runs {
        let t = Instant::now();
        digest = in_memory(black_box(&build), black_box(&probe));
        times.push(t.elapsed());
        table_bytes = Table::build(build.clone(), 0).bytes();
    }
    println!(
        "INMEMORY | rows {} | table {:.1} MiB | {:.1} ms",
        digest.0,
        table_bytes as f64 / (1 << 20) as f64,
        ms(Summary::of(&times).median)
    );
    for pbits in [2u32, 4, 6, 8, 10] {
        let mut part = Vec::new();
        let mut join = Vec::new();
        let mut last = None;
        for _ in 0..runs {
            let r = grace(&build, &probe, pbits, None);
            assert_eq!(r.digest, digest);
            part.push(r.partition);
            join.push(r.join);
            last = Some(r);
        }
        let r = last.expect("a run");
        let p = 1usize << pbits;
        println!(
            "GRACE partitions {p} | written {:.0} MiB | partition {:.1} ms | join {:.1} ms | write buffers {:.1} MiB | largest table {:.2} MiB | build rows per partition {}..{}",
            r.written as f64 / (1 << 20) as f64,
            ms(Summary::of(&part).median),
            ms(Summary::of(&join).median),
            (p * BUF) as f64 / (1 << 20) as f64,
            r.largest_table as f64 / (1 << 20) as f64,
            r.smallest_rows,
            r.largest_rows
        );
    }
}

// ---------------------------------------------------------------- 3. DataFusion with a memory limit

fn find<'a>(plan: &'a Arc<dyn ExecutionPlan>, name: &str) -> Option<&'a Arc<dyn ExecutionPlan>> {
    if plan.name() == name {
        return Some(plan);
    }
    plan.children().into_iter().find_map(|c| find(c, name))
}

fn sum_metric(plan: &Arc<dyn ExecutionPlan>, name: &str, metric: &str) -> usize {
    let mut total = 0;
    if plan.name() == name
        && let Some(m) = plan.metrics()
    {
        total += m
            .iter()
            .filter(|x| x.value().name() == metric)
            .map(|x| x.value().as_usize())
            .sum::<usize>();
    }
    for c in plan.children() {
        total += sum_metric(c, name, metric);
    }
    total
}

async fn datafusion(runs: usize) -> Result<()> {
    let (build, probe) = data();
    let expect = in_memory(&build, &probe).0 as i64;
    let table = |rows: &[(i64, i64)], k: &str, v: &str| -> Result<Arc<MemTable>> {
        let schema = Arc::new(Schema::new(vec![
            Field::new(k, DataType::Int64, false),
            Field::new(v, DataType::Int64, false),
        ]));
        let batches = rows
            .chunks(8192)
            .map(|c| {
                RecordBatch::try_new(
                    Arc::clone(&schema),
                    vec![
                        Arc::new(Int64Array::from(c.iter().map(|r| r.0).collect::<Vec<_>>()))
                            as ArrayRef,
                        Arc::new(Int64Array::from(c.iter().map(|r| r.1).collect::<Vec<_>>())),
                    ],
                )
            })
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(Arc::new(MemTable::try_new(schema, vec![batches])?))
    };
    println!(
        "\n== DataFusion 56, with and without a memory limit (hash join: one partition; sort-merge join: two)"
    );
    let sql = "SELECT count(*) FROM p JOIN b ON b.bk = p.pk";
    for (label, limit_mib, hash_join) in [
        ("hash join, no limit", 0usize, true),
        ("hash join, 64 MiB limit", 64, true),
        ("sort-merge join, 64 MiB limit", 64, false),
        ("hash join, 128 MiB limit", 128, true),
        ("sort-merge join, 128 MiB limit", 128, false),
    ] {
        let mut builder = RuntimeEnvBuilder::new();
        if limit_mib > 0 {
            builder = builder.with_memory_pool(Arc::new(FairSpillPool::new(limit_mib << 20)));
        }
        let runtime = builder.build_arc()?;
        // DataFusion plans a sort-merge join only with more than one partition.
        let mut config = SessionConfig::new().with_target_partitions(if hash_join { 1 } else { 2 });
        config.options_mut().optimizer.prefer_hash_join = hash_join;
        let ctx = SessionContext::new_with_config_rt(config, runtime);
        ctx.register_table("b", table(&build, "bk", "bv")?)?;
        ctx.register_table("p", table(&probe, "pk", "pv")?)?;
        let mut times = Vec::new();
        let mut outcome = String::new();
        let mut plan_last = None;
        for _ in 0..runs {
            // Drop the previous run's plan first: it still holds its build side's memory reservation.
            plan_last = None;
            let plan = ctx.sql(sql).await?.create_physical_plan().await?;
            let t = Instant::now();
            match collect(Arc::clone(&plan), ctx.task_ctx()).await {
                Ok(out) => {
                    times.push(t.elapsed());
                    let n = out[0]
                        .column(0)
                        .as_any()
                        .downcast_ref::<Int64Array>()
                        .expect("count")
                        .value(0);
                    assert_eq!(n, expect);
                    outcome = format!("rows {n}");
                }
                Err(e) => {
                    let msg = e.to_string();
                    let first = msg.lines().next().unwrap_or("").to_string();
                    outcome = format!("error: {}", first.chars().take(160).collect::<String>());
                    break;
                }
            }
            plan_last = Some(plan);
        }
        let join = plan_last
            .as_ref()
            .map(|p| {
                if find(p, "HashJoinExec").is_some() {
                    "HashJoinExec"
                } else if find(p, "SortMergeJoinExec").is_some() {
                    "SortMergeJoinExec"
                } else {
                    "?"
                }
            })
            .unwrap_or(if hash_join {
                "HashJoinExec"
            } else {
                "SortMergeJoinExec"
            });
        let build_mem = plan_last
            .as_ref()
            .map(|p| sum_metric(p, "HashJoinExec", "build_mem_used"))
            .unwrap_or(0);
        let (spills, spilled) = plan_last
            .as_ref()
            .map(|p| {
                (
                    sum_metric(p, "SortExec", "spill_count"),
                    sum_metric(p, "SortExec", "spilled_bytes"),
                )
            })
            .unwrap_or((0, 0));
        let time = if times.is_empty() {
            "-".to_string()
        } else {
            format!("{:.1} ms", ms(Summary::of(&times).median))
        };
        println!(
            "DATAFUSION {label} | {join} | {outcome} | hash table memory {:.0} MiB | sort spills {spills} | spilled {:.0} MiB | {time}",
            build_mem as f64 / (1 << 20) as f64,
            spilled as f64 / (1 << 20) as f64
        );
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    traced();
    let runs = 3;
    scale(runs);
    datafusion(runs).await?;
    Ok(())
}
