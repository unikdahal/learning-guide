//! Article: "Decimal arithmetic". Inspect scaled integers and rounding boundaries.
//! Run from lab/: cargo run -p m06-expressions --example money
mod common;

use datafusion::error::Result;
use datafusion::prelude::*;

#[tokio::main]
async fn main() -> Result<()> {
    let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    let setup = "CREATE TABLE lines (id BIGINT, price DECIMAL(8,2), rate DECIMAL(5,3)) AS VALUES (1,'0.05','0.100'),(2,'0.05','0.100'),(3,'-0.05','0.100'),(4,'1.00','0.300'),(5,'999999.99','0.015'),(6,NULL,'0.100')";
    println!("{setup}");
    ctx.sql(setup).await?;
    use datafusion::arrow::array::{Decimal128Array, Decimal256Array};
    let probe = "SELECT CAST(price + rate AS DECIMAL(8,2)) FROM lines WHERE id = 5";
    println!("{probe}");
    match ctx.sql(probe).await?.collect().await {
        Ok(rows) => println!("{rows:?}"),
        Err(err) => println!("{err}"),
    }
    for (name, expr) in [
        ("Add", "price + rate"),
        ("Multiply", "price * rate"),
        ("Cast", "CAST(price * rate AS DECIMAL(12,2))"),
        ("Round", "ROUND(price * rate, 2)"),
        ("Divide", "price / rate"),
        (
            "Wide",
            "CAST(price AS DECIMAL(42,2)) * CAST(rate AS DECIMAL(10,3))",
        ),
        ("Per line", "SUM(ROUND(price * rate, 2))"),
        ("At end", "ROUND(SUM(price * rate), 2)"),
    ] {
        let sql = if expr.contains("SUM") {
            format!("SELECT {expr} AS amount FROM lines WHERE id <= 2")
        } else {
            format!("SELECT id, price, rate, {expr} AS amount FROM lines ORDER BY id")
        };
        let output = common::record(&ctx, name, &sql).await?;
        let col = output.columns().last().unwrap();
        println!("Amount type: {}", col.data_type());
        for i in 0..col.len() {
            let value = if col.is_null(i) {
                "NULL".to_string()
            } else if let Some(a) = col.as_any().downcast_ref::<Decimal128Array>() {
                a.value(i).to_string()
            } else {
                col.as_any()
                    .downcast_ref::<Decimal256Array>()
                    .unwrap()
                    .value(i)
                    .to_string()
            };
            println!("Row {} integer: {value}", i + 1);
        }
    }
    Ok(())
}
