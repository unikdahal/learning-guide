//! Article: "CTEs: inline or materialize". Isolate PushDownFilter and compare the full optimizer.
//! Run from lab/: cargo run -p m12-logical-opt --example reuse
use std::sync::Arc;

use datafusion::arrow::util::pretty::pretty_format_batches;
use datafusion::error::Result;
use datafusion::optimizer::push_down_filter::PushDownFilter;
use datafusion::optimizer::{Optimizer, OptimizerContext};
use datafusion::prelude::*;

#[tokio::main]
async fn main() -> Result<()> {
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    let generic = SessionContext::new();
    let probe = "WITH s AS MATERIALIZED (SELECT 1) SELECT * FROM s";
    if let Err(error) = generic.sql(probe).await {
        println!("Generic: {probe}\n{error}");
    }
    let settings = SessionConfig::new().set_str("datafusion.sql_parser.dialect", "PostgreSQL");
    let ctx = SessionContext::new_with_config(settings);
    let setup = "CREATE TABLE sales (id INT, fee INT) AS VALUES (1,7),(2,7),(3,NULL),(4,2),(5,12)";
    println!("{setup}");
    ctx.sql(setup).await?;
    let state = ctx.state();
    let optimizer = Optimizer::with_rules(vec![Arc::new(PushDownFilter::new())]);
    let config = OptimizerContext::new().with_max_passes(1);
    for (label, sql) in [
        (
            "Once",
            "WITH s AS (SELECT id, fee FROM sales) SELECT id FROM s WHERE fee = 7 ORDER BY id",
        ),
        (
            "Twice",
            "WITH s AS (SELECT id, fee FROM sales) SELECT id FROM s WHERE fee = 7 UNION ALL SELECT id FROM s WHERE fee > 10 ORDER BY id",
        ),
        (
            "Shared",
            "WITH s AS MATERIALIZED (SELECT id, fee FROM sales) SELECT id FROM s WHERE fee = 7 UNION ALL SELECT id FROM s WHERE fee > 10 ORDER BY id",
        ),
        (
            "Inline",
            "WITH s AS NOT MATERIALIZED (SELECT id, fee FROM sales) SELECT id FROM s WHERE fee = 7 UNION ALL SELECT id FROM s WHERE fee > 10 ORDER BY id",
        ),
        (
            "Overlap",
            "WITH s AS MATERIALIZED (SELECT id, fee FROM sales) SELECT id FROM s WHERE fee = 7 UNION ALL SELECT id FROM s WHERE fee >= 7 ORDER BY id",
        ),
        (
            "Unfiltered",
            "WITH s AS MATERIALIZED (SELECT id, fee FROM sales) SELECT id FROM s WHERE fee = 7 UNION ALL SELECT id FROM s ORDER BY id",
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
