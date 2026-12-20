//! Low vs high cardinality grouping. Separate key range from group count.
//! Run from lab/: cargo run -p m09-aggregation --example domain
mod common;
use common::{Result, record};
use datafusion::{
    arrow::array::{ArrayRef, Int64Array, RecordBatch},
    physical_plan::aggregates::{group_values::new_group_values, order::GroupClustering},
    prelude::*,
};
use std::sync::Arc;

#[tokio::main]
async fn main() -> Result<()> {
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    let sql = "SELECT count(*) AS groups_seen, min(n) AS smallest, max(n) AS largest, sum(n) AS tickets FROM (SELECT desk, count(*) AS n FROM queue GROUP BY desk) AS sizes";
    for (name, distinct, last) in [
        ("Dense", 8, 7),
        ("Edge", 8, 4093),
        ("Beyond", 8, 4094),
        ("Wide", 8, 7000000),
        ("Unique", 4096, 4095),
    ] {
        let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
        let desks = (0..4096).map(|i| match i % distinct {
            k if k == distinct - 1 => last,
            k => k,
        });
        let key = Arc::new(Int64Array::from_iter_values(desks)) as ArrayRef;
        let batch = RecordBatch::try_from_iter_with_nullable([("desk", key.clone(), false)])?;
        ctx.register_batch("queue", batch.clone())?;
        record(&ctx, name, sql).await?;
        let mut groups = new_group_values(batch.schema(), &GroupClustering::None)?;
        let mut ids = vec![];
        groups.intern(&[key], &mut ids)?;
        println!(
            "Desk range: 0 through {last}\nTickets: {}\nGroup IDs: {}\nKey storage: {} bytes",
            ids.len(),
            groups.len(),
            groups.size()
        );
        println!("First ten IDs: {:?}", &ids[..10]);
    }
    Ok(())
}
