//! Article: "What zero-copy really means" (program from the "In Rust" section).
//!
//!     cargo run --release -p m03-representation --example zero_copy

use arrow::array::{Array, Int64Array, UInt32Array};
use arrow::compute::take;
use datafusion::arrow;

fn main() {
    let big = Int64Array::from_iter_values(0..10_000_000);
    let address = big.values().as_ptr();
    let small = big.slice(5_000_000, 10);
    drop(big);

    // The slice is 10 values, but it owns a reference to the whole 80 MB buffer.
    let shared = unsafe { address.add(5_000_000) } == small.values().as_ptr();
    println!(
        "10-row slice: points into the original buffer {shared}, holds {} bytes",
        small.get_buffer_memory_size()
    );

    // Copying the 10 values out lets the big buffer go once the slice is dropped.
    let detached = take(&small, &UInt32Array::from_iter_values(0..10), None).unwrap();
    drop(small);
    println!(
        "10 rows copied out: holds {} bytes",
        detached.get_buffer_memory_size()
    );
}
