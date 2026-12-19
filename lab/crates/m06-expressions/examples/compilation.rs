//! Article: "JIT-compiling expressions". Record the vectorized reference for compiled queries.
//! Run from lab/: cargo run -p m06-expressions --example compilation
mod common;

use datafusion::error::Result;
use datafusion::prelude::*;

#[tokio::main]
async fn main() -> Result<()> {
    let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    let setup = "CREATE TABLE items (id BIGINT, qty BIGINT, price BIGINT) AS VALUES (1,2,7),(2,NULL,8),(3,0,9),(4,2,7),(5,3,NULL)";
    println!("{setup}");
    ctx.sql(setup).await?;
    for (name, expr) in [
        ("Product", "qty * price"),
        ("Fee", "qty * price + 3"),
        ("Fallback", "COALESCE(qty * price, 0) + 3"),
        ("Guard", "CASE WHEN qty > 0 THEN price * qty ELSE 0 END"),
    ] {
        let sql = format!("SELECT id, {expr} AS amount FROM items ORDER BY id");
        let result = common::record(&ctx, name, &sql).await?;
        println!(
            "Type: {}\nNULLs: {}",
            result.column(1).data_type(),
            result.column(1).null_count()
        );
    }
    Ok(())
}
