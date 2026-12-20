//! External merge sort. Check every parcel and read the completed SortExec counters.
//! Run from lab/: cargo run -p m10-sorting-windows --example spill
use datafusion::{
    arrow::array::{ArrayRef, Int64Array, RecordBatch},
    datasource::MemTable,
    execution::runtime_env::RuntimeEnvBuilder,
    physical_plan::{collect, displayable, sorts::sort::SortExec},
    prelude::*,
};
use std::sync::Arc;
const N: i64 = 1 << 20;
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    let mut batches = vec![];
    for start in (0..N).step_by(4096) {
        let ids = start..start + 4096;
        let slots = Int64Array::from_iter_values(ids.clone().map(|i| i * 65537 % N));
        batches.push(RecordBatch::try_from_iter_with_nullable([
            ("slot", Arc::new(slots) as ArrayRef, false),
            ("parcel", Arc::new(Int64Array::from_iter_values(ids)), false),
        ])?);
    }
    let table = Arc::new(MemTable::try_new(batches[0].schema(), vec![batches])?);
    for (name, limit, reserve) in [
        ("Roomy", 64, 2),
        ("Boundary", 32, 2),
        ("Tight", 8, 2),
        ("Reserve", 8, 4),
    ] {
        let runtime = RuntimeEnvBuilder::new()
            .with_memory_limit(limit << 20, 1.0)
            .build_arc()?;
        let config = SessionConfig::new()
            .with_target_partitions(1)
            .with_batch_size(4096)
            .with_sort_spill_reservation_bytes(reserve << 20);
        let ctx = SessionContext::new_with_config_rt(config, runtime);
        ctx.register_table("depot", table.clone())?;
        let sql = "SELECT slot, parcel FROM depot ORDER BY slot";
        let df = ctx.sql(sql).await?;
        let plan = df.create_physical_plan().await?;
        println!(
            "=== {name}\n{sql}\n-- before\n{}",
            df.logical_plan().display_indent()
        );
        println!("-- after\n{}", df.into_optimized_plan()?.display_indent());
        println!("-- physical\n{}", displayable(plan.as_ref()).indent(false));
        assert!(plan.downcast_ref::<SortExec>().is_some());
        let output = collect(plan.clone(), ctx.task_ctx()).await?;
        let mut count = 0;
        println!("-- result\nslot | parcel");
        for batch in output {
            let col = |i| {
                batch
                    .column(i)
                    .as_any()
                    .downcast_ref::<Int64Array>()
                    .unwrap()
                    .values()
            };
            for (&slot, &parcel) in col(0).iter().zip(col(1).iter()) {
                assert_eq!(slot, count);
                assert!((0..N).contains(&parcel));
                assert_eq!(parcel * 65537 % N, slot);
                if !(3..N - 3).contains(&count) {
                    println!("{slot} | {parcel}");
                }
                count += 1;
            }
        }
        assert_eq!(count, N);
        println!("Verified {count} rows");
        let m = plan.metrics().unwrap();
        println!(
            "-- full\nPool: {limit} MiB\nReserve: {reserve} MiB\nSpills: {}\nSpilled rows: {}\nSpilled bytes: {}",
            m.spill_count().unwrap(),
            m.spilled_rows().unwrap(),
            m.spilled_bytes().unwrap()
        );
    }
    Ok(())
}
