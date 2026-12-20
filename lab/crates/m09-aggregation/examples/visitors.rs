//! Approximate distinct counts with HyperLogLog. Compare serialized partials with a one-pass sketch.
//! Run from lab/: cargo run -p m09-aggregation --example visitors
mod common;
use common::{Result, record};
use datafusion::{
    arrow::array::{ArrayRef, BinaryArray, Int64Array, RecordBatch},
    datasource::MemTable,
    physical_plan::{
        aggregates::{AggregateExec, AggregateMode},
        collect_partitioned,
    },
    prelude::*,
};
use std::sync::Arc;

fn batch(ids: impl Iterator<Item = i64>) -> Result<RecordBatch> {
    Ok(RecordBatch::try_from_iter_with_nullable([(
        "visitor",
        Arc::new(Int64Array::from_iter(ids.map(Some).chain([None]))) as ArrayRef,
        true,
    )])?)
}

async fn sketches(ctx: &SessionContext) -> Result<Vec<Vec<u8>>> {
    let mut plan = ctx
        .sql("SELECT approx_distinct(visitor) FROM visits")
        .await?
        .create_physical_plan()
        .await?;
    while !plan
        .downcast_ref::<AggregateExec>()
        .is_some_and(|a| *a.mode() == AggregateMode::Partial)
    {
        plan = plan.children()[0].clone();
    }
    let batches = collect_partitioned(plan, ctx.task_ctx()).await?;
    Ok(batches
        .iter()
        .map(|p| {
            p[0].column(0)
                .as_any()
                .downcast_ref::<BinaryArray>()
                .unwrap()
                .value(0)
                .to_vec()
        })
        .collect())
}

#[tokio::main]
async fn main() -> Result<()> {
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    for (name, n, offset) in [
        ("One", 1, 0),
        ("Small", 256, 128),
        ("Replay", 50000, 0),
        ("Overlap", 50000, 25000),
        ("Disjoint", 50000, 50000),
    ] {
        let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(2));
        let parts = vec![vec![batch(0..n)?], vec![batch(offset..offset + n)?]];
        ctx.register_table(
            "visits",
            Arc::new(MemTable::try_new(parts[0][0].schema(), parts)?),
        )?;
        record(&ctx,name,"SELECT count(DISTINCT visitor) AS exact_n, approx_distinct(visitor) AS estimate FROM visits").await?;
        let halves = sketches(&ctx).await?;
        let all = batch((0..n).chain(offset..offset + n))?;
        ctx.deregister_table("visits")?;
        ctx.register_table(
            "visits",
            Arc::new(MemTable::try_new(all.schema(), vec![vec![all], vec![]])?),
        )?;
        let once = sketches(&ctx).await?;
        let merged: Vec<_> = halves[0]
            .iter()
            .zip(&halves[1])
            .map(|(x, y)| *x.max(y))
            .collect();
        assert_eq!(merged, once[0]);
        println!(
            "A: 0..{n}\nB: {offset}..{}\nOne NULL added per input partition\nBytes per sketch: {}",
            offset + n,
            merged.len()
        );
        for (label, values) in [("A", &halves[0]), ("B", &halves[1]), ("Union", &merged)] {
            println!(
                "{label}: {} occupied, max rank {}",
                values.iter().filter(|&&x| x > 0).count(),
                values.iter().max().unwrap()
            );
        }
        println!("Register | A | B | Union");
        for (i, &v) in merged.iter().enumerate().filter(|(_, v)| **v != 0).take(6) {
            println!("{i:8} | {} | {} | {v}", halves[0][i], halves[1][i]);
        }
        println!("Every register matches one pass: {}", merged == once[0]);
    }
    Ok(())
}
