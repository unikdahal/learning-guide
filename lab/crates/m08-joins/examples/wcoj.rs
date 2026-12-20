//! Article: "Worst-case optimal joins" (programs from its "Worked example", "Measured" and "In real engines" sections).
//! The triangle query R(a, b) ⋈ S(b, c) ⋈ T(a, c) on one edge table, with every edge oriented from the smaller node
//! id to the larger, so that each triangle a < b < c is found once.
//! 1. Traced on a 6-node graph: a generic join (attribute order a, b, c) that intersects adjacency lists instead of
//!    joining two tables at a time.
//! 2. At scale: a random graph of about 1,000,000 edges over 65,536 nodes, and the same graph with 4 hub nodes that each
//!    have 4,096 smaller and 4,096 larger neighbors. A binary plan (R ⋈ S, then T) against the generic join: the
//!    number of intermediate rows (wedges a → b → c), triangles, and time.
//! 3. DataFusion 56 on the same query in SQL: three-table self-join, planned as binary hash joins.
//!
//! Run: cargo run --release -p m08-joins --example wcoj
use std::collections::HashSet;
use std::hint::black_box;
use std::sync::Arc;
use std::time::{Duration, Instant};

use datafusion::arrow::array::{ArrayRef, Int64Array};
use datafusion::arrow::datatypes::{DataType, Field, Schema};
use datafusion::arrow::record_batch::RecordBatch;
use datafusion::datasource::MemTable;
use datafusion::error::Result;
use datafusion::physical_plan::collect;
use datafusion::prelude::*;
use labkit::timing::Summary;

const NODES: u64 = 65_536;
const EDGES: usize = 1_048_576;
const HUBS: u64 = 4;
const HUB_DEGREE: usize = 4_096;

