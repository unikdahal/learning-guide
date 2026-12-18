//! Article: "Parquet nested data: repetition and definition levels" (program from the "In Rust" section).
//!
//!     cargo run --release -p m03-representation --example levels

use datafusion::{arrow, parquet};
use std::fs::File;
use std::sync::Arc;

use arrow::array::{ArrayRef, Int32Builder, ListBuilder, StringArray, StringBuilder, StructArray};
use arrow::datatypes::{DataType, Field};
use arrow::record_batch::RecordBatch;
use parquet::arrow::ArrowWriter;
use parquet::column::reader::ColumnReader;
use parquet::file::reader::{FileReader, SerializedFileReader};

/// Writes one column to a Parquet file, then prints every (R, D) pair stored for its leaf.
fn dump(name: &str, column: ArrayRef) -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::temp_dir().join(format!("{name}.parquet"));
    let batch = RecordBatch::try_from_iter([(name, column)])?;
    let mut writer = ArrowWriter::try_new(File::create(&path)?, batch.schema(), None)?;
    writer.write(&batch)?;
    writer.close()?;

    let reader = SerializedFileReader::new(File::open(&path)?)?;
    let leaf = reader.metadata().file_metadata().schema_descr().column(0);
    println!(
        "{}: max_def {}, max_rep {}",
        leaf.path().string(),
        leaf.max_def_level(),
        leaf.max_rep_level()
    );
    let (mut def, mut rep) = (Vec::new(), Vec::new());
    let shown: Vec<String> = match reader.get_row_group(0)?.get_column_reader(0)? {
        ColumnReader::ByteArrayColumnReader(mut r) => {
            let mut vals = Vec::new();
            r.read_records(usize::MAX, Some(&mut def), Some(&mut rep), &mut vals)?;
            vals.iter()
                .map(|v| format!("{:?}", v.as_utf8().unwrap()))
                .collect()
        }
        ColumnReader::Int32ColumnReader(mut r) => {
            let mut vals = Vec::new();
            r.read_records(usize::MAX, Some(&mut def), Some(&mut rep), &mut vals)?;
            vals.iter().map(|v| v.to_string()).collect()
        }
        _ => unreachable!("this program only writes strings and Int32"),
    };
    // A column with no repeated field stores no repetition levels: every value starts a record.
    if leaf.max_rep_level() == 0 {
        rep = vec![0; def.len()];
    }
    // A value is stored only where D equals max_def; walk the levels and pick them up in order.
    let max_def = leaf.max_def_level();
    let mut next = shown.iter();
    for (r, d) in rep.iter().zip(&def) {
        let v = if *d == max_def {
            next.next().unwrap().as_str()
        } else {
            "-"
        };
        println!("  R={r} D={d}  {v}");
    }
    println!();
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // tags: [["rust", "arrow"], [null], [], null]
    let mut tags = ListBuilder::new(StringBuilder::new());
    tags.values().append_value("rust");
    tags.values().append_value("arrow");
    tags.append(true);
    tags.values().append_null();
    tags.append(true);
    tags.append(true);
    tags.append(false);
    dump("tags", Arc::new(tags.finish()))?;

    // address: [{city: "Pune"}, {city: null}, null]
    let city: ArrayRef = Arc::new(StringArray::from(vec![Some("Pune"), None, None]));
    let fields = vec![Field::new("city", DataType::Utf8, true)];
    let address = StructArray::try_new(
        fields.into(),
        vec![city],
        Some(vec![true, true, false].into()),
    )?;
    dump("address", Arc::new(address))?;

    // matrix: [[[1, 2], [3]], [[], null], [], null, [[null]]]
    let mut m = ListBuilder::new(ListBuilder::new(Int32Builder::new()));
    m.values().values().append_value(1);
    m.values().values().append_value(2);
    m.values().append(true);
    m.values().values().append_value(3);
    m.values().append(true);
    m.append(true);
    m.values().append(true);
    m.values().append(false);
    m.append(true);
    m.append(true);
    m.append(false);
    m.values().values().append_null();
    m.values().append(true);
    m.append(true);
    dump("matrix", Arc::new(m.finish()))?;
    Ok(())
}
