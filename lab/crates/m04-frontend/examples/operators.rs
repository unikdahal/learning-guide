//! Article: "Logical plan operators" (programs from the "Worked example" and "In Rust" sections).
//! Walks DataFusion logical plans node by node and prints the schema each operator produces.
//! Run: cargo run -p m04-frontend --example operators
use datafusion::error::Result;
use datafusion::logical_expr::LogicalPlan;
use datafusion::prelude::*;

/// Print one line per operator, then one line per output column:
/// qualified name, bare name, type, nullability.
fn walk(plan: &LogicalPlan, depth: usize) {
    println!("NODE|{depth}|{}", plan.display());
    // Each column with the qualifier that tells same-named columns apart (c.id vs o.id).
    for (qualifier, f) in plan.schema().iter() {
        let name = match qualifier {
            Some(q) => format!("{q}.{}", f.name()),
            None => f.name().to_string(),
        };
        let null = if f.is_nullable() {
            "nullable"
        } else {
            "not null"
        };
        println!("FIELD|{name}|{}|{}|{null}", f.name(), f.data_type());
    }
    for input in plan.inputs() {
        walk(input, depth + 1);
    }
}

async fn show(ctx: &SessionContext, title: &str, sql: &str) -> Result<()> {
    println!("CASE|{title}|{sql}");
    walk(ctx.sql(sql).await?.logical_plan(), 0);
    Ok(())
}

async fn rows(ctx: &SessionContext, sql: &str) -> Result<()> {
    let batches = ctx.sql(sql).await?.collect().await?;
    let n: usize = batches.iter().map(|b| b.num_rows()).sum();
    println!(
        "ROWS|{sql}|{n}|{}",
        datafusion::arrow::util::pretty::pretty_format_batches(&batches)?
            .to_string()
            .lines()
            .nth(3)
            .unwrap_or("(none)")
    );
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let ctx = SessionContext::new();
    ctx.sql("CREATE TABLE customers (id INT NOT NULL, name VARCHAR NOT NULL, region VARCHAR)")
        .await?;
    ctx.sql("INSERT INTO customers VALUES (1,'Asha','east'),(2,'Bo','west'),(3,'Cy',NULL)")
        .await?
        .collect()
        .await?;
    ctx.sql(
        "CREATE TABLE orders (id INT NOT NULL, customer_id INT NOT NULL, amount DECIMAL(10,2))",
    )
    .await?;
    ctx.sql("INSERT INTO orders VALUES (10,1,25.00),(11,1,8.50),(12,2,NULL)")
        .await?
        .collect()
        .await?;

    show(
        &ctx,
        "Scan, Filter, Projection",
        "SELECT id, amount * 2 AS doubled FROM orders WHERE amount > 10",
    )
    .await?;
    show(
        &ctx,
        "Inner join",
        "SELECT c.name, o.amount FROM customers c JOIN orders o ON o.customer_id = c.id",
    )
    .await?;
    show(
        &ctx,
        "Left join",
        "SELECT c.name, o.id, o.amount FROM customers c LEFT JOIN orders o ON o.customer_id = c.id",
    )
    .await?;
    show(
        &ctx,
        "Aggregate",
        "SELECT customer_id, count(*) AS n, sum(amount) AS total FROM orders GROUP BY customer_id",
    )
    .await?;
    show(
        &ctx,
        "Sort and Limit",
        "SELECT id, amount FROM orders ORDER BY amount DESC NULLS LAST LIMIT 2",
    )
    .await?;
    show(
        &ctx,
        "Union",
        "SELECT id FROM customers UNION ALL SELECT customer_id FROM orders",
    )
    .await?;
    show(&ctx, "Window",
        "SELECT id, amount, rank() OVER (PARTITION BY customer_id ORDER BY amount DESC) AS r FROM orders").await?;

    // Cardinality rules worth knowing, checked by running them.
    rows(
        &ctx,
        "SELECT count(*), sum(amount) FROM orders WHERE amount > 1000",
    )
    .await?;
    rows(
        &ctx,
        "SELECT customer_id, count(*) FROM orders WHERE amount > 1000 GROUP BY customer_id",
    )
    .await?;
    rows(
        &ctx,
        "SELECT c.name, o.id FROM customers c LEFT JOIN orders o ON o.customer_id = c.id",
    )
    .await?;
    rows(
        &ctx,
        "SELECT c.name, o.id FROM customers c JOIN orders o ON o.customer_id = c.id",
    )
    .await?;
    Ok(())
}
