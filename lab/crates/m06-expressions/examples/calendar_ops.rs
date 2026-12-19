//! Article: "Date and timestamp arithmetic". Measure elapsed hours across calendar boundaries.
//! Run from lab/: cargo run -p m06-expressions --example calendar_ops
mod common;

use datafusion::error::Result;
use datafusion::prelude::*;

#[tokio::main]
async fn main() -> Result<()> {
    let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    ctx.sql("SET datafusion.execution.time_zone = 'America/New_York'")
        .await?;
    let setup = "CREATE TABLE events (id BIGINT, stamp VARCHAR) AS VALUES (1,'2024-03-09 12:00:00-05:00'),(2,'2024-11-02 12:00:00-04:00'),(3,'2024-01-31 12:00:00-05:00'),(4,'2024-01-30 12:00:00-05:00'),(5,NULL)";
    println!("{setup}");
    ctx.sql(setup).await?;
    use datafusion::arrow::array::TimestampNanosecondArray;
    for (name, expr) in [
        ("Day", "t + INTERVAL '1' DAY"),
        ("Hours", "t + INTERVAL '24' HOUR"),
        ("Month", "t + INTERVAL '1' MONTH"),
        ("Back", "t + INTERVAL '1' MONTH - INTERVAL '1' MONTH"),
        ("Twice", "t + INTERVAL '1' MONTH + INTERVAL '1' MONTH"),
        ("Together", "t + INTERVAL '2' MONTH"),
    ] {
        let sql = format!(
            "SELECT id, t, {expr} AS finish FROM (SELECT id, CAST(stamp AS TIMESTAMP WITH TIME ZONE) AS t FROM events) e ORDER BY id"
        );
        let output = common::record(&ctx, name, &sql).await?;
        let timestamps = |i| {
            output
                .column(i)
                .as_any()
                .downcast_ref::<TimestampNanosecondArray>()
                .unwrap()
        };
        println!("Type: {}", output.column(2).data_type());
        for (i, (a, b)) in timestamps(1).iter().zip(timestamps(2).iter()).enumerate() {
            if let (Some(a), Some(b)) = (a, b) {
                println!(
                    "ID {}: {} hours",
                    i + 1,
                    (b - a) as f64 / 3_600_000_000_000.0
                );
            } else {
                println!("ID {}: NULL", i + 1);
            }
        }
    }
    Ok(())
}
