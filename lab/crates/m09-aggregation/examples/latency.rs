//! Approximate quantiles. Compare p99 to sorted observations across a latency gap.
//! Run from lab/: cargo run -p m09-aggregation --example latency
mod common;
use common::{Result, record};
use datafusion::{
    arrow::array::{ArrayRef, Float64Array, RecordBatch},
    datasource::MemTable,
    prelude::*,
};
use std::sync::Arc;

#[tokio::main]
async fn main() -> Result<()> {
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    for (name, fast, limit, parts) in [
        ("Flat", 10001, 100, 1),
        ("Below", 9901, 100, 1),
        ("Above", 9900, 100, 1),
        ("Fine", 9900, 1000, 1),
        ("Split", 9900, 100, 2),
    ] {
        let ctx =
            SessionContext::new_with_config(SessionConfig::new().with_target_partitions(parts));
        let mut samples: Vec<_> = (0..10001)
            .map(|i| if i < fast { 10.0 } else { 1010.0 })
            .collect();
        let mut partitions = vec![];
        for p in 0..parts {
            let values =
                Float64Array::from_iter_values(samples.iter().copied().skip(p).step_by(parts));
            partitions.push(vec![RecordBatch::try_from_iter_with_nullable([(
                "ms",
                Arc::new(values) as ArrayRef,
                false,
            )])?]);
        }
        ctx.register_table(
            "requests",
            Arc::new(MemTable::try_new(partitions[0][0].schema(), partitions)?),
        )?;
        let sql =
            format!("SELECT approx_percentile_cont(ms, 0.99, {limit}) AS p99_ms FROM requests");
        record(&ctx, name, &sql).await?;
        let batches = ctx.sql(&sql).await?.collect().await?;
        let estimate = batches[0]
            .column(0)
            .as_any()
            .downcast_ref::<Float64Array>()
            .unwrap()
            .value(0);
        samples.sort_by(f64::total_cmp);
        let index = (samples.len() - 1) * 99 / 100;
        let exact = samples[index];
        let below = samples.partition_point(|&x| x < estimate);
        let through = samples.partition_point(|&x| x <= estimate);
        println!(
            "Partitions: {parts}\nCentroid setting: {limit}\n10 ms: {fast} rows\n1010 ms: {} rows",
            samples.len() - fast
        );
        println!(
            "Sorted index {index}: {exact} ms\nEstimate: {estimate} ms\nRows below estimate: {below}\nRows at or below: {through}\nAbsolute error: {} ms",
            (estimate - exact).abs()
        );
    }
    Ok(())
}
