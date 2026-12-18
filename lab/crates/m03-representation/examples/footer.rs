//! Article: "Anatomy of an Apache Parquet file" (program from the "In Rust" section).
//!
//!     cargo run --release -p m03-representation --example footer

use datafusion::{arrow, parquet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::sync::Arc;

use arrow::array::{ArrayRef, Int64Array};
use arrow::record_batch::RecordBatch;
use parquet::arrow::ArrowWriter;
use parquet::file::metadata::ParquetMetaDataReader;
use parquet::file::properties::WriterProperties;
use parquet::file::statistics::Statistics;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::temp_dir().join("footer.parquet");
    let ids: ArrayRef = Arc::new(Int64Array::from_iter_values(0..30_000));
    let batch = RecordBatch::try_from_iter([("id", ids)])?;
    let props = WriterProperties::builder()
        .set_max_row_group_row_count(Some(10_000))
        .build();
    let mut writer = ArrowWriter::try_new(File::create(&path)?, batch.schema(), Some(props))?;
    writer.write(&batch)?;
    writer.close()?;

    // Step 1: the last 8 bytes are the footer length and the magic number.
    let mut file = File::open(&path)?;
    let mut tail = [0u8; 8];
    file.seek(SeekFrom::End(-8))?;
    file.read_exact(&mut tail)?;
    assert_eq!(&tail[4..], b"PAR1");
    let footer_len = u32::from_le_bytes(tail[..4].try_into()?) as usize;

    // Step 2: the footer sits immediately before them.
    let mut footer = vec![0u8; footer_len];
    file.seek(SeekFrom::End(-8 - footer_len as i64))?;
    file.read_exact(&mut footer)?;
    let meta = ParquetMetaDataReader::decode_metadata(&footer)?;

    println!(
        "{} bytes in the file, {footer_len} in the footer: {} rows in {} row groups",
        file.metadata()?.len(),
        meta.file_metadata().num_rows(),
        meta.num_row_groups()
    );
    for rg in meta.row_groups() {
        let chunk = rg.column(0);
        let (start, len) = chunk.byte_range();
        if let Some(Statistics::Int64(s)) = chunk.statistics() {
            println!(
                "  {} rows at bytes {start}..{}  min {:?} max {:?}",
                rg.num_rows(),
                start + len,
                s.min_opt(),
                s.max_opt()
            );
        }
    }
    Ok(())
}
