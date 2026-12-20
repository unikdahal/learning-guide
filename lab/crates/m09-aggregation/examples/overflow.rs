//! Spilling aggregation. Measure spill counters with separated and adjacent duplicate keys.
//! Run from lab/: cargo run -p m09-aggregation --example overflow
mod common;
use common::{Result, record};
use datafusion::{
    arrow::array::{ArrayRef, Int64Array, RecordBatch},
    datasource::MemTable,
    execution::runtime_env::RuntimeEnvBuilder,
    physical_plan::aggregates::AggregateExec,
    prelude::*,
};
use std::sync::Arc;

#[tokio::main]
async fn main() -> Result<()> {
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    let sql = "SELECT count(*) AS accounts, min(net) AS low, max(net) AS high, sum(net) AS total FROM (SELECT account, sum(delta) AS net FROM ledger GROUP BY account) AS balances";
    let accounts = 262144;
    for (name, limit, paired) in [
        ("Roomy", 64, false),
        ("Split", 8, false),
        ("Pairs", 8, true),
        ("Tight", 4, false),
    ] {
        let runtime = RuntimeEnvBuilder::new()
            .with_memory_limit(limit * 1024 * 1024, 1.0)
            .build_arc()?;
        let config = SessionConfig::new()
            .with_target_partitions(1)
            .with_batch_size(1024);
        let ctx = SessionContext::new_with_config_rt(config, runtime);
        let mut batches = vec![];
        for start in (0..2 * accounts).step_by(1024) {
            let rows = (start..start + 1024).map(|i| {
                if paired {
                    (i / 2, i % 2)
                } else {
                    (i % accounts, i / accounts)
                }
            });
            let keys = Int64Array::from_iter_values(rows.clone().map(|(k, _)| k));
            let amounts =
                Int64Array::from_iter_values(rows.map(|(_, pass)| if pass == 0 { 10 } else { -7 }));
            batches.push(RecordBatch::try_from_iter_with_nullable([
                ("account", Arc::new(keys) as ArrayRef, false),
                ("delta", Arc::new(amounts) as ArrayRef, false),
            ])?);
        }
        ctx.register_table(
            "ledger",
            Arc::new(MemTable::try_new(batches[0].schema(), vec![batches])?),
        )?;
        let mut plan = record(&ctx, name, sql).await?;
        while !plan
            .downcast_ref::<AggregateExec>()
            .is_some_and(|a| !a.group_expr().is_empty())
        {
            plan = plan.children()[0].clone();
        }
        let m = plan.metrics().unwrap();
        println!(
            "Pool: {limit} MiB\nAdjacent pairs: {paired}\nInput rows: {}\nOutput rows: {}\nSpills: {}\nSpilled rows: {}\nSpilled bytes: {}",
            2 * accounts,
            m.output_rows().unwrap(),
            m.spill_count().unwrap(),
            m.spilled_rows().unwrap(),
            m.spilled_bytes().unwrap()
        );
    }
    Ok(())
}
