//! Decomposable and holistic aggregates. Inspect actual partial batches before the final merge.
//! Run from lab/: cargo run -p m09-aggregation --example states
mod common;
use common::{Result, record};
use datafusion::{
    arrow::array::{ArrayRef, Int64Array, RecordBatch},
    datasource::MemTable,
    physical_plan::{ExecutionPlan, collect_partitioned},
    prelude::*,
};
use std::sync::Arc;

fn partial(plan: &Arc<dyn ExecutionPlan>) -> Option<Arc<dyn ExecutionPlan>> {
    use datafusion::physical_plan::aggregates::{AggregateExec, AggregateMode};
    if let Some(agg) = plan.downcast_ref::<AggregateExec>()
        && agg.mode() == &AggregateMode::Partial
    {
        return Some(plan.clone());
    }
    plan.children().into_iter().find_map(partial)
}

#[tokio::main]
async fn main() -> Result<()> {
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    let sql = "SELECT count(x) AS n, sum(x) AS total, avg(x) AS mean, median(x) AS mid FROM sales";
    let batch = |values: Vec<Option<i64>>| {
        RecordBatch::try_from_iter_with_nullable([(
            "x",
            Arc::new(Int64Array::from(values)) as ArrayRef,
            true,
        )])
    };
    for (name, a, b) in [
        (
            "Uneven",
            vec![Some(2), None],
            vec![Some(8), Some(8), Some(20)],
        ),
        (
            "Separated",
            vec![Some(1), Some(2), Some(3)],
            vec![Some(10), Some(11), Some(12)],
        ),
        (
            "Crossed",
            vec![Some(1), Some(2), Some(90)],
            vec![Some(10), Some(11), Some(12)],
        ),
        ("Missing", vec![None, None], vec![Some(0), Some(4)]),
        ("All null", vec![None], vec![None, None]),
    ] {
        let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(2));
        // Keep the schema nullable in every partition.
        let parts = vec![vec![batch(a.clone())?], vec![batch(b.clone())?]];
        let table = MemTable::try_new(parts[0][0].schema(), parts)?;
        ctx.register_table("sales", Arc::new(table))?;
        let plan = record(&ctx, name, sql).await?;
        let stage = partial(&plan).expect("expected partial aggregation");
        let batches = collect_partitioned(stage, ctx.task_ctx()).await?;
        for (i, rows) in batches.iter().enumerate() {
            println!(
                "Partition {i}: {}",
                [&a, &b][i]
                    .iter()
                    .map(|v| v.map_or_else(|| "NULL".to_string(), |n| n.to_string()))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            for row in rows {
                for (field, column) in row.schema().fields().iter().zip(row.columns()) {
                    let value = datafusion::arrow::util::display::array_value_to_string(column, 0)?;
                    println!(
                        "{} = {}",
                        field.name(),
                        if value.is_empty() { "NULL" } else { &value }
                    );
                }
            }
        }
    }
    Ok(())
}
