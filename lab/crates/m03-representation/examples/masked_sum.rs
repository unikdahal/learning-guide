//! Article: "Arrow physical layout" (program from the "In Rust" section).
//!
//!     cargo run --release -p m03-representation --example masked_sum

use arrow::array::{Array, Int64Array};
use arrow::compute::sum;
use datafusion::arrow;

/// Sums `values`, counting value i only if bit (bit_offset + i) of `validity` is 1.
/// Least significant bit first, as Arrow specifies.
fn masked_sum(values: &[i64], validity: &[u8], bit_offset: usize) -> i64 {
    let mut total = 0i64;
    for (i, v) in values.iter().enumerate() {
        let j = bit_offset + i;
        let present = ((validity[j / 8] >> (j % 8)) & 1) as i64;
        // Multiply by 0 or 1 instead of branching: the same work whatever the bit says.
        total = total.wrapping_add(v * present);
    }
    total
}

fn main() {
    let a = Int64Array::from(vec![
        Some(7),
        None,
        Some(-1),
        Some(42),
        None,
        Some(5),
        Some(6),
        Some(8),
        Some(9),
        None,
    ]);
    let s = a.slice(3, 5); // [42, null, 5, 6, 8]

    // The slice's values are already offset; its bitmap is shared and starts at bit 3.
    let nulls = s.nulls().expect("this slice contains a null");
    assert_eq!(nulls.offset(), 3);

    let mine = masked_sum(s.values(), nulls.validity(), nulls.offset());
    assert_eq!(mine, 61);
    assert_eq!(sum(&s), Some(61));
    println!("masked sum = {mine}");
}
