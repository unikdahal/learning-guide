//! Article: "Constant folding and simplification". Trace constant evaluation and a failed literal cast.
//! Run from lab/: cargo run -p m06-expressions --example constants
mod common;

use datafusion::error::Result;
use datafusion::prelude::*;

#[tokio::main]
async fn main() -> Result<()> {
    let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    let setup = "CREATE TABLE orders (id BIGINT, qty BIGINT) AS VALUES (1,5),(2,NULL),(3,0),(4,5)";
    println!("{setup}");
    ctx.sql(setup).await?;
    let probe = "SELECT CASE WHEN id > 0 THEN qty ELSE CAST('bad' AS BIGINT) END FROM orders";
    println!("{probe}");
    let df = ctx.sql(probe).await?;
    println!("{}", df.logical_plan().display_indent());
    match df.into_optimized_plan() {
        Ok(plan) => println!("{}", plan.display_indent()),
        Err(err) => println!("Optimization failed: {err}"),
    }
    for (label, expr) in [
        ("Literal", "2 * 3"),
        ("Subtree", "qty + 2 * 3"),
        ("Identity", "qty * (3 - 2)"),
        ("Zero", "qty * (3 - 3)"),
        ("Fallback", "COALESCE(qty, 0) * (3 - 3)"),
        ("Dead arm", "CASE WHEN id > 0 THEN qty ELSE 1 / 0 END"),
    ] {
        let sql = format!("SELECT id, {expr} AS answer FROM orders ORDER BY id");
        let result = common::record(&ctx, label, &sql).await?;
        let col = result.column(1);
        println!(
            "Answer type: {}\nRows: {}\nNULLs: {}",
            col.data_type(),
            col.len(),
            col.null_count()
        );
    }
    Ok(())
}
