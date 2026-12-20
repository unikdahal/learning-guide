//! Lab: a vectorized hash aggregate in Rust. Merge local meter states and check each key against SQL.
//! Run from lab/: cargo run -p m09-aggregation --example vector
//! Measure from lab/: cargo run --release -p m09-aggregation --example vector -- --bench
mod common;
#[path = "common/vector_kernel.rs"]
mod vector_kernel;
use common::{Result, record};
use datafusion::{
    arrow::array::{ArrayRef, Int64Array, RecordBatch},
    datasource::MemTable,
    prelude::*,
};
use std::sync::Arc;
use vector_kernel::{Groups, Row, batch, column};

const SQL: &str = "SELECT meter, count(delta) AS n, sum(delta) AS net FROM readings GROUP BY meter ORDER BY meter NULLS FIRST";

fn fixtures() -> Vec<Vec<Vec<RecordBatch>>> {
    let a = batch(&[
        (Some(7), Some(5)),
        (Some(3), None),
        (Some(7), Some(-5)),
        (None, Some(4)),
    ]);
    let b = batch(&[
        (Some(3), None),
        (None, Some(2)),
        (Some(7), Some(6)),
        (Some(1), None),
    ]);
    let c = batch(&[(Some(1), Some(-2)), (Some(7), None)]);
    let empty = batch(&[]);
    vec![
        vec![vec![a.clone()], vec![b.clone()]],
        vec![vec![b.clone()], vec![a.clone()]],
        vec![vec![a.clone(), b.clone()], vec![c]],
        vec![vec![a], vec![empty.clone()]],
        vec![vec![empty.clone()], vec![empty]],
    ]
}

fn run(parts: &[Vec<RecordBatch>], trace: bool) -> Vec<Row> {
    let mut result = Groups::default();
    for (p, part) in parts.iter().enumerate() {
        let mut local = Groups::default();
        for batch in part {
            local.update(batch);
        }
        if trace {
            println!("P{p} batches: {}", part.len());
            for (id, (key, n, sum)) in local.rows().enumerate() {
                let show = |x: Option<i64>| x.map_or("NULL".to_string(), |v| v.to_string());
                println!("  ID {id}: key {} | n {n} | net {}", show(key), show(sum));
            }
        }
        result.merge(&local);
    }
    let mut output = result.rows().collect::<Vec<_>>();
    output.sort_unstable();
    output
}

async fn check(name: &str, parts: Vec<Vec<RecordBatch>>) -> Result<()> {
    let output = run(&parts, false);
    let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(2));
    ctx.register_table(
        "readings",
        Arc::new(MemTable::try_new(parts[0][0].schema(), parts.clone())?),
    )?;
    record(&ctx, name, SQL).await?;
    assert_eq!(output, run(&parts, true));
    let mut expected = vec![];
    for b in ctx.sql(SQL).await?.collect().await? {
        for ((k, n), sum) in column(&b, 0).iter().zip(column(&b, 1)).zip(column(&b, 2)) {
            expected.push((k, n.unwrap(), sum));
        }
    }
    assert_eq!(output, expected);
    println!("SQL match: {} groups", output.len());
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    if std::env::args().any(|s| s == "--bench") {
        vector_kernel::bench();
        return Ok(());
    }
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    for (name, parts) in ["Overlap", "Reverse", "Batches", "Zero", "Empty"]
        .into_iter()
        .zip(fixtures())
    {
        check(name, parts).await?;
    }
    Ok(())
}

#[test]
fn cancellation_is_not_missing() {
    let cases = fixtures();
    let rows = run(&cases[3], false);
    assert_eq!(
        rows,
        vec![
            (None, 1, Some(4)),
            (Some(3), 0, None),
            (Some(7), 2, Some(0))
        ]
    );
}

#[test]
fn partition_order_and_empty_input() {
    let cases = fixtures();
    assert_eq!(run(&cases[0], false), run(&cases[1], false));
    assert!(run(&cases[4], false).is_empty());
}

#[tokio::test]
async fn matches_sql() -> Result<()> {
    for parts in fixtures() {
        check("test", parts).await?;
    }
    Ok(())
}

#[test]
fn partial_merge_order_does_not_change_many_batches() {
    let mut parts = vec![vec![]; 3];
    for i in 0..18 {
        let rows = (0..35)
            .map(|j| {
                let index = (i * 35 + j) as i64;
                (
                    (index % 11 != 0).then_some(index % 19),
                    (index % 7 != 0).then_some(index % 23 - 11),
                )
            })
            .collect::<Vec<_>>();
        parts[i % 3].push(batch(&rows));
    }
    let expected = run(&parts, false);
    parts.reverse();
    for batches in &mut parts {
        batches.reverse();
    }
    assert_eq!(run(&parts, false), expected);
}
