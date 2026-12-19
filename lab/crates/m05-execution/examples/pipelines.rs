//! Article: "Pipelines and pipeline breakers" (programs from its "Worked example" and "In Rust" sections).
//! Plans ten queries with DataFusion 56 on one partition, prints each operator's emission type, splits
//! the plan into pipelines at its breakers, and then runs it, recording when the first batch of output
//! arrives, when the last does, and the most memory the query had allocated at once.
//!
//! Run: cargo run --release -p m05-execution --example pipelines
//! Set M05_JSON=1 to also print one JSON line per query (used to record the article's figures), and
//! M05_EXPLAIN=1 to print each query's EXPLAIN ANALYZE.
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use datafusion::arrow::util::pretty::pretty_format_batches;
use datafusion::error::Result;
use datafusion::physical_plan::aggregates::{AggregateExec, GroupClusteringMode};
use datafusion::physical_plan::execution_plan::EmissionType;
use datafusion::physical_plan::joins::{CrossJoinExec, HashJoinExec, NestedLoopJoinExec};
use datafusion::physical_plan::sorts::sort::SortExec;
use datafusion::physical_plan::windows::WindowAggExec;
use datafusion::physical_plan::{
    ExecutionPlan, ExecutionPlanProperties, displayable, execute_stream,
};
use datafusion::prelude::*;
use futures::StreamExt;

// ---------------------------------------------------------------- a counting allocator

/// Wraps the system allocator and keeps the number of bytes allocated now and at the peak.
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

const ORDERS: u64 = 4_000_000;
const CUSTOMERS: u64 = 100_000;
const DIR: &str = "/tmp/m05-pipelines";

async fn write_data() -> Result<()> {
    std::fs::create_dir_all(DIR)?;
    let ctx = SessionContext::new();
    let regions = "CASE value % 5 WHEN 0 THEN 'central' WHEN 1 THEN 'east' WHEN 2 THEN 'north' \
                   WHEN 3 THEN 'south' ELSE 'west' END";
    let customers = format!(
        "SELECT value AS id, {regions} AS region FROM generate_series(0, {})",
        CUSTOMERS - 1
    );
    let orders = format!(
        "SELECT value AS id, (value * 7919) % {CUSTOMERS} AS customer_id, 1 + (value * 31) % 100 AS amount \
         FROM generate_series(0, {})",
        ORDERS - 1
    );
    for (file, sql) in [
        ("customers", customers),
        ("orders", orders.clone()),
        (
            "orders_by_customer",
            format!("{orders} ORDER BY customer_id"),
        ),
    ] {
        ctx.sql(&format!(
            "COPY ({sql}) TO '{DIR}/{file}.parquet' STORED AS PARQUET"
        ))
        .await?
        .collect()
        .await?;
    }
    Ok(())
}

/// One partition, so each plan is a single chain of operators with no repartitioning.
async fn context() -> Result<SessionContext> {
    let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
    for t in ["orders", "customers"] {
        ctx.register_parquet(
            t,
            &format!("{DIR}/{t}.parquet"),
            ParquetReadOptions::default(),
        )
        .await?;
    }
    // The same orders, written sorted by customer_id, and declared sorted.
    ctx.sql(&format!(
        "CREATE EXTERNAL TABLE orders_by_customer (id BIGINT NOT NULL, customer_id BIGINT NOT NULL, \
         amount BIGINT NOT NULL) STORED AS PARQUET LOCATION '{DIR}/orders_by_customer.parquet' \
         WITH ORDER (customer_id ASC)"
    ))
    .await?;
    Ok(ctx)
}

// ---------------------------------------------------------------- splitting a plan into pipelines

/// Whether an operator consumes one input as a stream or must read all of it before emitting anything.
#[derive(Clone, Copy, PartialEq)]
enum Input {
    Streams,
    Breaks,
}

