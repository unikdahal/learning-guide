//! Article: Async I/O and prefetching. Plan six files at different partition counts.
//! Run from lab/: cargo run -p m07-scans --example ahead
//! Without statistics: cargo run -p m07-scans --example ahead -- --plain
#[allow(dead_code)]
mod common;
#[path = "common/counters.rs"]
mod counters;
use common::{Result, observe, orders};
use datafusion::parquet::arrow::ArrowWriter;
use datafusion::parquet::file::properties::{EnabledStatistics, WriterProperties};
use datafusion::prelude::*;
use std::fs::{self, File};

#[tokio::main]
async fn main() -> Result<()> {
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    let supplied = std::env::var_os("M07_DIR");
    let owned = supplied.is_none();
    let root = supplied
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join(format!("ahead-{}", std::process::id())));
    if owned {
        fs::create_dir(&root)?;
    }
    let plain = std::env::args().nth(1).as_deref() == Some("--plain");
    let mut paths = vec![];
    for i in 0..6 {
        let path = root.join(format!("batch{i}.parquet"));
        let batch = orders().slice(i, 1);
        let mut writer = ArrowWriter::try_new(
            File::create_new(&path)?,
            batch.schema(),
            Some(
                WriterProperties::builder()
                    .set_statistics_enabled(if plain {
                        EnabledStatistics::None
                    } else {
                        EnabledStatistics::Page
                    })
                    .build(),
            ),
        )?;
        writer.write(&batch)?;
        writer.close()?;
        paths.push(path);
    }
    for (label, n) in [("One", 1), ("Two", 2), ("Four", 4), ("Eight", 8)] {
        if plain && n != 4 {
            continue;
        }
        let label = if plain { "Plain" } else { label };
        let config = SessionConfig::new()
            .with_target_partitions(n)
            .with_repartition_file_scans(false);
        let ctx = SessionContext::new_with_config(config);
        ctx.register_parquet(
            "orders",
            root.to_str().unwrap(),
            ParquetReadOptions::default(),
        )
        .await?;
        let sql = "SELECT id, city FROM orders ORDER BY id";
        observe(&ctx, label, sql, counters::counters).await?;
        println!("Target partitions: {n}");
        println!("Input files: {}", paths.len());
    }
    if owned {
        for path in paths {
            fs::remove_file(path)?;
        }
        fs::remove_dir(root)?;
    }
    Ok(())
}
