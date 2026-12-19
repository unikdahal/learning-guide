//! Article: "Projection pruning". Isolate OptimizeProjections and compare the full optimizer.
//! Run from lab/: cargo run -p m12-logical-opt --example columns
use std::sync::Arc;

use datafusion::arrow::util::pretty::pretty_format_batches;
use datafusion::error::Result;
use datafusion::optimizer::optimize_projections::OptimizeProjections;
use datafusion::optimizer::{Optimizer, OptimizerContext};
use datafusion::prelude::*;

#[tokio::main]
async fn main() -> Result<()> {
    let ctx = SessionContext::new();
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    let setup = "CREATE TABLE visits (shop INT, visitor INT, spend INT, channel INT, memo VARCHAR) AS VALUES (1,10,4,2,'a'),(1,10,4,2,'b'),(1,11,NULL,1,'c'),(2,10,8,1,'d'),(2,10,8,1,'d')";
    println!("{setup}");
    ctx.sql(setup).await?;
    for batch in ctx.sql("SELECT * FROM visits").await?.collect().await? {
        let empty = batch.project(&[])?;
        println!(
            "Projected batch: {} columns, {} rows",
            empty.num_columns(),
            empty.num_rows()
        );
        assert_eq!(batch.num_rows(), empty.num_rows());
    }
    let state = ctx.state();
    let optimizer = Optimizer::with_rules(vec![Arc::new(OptimizeProjections::new())]);
    let config = OptimizerContext::new().with_max_passes(1);
    for (label, sql) in [
        ("All rows", "SELECT count(*) AS n FROM visits"),
        ("Known spend", "SELECT count(spend) AS n FROM visits"),
        (
            "Filter",
            "SELECT shop FROM visits WHERE spend > 5 ORDER BY shop",
        ),
        (
            "Hidden sort",
            "SELECT shop FROM visits ORDER BY channel, shop",
        ),
        (
            "Unused sum",
            "SELECT shop FROM (SELECT shop, sum(spend) AS total FROM visits GROUP BY shop) t ORDER BY shop",
        ),
        (
            "Distinct pairs",
            "SELECT shop FROM (SELECT DISTINCT shop, visitor FROM visits) t ORDER BY shop",
        ),
        (
            "Distinct shops",
            "SELECT DISTINCT shop FROM visits ORDER BY shop",
        ),
        (
            "Distinct rows",
            "SELECT shop FROM (SELECT DISTINCT * FROM visits) t ORDER BY shop",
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
