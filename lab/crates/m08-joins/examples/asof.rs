//! Article: "As-of joins" (programs from its "Worked example", "Measured" and "In real engines" sections).
//! For each trade, the latest quote of the same symbol at or before the trade's time (and NULL if there is none).
//! 1. Traced on 6 trades and 7 quotes of two symbols: both sides sorted by (symbol, time), and one forward merge.
//! 2. At scale: 4,194,304 trades and 4,194,304 quotes over 1,024 symbols, by sort and merge, and by hashing the quotes
//!    by symbol and binary-searching each trade's time; at 65,536 rows a side, also by scanning every quote of the
//!    trade's symbol, and by the usual SQL rewrite (an inequality join, then the latest quote per trade).
//! 3. DataFusion 56: its ASOF JOIN (AsOfJoinExec) against the rewrite, with the same answers.
//!
//! Run: cargo run --release -p m08-joins --example asof
use std::collections::HashMap;
use std::hint::black_box;
use std::sync::Arc;
use std::time::{Duration, Instant};

use datafusion::arrow::array::{ArrayRef, Int64Array};
use datafusion::arrow::datatypes::{DataType, Field, Schema};
use datafusion::arrow::record_batch::RecordBatch;
use datafusion::datasource::MemTable;
use datafusion::error::Result;
use datafusion::physical_plan::{ExecutionPlan, collect};
use datafusion::prelude::*;
use labkit::timing::Summary;

