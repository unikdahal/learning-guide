//! Article: "Dictionary and run-end encoded arrays" (program from the "In Rust" section).
//!
//!     cargo run --release -p m03-representation --example encoded_ops

use arrow::array::{Array, DictionaryArray, Int32Array, Int64Array, RunArray, StringArray};
use arrow::datatypes::{Int8Type, Int32Type};
use datafusion::arrow;

/// Counts rows equal to `target`: one string comparison per distinct value,
/// then one integer comparison per row.
fn count_equal(col: &DictionaryArray<Int8Type>, target: &str) -> usize {
    let dict = col
        .values()
        .as_any()
        .downcast_ref::<StringArray>()
        .expect("Utf8 values");
    let Some(code) = (0..dict.len()).find(|&i| dict.is_valid(i) && dict.value(i) == target) else {
        return 0; // not in the dictionary: no row can match
    };
    let code = Some(code as i8);
    col.keys().iter().filter(|k| *k == code).count()
}

/// Sums an unsliced run-end encoded column: one multiplication per run.
fn sum_runs(col: &RunArray<Int32Type>) -> i64 {
    let values = col
        .values()
        .as_any()
        .downcast_ref::<Int64Array>()
        .expect("Int64 values");
    let mut start = 0;
    let mut total = 0i64;
    for (run, &end) in col.run_ends().values().iter().enumerate() {
        total += values.value(run) * i64::from(end - start);
        start = end;
    }
    total
}

fn main() {
    let regions: DictionaryArray<Int8Type> =
        vec!["EU", "ASIA", "EU", "US", "ASIA"].into_iter().collect();
    assert_eq!(regions.values().len(), 3); // EU, ASIA, US stored once each
    assert_eq!(count_equal(&regions, "ASIA"), 2);
    assert_eq!(count_equal(&regions, "AFRICA"), 0);

    // [10, 10, 10, 20, 30, 30, 30]
    let runs = RunArray::<Int32Type>::try_new(
        &Int32Array::from(vec![3, 4, 7]),
        &Int64Array::from(vec![10, 20, 30]),
    )
    .expect("valid run ends");
    assert_eq!(runs.len(), 7);
    assert_eq!(sum_runs(&runs), 140);
    println!(
        "count = {}, sum = {}",
        count_equal(&regions, "ASIA"),
        sum_runs(&runs)
    );
}
