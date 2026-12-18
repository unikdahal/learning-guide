//! Article: "Arrow IPC and Arrow Flight" (program from the "In Rust" section).
//!
//!     cargo run --release -p m03-representation --example ipc_wire

use datafusion::arrow;
use std::io::Cursor;
use std::sync::Arc;
use std::time::Instant;

use arrow::array::{ArrayRef, Float64Array, Int64Array, StringArray};
use arrow::csv;
use arrow::ipc::reader::StreamReader;
use arrow::ipc::writer::{IpcWriteOptions, StreamWriter};
use arrow::ipc::{CompressionType, root_as_message};
use arrow::record_batch::RecordBatch;

/// Writes batches as an Arrow IPC stream, optionally compressing each buffer.
fn ipc_bytes(batches: &[RecordBatch], codec: Option<CompressionType>) -> Vec<u8> {
    let options = IpcWriteOptions::default()
        .try_with_compression(codec)
        .unwrap();
    let mut out = Vec::new();
    let mut w =
        StreamWriter::try_new_with_options(&mut out, &batches[0].schema(), options).unwrap();
    for b in batches {
        w.write(b).unwrap();
    }
    w.finish().unwrap();
    drop(w);
    out
}

/// Walks an IPC stream message by message: continuation marker, metadata length, then body.
fn dissect(bytes: &[u8]) {
    let mut pos = 0;
    loop {
        let marker = u32::from_le_bytes(bytes[pos..pos + 4].try_into().unwrap());
        let meta_len = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()) as usize;
        assert_eq!(marker, 0xFFFF_FFFF);
        if meta_len == 0 {
            println!("  byte {pos:>4}: end of stream (marker + zero length)");
            break;
        }
        let msg = root_as_message(&bytes[pos + 8..pos + 8 + meta_len]).unwrap();
        let body = msg.bodyLength() as usize;
        println!(
            "  byte {pos:>4}: {:?} message, {meta_len} bytes of metadata, {body} bytes of body",
            msg.header_type()
        );
        pos += 8 + meta_len + body;
    }
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1e3
}

fn main() {
    // Part 1: one small batch, taken apart.
    let ids: ArrayRef = Arc::new(Int64Array::from(vec![1, 2, 3]));
    let names: ArrayRef = Arc::new(StringArray::from(vec![Some("a"), Some("bc"), None]));
    let small = RecordBatch::try_from_iter([("id", ids), ("name", names)]).unwrap();
    let bytes = ipc_bytes(std::slice::from_ref(&small), None);
    println!(
        "== a 3-row batch as an IPC stream: {} bytes ==",
        bytes.len()
    );
    dissect(&bytes);

    // Part 2: 10 million rows in batches of 8,192, encoded and decoded in memory.
    let n = 10_000_000i64;
    let batches: Vec<RecordBatch> = (0..n)
        .step_by(8192)
        .map(|start| {
            let end = (start + 8192).min(n);
            let id: ArrayRef = Arc::new(Int64Array::from_iter_values(start..end));
            let v: ArrayRef = Arc::new(Float64Array::from_iter_values(
                (start..end).map(|i| (i % 1000) as f64 * 0.25),
            ));
            RecordBatch::try_from_iter([("id", id), ("value", v)]).unwrap()
        })
        .collect();
    let raw: usize = batches.iter().map(|b| b.get_array_memory_size()).sum();
    println!(
        "\n== {n} rows, Int64 + Float64, {:.1} MB in memory ==",
        raw as f64 / 1e6
    );
    println!(
        "{:<12} {:>9} {:>11} {:>11}",
        "format", "MB", "encode ms", "decode ms"
    );

    for (name, codec) in [
        ("IPC", None),
        ("IPC + LZ4", Some(CompressionType::LZ4_FRAME)),
        ("IPC + Zstd", Some(CompressionType::ZSTD)),
    ] {
        let t = Instant::now();
        let bytes = ipc_bytes(&batches, codec);
        let enc = ms(t);
        let t = Instant::now();
        let rows: usize = StreamReader::try_new(Cursor::new(&bytes), None)
            .unwrap()
            .map(|b| b.unwrap().num_rows())
            .sum();
        let dec = ms(t);
        assert_eq!(rows as i64, n);
        println!(
            "{name:<12} {:>9.1} {enc:>11.1} {dec:>11.1}",
            bytes.len() as f64 / 1e6
        );
    }

    let t = Instant::now();
    let mut text = Vec::new();
    {
        let mut w = csv::Writer::new(&mut text);
        for b in &batches {
            w.write(b).unwrap();
        }
    }
    let enc = ms(t);
    let t = Instant::now();
    let reader = csv::ReaderBuilder::new(batches[0].schema())
        .with_header(true)
        .build(Cursor::new(&text))
        .unwrap();
    let rows: usize = reader.map(|b| b.unwrap().num_rows()).sum();
    let dec = ms(t);
    assert_eq!(rows as i64, n);
    println!(
        "{:<12} {:>9.1} {enc:>11.1} {dec:>11.1}",
        "CSV",
        text.len() as f64 / 1e6
    );
}
