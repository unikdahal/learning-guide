//! Article: Late materialization in scans. Vary the spacing of eight selected rows.
//! Run from lab/: cargo run -p m07-scans --example defer
//! Without page indexes: cargo run -p m07-scans --example defer -- --bare
mod common;
#[path = "common/counters.rs"]
mod counters;
use common::{Fixture, Result, observe};
use datafusion::arrow::array::{Int64Array, RecordBatch, StringArray};
use datafusion::parquet::arrow::arrow_reader::{
    ArrowReaderOptions, ParquetRecordBatchReaderBuilder,
};
use datafusion::parquet::file::metadata::PageIndexPolicy;
use datafusion::parquet::file::properties::WriterProperties;
use datafusion::prelude::*;
use std::fs::File;
use std::sync::Arc;

#[tokio::main]
async fn main() -> Result<()> {
    let ids = Int64Array::from_iter_values(0..1024);
    let notes =
        StringArray::from_iter_values((0..1024).map(|i| format!("{i:04}{}", "x".repeat(252))));
    let batch = RecordBatch::try_from_iter(vec![
        ("id", Arc::new(ids) as _),
        ("note", Arc::new(notes) as _),
    ])?;
    use datafusion::parquet::file::properties::EnabledStatistics;
    let bare = std::env::args().nth(1).as_deref() == Some("--bare");
    let props = WriterProperties::builder()
        .set_statistics_enabled(if bare {
            EnabledStatistics::Chunk
        } else {
            EnabledStatistics::Page
        })
        .set_offset_index_disabled(bare)
        .set_dictionary_enabled(false)
        .set_write_batch_size(128)
        .set_data_page_row_count_limit(128)
        .build();
    let file = Fixture::new(batch, props)?;
    let opts = ArrowReaderOptions::new().with_page_index_policy(PageIndexPolicy::Required);
    let reader =
        ParquetRecordBatchReaderBuilder::try_new_with_options(File::open(&file.path)?, opts)?;
    let pages = reader
        .metadata()
        .page_index()
        .and_then(|i| i.offset_index(0, 1));
    let close = "id % 1024 < 8";
    for (label, enabled, index, test) in [
        ("Early", false, true, close),
        ("Late", true, true, close),
        ("Spread", true, true, "id % 128 = 0"),
        ("Boundary", true, true, "id % 1024 BETWEEN 124 AND 131"),
        ("SettingOff", true, false, close),
        ("None", true, true, "id % 128 = 129"),
    ] {
        if bare && label != "Late" {
            continue;
        }
        let label = if bare { "Bare" } else { label };
        let mut config = SessionConfig::new();
        let parquet = &mut config.options_mut().execution.parquet;
        parquet.pushdown_filters = enabled;
        parquet.enable_page_index = index;
        let ctx = file.session(config).await?;
        let sql = format!("SELECT substr(note, 1, 4) AS tag FROM orders WHERE {test} ORDER BY tag");
        let out = observe(&ctx, label, &sql, counters::counters).await?;
        println!("Reader filtering: {enabled}, index setting: {index}");
        println!(
            "Result rows: {}",
            out.iter().map(|b| b.num_rows()).sum::<usize>()
        );
        for col in reader.metadata().row_group(0).columns() {
            println!("{} chunk: {} bytes", col.column_path(), col.byte_range().1);
        }
        let Some(pages) = pages else {
            println!("No note offset index");
            continue;
        };
        for p in pages.page_locations() {
            println!(
                "Note page at row {}: {} bytes",
                p.first_row_index, p.compressed_page_size
            );
        }
    }
    Ok(())
}
