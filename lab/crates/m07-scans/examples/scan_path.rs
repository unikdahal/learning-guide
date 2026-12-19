//! Article: Reading a file end to end. Inspect the trailer, chunks and decoded batches.
//! Run from lab/: cargo run -p m07-scans --example scan_path
mod common;
use common::{Fixture, Result, orders, record};
use datafusion::parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use datafusion::parquet::file::properties::WriterProperties;
use datafusion::prelude::*;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

#[tokio::main]
async fn main() -> Result<()> {
    let props = WriterProperties::builder()
        .set_max_row_group_row_count(Some(4))
        .build();
    let file = Fixture::new(orders(), props)?;
    let mut input = File::open(&file.path)?;
    let tail = input.seek(SeekFrom::End(-8))?;
    let mut trailer = [0; 8];
    input.read_exact(&mut trailer)?;
    let length = u32::from_le_bytes(trailer[..4].try_into()?);
    let start = tail.checked_sub(u64::from(length)).unwrap();
    assert_eq!(&trailer[4..], b"PAR1");
    let reader = ParquetRecordBatchReaderBuilder::try_new(input)?;
    let meta = reader.metadata();
    let mut indexes = Vec::new();
    for group in meta.row_groups() {
        for col in group.columns() {
            indexes.extend(col.column_index_range());
            indexes.extend(col.offset_index_range());
        }
    }
    indexes.sort_by_key(|r| r.start);
    assert!(indexes.windows(2).all(|pair| pair[0].end == pair[1].start));
    println!("Index ranges: {indexes:?}");
    for size in [3, 4, 6, 16] {
        let ctx = file
            .session(SessionConfig::new().with_batch_size(size))
            .await?;
        let batches = record(&ctx, &format!("{size} rows"), "SELECT * FROM orders").await?;
        println!("Batch target: {size} rows");
        println!(
            "Returned: {:?} rows",
            batches.iter().map(|b| b.num_rows()).collect::<Vec<_>>()
        );
        println!(
            "File: {} bytes\nTrailer: {trailer:02x?}\nMetadata: [{start}, {tail}) = {length} bytes",
            tail + 8
        );
        for (i, group) in meta.row_groups().iter().enumerate() {
            if i == 0 {
                println!(
                    "Page indexes: [{}, {})",
                    indexes.first().unwrap().start,
                    indexes.last().unwrap().end
                );
            }
            println!("Group {i}: {} rows", group.num_rows());
            for col in group.columns() {
                let (offset, len) = col.byte_range();
                println!(
                    "  {} [{offset}, {}) {} bytes",
                    col.column_path().string(),
                    offset + len,
                    len
                );
            }
        }
    }
    Ok(())
}
