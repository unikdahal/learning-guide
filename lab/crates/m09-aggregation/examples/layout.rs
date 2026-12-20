//! Designing the aggregation hash table. Sample DataFusion group and SUM storage separately.
//! Run from lab/: cargo run -p m09-aggregation --example layout
mod common;
use common::{Result, record};
use datafusion::{
    arrow::array::{ArrayRef, Int64Array, RecordBatch, StringArray},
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
    let sql = "SELECT count(*) AS groups_seen, sum(net) AS total FROM (SELECT account, sum(amount) AS net FROM sales GROUP BY account) AS daily";
    for (name, width, distinct) in [
        ("Integer", 0, 512),
        ("Short", 8, 512),
        ("Long", 128, 512),
        ("Repeat", 128, 8),
        ("Capped", 128, 8),
    ] {
        let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
        let ids = (0..1024).map(|i| i % distinct);
        let key: ArrayRef = if width == 0 {
            Arc::new(Int64Array::from_iter_values(ids))
        } else {
            Arc::new(StringArray::from_iter_values(
                ids.map(|i| format!("{i:0width$}")),
            ))
        };
        let amount = Arc::new(Int64Array::from_iter(
            (0..1024).map(|i| if i % 13 == 0 { None } else { Some(i % 5 - 1) }),
        )) as ArrayRef;
        let data = RecordBatch::try_from_iter_with_nullable([
            ("account", key.clone(), false),
            ("amount", amount.clone(), true),
        ])?;
        ctx.register_table(
            "sales",
            Arc::new(MemTable::try_new(data.schema(), vec![vec![data.clone()]])?),
        )?;
        let mut plan = record(&ctx, name, sql).await?;
        while !plan
            .downcast_ref::<AggregateExec>()
            .is_some_and(|a| !a.group_expr().is_empty())
        {
            plan = plan.children()[0].clone();
        }
        let agg = plan.downcast_ref::<AggregateExec>().unwrap();
        let mut sum = agg.aggr_expr()[0].create_groups_accumulator()?;
        let mut keys = new_group_values(
            Arc::new(data.schema().project(&[0])?),
            &GroupClustering::None,
        )?;
        let mut indices = vec![];
        let mut start = 0usize;
        println!("Key type: {:?}", key.data_type());
        if width > 0 {
            println!("Bytes per label: {width}");
        }
        println!("Rows | Groups | Key bytes | SUM bytes");
        for end in [0, 8, 128, 129, 224, 225, 256, 257, 512, 1024] {
            if end > 0 {
                let limit = if name == "Capped" { 8 } else { 1024 };
                while start < end {
                    let count = (end - start).min(limit);
                    keys.intern(&[key.slice(start, count)], &mut indices)?;
                    sum.update_batch(&[amount.slice(start, count)], &indices, None, keys.len())?;
                    start += count;
                }
            }
            println!(
                "{end:4} | {:6} | {:9} | {:9}",
                keys.len(),
                keys.size(),
                sum.size()
            );
        }
        let totals = sum.evaluate(EmitTo::All)?;
        let sums = totals.as_any().downcast_ref::<Int64Array>().unwrap();
        let mut expected = vec![None; distinct as usize];
        for (i, v) in amount
            .as_any()
            .downcast_ref::<Int64Array>()
            .unwrap()
            .iter()
            .enumerate()
        {
            if let Some(x) = v {
                *expected[i % distinct as usize].get_or_insert(0i64) += x;
            }
        }
        assert_eq!(sums, &Int64Array::from(expected));
    }
    Ok(())
}
