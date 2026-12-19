//! Article: "Exchange-based parallelism" (programs from its "Worked example" and "In Rust" sections).
//! DataFusion 56 parallelizes a plan by splitting each operator into partitions and inserting exchange
//! operators between them. This program prints where those exchanges go, measures how the time and memory
//! of two queries change with the number of partitions on this 2-core machine, and shows what a hot key
//! does to a hash-partitioned join, using the join's per-partition metrics.
//!
//! Run: cargo run --release -p m05-execution --example exchange
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use datafusion::error::Result;
use datafusion::physical_plan::{ExecutionPlan, collect, displayable};
use datafusion::prelude::*;
use labkit::timing::Summary;

// ---------------------------------------------------------------- a counting allocator

struct Counting;
static CURRENT: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: forwards to the system allocator with the caller's layout.
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            let now = CURRENT.fetch_add(layout.size(), Ordering::Relaxed) + layout.size();
            PEAK.fetch_max(now, Ordering::Relaxed);
        }
        p
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: the pointer came from `alloc` above with this layout.
        unsafe { System.dealloc(ptr, layout) };
        CURRENT.fetch_sub(layout.size(), Ordering::Relaxed);
    }
}
#[global_allocator]
static ALLOCATOR: Counting = Counting;

// ---------------------------------------------------------------- data

const DIR: &str = "/tmp/m05-exchange";
const ORDERS: u64 = 8_000_000;
const CUSTOMERS: u64 = 100_000;

/// Orders in 8 files, with two join keys: `customer_id` spread evenly over 100,000 customers, and
/// `hot_customer`, where half of all orders belong to customer 0. Customers in one file.
async fn write_data() -> Result<()> {
    std::fs::create_dir_all(format!("{DIR}/orders"))?;
    let ctx = SessionContext::new();
    let per = ORDERS / 8;
    for f in 0..8 {
        let sql = format!(
            "COPY (SELECT value AS id, (value * 7919) % {CUSTOMERS} AS customer_id, \
             CASE WHEN value % 2 = 0 THEN 0 ELSE (value * 7919) % {CUSTOMERS} END AS hot_customer, \
             1 + (value * 31) % 100 AS amount FROM generate_series({}, {})) \
             TO '{DIR}/orders/part-{f}.parquet' STORED AS PARQUET",
            f * per,
            (f + 1) * per - 1
        );
        ctx.sql(&sql).await?.collect().await?;
    }
    ctx.sql(&format!(
        "COPY (SELECT value AS id, value % 5 AS region FROM generate_series(0, {})) \
         TO '{DIR}/customers.parquet' STORED AS PARQUET",
        CUSTOMERS - 1
    ))
    .await?
    .collect()
    .await?;
    Ok(())
}

async fn context(partitions: usize, settings: &[(&str, &str)]) -> Result<SessionContext> {
    let ctx =
        SessionContext::new_with_config(SessionConfig::new().with_target_partitions(partitions));
    for (k, v) in settings {
        ctx.sql(&format!("SET {k} = {v}")).await?;
    }
    ctx.register_parquet(
        "orders",
        &format!("{DIR}/orders/"),
        ParquetReadOptions::default(),
    )
    .await?;
    ctx.register_parquet(
        "customers",
        &format!("{DIR}/customers.parquet"),
        ParquetReadOptions::default(),
    )
    .await?;
    Ok(ctx)
}

const AGG: &str = "SELECT customer_id, sum(amount) AS total FROM orders GROUP BY customer_id";
const JOIN: &str = "SELECT c.region, sum(o.amount) AS total FROM orders o JOIN customers c ON o.customer_id = c.id \
                    GROUP BY c.region ORDER BY c.region";

/// Force a hash join to partition both inputs by key, instead of building one shared table.
const PARTITIONED: [(&str, &str); 2] = [
    (
        "datafusion.optimizer.hash_join_single_partition_threshold",
        "0",
    ),
    (
        "datafusion.optimizer.hash_join_single_partition_threshold_rows",
        "0",
    ),
];

// ---------------------------------------------------------------- measuring

struct Run {
    time: Duration,
    peak: usize,
    plan: Arc<dyn ExecutionPlan>,
}

