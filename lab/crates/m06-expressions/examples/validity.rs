//! Article: "Null handling in kernels". Change hidden payloads and trace checked Arrow division.
//! Run from lab/: cargo run -p m06-expressions --example validity
mod common;

use datafusion::arrow::array::{Array, Int64Array};
use datafusion::arrow::buffer::NullBuffer;
use datafusion::arrow::compute::kernels::numeric::div;
use datafusion::error::Result;
use datafusion::prelude::*;

fn bits(array: &dyn Array) -> String {
    (0..array.len())
        .map(|i| if array.is_valid(i) { '1' } else { '0' })
        .collect()
}

#[tokio::main]
async fn main() -> Result<()> {
    let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    let setup = "CREATE TABLE shares (id BIGINT, cost BIGINT, units BIGINT) AS VALUES (1,12,3),(2,8,NULL),(3,NULL,0),(4,NULL,NULL),(5,0,2),(6,18,3)";
    println!("{setup}");
    ctx.sql(setup).await?;
    let probe = "SELECT cost / 0 AS rate FROM shares WHERE id = 1";
    println!(
        "{probe}\n{}",
        ctx.sql(probe).await?.collect().await.unwrap_err()
    );
    let cost = Int64Array::new(
        vec![12, 8, 99, 99, 0, 18].into(),
        Some(NullBuffer::from(vec![true, true, false, false, true, true])),
    );
    for (name, hidden, start, len) in [
        ("Hidden zero", 0, 0, 6),
        ("Hidden 42", 42, 0, 6),
        ("Missing units", 0, 1, 1),
        ("Repacked", 42, 1, 1),
        ("Missing cost", 0, 2, 1),
        ("Middle slice", 0, 1, 4),
        ("All valid", 0, 4, 2),
    ] {
        let units = Int64Array::new(
            vec![3, hidden, 0, hidden, 2, 3].into(),
            Some(NullBuffer::from(vec![true, false, true, false, true, true])),
        );
        let sql = format!(
            "SELECT id, cost / units AS rate FROM shares WHERE id BETWEEN {} AND {} ORDER BY id",
            start + 1,
            start + len
        );
        let expected = common::record(&ctx, name, &sql).await?;
        let a = cost.slice(start, len);
        let b = units.slice(start, len);
        let result = div(&a, &b)?;
        println!("offset {start}, length {len}");
        println!("cost slots   {:?}", a.values().as_ref());
        println!("units slots  {:?}", b.values().as_ref());
        println!("cost valid   {}", bits(&a));
        println!("units valid  {}", bits(&b));
        println!("rate valid   {}", bits(result.as_ref()));
        assert_eq!(result.as_ref(), expected.column(1).as_ref());
        let raw = div(
            &Int64Array::new(a.values().clone(), None),
            &Int64Array::new(b.values().clone(), None),
        );
        match raw {
            Ok(_) => println!("Without masks: success"),
            Err(e) => println!("Without masks: {e}"),
        }
    }
    let truth = common::record(
        &ctx,
        "Boolean AND",
        "SELECT id, (cost < 0) AND (units > 0) AS answer FROM shares ORDER BY id",
    )
    .await?;
    println!("cost valid   {}", bits(&cost));
    println!(
        "units valid  {}",
        bits(&Int64Array::from(vec![
            Some(3),
            None,
            Some(0),
            None,
            Some(2),
            Some(3)
        ]))
    );
    println!("AND valid    {}", bits(truth.column(1).as_ref()));
    Ok(())
}
