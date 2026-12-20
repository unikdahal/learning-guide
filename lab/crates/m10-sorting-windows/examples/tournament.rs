//! K-way merge with tournament trees. Trace four leaves and compare DataFusion tie policies.
//! Run from lab/: cargo run -p m10-sorting-windows --example tournament
use datafusion::{
    arrow::{
        array::{ArrayRef, Int64Array, RecordBatch},
        util::pretty::pretty_format_batches,
    },
    datasource::MemTable,
    physical_plan::{collect, displayable, sorts::sort_preserving_merge::SortPreservingMergeExec},
    prelude::*,
};
use std::sync::Arc;

// Four leaves. None sorts after every live key, including i64::MAX.
fn trace(runs: &[Vec<i64>]) -> Vec<i64> {
    let mut pos = [0; 4];
    let key = |i: usize, pos: &[usize; 4]| runs[i].get(pos[i]).map(|&v| (v, i));
    let mut lost = [usize::MAX; 4];
    let mut matches = 0;
    let mut adjust = |mut w: usize, lost: &mut [usize; 4], pos: &[usize; 4]| {
        let mut node = (4 + w) / 2;
        while node != 0 {
            let other = lost[node];
            if other == usize::MAX {
                lost[node] = w;
                return;
            }
            matches += 1;
            if let Some(b) = key(other, pos)
                && key(w, pos).is_none_or(|a| b < a)
            {
                std::mem::swap(&mut w, &mut lost[node]);
            }
            node /= 2;
        }
        lost[0] = w;
    };
    for i in 0..4 {
        adjust(i, &mut lost, &pos);
    }
    let mut result = vec![];
    println!("key | winner | final left right");
    while let Some((v, i)) = key(lost[0], &pos) {
        println!("{v} | {i} | {} {} {}", lost[1], lost[2], lost[3]);
        result.push(v);
        pos[i] += 1;
        adjust(i, &mut lost, &pos);
    }
    println!("Matches including exhaustion: {matches}");
    result
}
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    for (name, runs, explicit) in [
        (
            "Weave",
            [vec![1, 9], vec![3, 7], vec![2, 6], vec![4, 8]],
            false,
        ),
        (
            "Ties",
            [vec![2, 2, 2], vec![2, 2], vec![2, 2], vec![2]],
            false,
        ),
        (
            "Explicit",
            [vec![2, 2, 2], vec![2, 2], vec![2, 2], vec![2]],
            true,
        ),
        ("Empty", [vec![1, 5], vec![], vec![1, 3], vec![2]], false),
    ] {
        let mut parts = vec![];
        for (i, run) in runs.iter().enumerate() {
            let b = RecordBatch::try_from_iter_with_nullable([
                (
                    "tick",
                    Arc::new(Int64Array::from(run.clone())) as ArrayRef,
                    false,
                ),
                (
                    "lane",
                    Arc::new(Int64Array::from(vec![i as i64; run.len()])),
                    false,
                ),
            ])?;
            parts.push(vec![b]);
        }
        let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(4));
        ctx.register_table(
            "events",
            Arc::new(MemTable::try_new(parts[0][0].schema(), parts)?),
        )?;
        let sql = if explicit {
            "SELECT tick,lane FROM events ORDER BY tick,lane"
        } else {
            "SELECT tick,lane FROM events ORDER BY tick"
        };
        let df = ctx.sql(sql).await?;
        let plan = df.create_physical_plan().await?;
        println!(
            "=== {name}\n{sql}\n-- before\n{}",
            df.logical_plan().display_indent()
        );
        println!("-- after\n{}", df.into_optimized_plan()?.display_indent());
        println!("-- physical\n{}", displayable(plan.as_ref()).indent(false));
        let out = collect(plan.clone(), ctx.task_ctx()).await?;
        println!("-- result\n{}\n-- full", pretty_format_batches(&out)?);
        let merge = plan.downcast_ref::<SortPreservingMergeExec>().unwrap();
        let stable = SortPreservingMergeExec::new(merge.expr().clone(), merge.input().clone())
            .with_round_robin_repartition(false);
        let fixed = collect(Arc::new(stable), ctx.task_ctx()).await?;
        for (i, run) in runs.iter().enumerate() {
            println!("Lane {i}: {run:?}");
        }
        let expected = trace(&runs);
        assert_eq!(expected, m10_sorting_windows::loser_tree_merge(&runs));
        for (policy, data) in [("Default", out), ("Input order", fixed)] {
            let mut ticks = vec![];
            let mut lanes = vec![];
            for batch in data {
                let col = |i| {
                    batch
                        .column(i)
                        .as_any()
                        .downcast_ref::<Int64Array>()
                        .unwrap()
                        .values()
                };
                ticks.extend_from_slice(col(0));
                lanes.extend_from_slice(col(1));
            }
            assert_eq!(ticks, expected);
            println!("{policy}: {lanes:?}");
        }
    }
    Ok(())
}
