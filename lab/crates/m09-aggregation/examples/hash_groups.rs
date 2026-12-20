//! Hash aggregation. Replay real GroupValues IDs and check per-group counters against SQL.
//! Run from lab/: cargo run -p m09-aggregation --example hash_groups
mod common;
use common::{Result, record};
use datafusion::{
    arrow::array::{ArrayRef, Int64Array, RecordBatch},
    datasource::MemTable,
    physical_plan::aggregates::{group_values::new_group_values, order::GroupClustering},
    prelude::*,
};
use std::{collections::BTreeMap, sync::Arc};

type Row = (Option<i64>, Option<i64>);
#[derive(Clone, Debug, Default, PartialEq)]
struct State {
    rows: i64,
    sum: Option<i64>,
}

fn batch(rows: &[Row]) -> Result<RecordBatch> {
    let column = |values: Vec<Option<i64>>| Arc::new(Int64Array::from(values)) as ArrayRef;
    Ok(RecordBatch::try_from_iter_with_nullable([
        ("shop", column(rows.iter().map(|x| x.0).collect()), true),
        ("amount", column(rows.iter().map(|x| x.1).collect()), true),
    ])?)
}

#[tokio::main]
async fn main() -> Result<()> {
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    let first = [
        (Some(9), Some(6)),
        (None, Some(5)),
        (Some(9), Some(-6)),
        (Some(2), None),
    ];
    let next = [
        (Some(2), Some(3)),
        (Some(9), Some(6)),
        (None, None),
        (Some(7), None),
    ];
    for (name, batches, filter, predicate) in [
        ("Original", [first, next], "", ""),
        ("Reversed", [next, first], "", ""),
        ("Positive", [first, next], " FILTER (WHERE amount > 0)", ""),
        ("Where", [first, next], "", " WHERE amount > 0"),
    ] {
        let sql = format!(
            "SELECT shop, count(*) AS n, sum(amount){filter} AS total FROM sales{predicate} GROUP BY shop ORDER BY shop NULLS LAST"
        );
        let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
        let input = vec![batch(&batches[0])?, batch(&batches[1])?];
        let schema = input[0].schema();
        let mut keys = new_group_values(Arc::new(schema.project(&[0])?), &GroupClustering::None)?;
        ctx.register_table("sales", Arc::new(MemTable::try_new(schema, vec![input])?))?;
        record(&ctx, name, &sql).await?;
        let mut states = Vec::<State>::new();
        let mut ids = vec![];
        let mut by_key = BTreeMap::new();
        for (i, rows) in batches.iter().enumerate() {
            let live: Vec<_> = rows
                .iter()
                .copied()
                .filter(|(_, v)| predicate.is_empty() || v.is_some_and(|v| v > 0))
                .collect();
            let data = batch(&live)?;
            keys.intern(&[data.column(0).clone()], &mut ids)?;
            states.resize(keys.len(), State::default());
            println!("Batch {i}");
            println!(
                "Keys: {}",
                live.iter().map(|r| show(r.0)).collect::<Vec<_>>().join(" ")
            );
            println!(
                "Amounts: {}",
                live.iter().map(|r| show(r.1)).collect::<Vec<_>>().join(" ")
            );
            println!("Group IDs: {ids:?}");
            for (&id, &(key, value)) in ids.iter().zip(&live) {
                by_key.insert(key, id);
                let state = &mut states[id];
                state.rows += 1;
                if let Some(v) = value
                    && (filter.is_empty() || v > 0)
                {
                    *state.sum.get_or_insert(0) += v;
                }
            }
            println!(
                "Counts: {:?}",
                states.iter().map(|s| s.rows).collect::<Vec<_>>()
            );
            println!(
                "Sums: {}",
                states
                    .iter()
                    .map(|s| show(s.sum))
                    .collect::<Vec<_>>()
                    .join(" ")
            );
        }
        let mut checked = BTreeMap::new();
        for output in ctx.sql(&sql).await?.collect().await? {
            let col = |i| {
                output
                    .column(i)
                    .as_any()
                    .downcast_ref::<Int64Array>()
                    .unwrap()
                    .iter()
            };
            for ((shop, n), sum) in col(0).zip(col(1)).zip(col(2)) {
                assert!(
                    checked
                        .insert(
                            shop,
                            State {
                                rows: n.unwrap(),
                                sum
                            }
                        )
                        .is_none()
                );
            }
        }
        assert_eq!(
            checked,
            by_key
                .into_iter()
                .map(|(k, id)| (k, states[id].clone()))
                .collect()
        );
    }
    Ok(())
}

fn show(value: Option<i64>) -> String {
    value.map_or_else(|| "NULL".to_string(), |n| n.to_string())
}