/// How each input of `plan` is consumed. Everything not listed streams.
fn inputs(plan: &dyn ExecutionPlan) -> Vec<Input> {
    let n = plan.children().len();
    if plan.is::<SortExec>() || plan.is::<WindowAggExec>() {
        // A sort can't emit its first row until it has seen the last; a top-k sort (with fetch) neither.
        vec![Input::Breaks]
    } else if let Some(agg) = plan.downcast_ref::<AggregateExec>() {
        // A hash aggregate must see every row before any group is complete. If the input is clustered
        // on the group keys, a group is complete as soon as the key changes, and the aggregate streams.
        if *agg.group_clustering_mode() == GroupClusteringMode::None {
            vec![Input::Breaks]
        } else {
            vec![Input::Streams]
        }
    } else if plan.is::<HashJoinExec>()
        || plan.is::<CrossJoinExec>()
        || plan.is::<NestedLoopJoinExec>()
    {
        // The left (build) input is read completely into a table; the right (probe) input streams.
        vec![Input::Breaks, Input::Streams]
    } else {
        vec![Input::Streams; n]
    }
}

/// One line of the plan: its operator, its depth, its emission type and the pipeline it runs in.
struct Node {
    depth: usize,
    text: String,
    emission: EmissionType,
    pipeline: usize,
}

/// A pipeline: operators from its source up to its sink, and the pipelines that must finish first.
#[derive(Default)]
struct Pipeline {
    ops: Vec<String>,
    after: Vec<usize>,
}

fn name(plan: &dyn ExecutionPlan) -> String {
    let line = displayable(plan).one_line().to_string();
    let line = line.trim();
    // Scans print every file range; keep just the file name.
    if let Some(i) = line.find("file_groups") {
        let file = line[i..]
            .split('/')
            .find(|s| s.contains(".parquet"))
            .map(|s| s.split(".parquet").next().unwrap_or(s))
            .unwrap_or("?");
        return format!("DataSourceExec: {file}.parquet");
    }
    line.to_string()
}

/// The first 70 characters of a line, for the console.
fn short(line: &str) -> String {
    let mut s: String = line.chars().take(70).collect();
    if line.chars().count() > 70 {
        s.push('…');
    }
    s
}

/// The operator's name for the pipeline list; scans also name their file.
fn op(plan: &dyn ExecutionPlan) -> String {
    let text = name(plan);
    match text.strip_prefix("DataSourceExec: ") {
        Some(file) => format!("DataSourceExec ({file})"),
        None => plan.name().to_string(),
    }
}

/// Walks the plan from the root. A node runs in the pipeline it emits into. Each input that the node
/// breaks on starts a new pipeline, which ends at this node and must finish before the current one.
fn split(
    plan: &Arc<dyn ExecutionPlan>,
    depth: usize,
    current: usize,
    nodes: &mut Vec<Node>,
    pipes: &mut Vec<Pipeline>,
) {
    nodes.push(Node {
        depth,
        text: name(plan.as_ref()),
        emission: plan.pipeline_behavior(),
        pipeline: current,
    });
    let how = inputs(plan.as_ref());
    let join = how.len() == 2;
    // In the pipeline it emits into, a breaker is the source (or, for a join, the probe step).
    let label = match (how.contains(&Input::Breaks), join) {
        (false, _) => op(plan.as_ref()),
        (true, true) => format!("{} (probe)", op(plan.as_ref())),
        (true, false) => format!("{} (source)", op(plan.as_ref())),
    };
    pipes[current].ops.push(label);
    for (child, how) in plan.children().into_iter().zip(how) {
        if how == Input::Streams {
            split(child, depth + 1, current, nodes, pipes);
        } else {
            pipes.push(Pipeline::default());
            let p = pipes.len() - 1;
            // ... and in the pipeline that feeds it, the sink (for a join, the build step).
            let sink = if join { "build" } else { "sink" };
            pipes[p].ops.push(format!("{} ({sink})", op(plan.as_ref())));
            pipes[current].after.push(p);
            split(child, depth + 1, p, nodes, pipes);
        }
    }
}

// ---------------------------------------------------------------- running and measuring

