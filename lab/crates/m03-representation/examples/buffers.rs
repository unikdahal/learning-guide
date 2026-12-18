//! Article: "Apache Arrow: the columnar in-memory standard" (program from the "In Rust" section).
//!
//!     cargo run --release -p m03-representation --example buffers

use arrow::array::{Array, StringArray};
use datafusion::arrow;

fn main() {
    let names = StringArray::from(vec![
        Some("Asha"),
        None,
        Some("Chen"),
        Some("Dara"),
        Some("Emeka"),
    ]);

    // Two buffers: offsets into one run of UTF-8 bytes.
    assert_eq!(names.value_offsets(), &[0, 4, 4, 8, 12, 17]);
    assert_eq!(names.value_data(), b"AshaChenDaraEmeka");

    // The null takes an empty range and a 0 bit in the validity bitmap.
    assert_eq!(names.null_count(), 1);
    assert!(names.is_null(1));

    // A slice is a new window over the offsets; the character data is not copied.
    let tail = names.slice(2, 3);
    assert_eq!(tail.value_offsets(), &[4, 8, 12, 17]);
    assert_eq!(tail.value_data().as_ptr(), names.value_data().as_ptr());
    println!(
        "slice shares {} bytes of string data",
        tail.value_data().len()
    );
}
