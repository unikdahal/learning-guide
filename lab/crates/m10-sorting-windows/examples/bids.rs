//! Top-K with heaps. Trace a bounded bid queue and compare offset plans.
//! Run from lab/: cargo run -p m10-sorting-windows --example bids
mod common;
use common::{Result, record};
use datafusion::prelude::*;
use std::{cmp::Reverse, collections::BinaryHeap};
#[tokio::main]
async fn main() -> Result<()> {
    println!("DataFusion {}", datafusion::DATAFUSION_VERSION);
    let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
    let bids = [
        (45, 7),
        (60, 9),
        (30, 4),
        (45, 3),
        (12, 1),
        (90, 5),
        (60, 2),
        (60, 8),
    ];
    let values = bids
        .iter()
        .map(|(amount, id)| format!("({amount},{id})"))
        .collect::<Vec<_>>()
        .join(",");
    ctx.sql(&format!(
        "CREATE TABLE bids AS SELECT * FROM (VALUES {values}) t(amount,id)"
    ))
    .await?
    .collect()
    .await?;
    for (name, limit, skip) in [
        ("Podium", 3, 0),
        ("Page", 3, 2),
        ("All", 9, 0),
        ("Edge", 5000, 0),
        ("Beyond", 5001, 0),
    ] {
        let sql = format!(
            "SELECT amount,id FROM bids ORDER BY amount DESC,id ASC LIMIT {limit} OFFSET {skip}"
        );
        record(&ctx, name, &sql).await?;
        let capacity = limit + skip;
        let mut heap = BinaryHeap::new();
        println!("Keep {capacity}\nBid (amount,id) | action | worst ID");
        for (amount, id) in bids {
            let bid = (Reverse(amount), id);
            let action = if heap.len() < capacity {
                heap.push(bid);
                "add"
            } else if bid < *heap.peek().unwrap() {
                *heap.peek_mut().unwrap() = bid;
                "replace"
            } else {
                "reject"
            };
            println!("({amount},{id}) | {action} | {}", heap.peek().unwrap().1);
        }
        let ids = heap
            .into_sorted_vec()
            .into_iter()
            .skip(skip)
            .map(|(_, id)| id)
            .collect::<Vec<_>>();
        let out = ctx.sql(&sql).await?.collect().await?;
        let mut actual = vec![];
        for b in out {
            for r in 0..b.num_rows() {
                actual.push(
                    datafusion::arrow::util::display::array_value_to_string(b.column(1), r)?
                        .parse::<i32>()?,
                );
            }
        }
        assert_eq!(actual, ids);
        println!("Returned IDs: {ids:?}");
    }
    Ok(())
}
