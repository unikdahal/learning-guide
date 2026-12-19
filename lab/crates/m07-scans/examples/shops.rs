//! Article: Partition pruning. Trace shop numbers supplied by Hive-style paths.
//! Run from lab/: cargo run -p m07-scans --example shops
//! Single directory: cargo run -p m07-scans --example shops -- --single
#[allow(dead_code)]
mod common;
#[path = "common/counters.rs"]
mod counters;
use common::{Result, observe, orders};
use datafusion::arrow::datatypes::DataType;
use datafusion::parquet::arrow::ArrowWriter;
use datafusion::prelude::*;
use std::fs::{self, File};

#[tokio::main]
async fn main() -> Result<()> {
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    let supplied = std::env::var_os("M07_DIR");
    let owned = supplied.is_none();
    let root = supplied
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join(format!("shops-{}", std::process::id())))
        .join("sales");
    let single = std::env::args().nth(1).as_deref() == Some("--single");
    if owned {
        fs::create_dir(root.parent().unwrap())?;
    }
    fs::create_dir(&root)?;
    let mut paths = vec![];
    for (shop, start, len) in [("01", 0, 1), ("1", 1, 3), ("2", 4, 6)] {
        let dir = root.join(format!("shop={shop}"));
        fs::create_dir(&dir)?;
        let path = dir.join("orders.parquet");
        let rows = orders().slice(start, len);
        let mut writer = ArrowWriter::try_new(File::create_new(&path)?, rows.schema(), None)?;
        writer.write(&rows)?;
        writer.close()?;
        paths.push(path);
        if single {
            break;
        }
    }
    let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
    let opts =
        ParquetReadOptions::default().table_partition_cols(vec![("shop".into(), DataType::Int64)]);
    ctx.register_parquet("orders", root.to_str().unwrap(), opts)
        .await?;
    for (label, suffix) in [
        ("All", ""),
        ("Equal", " WHERE shop = 1"),
        ("Range", " WHERE shop <= 1"),
        ("Second", " WHERE shop = 2"),
        ("Both", " WHERE shop = 2 AND units >= 5"),
        ("Either", " WHERE shop = 2 OR units >= 2"),
        ("Absent", " WHERE shop = 7"),
    ] {
        if single && !matches!(label, "All" | "Equal" | "Range") {
            continue;
        }
        let sql = format!("SELECT id, shop FROM orders{suffix} ORDER BY id");
        let out = observe(&ctx, label, &sql, counters::counters).await?;
        println!(
            "Result rows: {}",
            out.iter().map(|b| b.num_rows()).sum::<usize>()
        );
        for path in &paths {
            println!("Input: {}", path.strip_prefix(&root)?.display());
        }
    }
    if owned {
        for path in paths {
            fs::remove_file(&path)?;
            fs::remove_dir(path.parent().unwrap())?;
        }
        fs::remove_dir(&root)?;
        fs::remove_dir(root.parent().unwrap())?;
    }
    Ok(())
}
