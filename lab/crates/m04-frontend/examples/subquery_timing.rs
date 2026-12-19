//! Article: "Decorrelating subqueries" (program from the "Costs and trade-offs" section).
//! Times a correlated scalar subquery against the join it is rewritten into.
//! Run: cargo run --release -p m04-frontend --example subquery_timing
use datafusion::error::Result;
use datafusion::prelude::*;
use std::time::Instant;

async fn best_ms(ctx: &SessionContext, sql: &str) -> Result<f64> {
    let mut best = f64::MAX;
    for _ in 0..5 {
        let t = Instant::now();
        ctx.sql(sql).await?.collect().await?;
        best = best.min(t.elapsed().as_secs_f64() * 1e3);
    }
    Ok(best)
}

#[tokio::main]
async fn main() -> Result<()> {
    let ctx = SessionContext::new();
    // 1,000 customers and 200,000 orders, 200 per customer: the same data as the PostgreSQL and DuckDB runs.
    ctx.sql("CREATE TABLE bc AS SELECT value AS id, concat('c', value) AS name FROM generate_series(1, 1000)")
        .await?
        .collect()
        .await?;
    ctx.sql(
        "CREATE TABLE bo AS SELECT value AS id, 1 + (value * 7919) % 1000 AS customer_id, value % 100 AS amount \
         FROM generate_series(1, 200000)",
    )
    .await?
    .collect()
    .await?;
    let correlated =
        "SELECT name, (SELECT count(*) FROM bo WHERE bo.customer_id = bc.id) AS n FROM bc";
    let join = "SELECT bc.name, coalesce(t.n, 0) AS n FROM bc LEFT JOIN \
                (SELECT customer_id, count(*) AS n FROM bo GROUP BY customer_id) t ON t.customer_id = bc.id";
    println!(
        "correlated subquery: {:.2} ms",
        best_ms(&ctx, correlated).await?
    );
    println!("hand-written join:   {:.2} ms", best_ms(&ctx, join).await?);
    Ok(())
}