/// splitmix64 of (i, k): a well-mixed 64-bit value for row i of stream k.
fn rand(i: u64, k: u64) -> u64 {
    let mut z = i
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(k.wrapping_mul(0xD1B5_4A32_D192_ED03));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

/// (symbol, time, payload)
type Row = (i64, i64, i64);

/// (trades with a quote, sum of their quote prices): the join's answer.
type Digest = (u64, u64);

fn add(d: &mut Digest, price: Option<i64>) {
    if let Some(p) = price {
        d.0 += 1;
        d.1 = d.1.wrapping_add(p as u64);
    }
}

/// Sort both sides by (symbol, time) and merge: the quote cursor only moves forward.
fn sort_merge(trades: &[Row], quotes: &[Row], trace: Option<(&[&str], &[&str])>) -> Digest {
    let mut t: Vec<(Row, usize)> = trades.iter().copied().zip(0..).collect();
    let mut q: Vec<(Row, usize)> = quotes.iter().copied().zip(0..).collect();
    t.sort_unstable_by_key(|r| (r.0.0, r.0.1));
    q.sort_unstable_by_key(|r| (r.0.0, r.0.1));
    let mut d = (0, 0);
    let mut j = 0;
    for &((sym, time, _), ti) in &t {
        // Skip quotes of smaller symbols, then advance through this symbol's quotes up to the trade's time.
        while j < q.len() && q[j].0.0 < sym {
            j += 1;
        }
        let mut best = None;
        let mut k = j;
        while k < q.len() && q[k].0.0 == sym && q[k].0.1 <= time {
            best = Some(k);
            k += 1;
        }
        // The next trade of the same symbol is no earlier, so the cursor can start from the best quote found.
        if let Some(b) = best {
            j = b;
        }
        add(&mut d, best.map(|b| q[b].0.2));
        if let Some((tn, qn)) = trace {
            match best {
                Some(b) => println!(
                    "TRACE {} ({sym}, t={time}): latest quote at or before it is {} (t={}, price {})",
                    tn[ti], qn[q[b].1], q[b].0.1, q[b].0.2
                ),
                None => println!(
                    "TRACE {} ({sym}, t={time}): no quote of symbol {sym} at or before it: NULL",
                    tn[ti]
                ),
            }
        }
    }
    d
}

/// Hash the quotes by symbol, each symbol's quotes sorted by time; binary-search every trade, in any order.
fn hash_search(trades: &[Row], quotes: &[Row]) -> Digest {
    let mut by_sym: HashMap<i64, Vec<(i64, i64)>> = HashMap::new();
    for &(s, t, p) in quotes {
        by_sym.entry(s).or_default().push((t, p));
    }
    for v in by_sym.values_mut() {
        v.sort_unstable();
    }
    let mut d = (0, 0);
    for &(s, t, _) in trades {
        let price = by_sym.get(&s).and_then(|v| {
            let i = v.partition_point(|&(qt, _)| qt <= t);
            (i > 0).then(|| v[i - 1].1)
        });
        add(&mut d, price);
    }
    d
}

/// For every trade, scan every quote of its symbol.
fn scan_symbol(trades: &[Row], quotes: &[Row]) -> Digest {
    let mut by_sym: HashMap<i64, Vec<(i64, i64)>> = HashMap::new();
    for &(s, t, p) in quotes {
        by_sym.entry(s).or_default().push((t, p));
    }
    let mut d = (0, 0);
    for &(s, t, _) in trades {
        let best = by_sym
            .get(&s)
            .and_then(|v| v.iter().filter(|q| q.0 <= t).max_by_key(|q| q.0))
            .map(|q| q.1);
        add(&mut d, best);
    }
    d
}

fn traced() {
    let tn = ["t1", "t2", "t3", "t4", "t5", "t6"];
    let qn = ["q1", "q2", "q3", "q4", "q5", "q6", "q7"];
    // Symbols 1 and 2; times in seconds; prices.
    let trades: Vec<Row> = vec![
        (1, 5, 0),
        (2, 4, 0),
        (1, 12, 0),
        (2, 1, 0),
        (1, 9, 0),
        (2, 20, 0),
    ];
    let quotes: Vec<Row> = vec![
        (1, 3, 101),
        (2, 2, 55),
        (1, 8, 102),
        (1, 10, 103),
        (2, 15, 57),
        (1, 1, 100),
        (2, 6, 56),
    ];
    println!("== As-of join, traced: latest quote of the same symbol at or before each trade");
    let d = sort_merge(&trades, &quotes, Some((&tn, &qn)));
    assert_eq!(d, scan_symbol(&trades, &quotes));
    println!(
        "RESULT matched {} | price sum {} | agrees with scanning every quote",
        d.0, d.1
    );
}

/// Rows of (symbol, time, payload). Trades get their row number as payload (a unique id); quotes a price.
fn data(n: usize, syms: u64, k: u64, ids: bool) -> Vec<Row> {
    (0..n as u64)
        .map(|i| {
            let p = if ids {
                i as i64
            } else {
                (rand(i, k + 2) % 10_000) as i64
            };
            // Quote times are distinct (an odd multiplier permutes [0, 2^30)), so "the latest quote" is never a tie.
            let t = if ids {
                rand(i, k + 1) % (1 << 30)
            } else {
                i.wrapping_mul(2_654_435_761) % (1 << 30)
            };
            ((rand(i, k) % syms) as i64, t as i64, p)
        })
        .collect()
}

fn time<F: FnMut() -> Digest>(runs: usize, mut f: F) -> (Digest, Duration) {
    let mut d = (0, 0);
    let v: Vec<Duration> = (0..runs)
        .map(|_| {
            let t = Instant::now();
            d = black_box(f());
            t.elapsed()
        })
        .collect();
    (d, Summary::of(&v).median)
}

fn scale(runs: usize) {
    println!("\n== At scale");
    for (n, syms) in [(65_536usize, 64u64), (4_194_304, 1024)] {
        let (trades, quotes) = (data(n, syms, 1, true), data(n, syms, 11, false));
        let (d, tm) = time(runs, || sort_merge(&trades, &quotes, None));
        let (d2, th) = time(runs, || hash_search(&trades, &quotes));
        assert_eq!(d, d2);
        let scan = if n <= 65_536 {
            let (d3, t3) = time(runs, || scan_symbol(&trades, &quotes));
            assert_eq!(d, d3);
            format!("{:.1} ms", ms(t3))
        } else {
            "-".to_string()
        };
        println!(
            "ASOF rows {n} | symbols {syms} | matched {} | sort and merge {:.1} ms | hash and binary search {:.1} ms | scan the symbol's quotes {scan}",
            d.0,
            ms(tm),
            ms(th)
        );
    }
}

fn find(plan: &Arc<dyn ExecutionPlan>, names: &[&'static str]) -> Option<&'static str> {
    if let Some(n) = names.iter().find(|n| plan.name() == **n) {
        return Some(n);
    }
    plan.children().into_iter().find_map(|c| find(c, names))
}

async fn datafusion(runs: usize) -> Result<()> {
    println!("\n== DataFusion 56, one partition");
    let table = |rows: &[Row], p: &str| -> Result<Arc<MemTable>> {
        let schema = Arc::new(Schema::new(vec![
            Field::new("sym", DataType::Int64, false),
            Field::new("ts", DataType::Int64, false),
            Field::new(p, DataType::Int64, false),
        ]));
        let batches = rows
            .chunks(8192)
            .map(|c| {
                RecordBatch::try_new(
                    Arc::clone(&schema),
                    vec![
                        Arc::new(Int64Array::from(c.iter().map(|r| r.0).collect::<Vec<_>>()))
                            as ArrayRef,
                        Arc::new(Int64Array::from(c.iter().map(|r| r.1).collect::<Vec<_>>())),
                        Arc::new(Int64Array::from(c.iter().map(|r| r.2).collect::<Vec<_>>())),
                    ],
                )
            })
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(Arc::new(MemTable::try_new(schema, vec![batches])?))
    };
    let ops = [
        "AsOfJoinExec",
        "HashJoinExec",
        "NestedLoopJoinExec",
        "SortMergeJoinExec",
    ];
    for (n, syms) in [(65_536usize, 64u64), (4_194_304, 1024)] {
        let (trades, quotes) = (data(n, syms, 1, true), data(n, syms, 11, false));
        let expect = hash_search(&trades, &quotes);
        let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
        ctx.register_table("trades", table(&trades, "id")?)?;
        ctx.register_table("quotes", table(&quotes, "price")?)?;
        let asof = "SELECT count(q.price), sum(q.price) FROM trades t ASOF JOIN quotes q \
                    MATCH_CONDITION (t.ts >= q.ts) ON t.sym = q.sym";
        // The rewrite without ASOF: join each trade to every earlier quote of its symbol, keep the latest.
        let rewrite = "SELECT count(price), sum(price) FROM (\
                         SELECT t.id, first_value(q.price ORDER BY q.ts DESC) AS price FROM trades t \
                         LEFT JOIN quotes q ON t.sym = q.sym AND q.ts <= t.ts GROUP BY t.id)";
        let queries: Vec<(&str, &str)> = if n <= 65_536 {
            vec![("ASOF JOIN", asof), ("rewrite", rewrite)]
        } else {
            vec![("ASOF JOIN", asof)]
        };
        for (label, sql) in queries {
            let mut times = Vec::new();
            let mut op = "";
            for _ in 0..runs {
                let plan = ctx.sql(sql).await?.create_physical_plan().await?;
                op = find(&plan, &ops).unwrap_or("?");
                let t = Instant::now();
                let out = collect(Arc::clone(&plan), ctx.task_ctx()).await?;
                times.push(t.elapsed());
                let c = out[0]
                    .column(0)
                    .as_any()
                    .downcast_ref::<Int64Array>()
                    .expect("count")
                    .value(0);
                let s = out[0]
                    .column(1)
                    .as_any()
                    .downcast_ref::<Int64Array>()
                    .expect("sum")
                    .value(0);
                assert_eq!((c as u64, s as u64), expect, "{label}");
            }
            println!(
                "DATAFUSION {label} | rows {n} | {op} | {:.1} ms",
                ms(Summary::of(&times).median)
            );
        }
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    traced();
    scale(3);
    datafusion(3).await?;
    Ok(())
}
