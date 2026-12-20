//! Sort-based aggregation. Compare full, partial, unknown and invalid ordering metadata.
//! Run from lab/: cargo run -p m09-aggregation --example runs
mod common;
use common::{Result, record};
use datafusion::{
    arrow::array::{ArrayRef, Int64Array, RecordBatch},
    datasource::MemTable,
    physical_plan::{aggregates::AggregateExec, collect, execution_plan::reset_plan_states},
    prelude::*,
};
use std::sync::Arc;

fn batch(rows: &[(i64, i64, Option<i64>)]) -> Result<RecordBatch> {
    Ok(RecordBatch::try_from_iter_with_nullable([
        (
            "shop",
            Arc::new(Int64Array::from_iter_values(rows.iter().map(|r| r.0))) as ArrayRef,
            false,
        ),
        (
            "day",
            Arc::new(Int64Array::from_iter_values(rows.iter().map(|r| r.1))) as ArrayRef,
            false,
        ),
        (
            "amount",
            Arc::new(Int64Array::from_iter(rows.iter().map(|r| r.2))) as ArrayRef,
            true,
        ),
    ])?)
}

#[tokio::main]
async fn main() -> Result<()> {
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    let sql = "SELECT shop, day, count(*) AS n, sum(amount) AS total FROM sales GROUP BY shop, day ORDER BY shop, day";
    let sorted = [
        (1, 1, Some(4)),
        (1, 1, None),
        (1, 2, Some(6)),
        (1, 2, Some(3)),
        (2, 1, Some(8)),
        (2, 1, Some(-2)),
        (2, 2, None),
        (3, 1, Some(7)),
    ];
    let mut mixed = sorted;
    mixed.swap(1, 2);
    for (name, rows, order) in [
        ("Unknown", sorted, 0),
        ("Full", sorted, 2),
        ("Prefix", mixed, 1),
        ("Control", mixed, 0),
        ("Invalid", mixed, 2),
    ] {
        let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
        let batches = rows.chunks(3).map(batch).collect::<Result<Vec<_>>>()?;
        let mut table = MemTable::try_new(batches[0].schema(), vec![batches])?;
        let columns = ["shop", "day"];
        if order > 0 {
            let sort = columns[..order]
                .iter()
                .map(|c| col(*c).sort(true, false))
                .collect();
            // Invalid deliberately violates the provider contract for a negative control.
            table = table.with_sort_order(vec![sort]);
        }
        ctx.register_table("sales", Arc::new(table))?;
        let mut plan = record(&ctx, name, sql).await?;
        while plan.downcast_ref::<AggregateExec>().is_none() {
            plan = plan.children()[0].clone();
        }
        let agg = plan.downcast_ref::<AggregateExec>().unwrap();
        println!("Declared: {:?}", &columns[..order]);
        println!("Clustering: {:?}", agg.group_clustering_mode());
        for (i, chunk) in rows.chunks(3).enumerate() {
            let values = chunk
                .iter()
                .map(|(s, d, v)| {
                    format!(
                        "({s},{d},{})",
                        v.map_or("NULL".to_string(), |n| n.to_string())
                    )
                })
                .collect::<Vec<_>>();
            println!("Input {i}: {}", values.join(" "));
        }
        let output = collect(reset_plan_states(plan)?, ctx.task_ctx()).await?;
        for (i, b) in output.iter().enumerate() {
            let keys = (0..b.num_rows())
                .map(|j| {
                    let key = |k| {
                        b.column(k)
                            .as_any()
                            .downcast_ref::<Int64Array>()
                            .unwrap()
                            .value(j)
                    };
                    format!("({},{})", key(0), key(1))
                })
                .collect::<Vec<_>>();
            println!("Output {i}: {}", keys.join(" "));
        }
    }
    Ok(())
}
