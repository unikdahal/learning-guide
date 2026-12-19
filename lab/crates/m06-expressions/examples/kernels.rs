//! Article: "Vectorized expression kernels". Slice a batch, run Arrow kernels and verify against SQL.
//! Run from lab/: cargo run -p m06-expressions --example kernels
mod common;

use datafusion::arrow::array::{ArrayRef, Int64Array, RecordBatch};
use datafusion::arrow::compute::{
    concat_batches,
    kernels::numeric::{add, mul, sub},
};
use datafusion::error::Result;
use datafusion::prelude::*;

fn integers(array: &ArrayRef) -> &Int64Array {
    array.as_any().downcast_ref::<Int64Array>().unwrap()
}

fn show(label: &str, array: &ArrayRef) {
    let cells = integers(array)
        .iter()
        .map(|x| x.map_or("_".into(), |n| n.to_string()))
        .collect::<Vec<_>>();
    println!("{label:>8}  [{}]", cells.join(", "));
}

fn apply(input: &RecordBatch, formula: &str) -> Result<ArrayRef> {
    let product = mul(input.column(0), input.column(1))?;
    show("qty", input.column(0));
    show("price", input.column(1));
    show("product", &product);
    let shipping = input.column(2);
    let output = match formula {
        "qty * price + 3" => {
            println!("  scalar  3");
            add(&product, &Int64Array::new_scalar(3))?
        }
        "shipping - qty * price" => {
            show("shipping", shipping);
            sub(shipping, &product)?
        }
        "qty * price + shipping" => {
            show("shipping", shipping);
            add(&product, shipping)?
        }
        _ => unreachable!(),
    };
    show("amount", &output);
    Ok(output)
}

#[tokio::main]
async fn main() -> Result<()> {
    let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    let setup = "CREATE TABLE orders (id BIGINT, qty BIGINT, price BIGINT, shipping BIGINT) AS VALUES (1,2,7,3),(2,NULL,7,3),(3,2,7,NULL),(4,2,NULL,3),(5,2,7,3)";
    println!("{setup}");
    ctx.sql(setup).await?;
    let batches = ctx
        .sql("SELECT qty, price, shipping FROM orders ORDER BY id")
        .await?
        .collect()
        .await?;
    let batch = concat_batches(&batches[0].schema(), &batches)?;
    let formula = "qty * price + shipping";
    println!(
        "One-element array: {}",
        add(batch.column(0), &Int64Array::from(vec![3])).unwrap_err()
    );
    for (name, width, expr) in [
        ("Five rows", 5, formula),
        ("Pairs", 2, formula),
        ("Singletons", 1, formula),
        ("Scalar", 5, "qty * price + 3"),
        ("Subtract", 5, "shipping - qty * price"),
        ("Empty", 5, formula),
    ] {
        let predicate = if name == "Empty" { " WHERE false" } else { "" };
        let sql = format!("SELECT id, {expr} AS amount FROM orders{predicate} ORDER BY id");
        let expected = common::record(&ctx, name, &sql).await?;
        let count = if name == "Empty" { 0 } else { batch.num_rows() };
        let mut actual = Vec::new();
        for start in (0..count.max(1)).step_by(width) {
            let size = width.min(count - start);
            println!("offset {start}, length {size}");
            let slice = batch.slice(start, size);
            let result = apply(&slice, expr)?;
            assert_eq!(result.len(), size);
            actual.extend(integers(&result).iter());
        }
        assert_eq!(
            actual,
            integers(expected.column(1)).iter().collect::<Vec<_>>()
        );
    }
    Ok(())
}
