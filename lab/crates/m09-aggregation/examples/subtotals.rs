//! GROUPING SETS, ROLLUP and CUBE. Expose omitted keys and test empty input.
//! Run from lab/: cargo run -p m09-aggregation --example subtotals
mod common;
use common::{Result, record};
use datafusion::{arrow::util::pretty::pretty_format_batches, prelude::*};

#[tokio::main]
async fn main() -> Result<()> {
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
    let mut queries = include_str!("subtotals.sql").lines();
    ctx.sql(queries.next().unwrap()).await?.collect().await?;
    for (name, sql) in [
        "Sets", "Rollup", "Reverse", "Cube", "Empty", "Control", "Minimal", "Union",
    ]
    .into_iter()
    .zip(queries)
    {
        record(&ctx, name, sql).await?;
        let filter = if matches!(name, "Empty" | "Control" | "Minimal") {
            " WHERE units < 0"
        } else {
            ""
        };
        let inspect = if matches!(name, "Minimal" | "Union") {
            "SELECT k FROM (SELECT 1 AS k) t WHERE false".to_owned()
        } else {
            format!(
                "SELECT shop, aisle, units FROM sales{filter} ORDER BY shop NULLS LAST, aisle NULLS LAST"
            )
        };
        let rows = ctx.sql(&inspect).await?.collect().await?;
        println!(
            "{inspect}\nInput rows: {}",
            rows.iter().map(|b| b.num_rows()).sum::<usize>()
        );
        if !rows.is_empty() {
            println!("{}", pretty_format_batches(&rows)?);
        }
    }
    Ok(())
}
