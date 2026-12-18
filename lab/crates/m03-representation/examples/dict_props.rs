//! Article: "Dictionary encoding in storage" (program from the "In Rust" section).
//!
//!     cargo run --release -p m03-representation --example dict_props

use datafusion::{arrow, parquet};
use std::fs::File;
use std::sync::Arc;

use arrow::array::{ArrayRef, Int64Array, StringArray};
use arrow::record_batch::RecordBatch;
use parquet::arrow::ArrowWriter;
use parquet::file::properties::WriterProperties;
use parquet::file::reader::{FileReader, SerializedFileReader};
use parquet::schema::types::ColumnPath;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let n = 100_000;
    let regions = ["AFRICA", "AMERICA", "ASIA", "EUROPE", "MIDDLE EAST"];
    let batch = RecordBatch::try_from_iter([
        (
            "order_id",
            Arc::new(Int64Array::from_iter_values(0..n)) as ArrayRef,
        ),
        (
            "region",
            Arc::new(StringArray::from_iter_values(
                (0..n).map(|i| regions[i as usize % 5]),
            )) as ArrayRef,
        ),
    ])?;

    let props = WriterProperties::builder()
        .set_dictionary_page_size_limit(1024 * 1024) // the default, made explicit
        .set_column_dictionary_enabled(ColumnPath::from("order_id"), false) // unique: no dictionary
        .set_column_bloom_filter_enabled(ColumnPath::from("order_id"), true) // point lookups instead
        .build();

    let path = std::env::temp_dir().join("dict_props.parquet");
    let mut writer = ArrowWriter::try_new(File::create(&path)?, batch.schema(), Some(props))?;
    writer.write(&batch)?;
    writer.close()?;

    let reader = SerializedFileReader::new(File::open(&path)?)?;
    for col in reader.metadata().row_group(0).columns() {
        println!(
            "{:<8}  dictionary page: {:<5}  bloom filter: {:<5}  {:>7} bytes",
            col.column_path().string(),
            col.dictionary_page_offset().is_some(),
            col.bloom_filter_offset().is_some(),
            col.compressed_size(),
        );
    }
    Ok(())
}
