//! Round-trip the two batches from the Arrow IPC and Flight article.
use std::io::Cursor;
use std::sync::Arc;

use datafusion::arrow::array::{Int32Array, RecordBatch, StringArray};
use datafusion::arrow::datatypes::{DataType, Field, Schema};
use datafusion::arrow::ipc::reader::{FileReader, StreamReader};
use datafusion::arrow::ipc::writer::{FileWriter, StreamWriter};

fn main() {
    let schema = Arc::new(Schema::new(vec![
        Field::new("id", DataType::Int32, false),
        Field::new("name", DataType::Utf8, true),
    ]));
    let a = RecordBatch::try_new(
        schema.clone(),
        vec![
            Arc::new(Int32Array::from(vec![10, 20])),
            Arc::new(StringArray::from(vec![Some("AB"), None])),
        ],
    )
    .unwrap();
    let b = RecordBatch::try_new(
        schema.clone(),
        vec![
            Arc::new(Int32Array::from(vec![30, 40])),
            Arc::new(StringArray::from(vec![Some("C"), Some("")])),
        ],
    )
    .unwrap();
    let expected = vec![a, b];

    let mut stream = Vec::new();
    {
        let mut writer = StreamWriter::try_new(&mut stream, &schema).unwrap();
        for batch in &expected {
            writer.write(batch).unwrap();
        }
        writer.finish().unwrap();
    }
    let reader = StreamReader::try_new(Cursor::new(stream), None).unwrap();
    assert_eq!(reader.schema(), schema);
    let actual = reader.collect::<Result<Vec<_>, _>>().unwrap();
    assert_eq!(actual, expected);

    let mut file = Vec::new();
    {
        let mut writer = FileWriter::try_new(&mut file, &schema).unwrap();
        for batch in &expected {
            writer.write(batch).unwrap();
        }
        writer.finish().unwrap();
    }
    let reader = FileReader::try_new(Cursor::new(&file), None).unwrap();
    assert_eq!(reader.schema(), schema);
    let actual = reader.collect::<Result<Vec<_>, _>>().unwrap();
    assert_eq!(actual, expected);

    let mut reader = FileReader::try_new(Cursor::new(file), None).unwrap();
    reader.set_index(1).unwrap();
    assert_eq!(reader.next().unwrap().unwrap(), expected[1]);
    assert!(reader.next().is_none());
    println!("IPC stream and file: two batches, four rows, all values match");
}