async fn run(ctx: &SessionContext, sql: &str) -> Result<Run> {
    let plan = ctx.sql(sql).await?.create_physical_plan().await?;
    let base = CURRENT.load(Ordering::Relaxed);
    PEAK.store(base, Ordering::Relaxed);
    let t = Instant::now();
    let out = collect(Arc::clone(&plan), ctx.task_ctx()).await?;
    let time = t.elapsed();
    let peak = PEAK.load(Ordering::Relaxed).saturating_sub(base);
    drop(out);
    Ok(Run { time, peak, plan })
}

/// Names the exchange operators in a plan: where partitions are split, merged or re-sorted.
fn exchanges(plan: &Arc<dyn ExecutionPlan>, out: &mut Vec<String>) {
    let name = plan.name();
    if matches!(
        name,
        "RepartitionExec" | "CoalescePartitionsExec" | "SortPreservingMergeExec"
    ) {
        let line = displayable(plan.as_ref()).one_line().to_string();
        out.push(line.trim().to_string());
    }
    for c in plan.children() {
        exchanges(c, out);
    }
}

/// Per-partition output rows and compute time (ms) of the first operator called `name`.
fn per_partition(
    plan: &Arc<dyn ExecutionPlan>,
    name: &str,
    time_metric: &str,
) -> Option<Vec<(usize, f64)>> {
    if plan.name() == name {
        let m = plan.metrics()?;
        let n = plan.properties().output_partitioning().partition_count();
        let mut parts = vec![(0usize, 0f64); n];
        for metric in m.iter() {
            let Some(p) = metric.partition() else {
                continue;
            };
            let v = metric.value();
            if v.name() == "output_rows" {
                parts[p].0 += v.as_usize();
            } else if v.name() == time_metric {
                parts[p].1 += v.as_usize() as f64 / 1e6;
            }
        }
        return Some(parts);
    }
    plan.children()
        .into_iter()
        .find_map(|c| per_partition(c, name, time_metric))
}

/// Rows that went through the plan's hash RepartitionExec (summed over partitions).
fn exchanged_rows(plan: &Arc<dyn ExecutionPlan>) -> Option<usize> {
    if plan.name() == "RepartitionExec" {
        return plan.metrics().and_then(|m| m.output_rows());
    }
    plan.children().into_iter().find_map(exchanged_rows)
}

