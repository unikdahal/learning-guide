//! Article: "Parquet nested data: repetition and definition levels" (program from the "In Rust" section).
//!
//!     cargo run --release -p m03-representation --example level_cost

use datafusion::{arrow, parquet};
use std::fs::File;
use std::sync::Arc;

use arrow::array::{Array, ArrayRef, Int64Array, Int64Builder, ListBuilder};
use arrow::datatypes::{DataType, Field, Schema};
use arrow::record_batch::RecordBatch;
use parquet::arrow::ArrowWriter;
use parquet::file::properties::WriterProperties;
use parquet::file::reader::{FileReader, SerializedFileReader};

/// Writes one column, plain and uncompressed, and returns its column chunk's size in bytes.
fn chunk_bytes(field: Field, column: ArrayRef) -> Result<i64, Box<dyn std::error::Error>> {
    let path = std::env::temp_dir().join("level_cost.parquet");
    let batch = RecordBatch::try_new(Arc::new(Schema::new(vec![field])), vec![column])?;
    let props = WriterProperties::builder()
        .set_dictionary_enabled(false)
        .build();
    let mut writer = ArrowWriter::try_new(File::create(&path)?, batch.schema(), Some(props))?;
    writer.write(&batch)?;
    writer.close()?;
    let reader = SerializedFileReader::new(File::open(&path)?)?;
    Ok(reader
        .metadata()
        .row_groups()
        .iter()
        .map(|rg| rg.column(0).uncompressed_size())
        .sum())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let n = 1_000_000i64;
    let mut seed = 42u64;
    let mut coin = move || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 33).is_multiple_of(10) // true about 10% of the time
    };
    let values = || Int64Array::from_iter_values(0..n);
    let int = |nullable| Field::new("v", DataType::Int64, nullable);

    let required = chunk_bytes(int(false), Arc::new(values()))?;
    let optional = chunk_bytes(int(true), Arc::new(values()))?;
    let with_nulls: Int64Array = (0..n)
        .map(|i| if coin() { None } else { Some(i) })
        .collect();
    let nulls = chunk_bytes(int(true), Arc::new(with_nulls))?;

    // The same million values as lists of 1 to 19 elements.
    let mut lists = ListBuilder::new(Int64Builder::new());
    let (mut i, mut len) = (0, 1);
    while i < n {
        for _ in 0..len.min(n - i) {
            lists.values().append_value(i);
            i += 1;
        }
        lists.append(true);
        len = len % 19 + 1;
    }
    let lists = lists.finish();
    let list_field = Field::new("v", lists.data_type().clone(), true);
    let listed = chunk_bytes(list_field, Arc::new(lists))?;

    println!("1,000,000 Int64 values, plain encoding, uncompressed");
    println!("required, no levels:          {required:>9} bytes");
    println!(
        "optional, no nulls:           {optional:>9} bytes  (+{})",
        optional - required
    );
    println!("optional, ~10% nulls:         {nulls:>9} bytes");
    println!(
        "in lists of 1 to 19 values:   {listed:>9} bytes  (+{})",
        listed - required
    );
    Ok(())
}
