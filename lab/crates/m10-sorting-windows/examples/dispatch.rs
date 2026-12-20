//! Sorting in query engines. Compare default NULL placement and mixed-key job queues.
//! Run from lab/: cargo run -p m10-sorting-windows --example dispatch
mod common;
use common::{Result, record};
use datafusion::{arrow::util::display::array_value_to_string, prelude::*};

#[tokio::main]
async fn main() -> Result<()> {
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
    let mut queries = include_str!("dispatch.sql").lines();
    ctx.sql(queries.next().unwrap()).await?.collect().await?;
    for (name, sql) in [
        "Ascending",
        "Descending",
        "Explicit",
        "Reverse ID",
        "Hidden",
        "Fixed",
    ]
    .into_iter()
    .zip(queries)
    {
        record(&ctx, name, sql).await?;
        let batches = ctx.sql(sql).await?.collect().await?;
        let mut ids = vec![];
        for batch in batches {
            for row in 0..batch.num_rows() {
                ids.push(array_value_to_string(batch.column(0), row)?);
            }
        }
        println!("DataFusion: {}", ids.join(" "));
    }
    Ok(())
}
