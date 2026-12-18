//! Article: "String layouts: offsets vs views" (program from the "In Rust" section).
//!
//!     cargo run --release -p m03-representation --example views

use arrow::array::{Array, StringViewArray, UInt32Array};
use arrow::compute::take;
use datafusion::arrow;

/// Decodes one Arrow string view: 4-byte length, then either up to 12 inline bytes,
/// or a 4-byte prefix, a 4-byte buffer index and a 4-byte offset.
fn describe(view: u128) -> String {
    let bytes = view.to_le_bytes();
    let len = u32::from_le_bytes(bytes[0..4].try_into().unwrap()) as usize;
    if len <= 12 {
        let s = std::str::from_utf8(&bytes[4..4 + len]).unwrap();
        format!("{len:>2} bytes inline: {s:?}")
    } else {
        let prefix = std::str::from_utf8(&bytes[4..8]).unwrap();
        let buffer = u32::from_le_bytes(bytes[8..12].try_into().unwrap());
        let offset = u32::from_le_bytes(bytes[12..16].try_into().unwrap());
        format!("{len:>2} bytes, prefix {prefix:?}, buffer {buffer}, offset {offset}")
    }
}

fn main() {
    let a = StringViewArray::from(vec!["sku-0042", "query-execution", "vectorized-engine"]);
    for view in a.views().iter() {
        println!("{}", describe(*view));
    }

    // take copies three 16-byte views and shares the data buffer.
    let idx = UInt32Array::from(vec![2, 2, 1]);
    let taken = take(&a, &idx, None).unwrap();
    let taken = taken.as_any().downcast_ref::<StringViewArray>().unwrap();
    assert_eq!(taken.value(0), "vectorized-engine");
    assert_eq!(
        taken.data_buffers()[0].as_ptr(),
        a.data_buffers()[0].as_ptr()
    );
    println!("take shared the data buffer: true");
}
