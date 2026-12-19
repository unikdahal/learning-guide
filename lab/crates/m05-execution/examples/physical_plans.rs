//! Article: "From logical to physical plans" (programs from its "Worked example" and "In Rust" sections).
//! One logical plan, planned under different settings: DataFusion picks different physical operators,
//! inserts repartitions and sorts to meet each operator's required properties, and the answer stays the
//! same while the time changes. Also prints each physical optimizer pass and every node's properties.
//! Run: cargo run --release -p m05-execution --example physical_plans
use std::sync::Arc;

use datafusion::arrow::util::pretty::pretty_format_batches;
use datafusion::error::Result;
use datafusion::physical_expr_common::sort_expr::OrderingRequirements;
use datafusion::physical_plan::{ExecutionPlan, ExecutionPlanProperties, displayable};
use datafusion::prelude::*;
use labkit::timing::{Summary, repeat_async};

const ORDERS: u64 = 2_000_000;
const CUSTOMERS: u64 = 100_000;
const DIR: &str = "/tmp/m05-physical";

/// The query every variant plans: a join, a grouped aggregate and a sort.
const QUERY: &str = "SELECT c.region, count(*) AS n, sum(o.amount) AS total \
FROM orders o JOIN customers c ON o.customer_id = c.id \
GROUP BY c.region ORDER BY c.region";

async fn context(settings: &[(&str, &str)]) -> Result<SessionContext> {
    let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(4));
    for (k, v) in settings {
        ctx.sql(&format!("SET {k} = {v}")).await?;
    }
    // Two Parquet files written once by `write_data`; neither declares a sort order.
    ctx.register_parquet(
        "orders",
        &format!("{DIR}/orders.parquet"),
        ParquetReadOptions::default(),
    )
    .await?;
    ctx.register_parquet(
        "customers",
        &format!("{DIR}/customers.parquet"),
        ParquetReadOptions::default(),
    )
    .await?;
    // The same orders, written sorted by customer_id, and declared sorted with WITH ORDER.
    ctx.sql(&format!(
        "CREATE EXTERNAL TABLE orders_sorted (id BIGINT NOT NULL, customer_id BIGINT NOT NULL, amount BIGINT NOT NULL) \
         STORED AS PARQUET LOCATION '{DIR}/orders_sorted.parquet' WITH ORDER (customer_id ASC)"
    ))
    .await?;
    Ok(ctx)
}

async fn write_data() -> Result<()> {
    std::fs::create_dir_all(DIR)?;
    let ctx = SessionContext::new();
    let regions = "CASE value % 5 WHEN 0 THEN 'central' WHEN 1 THEN 'east' WHEN 2 THEN 'north' \
                   WHEN 3 THEN 'south' ELSE 'west' END";
    for (file, sql) in [
        (
            "customers",
            format!(
                "SELECT value AS id, {regions} AS region FROM generate_series(0, {})",
                CUSTOMERS - 1
            ),
        ),
        (
            "orders",
            format!(
                "SELECT value AS id, (value * 7919) % {CUSTOMERS} AS customer_id, 1 + (value * 31) % 100 AS amount \
                 FROM generate_series(0, {})",
                ORDERS - 1
            ),
        ),
    ] {
        ctx.sql(&format!(
            "COPY ({sql}) TO '{DIR}/{file}.parquet' STORED AS PARQUET"
        ))
        .await?
        .collect()
        .await?;
    }
    ctx.register_parquet(
        "o",
        &format!("{DIR}/orders.parquet"),
        ParquetReadOptions::default(),
    )
    .await?;
    ctx.sql(&format!(
        "COPY (SELECT * FROM o ORDER BY customer_id) TO '{DIR}/orders_sorted.parquet' STORED AS PARQUET"
    ))
    .await?
    .collect()
    .await?;
    Ok(())
}