struct Run {
    first: Duration,
    total: Duration,
    peak: usize,
    rows: usize,
    /// Rows each scan produced and rows each hash join built on, from the operators' metrics.
    counts: Vec<String>,
}

/// After a run, lists how many rows each scan produced and each hash join read into its table.
fn counts(plan: &Arc<dyn ExecutionPlan>, out: &mut Vec<String>) {
    if let Some(m) = plan.metrics() {
        let text = name(plan.as_ref());
        if let Some(file) = text.strip_prefix("DataSourceExec: ") {
            out.push(format!(
                "scan {file}: {} rows",
                m.output_rows().unwrap_or(0)
            ));
        } else if plan.is::<HashJoinExec>()
            && let Some(v) = m.sum_by_name("build_input_rows")
        {
            out.push(format!("hash table built on {} rows", v.as_usize()));
        }
    }
    for child in plan.children() {
        counts(child, out);
    }
}

/// Executes a fresh plan and records time to the first batch, time to the end, and peak extra memory.
async fn run(ctx: &SessionContext, sql: &str) -> Result<Run> {
    let plan = ctx.sql(sql).await?.create_physical_plan().await?;
    let base = CURRENT.load(Ordering::Relaxed);
    PEAK.store(base, Ordering::Relaxed);
    let start = Instant::now();
    let mut stream = execute_stream(Arc::clone(&plan), ctx.task_ctx())?;
    let mut first = None;
    let mut rows = 0;
    while let Some(batch) = stream.next().await {
        let batch = batch?;
        if batch.num_rows() > 0 && first.is_none() {
            first = Some(start.elapsed());
        }
        rows += batch.num_rows();
    }
    let total = start.elapsed();
    drop(stream);
    let peak = PEAK.load(Ordering::Relaxed).saturating_sub(base);
    let mut c = Vec::new();
    counts(&plan, &mut c);
    Ok(Run {
        first: first.unwrap_or(total),
        total,
        peak,
        rows,
        counts: c,
    })
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

const QUERIES: [(&str, &str); 10] = [
    (
        "filter",
        "SELECT id, amount * 2 AS doubled FROM orders WHERE amount > 98",
    ),
    (
        "filter and limit",
        "SELECT id, amount FROM orders WHERE amount > 98 LIMIT 10",
    ),
    ("sort", "SELECT id, amount FROM orders ORDER BY amount, id"),
    (
        "top 10",
        "SELECT id, amount FROM orders ORDER BY amount DESC, id LIMIT 10",
    ),
    (
        "top 10 by a computed key",
        "SELECT id, amount FROM orders ORDER BY (id * 7919) % 1000003, id LIMIT 10",
    ),
    (
        "hash aggregate",
        "SELECT customer_id, sum(amount) AS total FROM orders GROUP BY customer_id",
    ),
    (
        "aggregate on sorted input",
        "SELECT customer_id, sum(amount) AS total FROM orders_by_customer GROUP BY customer_id",
    ),
    (
        "hash join",
        "SELECT o.id, c.region FROM orders o JOIN customers c ON o.customer_id = c.id",
    ),
    (
        "hash join after a filter",
        "SELECT o.id, c.region FROM orders o JOIN customers c ON o.customer_id = c.id WHERE o.amount > 98",
    ),
    (
        "join, aggregate, sort",
        "SELECT c.region, count(*) AS n, sum(o.amount) AS total FROM orders o \
         JOIN customers c ON o.customer_id = c.id GROUP BY c.region ORDER BY c.region",
    ),
];

const RUNS: usize = 5;

fn json_str(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

#[tokio::main]
async fn main() -> Result<()> {
    if !std::path::Path::new(&format!("{DIR}/orders_by_customer.parquet")).exists() {
        write_data().await?;
    }
    let ctx = context().await?;
    let json = std::env::var("M05_JSON").is_ok();
    println!(
        "{ORDERS} orders, {CUSTOMERS} customers, one partition. Times are medians of {RUNS} runs after one warm-up.\n"
    );
    for (title, sql) in QUERIES {
        let plan = ctx.sql(sql).await?.create_physical_plan().await?;
        let mut nodes = Vec::new();
        let mut pipes = vec![Pipeline::default()];
        split(&plan, 0, 0, &mut nodes, &mut pipes);

        println!("== {title}\n{sql}\n");
        println!("plan (emission type, pipeline):");
        for n in &nodes {
            println!(
                "  {:indent$}{}  [{:?}, P{}]",
                "",
                short(&n.text),
                n.emission,
                n.pipeline + 1,
                indent = n.depth * 2
            );
        }
        // Pipelines run in dependency order: a pipeline's inputs before it. Print sources first.
        println!("pipelines (source → sink):");
        for (i, p) in pipes.iter().enumerate().rev() {
            let ops: Vec<&str> = p.ops.iter().rev().map(String::as_str).collect();
            let after: Vec<String> = p.after.iter().map(|a| format!("P{}", a + 1)).collect();
            let after = if after.is_empty() {
                String::new()
            } else {
                format!("   after {}", after.join(", "))
            };
            println!("  P{}: {}{after}", i + 1, ops.join(" → "));
        }

        if std::env::var("M05_EXPLAIN").is_ok() {
            let out = ctx
                .sql(&format!("EXPLAIN ANALYZE {sql}"))
                .await?
                .collect()
                .await?;
            println!("{}", pretty_format_batches(&out)?);
        }
        run(&ctx, sql).await?; // warm-up
        let mut runs = Vec::new();
        for _ in 0..RUNS {
            runs.push(run(&ctx, sql).await?);
        }
        let first = median(runs.iter().map(|r| r.first.as_secs_f64() * 1e3).collect());
        let total = median(runs.iter().map(|r| r.total.as_secs_f64() * 1e3).collect());
        let peak = median(runs.iter().map(|r| r.peak as f64 / 1048576.0).collect());
        let rows = runs[0].rows;
        println!("{}", runs[0].counts.join("; "));
        println!(
            "rows {rows}; first batch {first:.1} ms; last batch {total:.1} ms; first at {:.0}% of total; peak memory {peak:.1} MiB\n",
            100.0 * first / total
        );
        if json {
            let nodes_json: Vec<String> = nodes
                .iter()
                .map(|n| {
                    format!(
                        "{{\"depth\":{},\"text\":{},\"emission\":\"{:?}\",\"pipeline\":{}}}",
                        n.depth,
                        json_str(&n.text),
                        n.emission,
                        n.pipeline + 1
                    )
                })
                .collect();
            let pipes_json: Vec<String> = pipes
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let ops: Vec<String> = p.ops.iter().rev().map(|o| json_str(o)).collect();
                    let after: Vec<String> = p.after.iter().map(|a| (a + 1).to_string()).collect();
                    format!(
                        "{{\"id\":{},\"ops\":[{}],\"after\":[{}]}}",
                        i + 1,
                        ops.join(","),
                        after.join(",")
                    )
                })
                .collect();
            let firsts: Vec<String> = runs
                .iter()
                .map(|r| format!("{:.2}", r.first.as_secs_f64() * 1e3))
                .collect();
            let totals: Vec<String> = runs
                .iter()
                .map(|r| format!("{:.2}", r.total.as_secs_f64() * 1e3))
                .collect();
            let peaks: Vec<String> = runs
                .iter()
                .map(|r| format!("{:.2}", r.peak as f64 / 1048576.0))
                .collect();
            println!(
                "JSON {{\"title\":{},\"sql\":{},\"rows\":{rows},\"nodes\":[{}],\"pipelines\":[{}],\"first_ms\":[{}],\"total_ms\":[{}],\"peak_mib\":[{}],\"counts\":[{}]}}",
                json_str(title),
                json_str(sql),
                nodes_json.join(","),
                pipes_json.join(","),
                firsts.join(","),
                totals.join(","),
                peaks.join(","),
                runs[0]
                    .counts
                    .iter()
                    .map(|c| json_str(c))
                    .collect::<Vec<_>>()
                    .join(",")
            );
        }
    }
    Ok(())
}
