//! Article: "Type checking, coercion and function resolution"
//! (programs from the "Worked example", "In real engines" and "In Rust" sections).
//! Run: cargo run -p m04-frontend --example coercion
use datafusion::arrow::util::pretty::pretty_format_batches;
use datafusion::error::Result;
use datafusion::prelude::*;

/// Evaluate `expr` and report its value and the Arrow type the binder chose.
async fn value_and_type(ctx: &SessionContext, expr: &str) {
    let sql = format!("SELECT {expr} AS v, arrow_typeof({expr}) AS t");
    let out = match ctx.sql(&sql).await {
        Err(e) => format!("plan error: {}", first_line(&e.strip_backtrace())),
        Ok(df) => match df.collect().await {
            Err(e) => format!("execution error: {}", first_line(&e.strip_backtrace())),
            Ok(b) => {
                let text = pretty_format_batches(&b).unwrap().to_string();
                // Third line of the pretty table holds the single row.
                text.lines().nth(3).unwrap_or("").trim().to_string()
            }
        },
    };
    println!("{expr:<22} {out}");
}

fn first_line(s: &str) -> String {
    s.lines().next().unwrap_or("").to_string()
}

async fn plan(ctx: &SessionContext, sql: &str) -> Result<()> {
    println!("\n-- {sql}");
    let df = ctx.sql(sql).await?;
    println!(
        "optimized plan:\n{}",
        df.clone().into_optimized_plan()?.display_indent()
    );
    match df.collect().await {
        Ok(b) => println!("{}", pretty_format_batches(&b)?),
        Err(e) => println!("execution error: {}", first_line(&e.strip_backtrace())),
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let ctx = SessionContext::new();
    println!("-- the same expressions the article runs on PostgreSQL, DuckDB and SQLite");
    for e in [
        "1 + 1.5",
        "7 / 2",
        "'1' + 1",
        "'abc' + 1",
        "2147483647 + 1",
        "CAST('a' AS INT)",
        "0.1 + 0.2 = 0.3",
        "'10' < '9'",
        "substr(1234, 3)",
        "round(4, 4)",
    ] {
        value_and_type(&ctx, e).await;
    }

    // A numeric literal compared with a text column: where does the cast go?
    ctx.sql("CREATE TABLE codes (code VARCHAR) AS VALUES ('9'), ('10'), ('100')")
        .await?;
    plan(&ctx, "SELECT code FROM codes WHERE code > 9").await?;
    ctx.sql("INSERT INTO codes VALUES ('n/a')")
        .await?
        .collect()
        .await?;
    plan(&ctx, "SELECT code FROM codes WHERE code > 9").await?;

    // An integer column compared with a string literal: the literal is cast once, at plan time.
    ctx.sql("CREATE TABLE t (x INT) AS VALUES (1), (2), (3)")
        .await?;
    plan(&ctx, "SELECT x FROM t WHERE x = '2'").await?;
    // UNION unifies types with a different rule than comparison does.
    plan(&ctx, "SELECT x FROM t UNION ALL SELECT 'two'").await?;

    // Function resolution failures say which signatures were on offer.
    println!();
    for sql in ["SELECT round('x')", "SELECT date_trunc('day')"] {
        match ctx.sql(sql).await {
            Ok(df) => println!("{sql}: unexpectedly planned {}", df.schema()),
            Err(e) => println!("{sql}\n  {}", e.strip_backtrace().replace('\n', "\n  ")),
        }
    }
    Ok(())
}
