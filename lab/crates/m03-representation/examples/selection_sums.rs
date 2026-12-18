//! Article: "Selection vectors vs filtered copies" (program from the "In Rust" section).
//!
//!     cargo run --release -p m03-representation --example selection_sums

use arrow::array::{BooleanArray, Int64Array};
use arrow::compute::{filter, sum};
use datafusion::arrow;

/// The selection vector: the indices of the set bits.
/// (Assumes the mask has no nulls; a filter treats a null as false.)
fn selection_vector(mask: &BooleanArray) -> Vec<u32> {
    mask.values().set_indices().map(|i| i as u32).collect()
}

/// Work per selected row, through an index: a gather.
fn sum_selected(values: &[i64], sel: &[u32]) -> i64 {
    sel.iter().map(|&i| values[i as usize]).sum()
}

/// Work per input row, no branches: the same cost whatever the mask says.
fn sum_masked(values: &[i64], mask: &BooleanArray) -> i64 {
    values
        .iter()
        .zip(mask.values().iter())
        .map(|(v, keep)| v * i64::from(keep))
        .sum()
}

fn main() {
    let a = Int64Array::from_iter_values(0..10);
    let mask = BooleanArray::from_iter((0..10).map(|v| Some(v % 3 == 0)));

    let sel = selection_vector(&mask);
    assert_eq!(sel, [0, 3, 6, 9]);
    assert_eq!(sum_selected(a.values(), &sel), 18);
    assert_eq!(sum_masked(a.values(), &mask), 18);

    // The filtered copy: a new, dense array holding only the passing values.
    let copy = filter(&a, &mask).unwrap();
    assert_eq!(
        sum(copy.as_any().downcast_ref::<Int64Array>().unwrap()),
        Some(18)
    );
    println!("selection {sel:?}, sum 18 three ways");
}