async fn variant(title: &str, settings: &[(&str, &str)], sql: &str) -> Result<()> {
    let ctx = context(settings).await?;
    let plan = ctx.sql(sql).await?.create_physical_plan().await?;
    println!("=== {title}");
    let shown: Vec<String> = settings.iter().map(|(k, v)| format!("{k} = {v}")).collect();
    println!(
        "-- settings\ntarget_partitions = 4{}",
        shown.iter().map(|s| format!("\n{s}")).collect::<String>()
    );
    println!("-- sql\n{sql}");
    println!("-- plan\n{}", displayable(plan.as_ref()).indent(true));
    let batches = ctx.sql(sql).await?.collect().await?;
    println!("-- result\n{}", pretty_format_batches(&batches)?);
    // How many rows each scan produced, from the plan's run-time metrics.
    let analyzed = ctx
        .sql(&format!("EXPLAIN ANALYZE {sql}"))
        .await?
        .collect()
        .await?;
    let text = pretty_format_batches(&analyzed)?.to_string();
    let scans: Vec<String> = text
        .lines()
        .filter(|l| l.contains("DataSourceExec"))
        .filter_map(|l| {
            let file = l.split(".parquet").next()?.rsplit('/').next()?.to_string();
            let rows = l
                .split("output_rows=")
                .nth(1)?
                .split(',')
                .next()?
                .to_string();
            Some(format!("{file}: {rows} rows"))
        })
        .collect();
    println!("-- scanned\n{}", scans.join("\n"));
    let samples = repeat_async(2, 7, || async {
        ctx.sql(sql).await.unwrap().collect().await.unwrap()
    })
    .await;
    let s = Summary::of(&samples);
    println!(
        "-- time\nmedian {:.1} ms, min {:.1} ms, max {:.1} ms over {} runs\n",
        s.median.as_secs_f64() * 1e3,
        s.min.as_secs_f64() * 1e3,
        s.max.as_secs_f64() * 1e3,
        s.runs
    );
    Ok(())
}

/// Every node's output partitioning and ordering, and what it requires of its inputs.
fn properties(plan: &Arc<dyn ExecutionPlan>, depth: usize) {
    let pad = "  ".repeat(depth);
    let ordering = plan
        .output_ordering()
        .map(|o| o.to_string())
        .unwrap_or_else(|| "none".into());
    let reqs = plan.input_distribution_requirements();
    let mut required: Vec<String> = reqs
        .per_child_distributions()
        .map(|d| d.to_string())
        .collect();
    if reqs.is_co_partitioned() {
        required.push("co-partitioned".into());
    }
    let required_order: Vec<String> = plan
        .required_input_ordering()
        .iter()
        .map(|o| match o {
            None => "any".into(),
            Some(req) => {
                let kind = if matches!(req, OrderingRequirements::Hard(_)) {
                    "hard"
                } else {
                    "soft"
                };
                let keys: Vec<String> = req.first().iter().map(|r| r.to_string()).collect();
                format!("{kind}: {}", keys.join(", "))
            }
        })
        .collect();
    println!(
        "{pad}{} | out: {} | order: {ordering} | needs: [{}] | needs order: [{}]",
        plan.name(),
        plan.output_partitioning(),
        required.join(", "),
        required_order.join(", ")
    );
    for child in plan.children() {
        properties(child, depth + 1);
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    if !std::path::Path::new(&format!("{DIR}/orders_sorted.parquet")).exists() {
        write_data().await?;
    }
    println!("data: {ORDERS} orders, {CUSTOMERS} customers in 5 regions, Parquet files in {DIR}\n");

    variant("Default", &[], QUERY).await?;
    variant(
        "Partitioned hash join",
        &[
            (
                "datafusion.optimizer.hash_join_single_partition_threshold",
                "0",
            ),
            (
                "datafusion.optimizer.hash_join_single_partition_threshold_rows",
                "0",
            ),
        ],
        QUERY,
    )
    .await?;
    variant(
        "Sort-merge join instead of hash join",
        &[("datafusion.optimizer.prefer_hash_join", "false")],
        QUERY,
    )
    .await?;
    variant(
        "One partition",
        &[("datafusion.execution.target_partitions", "1")],
        QUERY,
    )
    .await?;

    let by_customer = "SELECT customer_id, sum(amount) AS total FROM {T} GROUP BY customer_id ORDER BY customer_id LIMIT 5";
    variant(
        "Group by an unsorted column",
        &[],
        &by_customer.replace("{T}", "orders"),
    )
    .await?;
    variant(
        "Group by a column the file is sorted on",
        &[],
        &by_customer.replace("{T}", "orders_sorted"),
    )
    .await?;

    // The physical optimizer, pass by pass, for the default plan.
    let ctx = context(&[]).await?;
    let rows = ctx
        .sql(&format!("EXPLAIN VERBOSE {QUERY}"))
        .await?
        .collect()
        .await?;
    println!("=== Physical optimizer passes");
    use datafusion::arrow::array::{Array, AsArray};
    for batch in &rows {
        let types = batch.column(0).as_string::<i32>();
        let plans = batch.column(1).as_string::<i32>();
        for i in 0..types.len() {
            let t = types.value(i);
            if (t.starts_with("initial_physical_plan") || t.starts_with("physical_plan after"))
                && !t.contains("_with_")
                && plans.value(i) != "SAME TEXT AS ABOVE"
            {
                println!("-- {t}\n{}", plans.value(i).trim_end());
            }
        }
    }

    println!("\n=== Properties of the default plan");
    let plan = ctx.sql(QUERY).await?.create_physical_plan().await?;
    properties(&plan, 0);
    Ok(())
}
