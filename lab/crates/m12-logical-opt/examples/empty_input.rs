//! Article: "What an optimizer is for". Compare empty inputs and empty answers.
//! Run from lab/: cargo run -p m12-logical-opt --example empty_input
use datafusion::arrow::util::pretty::pretty_format_batches;
use datafusion::error::Result;
use datafusion::prelude::*;

#[tokio::main]
async fn main() -> Result<()> {
    let ctx = SessionContext::new();
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    let setup = "CREATE TABLE orders (amount INT) AS VALUES (8),(25),(25),(NULL)";
    println!("{setup}");
    ctx.sql(setup).await?;
    for (label, clause) in [
        ("Boundary", "amount >= 25"),
        ("Above maximum", "amount > 25"),
        ("Contradiction", "amount > 25 AND amount <= 25"),
        ("False", "FALSE"),
        ("Grouped", "FALSE GROUP BY amount"),
        ("Unknown", "CAST(NULL AS BOOLEAN)"),
        ("Missing amount", "amount IS NULL"),
        ("NOT IN", "amount NOT IN (8, NULL)"),
    ] {
        let sql = format!("SELECT count(*) AS n, sum(amount) AS total FROM orders WHERE {clause}");
        println!("=== {label}\n{sql}");
        let df = ctx.sql(&sql).await?;
        println!("-- before\n{}", df.logical_plan().display_indent());
        let plan = df.clone().into_optimized_plan()?;
        println!("-- after\n{}", plan.display_indent());
        let batches = df.collect().await?;
        let rows: usize = batches.iter().map(|batch| batch.num_rows()).sum();
        println!(
            "-- result\n{rows} row(s)\n{}",
            pretty_format_batches(&batches)?
        );
    }
    Ok(())
}
