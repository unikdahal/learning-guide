//! Aggregation pushdown below joins. Compare join rows and repair counts for unmatched routes.
//! Run from lab/: cargo run -p m09-aggregation --example routes
mod common;
use common::{Result, record};
use datafusion::{arrow::util::pretty::pretty_format_batches, prelude::*};

#[tokio::main]
async fn main() -> Result<()> {
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
    let mut queries = include_str!("routes.sql").lines();
    for sql in queries.by_ref().take(2) {
        ctx.sql(sql).await?.collect().await?;
    }
    for (name, sql) in ["Inner", "Early", "Left", "Lost", "Repaired"]
        .into_iter()
        .zip(queries)
    {
        record(&ctx, name, sql).await?;
        let source = sql
            .split_once(" FROM ")
            .unwrap()
            .1
            .split_once(" GROUP BY zone")
            .unwrap()
            .0;
        let cols = if sql.contains("copies") {
            "id, zone, copies, measured, subtotal"
        } else {
            "id, zone, kg"
        };
        let inspect = format!("SELECT {cols} FROM {source} ORDER BY id, 3 NULLS LAST");
        let rows = ctx.sql(&inspect).await?.collect().await?;
        println!(
            "Joined rows: {}\n{}\n{inspect}",
            rows.iter().map(|b| b.num_rows()).sum::<usize>(),
            pretty_format_batches(&rows)?
        );
    }
    Ok(())
}
