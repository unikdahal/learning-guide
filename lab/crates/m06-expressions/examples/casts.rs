//! Article: "Casts and type conversion". Record casts plans, results and diagnostics.
//! Run from lab/: cargo run -p m06-expressions --example casts
mod common;

use datafusion::error::Result;
use datafusion::prelude::*;

#[tokio::main]
async fn main() -> Result<()> {
    let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    let setup = "CREATE TABLE incoming (id BIGINT, raw VARCHAR) AS VALUES (1,'007'),(2,' 7 '),(3,'2.5'),(4,'-2.5'),(5,'2147483648'),(6,'bad'),(7,NULL),(8,'7'),(9,'1e2')";
    println!("{setup}");
    ctx.sql(setup).await?;
    for id in [5, 6] {
        let sql = format!("SELECT CAST(raw AS INTEGER) FROM incoming WHERE id = {id}");
        let df = ctx.sql(&sql).await?;
        println!(
            "{sql}\n{}",
            df.clone().into_optimized_plan()?.display_indent()
        );
        match df.collect().await {
            Ok(rows) => println!("{rows:?}"),
            Err(err) => println!("{err}"),
        }
    }
    for (label, expr) in [
        ("Integer", "TRY_CAST(raw AS INTEGER)"),
        ("Wider", "TRY_CAST(raw AS BIGINT)"),
        ("Decimal", "TRY_CAST(raw AS DECIMAL(12,1))"),
        (
            "Two steps",
            "TRY_CAST(TRY_CAST(raw AS DECIMAL(12,1)) AS INTEGER)",
        ),
        (
            "Rejected",
            "raw IS NOT NULL AND TRY_CAST(raw AS INTEGER) IS NULL",
        ),
        ("Default", "COALESCE(TRY_CAST(raw AS INTEGER), 0)"),
    ] {
        let sql = format!("SELECT id, raw, {expr} AS parsed FROM incoming ORDER BY id");
        let output = common::record(&ctx, label, &sql).await?;
        let input = output.column(1);
        let parsed = output.column(2);
        let rejected = (0..output.num_rows())
            .filter(|&i| input.is_valid(i) && parsed.is_null(i))
            .map(|i| i + 1)
            .collect::<Vec<_>>();
        println!(
            "Result type: {}\nInput NULLs: {}\nOutput NULLs: {}\nNew NULL positions (1-based): {rejected:?}",
            parsed.data_type(),
            input.null_count(),
            parsed.null_count()
        );
    }
    Ok(())
}
