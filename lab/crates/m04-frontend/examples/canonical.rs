//! Article: "Expression trees and canonical form" (programs from the "Worked example" and "In Rust" sections).
//! Runs DataFusion's expression simplifier on one expression at a time, then shows how structural
//! equality decides what common-subexpression elimination can share.
//! Run: cargo run -p m04-frontend --example canonical
use std::collections::HashSet;
use std::sync::Arc;

use datafusion::arrow::datatypes::{DataType, Field, Schema};
use datafusion::common::DFSchema;
use datafusion::error::Result;
use datafusion::optimizer::simplify_expressions::{ExprSimplifier, SimplifyContext};
use datafusion::prelude::*;

#[tokio::main]
async fn main() -> Result<()> {
    // a and b may be NULL; n may not. flag is a nullable boolean, f a nullable float.
    let schema = Schema::new(vec![
        Field::new("a", DataType::Int64, true),
        Field::new("b", DataType::Int64, true),
        Field::new("n", DataType::Int64, false),
        Field::new("f", DataType::Float64, true),
        Field::new("flag", DataType::Boolean, true),
    ]);
    let df_schema = DFSchema::try_from(schema.clone())?;
    let ctx = SessionContext::new();
    let state = ctx.state();
    let simplifier = ExprSimplifier::new(
        SimplifyContext::builder()
            .with_schema(Arc::new(df_schema.clone()))
            .build(),
    );

    println!("== ExprSimplifier, one expression at a time");
    for sql in [
        "1 + 2 * 3",
        "a + 0",
        "a * 1",
        "a * 0",
        "n * 0",
        "a - a",
        "a = a",
        "n = n",
        "f * 0",
        "flag AND true",
        "flag AND false",
        "flag OR true",
        "NOT NOT flag",
        "NOT (a > 1)",
        "a IN (1)",
        "a IN (3, 1, 3)",
        "a BETWEEN 1 AND 5",
        "a > 5 AND a > 3",
        "CASE WHEN true THEN a ELSE b END",
        "1 = a",
        "a + b = b + a",
    ] {
        let expr = state.create_logical_expr(sql, &df_schema)?;
        let out = simplifier.simplify(expr)?;
        println!("{sql:<34} => {out}");
    }

    // Structural equality: the optimizer compares trees, not meanings.
    println!("\n== Are these the same expression?");
    let e = |s: &str| state.create_logical_expr(s, &df_schema);
    for (x, y) in [
        ("a + b", "a + b"),
        ("a + b", "b + a"),
        ("a + b", "(a + b)"),
        ("a = 1", "1 = a"),
    ] {
        let (ex, ey) = (e(x)?, e(y)?);
        let mut set = HashSet::new();
        set.insert(ex.clone());
        println!(
            "{x:<8} vs {y:<8} equal: {:<5}  same hash bucket: {}",
            ex == ey,
            set.contains(&ey)
        );
    }

    // Common-subexpression elimination shares only structurally equal subtrees.
    ctx.register_batch(
        "t",
        datafusion::arrow::record_batch::RecordBatch::new_empty(Arc::new(schema)),
    )?;
    println!("\n== Common subexpression elimination");
    let df = ctx
        .sql("SELECT (a + b) * 2 AS x, (a + b) * 3 AS y, (b + a) * 4 AS z FROM t")
        .await?;
    println!("{}", df.into_optimized_plan()?.display_indent());

    // GROUP BY matching uses plain structural equality.
    println!("\n== Does GROUP BY b + a cover SELECT a + b?");
    for sql in [
        "SELECT a + b FROM t GROUP BY a + b",
        "SELECT a + b FROM t GROUP BY b + a",
    ] {
        let r = match ctx.sql(sql).await {
            Ok(_) => "planned".to_string(),
            Err(e) => e.strip_backtrace().lines().next().unwrap_or("").to_string(),
        };
        println!("{sql:<38} => {r}");
    }

    // The full optimizer runs more rules than ExprSimplifier alone, e.g. on filter predicates.
    println!("\n== Filters after the whole optimizer");
    for pred in [
        "a > 5 AND a > 3",
        "a IN (3, 1, 3)",
        "a = 1 OR a = 1",
        "flag AND a > 1 AND flag",
        "a + 1 > 3",
    ] {
        let plan = ctx
            .sql(&format!("SELECT a FROM t WHERE {pred}"))
            .await?
            .into_optimized_plan()?;
        let text = plan.display_indent().to_string();
        let filter = text
            .lines()
            .find(|l| l.trim_start().starts_with("Filter"))
            .unwrap_or("")
            .trim();
        println!("{pred:<26} => {filter}");
    }
    Ok(())
}
