//! Article: "Inferring filters and transitive predicates". Run ExtractEquijoinPredicate followed by PushDownFilter and compare the full optimizer.
//! Run from lab/: cargo run -p m12-logical-opt --example infer
use std::sync::Arc;

use datafusion::arrow::util::pretty::pretty_format_batches;
use datafusion::error::Result;
use datafusion::optimizer::extract_equijoin_predicate::ExtractEquijoinPredicate;
use datafusion::optimizer::push_down_filter::PushDownFilter;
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
    let optimizer = Optimizer::with_rules(vec![
        Arc::new(ExtractEquijoinPredicate::new()),
        Arc::new(PushDownFilter::new()),
    ]);
    let config = OptimizerContext::new().with_max_passes(1);
    for (label, sql) in [
        (
            "Equality",
            "SELECT id, sid FROM buyers JOIN sales ON id = buyer WHERE id = 1 ORDER BY id, sid",
        ),
        (
            "Range",
            "SELECT id, sid FROM buyers JOIN sales ON id = buyer WHERE id > 2 ORDER BY id, sid",
        ),
        (
            "Other column",
            "SELECT id, sid FROM buyers JOIN sales ON id = buyer WHERE active = 1 ORDER BY id, sid",
        ),
        (
            "Left WHERE",
            "SELECT id, sid FROM buyers LEFT JOIN sales ON id = buyer WHERE id > 2 ORDER BY id, sid",
        ),
        (
            "Left ON",
            "SELECT id, sid FROM buyers LEFT JOIN sales ON id = buyer AND id > 2 ORDER BY id, sid",
        ),
        (
            "No match",
            "SELECT id, sid FROM buyers LEFT JOIN sales ON id = buyer WHERE buyer IS NULL ORDER BY id, sid",
        ),
        (
            "Chain",
            "SELECT b.id, sid, c.id AS other FROM buyers b JOIN sales ON b.id = buyer JOIN buyers c ON buyer = c.id WHERE c.id = 1 ORDER BY b.id, sid",
        ),
        (
            "Conflict",
            "SELECT id, sid FROM buyers JOIN sales ON id = buyer WHERE id = 1 AND buyer = 2 ORDER BY id, sid",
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
