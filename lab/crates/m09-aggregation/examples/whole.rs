//! Ungrouped aggregation. Follow partial rows through filters, including an empty partition.
//! Run from lab/: cargo run -p m09-aggregation --example whole
mod common;
use common::{Result, record};
use datafusion::{
    arrow::array::{ArrayRef, Int64Array, RecordBatch},
    datasource::MemTable,
    physical_plan::{ExecutionPlan, collect_partitioned, execution_plan::reset_plan_states},
    prelude::*,
};
use std::sync::Arc;

fn stages(mut node: &Arc<dyn ExecutionPlan>) -> Vec<Arc<dyn ExecutionPlan>> {
    let mut path = vec![node.clone()];
    while let Some(input) = node.children().first() {
        node = input;
        path.push(node.clone());
    }
    path.reverse();
    path
}

#[tokio::main]
async fn main() -> Result<()> {
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    let batch = |values: Vec<Option<i64>>| {
        RecordBatch::try_from_iter_with_nullable([(
            "amount",
            Arc::new(Int64Array::from(values)) as ArrayRef,
            true,
        )])
    };
    let parts = vec![
        vec![batch(vec![Some(7), None])?, batch(vec![Some(-7)])?],
        vec![batch(vec![Some(4), Some(4)])?],
        vec![],
    ];
    let sql =
        "SELECT count(*) AS rows_in, count(amount) AS priced, sum(amount) AS total FROM sales";
    for (name, query) in [
        ("Serial", sql.to_owned()),
        ("Parallel", sql.to_owned()),
        ("Nulls", format!("{sql} WHERE amount IS NULL")),
        ("Empty", format!("{sql} WHERE amount > 99")),
        ("Filtered", "SELECT count(*) AS rows_in, count(amount) FILTER (WHERE amount > 99) AS priced, sum(amount) FILTER (WHERE amount > 99) AS total FROM sales".into()),
        ("Having", format!("{sql} WHERE amount > 99 HAVING count(*) > 0")),
        ("Grouped", format!("{sql} WHERE amount > 99 GROUP BY amount")),
    ] {
        let inputs = if name == "Serial" {
            vec![parts.iter().flatten().cloned().collect()]
        } else {
            parts.clone()
        };
        let config = SessionConfig::new().with_target_partitions(inputs.len());
        let ctx = SessionContext::new_with_config(config);
        ctx.register_table("sales", Arc::new(MemTable::try_new(inputs[0][0].schema(), inputs)?))?;
        let root = record(&ctx, name, &query).await?;
        for node in stages(&root) {
            let parts = collect_partitioned(reset_plan_states(node.clone())?, ctx.task_ctx()).await?;
            let sizes = parts.iter().map(|part| part.iter().map(RecordBatch::num_rows).collect::<Vec<_>>()).collect::<Vec<_>>();
            let rows: usize = sizes.iter().flatten().sum();
            let unit = if rows == 1 { "row" } else { "rows" };
            println!("{}: {rows} {unit} {sizes:?}", node.name());
        }
    }
    Ok(())
}
