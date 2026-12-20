//! Vectorized aggregate updates. Compare masked and compacted SUM inputs against DataFusion SQL.
//! Run from lab/: cargo run -p m09-aggregation --example scatter
mod common;
use common::{Result, record};
use datafusion::{
    arrow::{
        array::{ArrayRef, BooleanArray, Int64Array, RecordBatch},
        compute::filter,
    },
    datasource::MemTable,
    logical_expr::EmitTo,
    physical_plan::aggregates::{
        AggregateExec, group_values::new_group_values, order::GroupClustering,
    },
    prelude::*,
};
use std::sync::Arc;

#[tokio::main]
async fn main() -> Result<()> {
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    let sql = "SELECT shop, sum(amount) FILTER (WHERE paid) AS receipts, sum(amount) AS booked FROM sales GROUP BY shop ORDER BY shop";
    let yes = Some(true);
    let no = Some(false);
    for (name, flags) in [
        ("Mixed", [yes, no, yes, None, yes, no, yes, no]),
        ("All", [yes; 8]),
        ("None", [no; 8]),
        ("Unknown", [None; 8]),
        ("Cancel", [yes, no, no, yes, no, no, no, no]),
    ] {
        let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
        let input = RecordBatch::try_from_iter_with_nullable([
            (
                "shop",
                Arc::new(Int64Array::from(vec![1, 2, 1, 1, 3, 2, 2, 4])) as ArrayRef,
                false,
            ),
            (
                "amount",
                Arc::new(Int64Array::from(vec![
                    Some(5),
                    Some(30),
                    Some(7),
                    Some(-5),
                    None,
                    Some(20),
                    Some(4),
                    Some(9),
                ])) as ArrayRef,
                true,
            ),
            (
                "paid",
                Arc::new(BooleanArray::from(flags.to_vec())) as ArrayRef,
                true,
            ),
        ])?;
        let batches = vec![input.slice(0, 4), input.slice(4, 4)];
        ctx.register_table(
            "sales",
            Arc::new(MemTable::try_new(input.schema(), vec![batches.clone()])?),
        )?;
        let mut plan = record(&ctx, name, sql).await?;
        while plan.downcast_ref::<AggregateExec>().is_none() {
            plan = plan.children()[0].clone();
        }
        let agg = plan.downcast_ref::<AggregateExec>().unwrap();
        let sum = &agg.aggr_expr()[0];
        let mut masked = sum.create_groups_accumulator()?;
        let mut compact = sum.create_groups_accumulator()?;
        let mut keys = new_group_values(
            Arc::new(input.schema().project(&[0])?),
            &GroupClustering::None,
        )?;
        let mut ids = vec![];
        for (i, b) in batches.iter().enumerate() {
            keys.intern(&[b.column(0).clone()], &mut ids)?;
            let paid = b.column(2).as_any().downcast_ref::<BooleanArray>().unwrap();
            let amount = b.column(1);
            masked.update_batch(std::slice::from_ref(amount), &ids, Some(paid), keys.len())?;
            let selected: Vec<_> = ids
                .iter()
                .zip(paid)
                .filter_map(|(&id, flag)| (flag == Some(true)).then_some(id))
                .collect();
            let values = filter(amount.as_ref(), paid)?;
            println!("Batch {i}: {} groups", keys.len());
            println!("IDs: {ids:?}");
            println!(
                "Paid: {}",
                paid.iter()
                    .map(|v| match v {
                        Some(true) => "T",
                        Some(false) => "F",
                        None => "?",
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            );
            println!("Selected IDs: {selected:?}");
            println!("Selected amounts: {}", show(&values));
            compact.update_batch(&[values], &selected, None, keys.len())?;
        }
        let left = masked.evaluate(EmitTo::All)?;
        let right = compact.evaluate(EmitTo::All)?;
        println!("Masked sums: {}", show(&left));
        println!("Compact sums: {}", show(&right));
        assert_eq!(&left, &right);
        let output = ctx.sql(sql).await?.collect().await?;
        let rows = output.iter().flat_map(|b| {
            b.column(1)
                .as_any()
                .downcast_ref::<Int64Array>()
                .unwrap()
                .iter()
        });
        assert_eq!(
            Int64Array::from_iter(rows),
            *left.as_any().downcast_ref::<Int64Array>().unwrap()
        );
    }
    Ok(())
}

fn show(array: &ArrayRef) -> String {
    let values = array.as_any().downcast_ref::<Int64Array>().unwrap();
    let items = values
        .iter()
        .map(|v| v.map_or("NULL".to_owned(), |n| n.to_string()))
        .collect::<Vec<_>>();
    format!("[{}]", items.join(", "))
}
