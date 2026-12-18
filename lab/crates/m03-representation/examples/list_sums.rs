//! Article: "Arrow nested types" (program from the "In Rust" section).
//!
//!     cargo run --release -p m03-representation --example list_sums

use arrow::array::{Array, Int64Array, ListArray};
use arrow::datatypes::Int64Type;
use datafusion::arrow;

/// Sum of each list, read straight from the shared child array.
/// Assumes the child has no nulls of its own, as in the lab's data.
fn sum_per_list(lists: &ListArray) -> Vec<Option<i64>> {
    let child = lists
        .values()
        .as_any()
        .downcast_ref::<Int64Array>()
        .expect("a List<Int64>");
    let offsets = lists.value_offsets();
    (0..lists.len())
        .map(|i| {
            if lists.is_null(i) {
                return None;
            }
            let (start, end) = (offsets[i] as usize, offsets[i + 1] as usize);
            Some(child.values()[start..end].iter().sum())
        })
        .collect()
}

fn main() {
    let lists = ListArray::from_iter_primitive::<Int64Type, _, _>(vec![
        Some(vec![Some(1), Some(2)]),
        Some(vec![]),
        None,
        Some(vec![Some(3), Some(4), Some(5)]),
    ]);
    assert_eq!(lists.value_offsets(), &[0, 2, 2, 2, 5]);
    // An empty list and a null list have the same empty range; only validity differs.
    assert_eq!(sum_per_list(&lists), vec![Some(3), Some(0), None, Some(12)]);

    // A slice keeps the whole child; its offsets just don't start at 0.
    let tail = lists.slice(2, 2);
    assert_eq!(tail.value_offsets(), &[2, 2, 5]);
    assert_eq!(sum_per_list(&tail), vec![None, Some(12)]);
    println!("per-list sums: {:?}", sum_per_list(&lists));
}
