//! Article: Projection pushdown. Compare required input chunks with scan byte counters.
//! Run from lab/: cargo run -p m07-scans --example columns
mod common;
#[path = "common/counters.rs"]
mod counters;
use common::{Fixture, Result, observe, orders};
use datafusion::parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use datafusion::parquet::file::properties::WriterProperties;
use datafusion::prelude::*;
use std::fs::File;

#[tokio::main]
async fn main() -> Result<()> {
    let props = WriterProperties::builder()
        .set_max_row_group_row_count(Some(4))
        .build();
    let file = Fixture::new(orders(), props)?;
    let ctx = file.session(SessionConfig::new()).await?;
    let reader = ParquetRecordBatchReaderBuilder::try_new(File::open(&file.path)?)?;
    for (label, sql) in [
        ("All", "SELECT * FROM orders"),
        ("ID", "SELECT id FROM orders"),
        ("Twice", "SELECT city, id, city AS destination FROM orders"),
        ("Hidden", "SELECT id FROM orders WHERE units >= 2"),
        ("Rows", "SELECT COUNT(*) AS n FROM orders"),
        ("Present", "SELECT COUNT(units) AS n FROM orders"),
        ("Constant", "SELECT 1 AS marker FROM orders"),
    ] {
        let out = observe(&ctx, label, sql, counters::counters).await?;
        println!(
            "Result rows: {}",
            out.iter().map(|b| b.num_rows()).sum::<usize>()
        );
        for i in 0..reader.schema().fields().len() {
            let chunks = reader
                .metadata()
                .row_groups()
                .iter()
                .map(|g| g.column(i).byte_range().1)
                .collect::<Vec<_>>();
            println!(
                "{}: {chunks:?} = {} bytes",
                reader.schema().field(i).name(),
                chunks.iter().sum::<u64>()
            );
        }
    }
    Ok(())
}
