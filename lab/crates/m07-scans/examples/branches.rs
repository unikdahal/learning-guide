//! Article: Branchless filter evaluation. Check two index writers against SQL.
//! Run from lab/: cargo run -p m07-scans --example branches
#[allow(dead_code)]
mod common;
#[path = "common/compact.rs"]
mod compact;
use common::{Result, record};
use compact::{CASES, conditional, pattern, predicated};
use datafusion::arrow::array::Int64Array;
use datafusion::prelude::*;

#[tokio::main]
async fn main() -> Result<()> {
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    let ctx = SessionContext::new();
    for label in CASES {
        let mask = pattern(label, 64);
        let rows = mask
            .iter()
            .enumerate()
            .map(|(i, b)| format!("({i},{b})"))
            .collect::<Vec<_>>()
            .join(",");
        let sql = format!(
            "SELECT pos FROM (VALUES {rows}) AS t(pos, keep_flag) WHERE keep_flag = 1 ORDER BY pos"
        );
        let batches = record(&ctx, label, &sql).await?;
        let positions = batches
            .iter()
            .flat_map(|b| {
                b.column(0)
                    .as_any()
                    .downcast_ref::<Int64Array>()
                    .unwrap()
                    .values()
                    .iter()
                    .map(|v| *v as u32)
            })
            .collect::<Vec<_>>();
        let mut out = vec![u32::MAX; mask.len()];
        let n = conditional(&mask, &mut out);
        assert_eq!(positions, out[..n]);
        out.fill(u32::MAX);
        let n = predicated(&mask, &mut out);
        assert_eq!(positions, out[..n]);
        println!("First eight writes (slot, position, used after):");
        let mut used = 0;
        for (i, &keep) in mask.iter().take(8).enumerate() {
            let slot = used;
            used += usize::from(keep != 0);
            println!("{slot}, {i}, {used} (flag {keep})");
        }
        println!("Both kernels: {n} positions");
    }
    Ok(())
}
