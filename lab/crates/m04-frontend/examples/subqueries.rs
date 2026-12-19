//! Articles: "Representing subqueries" and "Decorrelating subqueries" (programs from their
//! "Worked example" and "In Rust" sections). For each kind of subquery, prints the plan the SQL
//! planner built (subquery still nested), the plan after optimization, and the result.
//! Run: cargo run -p m04-frontend --example subqueries
use datafusion::arrow::util::pretty::pretty_format_batches;
use datafusion::error::Result;
use datafusion::prelude::*;

async fn show(ctx: &SessionContext, title: &str, sql: &str) -> Result<()> {
    println!("=== {title}\n{sql}");
    let df = match ctx.sql(sql).await {
        Ok(df) => df,
        Err(e) => {
            println!(
                "PLAN ERROR: {}\n",
                e.strip_backtrace().lines().next().unwrap_or("")
            );
            return Ok(());
        }
    };
    println!("-- bound\n{}", df.logical_plan().display_indent());
    match df.clone().into_optimized_plan() {
        Ok(p) => println!("-- optimized\n{}", p.display_indent()),
        Err(e) => println!(
            "-- optimized\nERROR: {}",
            e.strip_backtrace().lines().next().unwrap_or("")
        ),
    }
    match df.collect().await {
        Ok(b) => println!("-- result\n{}\n", pretty_format_batches(&b)?),
        Err(e) => println!(
            "-- result\nERROR: {}\n",
            e.strip_backtrace().lines().last().unwrap_or("")
        ),
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let ctx = SessionContext::new();
    ctx.sql(
        "CREATE TABLE customers (id INT NOT NULL, name VARCHAR NOT NULL, region VARCHAR) AS VALUES \
             (1,'Asha','east'),(2,'Bo','west'),(3,'Cy','east')",
    )
    .await?;
    ctx.sql(
        "CREATE TABLE orders (id INT NOT NULL, customer_id INT, amount INT) AS VALUES \
             (10,1,25),(11,1,8),(12,2,40)",
    )
    .await?;
    // A second order table whose customer_id column contains a NULL, for the NOT IN trap.
    ctx.sql(
        "CREATE TABLE orders_n (id INT NOT NULL, customer_id INT, amount INT) AS VALUES \
             (10,1,25),(11,NULL,8)",
    )
    .await?;

    show(&ctx, "Correlated EXISTS",
        "SELECT name FROM customers c WHERE EXISTS (SELECT 1 FROM orders o WHERE o.customer_id = c.id)").await?;
    show(&ctx, "NOT EXISTS",
        "SELECT name FROM customers c WHERE NOT EXISTS (SELECT 1 FROM orders o WHERE o.customer_id = c.id)").await?;
    show(
        &ctx,
        "IN subquery",
        "SELECT name FROM customers WHERE id IN (SELECT customer_id FROM orders WHERE amount > 20)",
    )
    .await?;
    show(
        &ctx,
        "NOT IN, no NULLs in the subquery",
        "SELECT name FROM customers WHERE id NOT IN (SELECT customer_id FROM orders)",
    )
    .await?;
    show(
        &ctx,
        "NOT IN, a NULL in the subquery",
        "SELECT name FROM customers WHERE id NOT IN (SELECT customer_id FROM orders_n)",
    )
    .await?;
    show(
        &ctx,
        "Scalar subquery, uncorrelated",
        "SELECT name FROM customers WHERE id = (SELECT max(customer_id) FROM orders)",
    )
    .await?;
    show(&ctx, "Correlated scalar aggregate (sum)",
        "SELECT name, (SELECT sum(amount) FROM orders o WHERE o.customer_id = c.id) AS total FROM customers c").await?;
    show(&ctx, "Correlated scalar aggregate (count)",
        "SELECT name, (SELECT count(*) FROM orders o WHERE o.customer_id = c.id) AS n FROM customers c").await?;
    show(&ctx, "EXISTS inside OR",
        "SELECT name FROM customers c WHERE region = 'west' OR EXISTS (SELECT 1 FROM orders o WHERE o.customer_id = c.id AND o.amount > 20)").await?;
    show(&ctx, "Correlated comparison with an aggregate",
        "SELECT o.id FROM orders o WHERE o.amount > (SELECT avg(o2.amount) FROM orders o2 WHERE o2.customer_id = o.customer_id)").await?;
    show(&ctx, "Correlated subquery with LIMIT",
        "SELECT name, (SELECT o.amount FROM orders o WHERE o.customer_id = c.id ORDER BY o.amount DESC LIMIT 1) AS top FROM customers c").await?;
    Ok(())
}
