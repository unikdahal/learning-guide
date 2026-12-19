//! Article: Bloom filters for pruning. Find a real false positive and probe signed zero.
//! Run from lab/: cargo run -p m07-scans --example bloom
//! Reduced case: cargo run -p m07-scans --example bloom -- --zero
mod common;
#[path = "common/counters.rs"]
mod counters;
use common::{Fixture, Result, observe};
use datafusion::arrow::array::{Float64Array, Int64Array, RecordBatch};
use datafusion::parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use datafusion::parquet::file::properties::WriterProperties;
use datafusion::prelude::*;
use std::fs::File;
use std::sync::Arc;

#[tokio::main]
async fn main() -> Result<()> {
    if std::env::args().nth(1).as_deref() == Some("--zero") {
        return signed_zero().await;
    }
    let keys = (0..3)
        .flat_map(|g| (0..32).map(move |i| 100 * i + g))
        .collect::<Vec<i64>>();
    let amounts = (0..96)
        .map(|i| match i % 32 {
            0 => -0.0,
            1 => -1.0,
            _ => 1.0,
        })
        .collect::<Vec<f64>>();
    let batch = RecordBatch::try_from_iter(vec![
        ("sku", Arc::new(Int64Array::from(keys.clone())) as _),
        ("amount", Arc::new(Float64Array::from(amounts)) as _),
    ])?;
    let props = WriterProperties::builder()
        .set_max_row_group_row_count(Some(32))
        .set_dictionary_enabled(false)
        .set_bloom_filter_enabled(true)
        .set_bloom_filter_max_ndv(32)
        .set_bloom_filter_fpp(0.05)
        .build();
    let file = Fixture::new(batch, props)?;
    let reader = ParquetRecordBatchReaderBuilder::try_new(File::open(&file.path)?)?;
    let filters = (0..3)
        .map(|g| {
            reader
                .get_row_group_column_bloom_filter(g, 0)
                .map(Option::unwrap)
        })
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let probe = |k: i64| filters.iter().map(|f| f.check(&k)).collect::<Vec<_>>();
    for (g, group) in keys.chunks(32).enumerate() {
        assert!(group.iter().all(|k| filters[g].check(k)));
    }
    let missing = (3..3100).filter(|k| !keys.contains(k)).collect::<Vec<_>>();
    let maybes = |k: i64| probe(k).iter().filter(|&&b| b).count();
    let hits: usize = missing.iter().map(|k| maybes(*k)).sum();
    let gap = *missing.iter().find(|&&k| maybes(k) == 0).unwrap();
    let collision = *missing.iter().find(|&&k| maybes(k) == 1).unwrap();
    for (label, enabled, key) in [
        ("Off", false, Some(gap)),
        ("Absent", true, Some(gap)),
        ("Collision", true, Some(collision)),
        ("Present", true, Some(1501)),
        ("ZeroOff", false, None),
        ("ZeroOn", true, None),
    ] {
        let mut config = SessionConfig::new();
        config.options_mut().execution.parquet.bloom_filter_on_read = enabled;
        let ctx = file.session(config).await?;
        let sql = match key {
            Some(k) => format!("SELECT sku FROM orders WHERE sku = {k}"),
            None => "SELECT sku FROM orders WHERE amount = CAST(0 AS DOUBLE)".into(),
        };
        let out = observe(&ctx, label, &sql, counters::counters).await?;
        println!("Bloom on read: {enabled}");
        println!(
            "Result rows: {}",
            out.iter().map(|b| b.num_rows()).sum::<usize>()
        );
        if let Some(k) = key {
            println!("SKU maybes: {:?}", probe(k));
            println!(
                "Stored copies: {}",
                keys.iter().filter(|&&v| v == k).count()
            );
            println!(
                "Blocks per filter: {:?}",
                filters.iter().map(|f| f.num_blocks()).collect::<Vec<_>>()
            );
            println!(
                "Absent probes: {} keys, {} positives in {} checks",
                missing.len(),
                hits,
                missing.len() * 3
            );
        } else {
            for g in 0..3 {
                let f = reader.get_row_group_column_bloom_filter(g, 1)?.unwrap();
                println!(
                    "Group {g}: -0.0={} +0.0={}",
                    f.check(&-0.0_f64),
                    f.check(&0.0_f64)
                );
            }
        }
    }
    Ok(())
}

async fn signed_zero() -> Result<()> {
    let amounts = Float64Array::from(vec![-0.0, 1.0]);
    let batch = RecordBatch::try_from_iter([(
        "amount",
        Arc::new(amounts) as datafusion::arrow::array::ArrayRef,
    )])?;
    let props = WriterProperties::builder()
        .set_dictionary_enabled(false)
        .set_bloom_filter_enabled(true)
        .set_bloom_filter_max_ndv(2)
        .build();
    let file = Fixture::new(batch, props)?;
    for enabled in [false, true] {
        let mut config = SessionConfig::new();
        config.options_mut().execution.parquet.bloom_filter_on_read = enabled;
        let ctx = file.session(config).await?;
        let sql = "SELECT amount FROM orders WHERE amount = CAST(0 AS DOUBLE)";
        let label = if enabled { "Enabled" } else { "Disabled" };
        let out = observe(&ctx, label, sql, counters::counters).await?;
        println!(
            "Result rows: {}",
            out.iter().map(|b| b.num_rows()).sum::<usize>()
        );
    }
    Ok(())
}
