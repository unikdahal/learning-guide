//! Article: "DataFrame APIs as plan builders" (programs from the "Worked example" and "In Rust" sections).
//! Builds the same query with SQL and with the DataFrame API and compares the plans.
//! Run: cargo run -p m04-frontend --example dataframes
use datafusion::error::Result;
use datafusion::functions_aggregate::expr_fn::{count, sum};
use datafusion::prelude::*;

#[tokio::main]
async fn main() -> Result<()> {
    let ctx = SessionContext::new();
    ctx.sql(
        "CREATE TABLE orders (id INT NOT NULL, customer_id INT NOT NULL, amount INT) AS VALUES \
             (10,1,25),(11,1,8),(12,2,40),(13,3,15)",
    )
    .await?;

    let sql = ctx
        .sql(
            "SELECT customer_id, sum(amount) AS total, count(*) AS n FROM orders \
              WHERE amount > 10 GROUP BY customer_id ORDER BY total DESC",
        )
        .await?;

    // The same query, one method call per operator.
    let api = ctx
        .table("orders")
        .await?
        .filter(col("amount").gt(lit(10)))?
        .aggregate(
            vec![col("customer_id")],
            vec![sum(col("amount")).alias("total"), count(lit(1)).alias("n")],
        )?
        .sort(vec![col("total").sort(false, true)])?;

    println!(
        "== SQL, bound plan\n{}\n",
        sql.logical_plan().display_indent()
    );
    println!(
        "== DataFrame API, bound plan\n{}\n",
        api.logical_plan().display_indent()
    );
    let a = sql
        .clone()
        .into_optimized_plan()?
        .display_indent()
        .to_string();
    let b = api
        .clone()
        .into_optimized_plan()?
        .display_indent()
        .to_string();
    println!("== SQL, optimized\n{a}\n");
    println!("== DataFrame API, optimized\n{b}\n");
    println!("optimized plans identical: {}", a == b);

    // Each call builds and checks a plan node immediately; nothing runs until collect().
    match ctx.table("orders").await?.select(vec![col("amout")]) {
        Ok(_) => println!("typo accepted"),
        Err(e) => println!(
            "\ntypo caught at the select() call: {}",
            e.strip_backtrace().lines().next().unwrap_or("")
        ),
    }

    // Programmatic composition: filters chosen at run time, folded into one plan.
    let filters = [("amount", 10), ("customer_id", 1)];
    let mut df = ctx.table("orders").await?;
    for (column, min) in filters {
        df = df.filter(col(column).gt(lit(min)))?;
    }
    println!(
        "\n== Filters added in a loop, optimized\n{}",
        df.into_optimized_plan()?.display_indent()
    );
    Ok(())
}
