//! Article: "Parquet page index and bloom filters" (program from the "In Rust" section).
//!
//!     cargo run --release -p m03-representation --example page_index

use datafusion::{arrow, parquet};
use std::fs::File;
use std::sync::Arc;

use arrow::array::{ArrayRef, Int64Array};
use arrow::record_batch::RecordBatch;
use parquet::arrow::ArrowWriter;
use parquet::file::properties::ReaderProperties;
use parquet::file::properties::WriterProperties;
use parquet::file::reader::{FileReader, SerializedFileReader};
use parquet::file::serialized_reader::ReadOptionsBuilder;
use parquet::schema::types::ColumnPath;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let n = 100_000i64;
    // price rises slowly (sorted); customer_id is a scrambled permutation of 0..n (unclustered).
    let price: ArrayRef = Arc::new(Int64Array::from_iter_values((0..n).map(|i| i / 100)));
    let customer: ArrayRef = Arc::new(Int64Array::from_iter_values((0..n).map(|i| i * 7_919 % n)));
    let batch = RecordBatch::try_from_iter([("price", price), ("customer_id", customer)])?;

    let props = WriterProperties::builder()
        .set_data_page_row_count_limit(10_000)
        .set_dictionary_enabled(false)
        .set_column_bloom_filter_enabled(ColumnPath::from("customer_id"), true)
        .set_column_bloom_filter_fpp(ColumnPath::from("customer_id"), 0.01)
        .set_column_bloom_filter_max_ndv(ColumnPath::from("customer_id"), n as u64)
        .build();
    let path = std::env::temp_dir().join("page_index.parquet");
    let mut writer = ArrowWriter::try_new(File::create(&path)?, batch.schema(), Some(props))?;
    writer.write(&batch)?;
    writer.close()?;

    // Page indexes and Bloom filters are only read when asked for.
    let options = ReadOptionsBuilder::new()
        .with_page_index()
        .with_reader_properties(
            ReaderProperties::builder()
                .set_read_bloom_filter(true)
                .build(),
        )
        .build();
    let reader = SerializedFileReader::new_with_options(File::open(&path)?, options)?;
    let meta = reader.metadata();

    // OffsetIndex for price: where each page is and which rows it holds.
    let pages = meta.offset_index().unwrap()[0][0].page_locations();
    // ColumnIndex for price: each page's bounds.
    let bounds = &meta.column_index().unwrap()[0][0];
    println!("price: {} data pages", pages.len());
    let (lo, hi) = (230, 270);
    for (i, page) in pages.iter().enumerate() {
        let (min, max) = page_bounds(bounds, i);
        let keep = max >= lo && min <= hi;
        println!(
            "  page {i}: rows from {:>6}, bytes {:>6}..{:<6} min {min:>4} max {max:>4}  {}",
            page.first_row_index,
            page.offset,
            page.offset + page.compressed_page_size as i64,
            if keep { "keep for 230..=270" } else { "skip" }
        );
    }

    // The Bloom filter on customer_id: probe every present id, and as many absent ones.
    let row_group = reader.get_row_group(0)?;
    let bloom = row_group.get_column_bloom_filter(1).expect("written above");
    let present = (0..n).filter(|v| bloom.check(v)).count();
    let false_pos = (n..2 * n).filter(|v| bloom.check(v)).count();
    let bytes = meta
        .row_group(0)
        .column(1)
        .bloom_filter_length()
        .unwrap_or(0);
    println!("customer_id bloom filter: {bytes} bytes for {n} distinct values");
    println!(
        "  {} of {n} present ids found; {} of {} absent ids 'possibly present' ({:.2}%)",
        present,
        false_pos,
        n,
        100.0 * false_pos as f64 / n as f64
    );
    Ok(())
}

/// Reads page i's min and max from an Int64 column index.
fn page_bounds(
    index: &parquet::file::page_index::column_index::ColumnIndexMetaData,
    i: usize,
) -> (i64, i64) {
    match index {
        parquet::file::page_index::column_index::ColumnIndexMetaData::INT64(ix) => {
            (*ix.min_value(i).unwrap(), *ix.max_value(i).unwrap())
        }
        _ => unreachable!("price is Int64"),
    }
}
