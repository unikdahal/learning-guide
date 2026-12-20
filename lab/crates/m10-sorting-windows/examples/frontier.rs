//! Dynamic filters from top-K. Inspect runtime pruning on three Parquet layouts.
//! Run from lab/: cargo run -p m10-sorting-windows --example frontier
mod common;
use common::{Result, record};
use datafusion::{
    arrow::array::{ArrayRef, Int64Array, RecordBatch},
    parquet::arrow::ArrowWriter,
    prelude::*,
};
use std::{
    fs::{File, remove_file},
    sync::Arc,
};
const GROUP: i64 = 8192;
const GROUPS: i64 = 32;
fn batch(mode: &str, g: i64) -> Result<RecordBatch> {
    let ids = Int64Array::from_iter_values((0..GROUP).map(|j| match mode {
        "Late" => g * GROUP + j,
        "Spread" => j * GROUPS + g,
        _ => (GROUPS - 1 - g) * GROUP + j,
    }));
    Ok(RecordBatch::try_from_iter_with_nullable([(
        "score",
        Arc::new(ids) as ArrayRef,
        false,
    )])?)
}
#[tokio::main]
async fn main() -> Result<()> {
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    for name in ["Off", "Early", "Late", "Spread"] {
        let path = std::env::temp_dir().join(format!("scores-{}.parquet", std::process::id()));
        let mut writer =
            ArrowWriter::try_new(File::create_new(&path)?, batch(name, 0)?.schema(), None)?;
        for g in 0..GROUPS {
            writer.write(&batch(name, g)?)?;
            writer.flush()?;
        }
        let meta = writer.close()?;
        let mut config = SessionConfig::new()
            .with_target_partitions(1)
            .with_batch_size(GROUP as usize);
        config
            .options_mut()
            .optimizer
            .enable_topk_dynamic_filter_pushdown = name != "Off";
        let ctx = SessionContext::new_with_config(config);
        ctx.register_parquet(
            "scores",
            path.to_str().unwrap(),
            ParquetReadOptions::default(),
        )
        .await?;
        let plan = record(
            &ctx,
            name,
            "SELECT score FROM scores ORDER BY score DESC LIMIT 3",
        )
        .await?;
        let mut scan = plan;
        while !scan.children().is_empty() {
            scan = scan.children()[0].clone();
        }
        let m = scan.metrics().unwrap();
        println!(
            "Groups: {}\nScan rows: {}",
            meta.num_row_groups(),
            m.output_rows().unwrap()
        );
        for metric in ["row_groups_pruned_dynamic_filter", "bytes_scanned"] {
            println!("{metric}: {}", m.sum_by_name(metric).unwrap().as_usize());
        }
        remove_file(path)?;
    }
    Ok(())
}
