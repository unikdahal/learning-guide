//! Article: "Common subexpression elimination". Log the IDs reaching repeated calls.
//! Run from lab/: cargo run -p m06-expressions --example reuse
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
    let calls = Arc::new(Mutex::new(Vec::new()));
    for (label, volatility) in [
        ("known", Volatility::Immutable),
        ("changing", Volatility::Volatile),
    ] {
        let log = Arc::clone(&calls);
        ctx.register_udf(create_udf(
            label,
            vec![DataType::Int64],
            DataType::Int64,
            volatility,
            Arc::new(move |args| {
                let values = args[0].clone().into_array(1)?;
                let array = values.as_any().downcast_ref::<Int64Array>().unwrap();
                let inputs = array.iter().collect::<Vec<_>>();
                log.lock().unwrap().push(format!(
                    "{label}: {}",
                    inputs
                        .iter()
                        .map(|v| v.map_or("NULL".to_string(), |n| n.to_string()))
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
                Ok(args[0].clone())
            }),
        ));
    }
    for (name, query) in [
        (
            "Once",
            "SELECT id, known(id) + 10 AS fee FROM jobs ORDER BY id",
        ),
        (
            "Twice",
            "SELECT id, known(id) + 10 AS fee, known(id) * 2 AS score FROM jobs ORDER BY id",
        ),
        (
            "Volatile",
            "SELECT id, changing(id) + 10 AS fee, changing(id) * 2 AS score FROM jobs ORDER BY id",
        ),
        (
            "Guarded",
            "SELECT id, CASE WHEN units > 0 THEN known(id) + known(id) ELSE 0 END AS score FROM jobs ORDER BY id",
        ),
        (
            "Mixed",
            "SELECT id, known(id) + 10 AS fee, CASE WHEN units > 0 THEN known(id) ELSE 0 END AS score FROM jobs ORDER BY id",
        ),
        (
            "Filter",
            "SELECT id, known(id) AS score FROM jobs WHERE known(id) <= 2 ORDER BY id",
        ),
        (
            "Repeated values",
            "SELECT id, known(units) + 10 AS fee, known(units) * 2 AS score FROM jobs ORDER BY id",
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