/// splitmix64 of (i, k): a well-mixed 64-bit value for row i of stream k.
fn rand(i: u64, k: u64) -> u64 {
    let mut z = i
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(k.wrapping_mul(0xD1B5_4A32_D192_ED03));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

/// Sorted, deduplicated edges u < v.
fn graph(hubs: bool) -> Vec<(u32, u32)> {
    let mut e: Vec<(u32, u32)> = (0..EDGES as u64)
        .map(|i| {
            let (a, b) = ((rand(i, 1) % NODES) as u32, (rand(i, 2) % NODES) as u32);
            (a.min(b), a.max(b))
        })
        .filter(|(a, b)| a != b)
        .collect();
    if hubs {
        for h in 0..HUBS {
            let hub = (NODES / 2 + h) as u32;
            for i in 0..HUB_DEGREE as u64 {
                let below = (rand(i, 10 + h) % (NODES / 2)) as u32;
                let above = (NODES / 2 + HUBS + rand(i, 20 + h) % (NODES / 2 - HUBS)) as u32;
                e.push((below, hub));
                e.push((hub, above));
            }
        }
    }
    e.sort_unstable();
    e.dedup();
    e
}

/// Adjacency lists: out[u] = sorted v with (u, v) an edge.
fn adjacency(e: &[(u32, u32)]) -> Vec<Vec<u32>> {
    let mut out = vec![Vec::new(); NODES as usize];
    for &(a, b) in e {
        out[a as usize].push(b);
    }
    out
}

/// Binary plan: join R and S on b, producing every wedge a → b → c, then keep those with (a, c) in T.
fn binary(e: &[(u32, u32)], out: &[Vec<u32>]) -> (u64, u64) {
    let t: HashSet<u64> = e
        .iter()
        .map(|&(a, c)| ((a as u64) << 32) | c as u64)
        .collect();
    let (mut wedges, mut tri) = (0u64, 0u64);
    for &(a, b) in e {
        for &c in &out[b as usize] {
            wedges += 1;
            tri += t.contains(&(((a as u64) << 32) | c as u64)) as u64;
        }
    }
    (wedges, tri)
}

/// Generic join, attribute order a, b, c: for each a, each b in out(a), and each c in out(a) ∩ out(b). The
/// intersection walks the shorter list and binary-searches the longer, so its cost is bounded by the smaller degree.
fn generic(out: &[Vec<u32>], trace: bool) -> (u64, u64) {
    let (mut work, mut tri) = (0u64, 0u64);
    for (a, oa) in out.iter().enumerate() {
        for &b in oa {
            let ob = &out[b as usize];
            let (small, large) = if oa.len() <= ob.len() {
                (oa, ob)
            } else {
                (ob, oa)
            };
            let mut found = Vec::new();
            for &c in small {
                work += 1;
                if large.binary_search(&c).is_ok() {
                    tri += 1;
                    if trace {
                        found.push(c);
                    }
                }
            }
            if trace {
                println!(
                    "TRACE a = {a}, b = {b}: out(a) = {:?}, out(b) = {:?}, intersection {:?}",
                    oa, ob, found
                );
            }
        }
    }
    (work, tri)
}

fn traced() {
    // Two triangles, 0-1-2 and 1-2-4, plus edges that close nothing.
    let e: Vec<(u32, u32)> = vec![(0, 1), (0, 2), (1, 2), (1, 3), (1, 4), (2, 4), (3, 5)];
    let mut out = vec![Vec::new(); 6];
    for &(a, b) in &e {
        out[a as usize].push(b);
    }
    println!("== Triangles by generic join: edges {:?}", e);
    let (_, tri) = generic(&out, true);
    let (wedges, tri2) = binary(&e, &out);
    assert_eq!(tri, tri2);
    println!("RESULT triangles {tri} | binary plan wedges {wedges}");
}

fn time<F: FnMut() -> (u64, u64)>(runs: usize, mut f: F) -> ((u64, u64), Duration) {
    let mut r = (0, 0);
    let v: Vec<Duration> = (0..runs)
        .map(|_| {
            let t = Instant::now();
            r = black_box(f());
            t.elapsed()
        })
        .collect();
    (r, Summary::of(&v).median)
}

async fn scale(runs: usize) -> Result<()> {
    println!("\n== At scale");
    for (label, hubs) in [("random", false), ("random plus 4 hubs", true)] {
        let e = graph(hubs);
        let out = adjacency(&e);
        let ((wedges, tri), tb) = time(runs, || binary(&e, &out));
        let ((work, tri2), tg) = time(runs, || generic(&out, false));
        assert_eq!(tri, tri2);
        // DataFusion: the triangle query as a three-way self-join of the edge table.
        let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
        let schema = Arc::new(Schema::new(vec![
            Field::new("src", DataType::Int64, false),
            Field::new("dst", DataType::Int64, false),
        ]));
        let batches = e
            .chunks(8192)
            .map(|c| {
                RecordBatch::try_new(
                    Arc::clone(&schema),
                    vec![
                        Arc::new(Int64Array::from(
                            c.iter().map(|x| x.0 as i64).collect::<Vec<_>>(),
                        )) as ArrayRef,
                        Arc::new(Int64Array::from(
                            c.iter().map(|x| x.1 as i64).collect::<Vec<_>>(),
                        )),
                    ],
                )
            })
            .collect::<std::result::Result<Vec<_>, _>>()?;
        ctx.register_table(
            "e",
            Arc::new(MemTable::try_new(Arc::clone(&schema), vec![batches])?),
        )?;
        let sql = "SELECT count(*) FROM e r JOIN e s ON r.dst = s.src JOIN e t ON t.src = r.src AND t.dst = s.dst";
        let mut times = Vec::new();
        for _ in 0..runs {
            let plan = ctx.sql(sql).await?.create_physical_plan().await?;
            let t0 = Instant::now();
            let res = collect(plan, ctx.task_ctx()).await?;
            times.push(t0.elapsed());
            let n = res[0]
                .column(0)
                .as_any()
                .downcast_ref::<Int64Array>()
                .expect("count")
                .value(0);
            assert_eq!(n as u64, tri);
        }
        let max_deg = out.iter().map(|v| v.len()).max().unwrap_or(0);
        println!(
            "WCOJ {label} | edges {} | max out-degree {max_deg} | triangles {tri} | binary wedges {wedges} | binary {:.1} ms | generic work {work} | generic {:.1} ms | DataFusion {:.1} ms",
            e.len(),
            ms(tb),
            ms(tg),
            ms(Summary::of(&times).median)
        );
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    traced();
    scale(3).await?;
    Ok(())
}
