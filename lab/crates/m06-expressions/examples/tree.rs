//! Article: "Interpreting expression trees". Count recursive row visits and check DataFusion's answer.
//! Run from lab/: cargo run -p m06-expressions --example tree
use datafusion::arrow::array::{Array, Int64Array};
use datafusion::arrow::util::pretty::pretty_format_batches;
use datafusion::error::Result;
use datafusion::physical_plan::displayable;
use datafusion::prelude::*;
use m06_expressions::ScalarExpr;
use m06_expressions::{ScalarExpr::*, eval_row_counted};

fn sql(expr: &ScalarExpr) -> String {
    match expr {
        Col(i) => ["qty", "price", "shipping"][*i].to_owned(),
        Lit(n) => n.to_string(),
        Add(a, b) => format!("({} + {})", sql(a), sql(b)),
        Sub(a, b) => format!("({} - {})", sql(a), sql(b)),
        Mul(a, b) => format!("({} * {})", sql(a), sql(b)),
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    let setup = "CREATE TABLE orders (id BIGINT, qty BIGINT, price BIGINT, shipping BIGINT) AS VALUES (1,2,7,3),(2,NULL,7,3),(3,2,7,NULL),(4,2,NULL,3),(5,2,7,3)";
    println!("{setup}");
    ctx.sql(setup).await?;
    let batch = ctx
        .sql("SELECT qty, price, shipping FROM orders ORDER BY id")
        .await?
        .collect()
        .await?;
    let input = datafusion::arrow::compute::concat_batches(&batch[0].schema(), &batch)?;
    let rows: Vec<_> = (0..input.num_rows())
        .map(|i| {
            std::array::from_fn::<_, 3, _>(|j| {
                let a = input
                    .column(j)
                    .as_any()
                    .downcast_ref::<Int64Array>()
                    .unwrap();
                (!a.is_null(i)).then(|| a.value(i))
            })
        })
        .collect();
    let product = || Box::new(Mul(Box::new(Col(0)), Box::new(Col(1))));
    let shipping = || Box::new(Col(2));
    for (name, tree) in [
        ("Product", *product()),
        ("Product first", Add(product(), shipping())),
        ("Shipping first", Add(shipping(), product())),
        (
            "Flat discount",
            Sub(Box::new(Add(product(), shipping())), Box::new(Lit(1))),
        ),
        ("Zero factor", Mul(Box::new(Lit(0)), product())),
    ] {
        let query = format!(
            "SELECT id, {} AS amount FROM orders ORDER BY id",
            sql(&tree)
        );
        let df = ctx.sql(&query).await?;
        let physical = df.create_physical_plan().await?;
        println!(
            "=== {name}\n{query}\n-- before\n{}",
            df.logical_plan().display_indent()
        );
        println!(
            "-- after\n{}",
            df.clone().into_optimized_plan()?.display_indent()
        );
        println!(
            "-- physical\n{}",
            displayable(physical.as_ref()).indent(false)
        );
        let result = df.collect().await?;
        let amounts = datafusion::arrow::compute::concat_batches(&result[0].schema(), &result)?;
        let amounts = amounts
            .column(1)
            .as_any()
            .downcast_ref::<Int64Array>()
            .unwrap();
        assert_eq!(rows.len(), amounts.len());
        println!("-- full\nid  qty  price  shipping  calls");
        let mut total = 0;
        for (i, row) in rows.iter().enumerate() {
            let mut calls = 0;
            let value = eval_row_counted(&tree, row, &mut calls);
            assert_eq!(value, (!amounts.is_null(i)).then(|| amounts.value(i)));
            let [q, p, s] = row.map(|n| n.map_or("NULL".into(), |v| v.to_string()));
            println!("{:2}  {q:>4}  {p:>5}  {s:>8}  {calls:>5}", i + 1);
            total += calls;
        }
        println!("Total visits: {total}");
        println!("-- result\n{}", pretty_format_batches(&result)?);
    }
    Ok(())
}
