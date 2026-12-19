//! Article: "User-defined functions". Trace scalar and array inputs to a Rust UDF.
//! Run from lab/: cargo run -p m06-expressions --example callbacks
mod common;

use datafusion::error::Result;
use datafusion::prelude::*;

#[tokio::main]
async fn main() -> Result<()> {
    let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    let setup = "CREATE TABLE parcels (id BIGINT, pieces BIGINT) AS VALUES (1,3),(2,NULL),(3,0),(4,3),(5,1),(6,NULL)";
    println!("{setup}");
    ctx.sql(setup).await?;
    use datafusion::arrow::array::Int64Array;
    use datafusion::arrow::datatypes::DataType;
    use datafusion::common::ScalarValue;
    use datafusion::logical_expr::{ColumnarValue, Volatility};
    use std::sync::{Arc, Mutex};
    let calls = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&calls);
    ctx.register_udf(create_udf(
        "billable",
        vec![DataType::Int64],
        DataType::Int64,
        Volatility::Volatile,
        Arc::new(move |args| {
            let scalar = matches!(args[0], ColumnarValue::Scalar(_));
            let input = args[0].clone().into_array(1)?;
            let pieces = input.as_any().downcast_ref::<Int64Array>().unwrap();
            let values = pieces
                .iter()
                .map(|v| v.map_or("NULL".to_string(), |n| n.to_string()))
                .collect::<Vec<_>>();
            let shape = if scalar { "Scalar" } else { "Array" };
            log.lock()
                .unwrap()
                .push(format!("{shape}: {}", values.join(", ")));
            let output = Int64Array::from_iter_values(pieces.iter().map(|v| v.unwrap_or(1)));
            if scalar {
                Ok(ColumnarValue::Scalar(ScalarValue::Int64(Some(
                    output.value(0),
                ))))
            } else {
                Ok(ColumnarValue::Array(Arc::new(output)))
            }
        }),
    ));
    for (name, expr) in [
        ("Column", "billable(pieces)"),
        ("Literal", "billable(CAST(3 AS BIGINT))"),
        ("Missing", "billable(CAST(NULL AS BIGINT))"),
        (
            "Guard",
            "CASE WHEN pieces > 0 THEN billable(pieces) ELSE 0 END",
        ),
        ("Before", "billable(COALESCE(pieces, 0))"),
        ("After", "COALESCE(billable(pieces), 0)"),
    ] {
        calls.lock().unwrap().clear();
        let sql = format!("SELECT id, pieces, {expr} AS charged FROM parcels ORDER BY id");
        common::record(&ctx, name, &sql).await?;
        for entry in calls.lock().unwrap().iter() {
            println!("{entry}");
        }
    }
    Ok(())
}
