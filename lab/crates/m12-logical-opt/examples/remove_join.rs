//! Article: "Join elimination". Isolate EliminateJoin and compare the full optimizer.
//! Run from lab/: cargo run -p m12-logical-opt --example remove_join
use std::sync::Arc;

use datafusion::arrow::util::pretty::pretty_format_batches;
use datafusion::error::Result;
use datafusion::optimizer::eliminate_join::EliminateJoin;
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
    let optimizer = Optimizer::with_rules(vec![Arc::new(EliminateJoin::new())]);
    let config = OptimizerContext::new().with_max_passes(1);
    for (label, sql) in [
        ("Buyers", "SELECT id FROM buyers ORDER BY id"),
        (
            "Left join",
            "SELECT id FROM buyers LEFT JOIN sales ON id = buyer ORDER BY id",
        ),
        (
            "Grouped sales",
            "SELECT id FROM buyers LEFT JOIN (SELECT buyer FROM sales GROUP BY buyer) s ON id = buyer ORDER BY id",
        ),
        (
            "Distinct",
            "SELECT DISTINCT id FROM buyers LEFT JOIN sales ON id = buyer ORDER BY id",
        ),
        (
            "Limit first",
            "SELECT DISTINCT id FROM (SELECT id FROM buyers LEFT JOIN sales ON id = buyer ORDER BY id LIMIT 2) t ORDER BY id",
        ),
        (
            "Count",
            "SELECT count(*) AS n FROM buyers LEFT JOIN sales ON id = buyer",
        ),
        (
            "Minimum",
            "SELECT min(id) AS first_id FROM buyers LEFT JOIN sales ON id = buyer",
        ),
        (
            "Inner",
            "SELECT DISTINCT id FROM buyers JOIN sales ON id = buyer ORDER BY id",
        ),
        (
            "Foreign key",
            "SELECT sid FROM sales JOIN buyers ON buyer = id ORDER BY sid",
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
