//! Article: "Rule-based rewriting". Isolate EliminateLimit and compare the full optimizer.
//! Run from lab/: cargo run -p m12-logical-opt --example one_rule
use std::sync::Arc;

use datafusion::arrow::util::pretty::pretty_format_batches;
use datafusion::error::Result;
use datafusion::optimizer::eliminate_limit::EliminateLimit;
use datafusion::optimizer::{Optimizer, OptimizerContext};
use datafusion::prelude::*;

#[tokio::main]
async fn main() -> Result<()> {
    let ctx = SessionContext::new();
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    let setup = "CREATE TABLE tickets (id INT, fee INT) AS VALUES (1,7),(2,7),(3,NULL)";
    println!("{setup}");
    ctx.sql(setup).await?;
    let state = ctx.state();
    let optimizer = Optimizer::with_rules(vec![Arc::new(EliminateLimit::new())]);
    let config = OptimizerContext::new().with_max_passes(1);
    for (label, sql) in [
        (
            "Take none",
            "SELECT id, fee FROM tickets ORDER BY id LIMIT 0",
        ),
        (
            "Skip none",
            "SELECT id, fee FROM tickets ORDER BY id OFFSET 0",
        ),
        (
            "Skip one",
            "SELECT id, fee FROM tickets ORDER BY id OFFSET 1",
        ),
        (
            "Count outside",
            "SELECT count(*) AS n FROM (SELECT id FROM tickets LIMIT 0) t",
        ),
        ("Count inside", "SELECT count(*) AS n FROM tickets LIMIT 0"),
        ("At most one", "SELECT count(*) AS n FROM tickets LIMIT 1"),
        ("At most two", "SELECT count(*) AS n FROM tickets LIMIT 2"),
        (
            "Computed zero",
            "SELECT id, fee FROM tickets ORDER BY id LIMIT (2 - 2)",
        ),
    ] {
        let df = ctx.sql(sql).await?;
        let before = state.analyzer().execute_and_check(
            df.logical_plan().clone(),
            state.config_options(),
            |_, _| {},
        )?;
        println!("=== {label}\n{sql}\n-- before\n{}", before.display_indent());
        let after = optimizer.optimize(before.clone(), &config, |_, _| {})?;
        assert_eq!(before.schema(), after.schema());
        println!("-- after\n{}", after.display_indent());
        println!(
            "-- full\n{}",
            df.clone().into_optimized_plan()?.display_indent()
        );
        let result = df.collect().await?;
        let rewritten = ctx.execute_logical_plan(after).await?.collect().await?;
        let table = pretty_format_batches(&result)?.to_string();
        assert_eq!(table, pretty_format_batches(&rewritten)?.to_string());
        let rows: usize = result.iter().map(|b| b.num_rows()).sum();
        println!("-- result\n{rows} row(s)\n{table}");
    }
    Ok(())
}
