//! Partial and final aggregation. Count and inspect real partial states by input partition.
//! Run from lab/: cargo run -p m09-aggregation --example phases
mod common;
use common::{Result, record};
use datafusion::{
    arrow::{
        array::{ArrayRef, Int64Array, RecordBatch},
        util::display::array_value_to_string,
    },
    datasource::MemTable,
    physical_plan::{
        aggregates::AggregateExec, collect_partitioned, execution_plan::reset_plan_states,
    },
    prelude::*,
};
use std::sync::Arc;

#[tokio::main]
async fn main() -> Result<()> {
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    let amounts = [
        Some(2),
        Some(8),
        Some(20),
        Some(3),
        None,
        Some(9),
        None,
        None,
        None,
        Some(-1),
        Some(1),
        Some(0),
    ];
    let sql = "SELECT shop, avg(amount) AS mean FROM sales GROUP BY shop ORDER BY shop";
    for (name, partitions, routing) in [
        ("Local", 4, [0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3]),
        ("Split", 4, [0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 0]),
        ("Spread", 3, [0, 1, 2, 0, 1, 2, 0, 1, 2, 0, 1, 2]),
        ("Fewer", 2, [0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1]),
        ("Single", 1, [0; 12]),
    ] {
        let mut parts = vec![];
        for p in 0..partitions {
            let indices = (0..amounts.len()).filter(|&i| routing[i] == p);
            let keys = Int64Array::from_iter_values(indices.clone().map(|i| (i / 3 + 1) as i64));
            let values = Int64Array::from_iter(indices.map(|i| amounts[i]));
            parts.push(vec![RecordBatch::try_from_iter_with_nullable([
                ("shop", Arc::new(keys) as ArrayRef, false),
                ("amount", Arc::new(values) as ArrayRef, true),
            ])?]);
        }
        let ctx = SessionContext::new_with_config(
            SessionConfig::new().with_target_partitions(partitions),
        );
        ctx.register_table(
            "sales",
            Arc::new(MemTable::try_new(parts[0][0].schema(), parts)?),
        )?;
        let mut plan = record(&ctx, name, sql).await?;
        println!("Input rows: {}", amounts.len());
        println!("Source partitions: {partitions}");
        loop {
            if let Some(agg) = plan.downcast_ref::<AggregateExec>() {
                let mode = agg.mode();
                let output =
                    collect_partitioned(reset_plan_states(plan.clone())?, ctx.task_ctx()).await?;
                let n: usize = output.iter().flatten().map(RecordBatch::num_rows).sum();
                println!("{mode:?} rows: {n}");
                let labels = plan
                    .schema()
                    .fields()
                    .iter()
                    .map(|f| f.name().clone())
                    .collect::<Vec<_>>();
                println!("{}", labels.join(" | "));
                for (p, batches) in output.iter().enumerate() {
                    let mut lines = vec![];
                    for batch in batches {
                        for r in 0..batch.num_rows() {
                            let mut values = vec![];
                            for column in batch.columns() {
                                let v = array_value_to_string(column, r)?;
                                values.push(if v.is_empty() { "NULL".to_owned() } else { v });
                            }
                            lines.push(values.join(" | "));
                        }
                    }
                    lines.sort();
                    for line in lines {
                        println!("P{p}: {line}");
                    }
                }
            }
            let Some(next) = plan.children().into_iter().next().cloned() else {
                break;
            };
            plan = next;
        }
    }
    Ok(())
}
