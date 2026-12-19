//! Article: "Conditional expressions: CASE, AND, OR". Log the IDs reaching each branch.
//! Run from lab/: cargo run -p m06-expressions --example branches
mod common;

use datafusion::arrow::array::Int64Array;
use datafusion::arrow::datatypes::DataType;
use datafusion::error::Result;
use datafusion::logical_expr::Volatility;
use datafusion::prelude::*;
use std::sync::{Arc, Mutex};

#[tokio::main]
async fn main() -> Result<()> {
    let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    let setup = "CREATE TABLE jobs (id BIGINT, units BIGINT) AS VALUES (1,1),(2,0),(3,NULL),(4,2),(5,0),(6,NULL)";
    println!("{setup}");
    ctx.sql(setup).await?;
    let probe = "SELECT id FROM jobs WHERE units > 0 AND id / units > 0 ORDER BY id";
    println!("{probe}");
    match ctx.sql(probe).await?.collect().await {
        Ok(rows) => println!(
            "{}",
            datafusion::arrow::util::pretty::pretty_format_batches(&rows)?
        ),
        Err(e) => println!("{e}"),
    }
    let calls = Arc::new(Mutex::new(Vec::new()));
    for label in ["hit_a", "hit_b", "hit_c"] {
        let log = Arc::clone(&calls);
        ctx.register_udf(create_udf(
            label,
            vec![DataType::Int64],
            DataType::Int64,
            Volatility::Volatile,
            Arc::new(move |args| {
                let values = args[0].clone().into_array(1)?;
                let array = values.as_any().downcast_ref::<Int64Array>().unwrap();
                let ids = array.iter().flatten().collect::<Vec<_>>();
                log.lock().unwrap().push(format!("{label}: {ids:?}"));
                Ok(args[0].clone())
            }),
        ));
    }
    for (name, query) in [
        (
            "Two arms",
            "SELECT id, CASE WHEN units > 0 THEN hit_a(id) ELSE -hit_b(id) END AS answer FROM jobs ORDER BY id",
        ),
        (
            "First match",
            "SELECT id, CASE WHEN units > 0 THEN hit_a(id) WHEN units IS NOT NULL THEN -hit_b(id) ELSE 10 * hit_c(id) END AS answer FROM jobs ORDER BY id",
        ),
        (
            "AND",
            "SELECT id, units > 0 AND hit_a(id) % 2 = 0 AS answer FROM jobs ORDER BY id",
        ),
        (
            "OR",
            "SELECT id, units > 0 OR hit_a(id) % 2 = 0 AS answer FROM jobs ORDER BY id",
        ),
        (
            "Filter",
            "SELECT id FROM jobs WHERE units > 0 AND hit_a(id) % 2 = 0 ORDER BY id",
        ),
        (
            "Guard division",
            "SELECT id, CASE WHEN units > 0 THEN hit_a(id) / units ELSE 0 END AS answer FROM jobs ORDER BY id",
        ),
        (
            "One left",
            "SELECT id, id <= 1 AND hit_a(id) % 2 = 0 AS answer FROM jobs ORDER BY id",
        ),
        (
            "Two left",
            "SELECT id, id <= 2 AND hit_a(id) % 2 = 0 AS answer FROM jobs ORDER BY id",
        ),
    ] {
        calls.lock().unwrap().clear();
        common::record(&ctx, name, query).await?;
        for entry in calls.lock().unwrap().iter() {
            println!("{entry}");
        }
    }
    Ok(())
}
