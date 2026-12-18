//! Article: "Building logical plans from the AST" (programs from the "Worked example" and "In Rust" sections).
//! Prints the plan DataFusion's SQL planner builds (before any optimization) for queries that
//! exercise each clause, plus the errors it raises for queries that can't be lowered.
//! Run: cargo run -p m04-frontend --example lowering
use datafusion::error::Result;
use datafusion::prelude::*;

async fn plan(ctx: &SessionContext, title: &str, sql: &str) {
    println!("=== {title}\n{sql}");
    match ctx.sql(sql).await {
        Ok(df) => println!("{}\n", df.logical_plan().display_indent()),
        Err(e) => println!(
            "ERROR: {}\n",
            e.strip_backtrace().lines().next().unwrap_or("")
        ),
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let ctx = SessionContext::new();
    ctx.sql("CREATE TABLE customers (id INT NOT NULL, name VARCHAR NOT NULL, region VARCHAR, PRIMARY KEY (id))")
        .await?;
    ctx.sql(
        "CREATE TABLE orders (id INT NOT NULL, customer_id INT NOT NULL, amount DECIMAL(10,2))",
    )
    .await?;

    plan(&ctx, "Every clause at once",
        "SELECT c.region, sum(o.amount) AS total FROM orders o JOIN customers c ON o.customer_id = c.id \
         WHERE o.amount > 5 GROUP BY c.region HAVING count(*) > 1 ORDER BY total DESC LIMIT 3").await;
    plan(&ctx, "An aggregate inside an expression",
        "SELECT customer_id, sum(amount) * 100 / count(*) AS avg_cents FROM orders GROUP BY customer_id").await;
    plan(
        &ctx,
        "ORDER BY a column the SELECT list drops",
        "SELECT name FROM customers ORDER BY region",
    )
    .await;
    plan(
        &ctx,
        "DISTINCT with ORDER BY a dropped column",
        "SELECT DISTINCT name FROM customers ORDER BY region",
    )
    .await;
    plan(
        &ctx,
        "A column that is neither grouped nor aggregated",
        "SELECT region, name FROM customers GROUP BY region",
    )
    .await;
    plan(
        &ctx,
        "Grouped by the primary key",
        "SELECT id, name FROM customers GROUP BY id",
    )
    .await;
    plan(
        &ctx,
        "A window function over an aggregate",
        "SELECT customer_id, sum(amount) AS total, rank() OVER (ORDER BY sum(amount) DESC) AS r \
         FROM orders GROUP BY customer_id",
    )
    .await;
    plan(
        &ctx,
        "HAVING without GROUP BY",
        "SELECT count(*) FROM orders HAVING count(*) > 100",
    )
    .await;
    plan(
        &ctx,
        "GROUP BY an ordinal and an alias",
        "SELECT customer_id AS cid, count(*) FROM orders GROUP BY 1",
    )
    .await;
    plan(
        &ctx,
        "An aggregate in WHERE",
        "SELECT customer_id FROM orders WHERE sum(amount) > 10 GROUP BY customer_id",
    )
    .await;
    Ok(())
}
