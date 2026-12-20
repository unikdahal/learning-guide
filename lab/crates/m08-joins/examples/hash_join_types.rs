//! Article: "Outer, semi and anti joins in a hash join" (programs from its "Worked example", "Costs" and "In real
//! engines" sections).
//! 1. One build table and one probe input, joined seven ways by a single hash join loop: inner, probe-side outer,
//!    semi and anti (decided while probing), and build-side outer, semi and anti (decided at the end from a
//!    visited bitmap). Each result is checked against DataFusion 56's HashJoinExec with the same join type.
//! 2. The same seven variants at scale: 1,048,576 customers as the build side, 4,194,304 orders probing it.
//! 3. DataFusion 56 on SQL that asks for these joins: the physical join type it plans, its build side, and its time.
//!
//! Run: cargo run --release -p m08-joins --example hash_join_types
use std::hint::black_box;
use std::sync::Arc;
use std::time::{Duration, Instant};

use datafusion::arrow::array::{Array, ArrayRef, Int64Array, StringArray};
use datafusion::arrow::datatypes::{DataType, Field, Schema};
use datafusion::arrow::record_batch::RecordBatch;
use datafusion::datasource::MemTable;
use datafusion::error::Result;
use datafusion::logical_expr::JoinType;
use datafusion::physical_expr::expressions::col as physical_col;
use datafusion::physical_plan::joins::{HashJoinExecBuilder, PartitionMode};
use datafusion::physical_plan::{ExecutionPlan, collect, displayable};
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

/// The seven variants, named by which side's rows they return and when they can decide.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Inner,
    ProbeOuter,
    ProbeSemi,
    ProbeAnti,
    BuildOuter,
    BuildSemi,
    BuildAnti,
}

const KINDS: [Kind; 7] = [
    Kind::Inner,
    Kind::ProbeOuter,
    Kind::ProbeSemi,
    Kind::ProbeAnti,
    Kind::BuildOuter,
    Kind::BuildSemi,
    Kind::BuildAnti,
];

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Inner => "inner",
            Kind::ProbeOuter => "probe-side outer",
            Kind::ProbeSemi => "probe-side semi",
            Kind::ProbeAnti => "probe-side anti",
            Kind::BuildOuter => "build-side outer",
            Kind::BuildSemi => "build-side semi",
            Kind::BuildAnti => "build-side anti",
        }
    }
    /// DataFusion's join type for this variant when the build side is the left input.
    fn datafusion(self) -> JoinType {
        match self {
            Kind::Inner => JoinType::Inner,
            Kind::ProbeOuter => JoinType::Right,
            Kind::ProbeSemi => JoinType::RightSemi,
            Kind::ProbeAnti => JoinType::RightAnti,
            Kind::BuildOuter => JoinType::Left,
            Kind::BuildSemi => JoinType::LeftSemi,
            Kind::BuildAnti => JoinType::LeftAnti,
        }
    }
    fn needs_bitmap(self) -> bool {
        matches!(self, Kind::BuildOuter | Kind::BuildSemi | Kind::BuildAnti)
    }
}

/// A chained table: heads per bucket, next per row (positions + 1; 0 ends a chain).
struct Table {
    bits: u32,
    heads: Vec<u32>,
    next: Vec<u32>,
    keys: Vec<i64>,
}

