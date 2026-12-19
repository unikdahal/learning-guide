//! Article: Zone maps and min/max statistics. Compare equal multisets with different bounds.
//! Run from lab/: cargo run -p m07-scans --example bounds
mod common;
#[path = "common/counters.rs"]
mod counters;
use common::{Fixture, Result, observe};
use datafusion::arrow::array::{Int64Array, RecordBatch};
use datafusion::parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use datafusion::parquet::file::properties::{EnabledStatistics, WriterProperties};
use datafusion::parquet::file::statistics::Statistics;
use datafusion::prelude::*;
use std::fs::File;
use std::sync::Arc;

#[tokio::main]
async fn main() -> Result<()> {
    let packed = Arc::new(Int64Array::from_iter((1..=12).map(Some).chain([None; 4])));
    let mixed = Arc::new(Int64Array::from_iter(
        (1..=4).flat_map(|i| [Some(i), Some(i + 4), Some(i + 8), None]),
    ));
    let batch = RecordBatch::try_from_iter(vec![
        ("packed", packed.clone() as _),
        ("mixed", mixed as _),
        ("blind", packed as _),
    ])?;
    let props = WriterProperties::builder()
        .set_max_row_group_row_count(Some(4))
        .set_statistics_enabled(EnabledStatistics::Chunk)
        .set_column_statistics_enabled("blind".into(), EnabledStatistics::None)
        .build();
    let file = Fixture::new(batch, props)?;
    let ctx = file.session(SessionConfig::new()).await?;
    let reader = ParquetRecordBatchReaderBuilder::try_new(File::open(&file.path)?)?;
    for (label, col, test) in [
        ("Packed", 0, "= 6"),
        ("Mixed", 1, "= 6"),
        ("Blind", 2, "= 6"),
        ("Strict", 0, "< 5"),
        ("Inclusive", 0, "<= 5"),
        ("Nulls", 0, "IS NULL"),
        ("Scattered", 1, "IS NULL"),
    ] {
        let name = reader.schema().field(col).name();
        let sql = format!("SELECT {name} FROM orders WHERE {name} {test}");
        let out = observe(&ctx, label, &sql, counters::counters).await?;
        println!(
            "Result rows: {}",
            out.iter().map(|b| b.num_rows()).sum::<usize>()
        );
        for (i, group) in reader.metadata().row_groups().iter().enumerate() {
            match group.column(col).statistics() {
                Some(Statistics::Int64(s)) => println!(
                    "Group {i}: min={:?} max={:?} nulls={:?}",
                    s.min_opt(),
                    s.max_opt(),
                    s.null_count_opt()
                ),
                None => println!("Group {i}: no statistics"),
                _ => unreachable!(),
            }
        }
    }
    Ok(())
}
