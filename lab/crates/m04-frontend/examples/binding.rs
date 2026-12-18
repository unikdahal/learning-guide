//! Article: "Name resolution and binding" (programs from the "Worked example" and "In Rust" sections).
//! The same scoping questions the article asks of PostgreSQL, DuckDB and SQLite, asked of DataFusion.
//! Run: cargo run -p m04-frontend --example binding
use datafusion::arrow::util::pretty::pretty_format_batches;
use datafusion::error::Result;
use datafusion::prelude::*;

async fn run(ctx: &SessionContext, sql: &str) {
    println!("\n-- {sql}");
    let out = match ctx.sql(sql).await {
        Err(e) => format!("plan error: {}", e.strip_backtrace()),
        Ok(df) => match df.collect().await {
            Ok(batches) => pretty_format_batches(&batches).unwrap().to_string(),
            Err(e) => format!("execution error: {}", e.strip_backtrace()),
        },
    };
    for line in out.lines() {
        println!("   {line}");
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let ctx = SessionContext::new();
    ctx.sql("CREATE TABLE t (x INT, y INT) AS VALUES (1,10),(2,20),(3,30),(4,40)")
        .await?;
    ctx.sql("CREATE TABLE customers (id INT, name VARCHAR) AS VALUES (1,'Asha'),(2,'Bo')")
        .await?;
    ctx.sql("CREATE TABLE orders (order_id INT, customer_id INT, amount INT) AS VALUES (10,1,25),(11,2,8),(12,3,40)")
        .await?;

    // Which scope does each name come from?
    run(&ctx, "SELECT x * 10 AS z FROM t WHERE z > 20").await;
    run(
        &ctx,
        "SELECT x % 2 AS x, count(*) FROM t GROUP BY x ORDER BY 1",
    )
    .await;
    run(&ctx, "SELECT -x AS x FROM t ORDER BY x").await;
    run(&ctx, "SELECT -x AS x FROM t ORDER BY x + 0").await;
    run(
        &ctx,
        "SELECT id FROM customers c JOIN customers d ON c.id = d.id",
    )
    .await;
    run(&ctx, "SELECT \"X\" FROM t").await;
    // The typo trap: `orders` has no `id`, so the inner `id` silently binds to the outer query.
    run(
        &ctx,
        "SELECT name FROM customers WHERE id IN (SELECT id FROM orders WHERE amount > 20)",
    )
    .await;

    // What binding produced: outer references are explicit in the plan.
    let df = ctx
        .sql("SELECT name FROM customers c WHERE EXISTS (SELECT 1 FROM orders o WHERE o.customer_id = c.id)")
        .await?;
    println!("\n-- bound plan for a correlated EXISTS");
    println!("{}", df.logical_plan().display_indent());
    Ok(())
}
