//! Article: "The AST is not a plan" (programs from the "Worked example" and "In Rust" sections).
//! Shows what the parser produced, then what DataFusion's SQL planner made of it,
//! then what the optimizer made of that.
//! Run: cargo run -p m04-frontend --example ast_vs_plan
use datafusion::error::Result;
use datafusion::prelude::*;
use datafusion::sql::sqlparser::ast::{SetExpr, Statement};
use datafusion::sql::sqlparser::dialect::GenericDialect;
use datafusion::sql::sqlparser::parser::Parser;

/// Print the parts of the syntax tree a planner cares about. Every name is still just text.
fn show_ast(sql: &str) {
    let stmts = Parser::parse_sql(&GenericDialect {}, sql).unwrap();
    let Statement::Query(q) = &stmts[0] else {
        return;
    };
    let SetExpr::Select(s) = q.body.as_ref() else {
        return;
    };
    println!("AST");
    let items: Vec<String> = s.projection.iter().map(|p| p.to_string()).collect();
    println!("  projection : {}", items.join(" | "));
    let from: Vec<String> = s.from.iter().map(|f| f.relation.to_string()).collect();
    println!("  from       : {}", from.join(" | "));
    if let Some(w) = &s.selection {
        println!("  where      : {w}");
    }
}

async fn show(ctx: &SessionContext, title: &str, sql: &str) -> Result<()> {
    println!("\n=== {title}\n{sql}");
    show_ast(sql);
    let df = ctx.sql(sql).await?;
    println!("Logical plan (after binding, before optimization)");
    println!(
        "{}",
        indent(&df.logical_plan().display_indent().to_string())
    );
    let cols: Vec<String> = df
        .schema()
        .fields()
        .iter()
        .map(|f| format!("{} {}", f.name(), f.data_type()))
        .collect();
    println!("  output columns: {}", cols.join(", "));
    println!("Optimized logical plan");
    println!(
        "{}",
        indent(&df.into_optimized_plan()?.display_indent().to_string())
    );
    Ok(())
}

fn indent(s: &str) -> String {
    s.lines()
        .map(|l| format!("  {l}"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[tokio::main]
async fn main() -> Result<()> {
    let ctx = SessionContext::new();
    ctx.sql("CREATE TABLE customers (id INT, name VARCHAR, region VARCHAR) AS VALUES (1,'Asha','east'),(2,'Bo','west')")
        .await?;
    ctx.sql("CREATE TABLE orders (id INT, customer_id INT, amount DECIMAL(10,2)) AS VALUES (1,1,25.00),(2,2,8.50),(3,1,40.00)")
        .await?;

    show(
        &ctx,
        "Names become columns with types",
        "SELECT * FROM orders WHERE amount > 10",
    )
    .await?;
    show(
        &ctx,
        "Two trees, one meaning: DISTINCT",
        "SELECT DISTINCT region FROM customers",
    )
    .await?;
    show(
        &ctx,
        "Two trees, one meaning: GROUP BY",
        "SELECT region FROM customers GROUP BY region",
    )
    .await?;
    show(
        &ctx,
        "A subquery in the tree becomes a join in the plan",
        "SELECT name FROM customers WHERE id IN (SELECT customer_id FROM orders WHERE amount > 10)",
    )
    .await?;

    // Same text, different meaning: once `big_orders` is a view, the identical query expands.
    ctx.sql("CREATE VIEW big_orders AS SELECT * FROM orders WHERE amount > 10")
        .await?;
    show(
        &ctx,
        "The catalog decides what a name is",
        "SELECT count(*) FROM big_orders",
    )
    .await?;
    Ok(())
}
