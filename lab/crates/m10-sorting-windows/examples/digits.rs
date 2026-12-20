//! Comparison sorts vs radix sort. Replay the byte passes and compare them with DataFusion.
//! Run from lab/: cargo run -p m10-sorting-windows --example digits
//! Timing: cargo run --release -p m10-sorting-windows --example digits -- --bench
mod common;
#[path = "common/digits.rs"]
mod digits;
use common::{Result, record};
use datafusion::{arrow::array::Int64Array, prelude::*};

#[tokio::main]
async fn main() -> Result<()> {
    if std::env::args().any(|s| s == "--bench") {
        digits::bench();
        return Ok(());
    }
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
    for (name, mut keys) in [
        ("Mixed", vec![257i32, -1, 0, 256, -256, 1]),
        ("Ordered", vec![-256, -1, 0, 1, 256, 257]),
        ("Reverse", vec![257, 256, 1, 0, -1, -256]),
        ("Repeats", vec![1, 0, 1, 0, 1, 0]),
        ("Bounds", vec![i32::MAX, 0, i32::MIN, -1, 1]),
    ] {
        let rows = keys
            .iter()
            .map(|x| format!("({x})"))
            .collect::<Vec<_>>()
            .join(",");
        let sql = format!("SELECT k FROM (VALUES {rows}) AS t(k) ORDER BY k");
        record(&ctx, name, &sql).await?;
        let mut reference = keys.clone();
        reference.sort_unstable();
        let mut scratch = vec![0; keys.len()];
        println!(
            "Input: {}",
            keys.iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(" ")
        );
        digits::radix(&mut keys, &mut scratch, true);
        assert_eq!(keys, reference);
        let mut actual = vec![];
        for batch in ctx.sql(&sql).await?.collect().await? {
            let arr = batch
                .column(0)
                .as_any()
                .downcast_ref::<Int64Array>()
                .unwrap();
            actual.extend_from_slice(arr.values());
        }
        assert_eq!(
            actual,
            keys.iter().copied().map(i64::from).collect::<Vec<_>>()
        );
        println!("Both sorts match SQL");
    }
    Ok(())
}
