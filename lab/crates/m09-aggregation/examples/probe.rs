//! Skipping partial aggregation adaptively. Observe a batch boundary and a late change of mind.
//! Run from lab/: cargo run -p m09-aggregation --example probe
mod common;
use common::{Result, record};
use datafusion::{
    arrow::array::{ArrayRef, Int64Array, RecordBatch},
    datasource::MemTable,
    physical_plan::aggregates::{AggregateExec, AggregateMode},
    prelude::*,
};
use std::sync::Arc;

#[tokio::main]
async fn main() -> Result<()> {
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    for (name, widths, threshold) in [
        ("Burst", [10, 1, 1, 1], 10),
        ("Quiet", [1, 1, 1, 10], 10),
        ("Boundary", [8, 1, 1, 1], 10),
        ("Late", [8, 10, 1, 1], 10),
        ("Wait", [10, 1, 1, 1], 11),
        ("Default", [10, 1, 1, 1], 100000),
    ] {
        let mut config = SessionConfig::new()
            .with_target_partitions(2)
            .with_batch_size(10);
        config
            .options_mut()
            .execution
            .skip_partial_aggregation_probe_rows_threshold = threshold;
        let ratio = config
            .options()
            .execution
            .skip_partial_aggregation_probe_ratio_threshold;
        let ctx = SessionContext::new_with_config(config);
        let mut batches = vec![];
        let mut keys = std::collections::BTreeSet::new();
        let mut cumulative = vec![];
        for (i, width) in widths.iter().enumerate() {
            let start = if name == "Late" && i == 1 { 8 } else { 0 };
            let ids = (0..10).map(|j| start + j % width);
            keys.extend(ids.clone());
            cumulative.push(keys.len());
            let key = Arc::new(Int64Array::from_iter_values(ids)) as ArrayRef;
            batches.push(RecordBatch::try_from_iter_with_nullable([(
                "sensor", key, false,
            )])?);
        }
        ctx.register_table(
            "events",
            Arc::new(MemTable::try_new(
                batches[0].schema(),
                vec![batches.clone(), batches],
            )?),
        )?;
        let mut plan = record(
            &ctx,
            name,
            "SELECT sensor, count(*) AS readings FROM events GROUP BY sensor ORDER BY sensor",
        )
        .await?;
        while !plan
            .downcast_ref::<AggregateExec>()
            .is_some_and(|a| *a.mode() == AggregateMode::Partial)
        {
            plan = plan.children()[0].clone();
        }
        let metrics = plan.metrics().unwrap();
        let skipped = metrics
            .sum_by_name("skipped_aggregation_rows")
            .unwrap()
            .as_usize();
        println!(
            "Probe minimum: {threshold} rows\nRatio threshold: {ratio}\nPer partition, batches of 10\nDistinct in batch: {widths:?}\nDistinct so far: {cumulative:?}\nBoth partitions combined\nInput rows: 80\nSkipped rows: {skipped}\nPartial output: {} rows",
            metrics.output_rows().unwrap()
        );
    }
    Ok(())
}
