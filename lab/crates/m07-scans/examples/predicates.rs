//! Article: Predicate pushdown. Separate candidate groups from guaranteed matches.
//! Run from lab/: cargo run -p m07-scans --example predicates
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
    let range = "SELECT id FROM orders WHERE units >= 5";
    let mut baseline = None;
    for (label, enabled, sql) in [
        ("Off", false, range),
        ("On", true, range),
        ("Gap", true, "SELECT id FROM orders WHERE units = 4"),
        ("Missing", true, "SELECT id FROM orders WHERE units IS NULL"),
        (
            "Both",
            true,
            "SELECT id FROM orders WHERE units >= 5 AND id % 2 = 0",
        ),
        (
            "Either",
            true,
            "SELECT id FROM orders WHERE units >= 5 OR id % 2 = 0",
        ),
    ] {
        let mut config = SessionConfig::new();
        config.options_mut().execution.parquet.pushdown_filters = enabled;
        let ctx = file.session(config).await?;
        let out = observe(&ctx, label, sql, counters::counters).await?;
        println!("pushdown_filters: {enabled}");
        let mut ids = out
            .iter()
            .flat_map(|batch| {
                batch
                    .column(0)
                    .as_any()
                    .downcast_ref::<datafusion::arrow::array::Int64Array>()
                    .unwrap()
                    .values()
                    .iter()
                    .copied()
            })
            .collect::<Vec<_>>();
        ids.sort_unstable();
        println!("Sorted IDs: {ids:?}");
        if sql == range
            && let Some(previous) = baseline.replace(ids.clone())
        {
            assert_eq!(ids, previous);
        }
    }
    Ok(())
}
