//! Article: "Rule ordering and fixpoints". Trace two schedules of the same three rules.
//! Run from lab/: cargo run -p m12-logical-opt --example passes
use std::sync::Arc;

use datafusion::arrow::util::pretty::pretty_format_batches;
use datafusion::error::Result;
use datafusion::optimizer::eliminate_filter::EliminateFilter;
use datafusion::optimizer::propagate_empty_relation::PropagateEmptyRelation;
use datafusion::optimizer::simplify_expressions::SimplifyExpressions;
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
    let forward = Optimizer::with_rules(vec![
        Arc::new(SimplifyExpressions::new()),
        Arc::new(EliminateFilter::new()),
        Arc::new(PropagateEmptyRelation::new()),
    ]);
    let reverse = Optimizer::with_rules(forward.rules.iter().rev().cloned().collect());
    let config = OptimizerContext::new().with_max_passes(8);
    for (label, sql) in [
        (
            "Fold first",
            "SELECT id FROM tickets WHERE 1 = 0 ORDER BY id",
        ),
        (
            "Already false",
            "SELECT id FROM tickets WHERE false ORDER BY id",
        ),
        (
            "Always true",
            "SELECT id FROM tickets WHERE 1 = 1 ORDER BY id",
        ),
        ("Count", "SELECT count(*) AS n FROM tickets WHERE 1 = 0"),
        (
            "Groups",
            "SELECT fee, count(*) AS n FROM tickets WHERE 1 = 0 GROUP BY fee ORDER BY fee",
        ),
        (
            "Stable",
            "SELECT id FROM tickets WHERE fee IS NULL ORDER BY id",
        ),
    ] {
        let df = ctx.sql(sql).await?;
        let before = state.analyzer().execute_and_check(
            df.logical_plan().clone(),
            state.config_options(),
            |_, _| {},
        )?;
        println!("=== {label}\n{sql}\n-- before\n{}", before.display_indent());
        let result = df.clone().collect().await?;
        let table = pretty_format_batches(&result)?.to_string();
        for (name, optimizer) in [("reverse", &reverse), ("forward", &forward)] {
            let mut trace = Vec::new();
            let end = optimizer.optimize(before.clone(), &config, |plan, rule| {
                trace.push((rule.name().to_string(), plan.display_indent().to_string()));
            })?;
            let width = optimizer.rules.len();
            assert_eq!(trace.len() % width, 0);
            println!("-- {name}Log");
            for (index, (rule, plan)) in trace.iter().enumerate() {
                println!("Pass {} / {rule}\n{plan}", index / width + 1);
            }
            let first = if name == "reverse" {
                "after"
            } else {
                "forward"
            };
            println!("-- {first}\n{}", trace[width - 1].1);
            if name == "reverse" {
                if let Some((_, second)) = trace.get(2 * width - 1) {
                    println!("-- second\n{second}");
                }
                println!("-- end\n{}", end.display_indent());
            }
            assert_eq!(before.schema(), end.schema());
            let rewritten = ctx.execute_logical_plan(end).await?.collect().await?;
            assert_eq!(table, pretty_format_batches(&rewritten)?.to_string());
        }
        println!("-- full\n{}", df.into_optimized_plan()?.display_indent());
        let rows: usize = result.iter().map(|b| b.num_rows()).sum();
        println!("-- result\n{rows} row(s)\n{table}");
    }
    Ok(())
}
