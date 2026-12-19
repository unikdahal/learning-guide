//! Article: "Pushing down limits and top-K". Isolate PushDownLimit and compare the full optimizer.
//! Run from lab/: cargo run -p m12-logical-opt --example topk
use std::sync::Arc;

use datafusion::arrow::util::pretty::pretty_format_batches;
use datafusion::error::Result;
use datafusion::optimizer::push_down_limit::PushDownLimit;
use datafusion::optimizer::{Optimizer, OptimizerContext};
use datafusion::prelude::*;

#[tokio::main]
async fn main() -> Result<()> {
    let ctx = SessionContext::new();
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    for setup in [
        "CREATE TABLE buyers (id INT, active INT) AS VALUES (1,1),(2,0),(3,1),(4,1)",
        "CREATE TABLE sales (sid INT, buyer INT, fee INT) AS VALUES (10,1,7),(11,1,7),(12,2,2),(13,3,NULL),(14,NULL,9)",
    ] {
        println!("{setup}");
        ctx.sql(setup).await?;
    }
    let state = ctx.state();
    let optimizer = Optimizer::with_rules(vec![Arc::new(PushDownLimit::new())]);
    let config = OptimizerContext::new().with_max_passes(1);
    for (label, sql) in [
        (
            "First page",
            "SELECT sid, fee FROM sales ORDER BY fee DESC NULLS LAST, sid LIMIT 2",
        ),
        (
            "Next page",
            "SELECT sid, fee FROM sales ORDER BY fee DESC NULLS LAST, sid LIMIT 2 OFFSET 2",
        ),
        (
            "Filter first",
            "SELECT sid, fee FROM sales WHERE buyer IS NOT NULL ORDER BY fee DESC NULLS LAST, sid LIMIT 2",
        ),
        (
            "Limit first",
            "SELECT sid, fee FROM (SELECT sid, fee, buyer FROM sales ORDER BY fee DESC NULLS LAST, sid LIMIT 2) t WHERE buyer IS NOT NULL ORDER BY fee DESC NULLS LAST, sid",
        ),
        (
            "Two sources",
            "SELECT sid, fee FROM sales WHERE sid < 12 UNION ALL SELECT sid, fee FROM sales WHERE sid >= 12 ORDER BY fee DESC NULLS LAST, sid LIMIT 2 OFFSET 2",
        ),
        (
            "Left join",
            "SELECT id FROM buyers LEFT JOIN sales ON id = buyer ORDER BY id DESC LIMIT 2",
        ),
        (
            "Inner join",
            "SELECT id FROM buyers JOIN sales ON id = buyer ORDER BY id DESC LIMIT 2",
        ),
        (
            "Copies",
            "SELECT id FROM buyers LEFT JOIN sales ON id = buyer ORDER BY id LIMIT 2",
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
