//! Article: Caching metadata and data. Replace a two-row file with controlled modification times.
//! Run from lab/: cargo run -p m07-scans --example reuse
mod common;
#[path = "common/counters.rs"]
mod counters;
use common::{Fixture, Result, observe};
use datafusion::arrow::array::{ArrayRef, Int64Array, RecordBatch};
use datafusion::parquet::arrow::{ArrowWriter, arrow_reader::ParquetRecordBatchReaderBuilder};
use datafusion::parquet::file::properties::WriterProperties;
use datafusion::prelude::*;
use std::fs::{self, File};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

fn rows(id: i64) -> RecordBatch {
    RecordBatch::try_from_iter([(
        "id",
        Arc::new(Int64Array::from(vec![id, id + 1])) as ArrayRef,
    )])
    .unwrap()
}

#[tokio::main]
async fn main() -> Result<()> {
    let file = Fixture::new(rows(1), WriterProperties::default())?;
    let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1700000000);
    File::open(&file.path)?.set_modified(start)?;
    let ctx = file.session(SessionConfig::new()).await?;
    let generation = file.path.with_file_name("next.parquet");
    for (name, id, seconds, sql) in [
        ("First", 1, 0, "SELECT id FROM orders ORDER BY id"),
        ("Repeat", 1, 0, "SELECT id FROM orders ORDER BY id"),
        ("Absent", 1, 0, "SELECT id FROM orders WHERE id = 3"),
        ("Replaced", 3, 0, "SELECT id FROM orders WHERE id = 3"),
        ("Fresh", 3, 0, "SELECT id FROM orders WHERE id = 3"),
        ("Changed", 3, 60, "SELECT id FROM orders WHERE id = 3"),
    ] {
        if name == "Replaced" {
            let batch = rows(id);
            let mut writer =
                ArrowWriter::try_new(File::create_new(&generation)?, batch.schema(), None)?;
            writer.write(&batch)?;
            writer.close()?;
            File::open(&generation)?.set_modified(start)?;
            fs::rename(&generation, &file.path)?;
        }
        if seconds > 0 {
            File::open(&file.path)?.set_modified(start + Duration::from_secs(seconds))?;
        }
        let session = if name == "Fresh" {
            file.session(SessionConfig::new()).await?
        } else {
            ctx.clone()
        };
        let cache = session
            .runtime_env()
            .cache_manager
            .get_file_metadata_cache();
        let hits = || cache.list_entries().values().map(|e| e.hits).sum::<usize>();
        let before = hits();
        let result = observe(&session, name, sql, counters::counters).await?;
        println!("Hits before query: {before}");
        println!("Hits after query: {}", hits());
        println!(
            "Result rows: {}",
            result.iter().map(|b| b.num_rows()).sum::<usize>()
        );
        let meta = fs::metadata(&file.path)?;
        println!("File size: {} bytes", meta.len());
        println!(
            "Modified: +{} s",
            meta.modified()?.duration_since(start)?.as_secs()
        );
        let reader = ParquetRecordBatchReaderBuilder::try_new(File::open(&file.path)?)?.build()?;
        for batch in reader {
            let b = batch?;
            println!(
                "Direct IDs: {:?}",
                b.column(0)
                    .as_any()
                    .downcast_ref::<Int64Array>()
                    .unwrap()
                    .values()
                    .as_ref()
            );
        }
    }
    Ok(())
}