fn bucket(k: i64, bits: u32) -> usize {
    ((k as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> (64 - bits)) as usize
}

impl Table {
    fn build(keys: &[Option<i64>]) -> Self {
        let bits = keys.len().next_power_of_two().trailing_zeros().max(2);
        let mut t = Table {
            bits,
            heads: vec![0; 1 << bits],
            next: vec![0; keys.len()],
            keys: vec![0; keys.len()],
        };
        for (i, k) in keys.iter().enumerate() {
            if let Some(k) = *k {
                let b = bucket(k, bits);
                t.keys[i] = k;
                t.next[i] = t.heads[b];
                t.heads[b] = i as u32 + 1;
            }
        }
        t
    }
}

/// Output rows as (probe row, build row) with None for a NULL-padded side. `trace` prints every decision.
fn join(
    t: &Table,
    probe: &[Option<i64>],
    kind: Kind,
    trace: Option<(&[&str], &[&str])>,
) -> Vec<(Option<u32>, Option<u32>)> {
    let mut out = Vec::with_capacity(probe.len() + t.next.len());
    let mut visited = vec![false; if kind.needs_bitmap() { t.next.len() } else { 0 }];
    let tracing = trace.is_some();
    // Format only when tracing: the untraced loop is also the one that is timed.
    macro_rules! say {
        ($($arg:tt)*) => {
            if tracing {
                println!("TRACE {} | {}", kind.name(), format!($($arg)*));
            }
        };
    }
    let pname = |j: usize| trace.map(|(p, _)| p[j].to_string()).unwrap_or_default();
    let bname = |i: usize| trace.map(|(_, b)| b[i].to_string()).unwrap_or_default();
    for (j, k) in probe.iter().enumerate() {
        let mut matched = false;
        if let Some(k) = *k {
            let mut c = t.heads[bucket(k, t.bits)];
            while c != 0 {
                let i = c as usize - 1;
                if t.keys[i] == k {
                    matched = true;
                    match kind {
                        Kind::Inner | Kind::ProbeOuter => {
                            say!("{} matches {}: emit the pair", pname(j), bname(i));
                            out.push((Some(j as u32), Some(i as u32)));
                        }
                        Kind::BuildOuter => {
                            say!(
                                "{} matches {}: emit the pair, mark {} visited",
                                pname(j),
                                bname(i),
                                bname(i)
                            );
                            out.push((Some(j as u32), Some(i as u32)));
                            visited[i] = true;
                        }
                        Kind::BuildSemi | Kind::BuildAnti => {
                            say!(
                                "{} matches {}: mark {} visited",
                                pname(j),
                                bname(i),
                                bname(i)
                            );
                            visited[i] = true;
                        }
                        Kind::ProbeSemi | Kind::ProbeAnti => {
                            say!("{} matches {}: stop walking the chain", pname(j), bname(i));
                            break;
                        }
                    }
                }
                c = t.next[i];
            }
        } else {
            say!("{} has a NULL key: no lookup", pname(j));
        }
        match kind {
            Kind::ProbeOuter if !matched => {
                say!("{} found no match: emit it padded with NULLs", pname(j));
                out.push((Some(j as u32), None));
            }
            Kind::ProbeSemi if matched => {
                say!("emit {} once", pname(j));
                out.push((Some(j as u32), None));
            }
            Kind::ProbeAnti if !matched => {
                say!("{} found no match: emit it", pname(j));
                out.push((Some(j as u32), None));
            }
            _ => {}
        }
    }
    if kind.needs_bitmap() {
        say!("probe input exhausted: scan the visited bitmap");
        for (i, &v) in visited.iter().enumerate() {
            match kind {
                Kind::BuildOuter if !v => {
                    say!("{} was never visited: emit it padded with NULLs", bname(i));
                    out.push((None, Some(i as u32)));
                }
                Kind::BuildSemi if v => {
                    say!("{} was visited: emit it", bname(i));
                    out.push((None, Some(i as u32)));
                }
                Kind::BuildAnti if !v => {
                    say!("{} was never visited: emit it", bname(i));
                    out.push((None, Some(i as u32)));
                }
                _ => {}
            }
        }
    }
    out
}

// ---------------------------------------------------------------- 1. the trace, checked against DataFusion

const BUILD: [(&str, Option<i64>); 5] = [
    ("c1", Some(1)),
    ("c2", Some(2)),
    ("c3", Some(2)),
    ("c4", Some(4)),
    ("c5", None),
];
const PROBE: [(&str, Option<i64>); 5] = [
    ("o1", Some(2)),
    ("o2", Some(3)),
    ("o3", Some(2)),
    ("o4", Some(1)),
    ("o5", None),
];

fn names(rows: &[(Option<u32>, Option<u32>)]) -> Vec<String> {
    let mut v: Vec<String> = rows
        .iter()
        .map(|(p, b)| {
            format!(
                "{} {}",
                p.map(|j| PROBE[j as usize].0).unwrap_or("NULL"),
                b.map(|i| BUILD[i as usize].0).unwrap_or("NULL")
            )
        })
        .collect();
    v.sort();
    v
}

async fn trace() -> Result<()> {
    let t = Table::build(&BUILD.map(|r| r.1));
    let probe = PROBE.map(|r| r.1);
    let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
    let batch = |rows: &[(&str, Option<i64>)], id: &str, k: &str| -> Result<RecordBatch> {
        Ok(RecordBatch::try_new(
            Arc::new(Schema::new(vec![
                Field::new(id, DataType::Utf8, false),
                Field::new(k, DataType::Int64, true),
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
    ctx.register_batch("c", batch(&BUILD, "cid", "ck")?)?;
    ctx.register_batch("o", batch(&PROBE, "oid", "ok")?)?;
    for kind in KINDS {
        let rows = join(
            &t,
            &probe,
            kind,
            Some((&PROBE.map(|r| r.0), &BUILD.map(|r| r.0))),
        );
        let ours = names(&rows);
        println!("RESULT {} | {}", kind.name(), ours.join(", "));
        // DataFusion: HashJoinExec with the build side (customers) on the left.
        let c = ctx
            .sql("SELECT cid, ck FROM c")
            .await?
            .create_physical_plan()
            .await?;
        let o = ctx
            .sql("SELECT oid, ok FROM o")
            .await?
            .create_physical_plan()
            .await?;
        let on = vec![(
            physical_col("ck", &c.schema())?,
            physical_col("ok", &o.schema())?,
        )];
        let plan = HashJoinExecBuilder::new(c, o, on, kind.datafusion())
            .with_partition_mode(PartitionMode::CollectLeft)
            .build_exec()?;
        let schema = plan.schema();
        let mut got = Vec::new();
        for b in collect(plan, ctx.task_ctx()).await? {
            let col = |name: &str| -> Option<StringArray> {
                schema.index_of(name).ok().map(|i| {
                    b.column(i)
                        .as_any()
                        .downcast_ref::<StringArray>()
                        .expect("utf8")
                        .clone()
                })
            };
            let (cid, oid) = (col("cid"), col("oid"));
            for r in 0..b.num_rows() {
                let pick = |a: &Option<StringArray>| match a {
                    Some(a) if a.is_valid(r) => a.value(r).to_string(),
                    _ => "NULL".to_string(),
                };
                got.push(format!("{} {}", pick(&oid), pick(&cid)));
            }
        }
        got.sort();
        assert_eq!(
            got,
            ours,
            "{} disagrees with DataFusion {:?}",
            kind.name(),
            kind.datafusion()
        );
        println!(
            "CHECK {} | DataFusion {:?} agrees",
            kind.name(),
            kind.datafusion()
        );
    }
    Ok(())
}

// ---------------------------------------------------------------- 2. at scale

const CUSTOMERS: usize = 1024 * 1024;
const ORDERS: usize = 4 * 1024 * 1024;

fn data() -> (Vec<i64>, Vec<i64>) {
    let customers: Vec<i64> = (0..CUSTOMERS as i64).collect();
    // Order customer ids fall in [0, 1.5 x CUSTOMERS): a third of the orders have no customer, and some
    // customers have no order.
    let orders: Vec<i64> = (0..ORDERS as u64)
        .map(|i| (rand(i, 2) % (CUSTOMERS as u64 * 3 / 2)) as i64)
        .collect();
    (customers, orders)
}

fn scale(runs: usize) -> Vec<(Kind, usize)> {
    let (customers, orders) = data();
    println!("\n== build on {CUSTOMERS} customers, probe with {ORDERS} orders");
    let t = Table::build(&customers.iter().map(|&k| Some(k)).collect::<Vec<_>>());
    let probe: Vec<Option<i64>> = orders.iter().map(|&k| Some(k)).collect();
    let mut counts = Vec::new();
    for kind in KINDS {
        let mut n = 0;
        let d = time(runs, || n = black_box(join(&t, &probe, kind, None)).len());
        println!(
            "SCALE {} | rows {n} | {:.1} ms",
            kind.name(),
            d.as_secs_f64() * 1e3
        );
        counts.push((kind, n));
    }
    counts
}

// ---------------------------------------------------------------- 3. DataFusion's own plans

fn find<'a>(plan: &'a Arc<dyn ExecutionPlan>, name: &str) -> Option<&'a Arc<dyn ExecutionPlan>> {
    if plan.name() == name {
        return Some(plan);
    }
    plan.children().into_iter().find_map(|c| find(c, name))
}

async fn datafusion(counts: &[(Kind, usize)], runs: usize) -> Result<()> {
    let (customers, orders) = data();
    println!("\n== DataFusion 56 plans for SQL, one partition");
    for perfect in [false, true] {
        // Customer ids are dense integers, so by default DataFusion 56 replaces the hash table with a perfect hash
        // join (an array indexed by key). With `perfect` false the density threshold is raised to its maximum so that it uses
        // its general hash table, the one this article describes.
        let mut config = SessionConfig::new().with_target_partitions(1);
        if !perfect {
            config
                .options_mut()
                .execution
                .perfect_hash_join_min_key_density = f64::MAX;
            config
                .options_mut()
                .execution
                .perfect_hash_join_small_build_threshold = 0;
        }
        let ctx = SessionContext::new_with_config(config);
        let table = |name: &str, v: &[i64]| -> Result<Arc<MemTable>> {
            let schema = Arc::new(Schema::new(vec![Field::new(name, DataType::Int64, false)]));
            let batches = v
                .chunks(8192)
                .map(|c| {
                    RecordBatch::try_new(
                        Arc::clone(&schema),
                        vec![Arc::new(Int64Array::from(c.to_vec())) as ArrayRef],
                    )
                })
                .collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(Arc::new(MemTable::try_new(schema, vec![batches])?))
        };
        ctx.register_table("customers", table("id", &customers)?)?;
        ctx.register_table("orders", table("customer_id", &orders)?)?;
        let count = |k: Kind| counts.iter().find(|c| c.0 == k).map(|c| c.1).unwrap_or(0);
        let queries = [
            (
                "orders JOIN customers",
                "SELECT count(*) FROM orders o JOIN customers c ON o.customer_id = c.id",
                count(Kind::Inner),
            ),
            (
                "orders LEFT JOIN customers",
                "SELECT count(*) FROM orders o LEFT JOIN customers c ON o.customer_id = c.id",
                count(Kind::ProbeOuter),
            ),
            (
                "customers LEFT JOIN orders",
                "SELECT count(*) FROM customers c LEFT JOIN orders o ON o.customer_id = c.id",
                count(Kind::BuildOuter),
            ),
            (
                "orders WHERE EXISTS customer",
                "SELECT count(*) FROM orders o WHERE EXISTS (SELECT 1 FROM customers c WHERE c.id = o.customer_id)",
                count(Kind::ProbeSemi),
            ),
            (
                "orders WHERE NOT EXISTS customer",
                "SELECT count(*) FROM orders o WHERE NOT EXISTS (SELECT 1 FROM customers c WHERE c.id = o.customer_id)",
                count(Kind::ProbeAnti),
            ),
            (
                "customers WHERE EXISTS order",
                "SELECT count(*) FROM customers c WHERE EXISTS (SELECT 1 FROM orders o WHERE o.customer_id = c.id)",
                count(Kind::BuildSemi),
            ),
            (
                "customers WHERE NOT EXISTS order",
                "SELECT count(*) FROM customers c WHERE NOT EXISTS (SELECT 1 FROM orders o WHERE o.customer_id = c.id)",
                count(Kind::BuildAnti),
            ),
        ];
        for (label, sql, expect) in queries {
            let mut times = Vec::new();
            let mut last = None;
            for _ in 0..runs {
                let plan = ctx.sql(sql).await?.create_physical_plan().await?;
                let t = Instant::now();
                let out = collect(Arc::clone(&plan), ctx.task_ctx()).await?;
                times.push(t.elapsed());
                let n = out[0]
                    .column(0)
                    .as_any()
                    .downcast_ref::<Int64Array>()
                    .expect("count")
                    .value(0);
                assert_eq!(n as usize, expect, "{label}");
                last = Some(plan);
            }
            let plan = last.expect("a run");
            let hj = find(&plan, "HashJoinExec").expect("a hash join");
            let line = displayable(hj.as_ref()).one_line().to_string();
            let jt = line
                .split("join_type=")
                .nth(1)
                .and_then(|s| s.split(',').next())
                .unwrap_or("?")
                .to_string();
            let build_rows = hj
                .metrics()
                .and_then(|m| m.sum_by_name("build_input_rows"))
                .map(|v| v.as_usize())
                .unwrap_or(0);
            let build = if build_rows == CUSTOMERS {
                "customers"
            } else {
                "orders"
            };
            let array_maps = hj
                .metrics()
                .and_then(|m| m.sum_by_name("array_map_created_count"))
                .map(|v| v.as_usize())
                .unwrap_or(0);
            println!(
                "DATAFUSION {} | {label} | join_type {jt} | build side {build} | rows {expect} | {:.1} ms | array maps {array_maps}",
                if perfect { "default" } else { "hash table" },
                Summary::of(&times).median.as_secs_f64() * 1e3
            );
        }
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    trace().await?;
    let counts = scale(5);
    datafusion(&counts, 5).await
}
