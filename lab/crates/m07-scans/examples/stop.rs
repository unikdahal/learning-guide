//! Article: Limit pushdown and early termination. Contrast ordered and unordered fetches.
//! Run from lab/: cargo run -p m07-scans --example stop
mod common;
#[path = "common/counters.rs"]
mod counters;
use common::{Fixture, Result, observe, orders};
use datafusion::parquet::file::properties::WriterProperties;
use datafusion::prelude::*;

#[tokio::main]
async fn main() -> Result<()> {
    let props = WriterProperties::builder()
        .set_max_row_group_row_count(Some(4))
        .build();
    let file = Fixture::new(orders(), props)?;
    for (name, enabled, sql) in [
        ("All", false, "SELECT id FROM orders"),
        ("Two", false, "SELECT id FROM orders LIMIT 2"),
        ("Offset", false, "SELECT id FROM orders LIMIT 2 OFFSET 4"),
        (
            "Parent",
            false,
            "SELECT id FROM orders WHERE id >= 3 LIMIT 2",
        ),
        (
            "Reader",
            true,
            "SELECT id FROM orders WHERE id >= 3 LIMIT 2",
        ),
        (
            "Ordered",
            true,
            "SELECT id FROM orders WHERE id >= 3 ORDER BY id LIMIT 2",
        ),
        (
            "Largest",
            true,
            "SELECT id, units FROM orders ORDER BY units DESC NULLS LAST, id LIMIT 2",
        ),
        ("Zero", false, "SELECT id FROM orders LIMIT 0"),
    ] {
        let mut config = SessionConfig::new();
        config.options_mut().execution.parquet.pushdown_filters = enabled;
        let ctx = file.session(config).await?;
        let result = observe(&ctx, name, sql, counters::counters).await?;
        println!("Reader filtering: {enabled}");
        println!(
            "Result rows: {}",
            result.iter().map(|b| b.num_rows()).sum::<usize>()
        );
    }
    Ok(())
}
