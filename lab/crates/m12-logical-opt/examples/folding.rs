//! Article: "Simplifying expressions in plans". Isolate SimplifyExpressions and compare the full optimizer.
//! Run from lab/: cargo run -p m12-logical-opt --example folding
use std::sync::Arc;

use datafusion::arrow::util::pretty::pretty_format_batches;
use datafusion::error::Result;
use datafusion::optimizer::simplify_expressions::SimplifyExpressions;
use datafusion::optimizer::{Optimizer, OptimizerContext};
use datafusion::prelude::*;

#[tokio::main]
async fn main() -> Result<()> {
    let ctx = SessionContext::new();
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    let setup = "CREATE TABLE bids (id INT, amount INT) AS VALUES (1,0),(2,8),(3,NULL),(4,8)";
    println!("{setup}");
    ctx.sql(setup).await?;
    let state = ctx.state();
    // Each occurrence can draw a different value. Compare the same SQL with
    // only simplify_expressions removed. Never assert a particular random count.
    let rules = state
        .optimizers()
        .iter()
        .filter(|rule| rule.name() != "simplify_expressions")
        .cloned()
        .collect();
    let control = SessionContext::new_with_state(
        datafusion::execution::session_state::SessionStateBuilder::new_from_existing(state.clone())
            .with_optimizer_rules(rules)
            .build(),
    );
    let minimal =
        "SELECT coalesce(random() > 0.5, false) OR NOT coalesce(random() > 0.5, false) AS ok";
    let repeated = format!(
        "SELECT ok, count(*) AS n FROM ({minimal} FROM generate_series(1, 10000)) t GROUP BY ok ORDER BY ok"
    );
    for (label, session) in [
        ("Default", &ctx),
        ("Without simplify_expressions", &control),
    ] {
        for query in [minimal, repeated.as_str()] {
            let probe = session.sql(query).await?;
            println!(
                "{label}\n{query}\n{}",
                probe.clone().into_optimized_plan()?.display_indent()
            );
            println!("{}", pretty_format_batches(&probe.collect().await?)?);
        }
    }
    let optimizer = Optimizer::with_rules(vec![Arc::new(SimplifyExpressions::new())]);
    let config = OptimizerContext::new().with_max_passes(1);
    for (label, sql) in [
        (
            "Constant",
            "SELECT id, amount + (2 * 3) AS price FROM bids ORDER BY id",
        ),
        (
            "Always true",
            "SELECT id FROM bids WHERE 2 * 3 = 6 ORDER BY id",
        ),
        (
            "Self comparison",
            "SELECT id, amount = amount AS same FROM bids ORDER BY id",
        ),
        (
            "Filter",
            "SELECT id FROM bids WHERE amount = amount ORDER BY id",
        ),
        (
            "Negated",
            "SELECT id FROM bids WHERE NOT (amount = amount) ORDER BY id",
        ),
        (
            "Or not",
            "SELECT id, (amount > 5) OR NOT (amount > 5) AS ok FROM bids ORDER BY id",
        ),
        (
            "Zero",
            "SELECT id, amount * 0 AS price FROM bids ORDER BY id",
        ),
        (
            "Fallback",
            "SELECT id, coalesce(amount, 0) * 0 AS price FROM bids ORDER BY id",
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
