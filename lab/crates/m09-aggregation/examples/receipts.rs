//! DISTINCT aggregates. Compare two-level grouping with two deliberately wrong rewrites.
//! Run from lab/: cargo run -p m09-aggregation --example receipts
mod common;
use common::{Result, record};
use datafusion::{arrow::util::pretty::pretty_format_batches, prelude::*};

#[tokio::main]
async fn main() -> Result<()> {
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
    let mut queries = include_str!("receipts.sql").lines();
    ctx.sql(queries.next().unwrap()).await?.collect().await?;
    for (name, sql) in [
        "Buyers",
        "Two levels",
        "Count star",
        "Mixed",
        "Two sets",
        "Triples",
        "Cast",
    ]
    .into_iter()
    .zip(queries)
    {
        record(&ctx, name, sql).await?;
        let inspect = match name {
            "Triples" => {
                "SELECT DISTINCT shop, buyer, item FROM sales ORDER BY shop, buyer NULLS LAST, item NULLS LAST"
            }
            "Two sets" => {
                "SELECT shop, buyer, item FROM sales ORDER BY shop, buyer NULLS LAST, item NULLS LAST"
            }
            _ => {
                "SELECT shop, buyer, count(*) AS copies FROM sales GROUP BY shop, buyer ORDER BY shop, buyer NULLS LAST"
            }
        };
        let rows = ctx.sql(inspect).await?.collect().await?;
        println!("{inspect}\n{}", pretty_format_batches(&rows)?);
    }
    Ok(())
}
