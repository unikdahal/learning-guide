//! Article: "Parquet row groups, pages and statistics" (program from the "In Rust" section).
//!
//!     cargo run --release -p m03-representation --example prune

use datafusion::{arrow, parquet};
use std::fs::File;
use std::path::Path;
use std::sync::Arc;

use arrow::array::{ArrayRef, Int64Array};
use arrow::record_batch::RecordBatch;
use parquet::arrow::ArrowWriter;
use parquet::file::properties::WriterProperties;
use parquet::file::reader::{FileReader, SerializedFileReader};
use parquet::file::statistics::Statistics;

fn write(path: &Path, ids: Vec<i64>) -> Result<(), Box<dyn std::error::Error>> {
    let batch = RecordBatch::try_from_iter([("id", Arc::new(Int64Array::from(ids)) as ArrayRef)])?;
    let props = WriterProperties::builder()
        .set_max_row_group_row_count(Some(10_000))
        .build();
    let mut writer = ArrowWriter::try_new(File::create(path)?, batch.schema(), Some(props))?;
    writer.write(&batch)?;
    writer.close()?;
    Ok(())
}

/// Row groups whose [min, max] overlaps [lo, hi]. Without statistics, a row group must be kept.
fn may_match(path: &Path, lo: i64, hi: i64) -> Result<Vec<usize>, Box<dyn std::error::Error>> {
    let reader = SerializedFileReader::new(File::open(path)?)?;
    let mut keep = Vec::new();
    for (i, rg) in reader.metadata().row_groups().iter().enumerate() {
        let overlaps = match rg.column(0).statistics() {
            Some(Statistics::Int64(s)) => match (s.min_opt(), s.max_opt()) {
                (Some(&min), Some(&max)) => max >= lo && min <= hi,
                _ => true,
            },
            _ => true,
        };
        if overlaps {
            keep.push(i);
        }
    }
    Ok(keep)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir();
    let n = 30_000i64;
    // 7,919 shares no factor with 30,000, so this visits every id once, in scrambled order.
    let shuffled = (0..n).map(|i| (i * 7_919) % n).collect();
    write(&dir.join("sorted.parquet"), (0..n).collect())?;
    write(&dir.join("shuffled.parquet"), shuffled)?;
    for name in ["sorted.parquet", "shuffled.parquet"] {
        let keep = may_match(&dir.join(name), 15_000, 15_010)?;
        println!("{name:<17} row groups to read: {keep:?}");
    }
    Ok(())
}