fn describe(parts: &[(usize, f64)]) -> String {
    let d: Vec<String> = parts
        .iter()
        .enumerate()
        .map(|(p, (rows, t))| format!("p{p} {rows} rows {t:.1} ms"))
        .collect();
    d.join(" | ")
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

#[tokio::main(flavor = "multi_thread", worker_threads = 2)]
async fn main() -> Result<()> {
    if !std::path::Path::new(&format!("{DIR}/customers.parquet")).exists() {
        write_data().await?;
    }
    let runs = 7;

    // 1. Where the exchanges go, for each number of partitions.
    let parts = [1, 2, 4, 8, 16];
    for (title, sql) in [("aggregate", AGG), ("join, aggregate, sort", JOIN)] {
        for p in parts {
            let ctx = context(p, &[]).await?;
            let plan = ctx.sql(sql).await?.create_physical_plan().await?;
            println!(
                "== PLAN {title} | partitions {p}\n{}== END",
                displayable(plan.as_ref()).indent(false)
            );
            let mut ex = Vec::new();
            exchanges(&plan, &mut ex);
            for e in ex {
                println!("EXCHANGE {title} | partitions {p} | {e}");
            }
        }
        println!();
    }

    // 2. Partitions vs time and memory. Every setting takes a turn in each round.
    for (title, sql) in [("aggregate", AGG), ("join, aggregate, sort", JOIN)] {
        let mut times = vec![Vec::new(); parts.len()];
        let mut peaks = vec![Vec::new(); parts.len()];
        for _ in 0..runs {
            for (i, &p) in parts.iter().enumerate() {
                let ctx = context(p, &[]).await?;
                let r = run(&ctx, sql).await?;
                times[i].push(r.time);
                peaks[i].push(r.peak);
            }
        }
        for (i, &p) in parts.iter().enumerate() {
            let s = Summary::of(&times[i]);
            let mut pk = peaks[i].clone();
            pk.sort_unstable();
            println!(
                "SCALE {title} | partitions {p} | {:.1} ms (min {:.1}, max {:.1}) | peak memory {:.1} MiB",
                ms(s.median),
                ms(s.min),
                ms(s.max),
                pk[pk.len() / 2] as f64 / 1048576.0
            );
        }
    }
    println!();

    // 2b. What crosses the exchange. DataFusion's partial aggregate checks the first 100,000 rows of each
    //     partition; if they hold more than 0.8 groups per row, it stops aggregating and passes rows on.
    let cases = [
        ("partial aggregation adaptive (default)", "0.8"),
        ("partial aggregation always on", "1.0"),
    ];
    let mut times = vec![Vec::new(); cases.len()];
    let mut rows = vec![0; cases.len()];
    for _ in 0..runs {
        for (i, (_, ratio)) in cases.iter().enumerate() {
            let ctx = context(
                2,
                &[(
                    "datafusion.execution.skip_partial_aggregation_probe_ratio_threshold",
                    ratio,
                )],
            )
            .await?;
            let r = run(&ctx, AGG).await?;
            times[i].push(r.time);
            rows[i] = exchanged_rows(&r.plan).unwrap_or(0);
        }
    }
    for (i, (title, _)) in cases.iter().enumerate() {
        let s = Summary::of(&times[i]);
        println!(
            "CROSS {title} | partitions 2 | {:.1} ms (min {:.1}, max {:.1}) | rows through the exchange {}",
            ms(s.median),
            ms(s.min),
            ms(s.max),
            rows[i]
        );
    }
    println!();

    // 3. A hot key: in `hot_customer`, half of all orders belong to customer 0.
    //    (a) A window function partitioned by the key: rows must be hash-partitioned by key.
    let window = |key: &str| {
        format!(
            "SELECT max(rn) FROM (SELECT row_number() OVER (PARTITION BY {key} ORDER BY amount, id) AS rn FROM orders)"
        )
    };
    {
        let ctx = context(2, &[]).await?;
        let plan = ctx
            .sql(&window("hot_customer"))
            .await?
            .create_physical_plan()
            .await?;
        println!(
            "== window plan with 2 partitions\n{}",
            displayable(plan.as_ref()).indent(false)
        );
    }
    let keys = [("even keys", "customer_id"), ("hot key", "hot_customer")];
    let mut times = vec![Vec::new(); keys.len()];
    let mut last = Vec::new();
    for _ in 0..runs {
        last.clear();
        for (i, (_, key)) in keys.iter().enumerate() {
            let ctx = context(2, &[]).await?;
            let r = run(&ctx, &window(key)).await?;
            times[i].push(r.time);
            last.push(r.plan);
        }
    }
    for (i, (title, _)) in keys.iter().enumerate() {
        let s = Summary::of(&times[i]);
        let parts = per_partition(&last[i], "SortExec", "elapsed_compute").unwrap_or_default();
        println!(
            "WINDOW {title} | {:.1} ms (min {:.1}, max {:.1}) | sort per partition: {}",
            ms(s.median),
            ms(s.min),
            ms(s.max),
            describe(&parts)
        );
    }

    //    (b) A join on the key: partition both sides by key, or build one table that every partition shares.
    let join = |key: &str| {
        format!(
            "SELECT c.region, count(*) AS n FROM orders o JOIN customers c ON o.{key} = c.id GROUP BY c.region"
        )
    };
    type Case<'a> = (&'a str, &'a str, &'a [(&'a str, &'a str)]);
    let cases: [Case; 4] = [
        ("even keys, partitioned join", "customer_id", &PARTITIONED),
        ("hot key, partitioned join", "hot_customer", &PARTITIONED),
        ("even keys, one shared table", "customer_id", &[]),
        ("hot key, one shared table", "hot_customer", &[]),
    ];
    let mut times = vec![Vec::new(); cases.len()];
    let mut last = Vec::new();
    for _ in 0..runs {
        last.clear();
        for (i, (_, key, settings)) in cases.iter().enumerate() {
            let ctx = context(2, settings).await?;
            let r = run(&ctx, &join(key)).await?;
            times[i].push(r.time);
            last.push(r.plan);
        }
    }
    for (i, (title, ..)) in cases.iter().enumerate() {
        let s = Summary::of(&times[i]);
        let parts = per_partition(&last[i], "HashJoinExec", "join_time").unwrap_or_default();
        let text = displayable(last[i].as_ref()).indent(false).to_string();
        let mode = if text.contains("mode=Partitioned") {
            "Partitioned"
        } else {
            "CollectLeft"
        };
        println!(
            "JOIN {title} | {:.1} ms (min {:.1}, max {:.1}) | mode {mode} | probe per partition: {}",
            ms(s.median),
            ms(s.min),
            ms(s.max),
            describe(&parts)
        );
    }
    Ok(())
}
