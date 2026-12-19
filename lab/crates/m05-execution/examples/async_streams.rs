//! Article: "Async streams as an execution model" (programs from its "Worked example" and "In Rust" sections).
//! DataFusion 56 runs each partition of a plan as an async stream on a Tokio runtime. A custom source,
//! registered as a streaming table, shows what that gives and what it doesn't:
//!   1. waiting overlaps: a source that waits (as for object storage) with `.await` lets other partitions
//!      run, while one that blocks its thread does not;
//!   2. cancellation: dropping a running query stops it at its next yield point;
//!   3. no preemption: a task yields only between batches, so a slow batch (here, a deliberately slow UDF)
//!      holds its thread, delaying other tasks on the runtime and cancellation; a separate runtime helps.
//!
//! Run: cargo run --release -p m05-execution --example async_streams
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use datafusion::arrow::array::{Array, ArrayRef, Int64Array};
use datafusion::arrow::datatypes::{DataType, Field, Schema, SchemaRef};
use datafusion::arrow::record_batch::RecordBatch;
use datafusion::catalog::streaming::StreamingTable;
use datafusion::error::Result;
use datafusion::execution::TaskContext;
use datafusion::logical_expr::{ColumnarValue, ScalarUDF, Volatility, create_udf};
use datafusion::physical_plan::SendableRecordBatchStream;
use datafusion::physical_plan::stream::RecordBatchStreamAdapter;
use datafusion::physical_plan::streaming::PartitionStream;
use datafusion::prelude::*;
use labkit::timing::Summary;

// ---------------------------------------------------------------- a source with a configurable wait

/// When tracing is on: the start of the run, and each wait as (partition, start ms, end ms).
type Trace = Option<(Instant, Vec<(usize, f64, f64)>)>;
static TRACE: std::sync::Mutex<Trace> = std::sync::Mutex::new(None);

fn record(part: usize, t0: Instant, t1: Instant) {
    if let Some((epoch, v)) = TRACE.lock().expect("lock").as_mut() {
        v.push((part, ms(t0 - *epoch), ms(t1 - *epoch)));
    }
}

/// What the source does before producing each batch.
#[derive(Debug, Clone, Copy)]
enum Wait {
    /// Nothing: batches are computed in memory, so the stream never returns Pending.
    None,
    /// Waits like a network read: `tokio::time::sleep(d).await`, which returns Pending and frees the thread.
    Async(Duration),
    /// Waits by blocking the thread: `std::thread::sleep(d)`, which the runtime can't see.
    Blocking(Duration),
}

#[derive(Debug)]
struct Source {
    schema: SchemaRef,
    part: usize,
    batches: usize,
    rows: usize,
    wait: Wait,
    produced: Arc<AtomicUsize>,
}

fn schema() -> SchemaRef {
    Arc::new(Schema::new(vec![
        Field::new("k", DataType::Int64, false),
        Field::new("v", DataType::Int64, false),
    ]))
}

impl PartitionStream for Source {
    fn schema(&self) -> &SchemaRef {
        &self.schema
    }
    fn execute(&self, _ctx: Arc<TaskContext>) -> SendableRecordBatchStream {
        let (schema, part, batches, rows, wait, produced) = (
            Arc::clone(&self.schema),
            self.part,
            self.batches,
            self.rows,
            self.wait,
            Arc::clone(&self.produced),
        );
        let s2 = Arc::clone(&schema);
        let stream = futures::stream::unfold(0usize, move |i| {
            let (schema, produced) = (Arc::clone(&s2), Arc::clone(&produced));
            async move {
                if i == batches {
                    return None;
                }
                let t0 = Instant::now();
                match wait {
                    Wait::None => {}
                    Wait::Async(d) => tokio::time::sleep(d).await,
                    Wait::Blocking(d) => std::thread::sleep(d),
                }
                if !matches!(wait, Wait::None) {
                    record(part, t0, Instant::now());
                }
                let start = ((part * batches + i) * rows) as i64;
                let k: ArrayRef = Arc::new(Int64Array::from_iter_values(
                    (start..start + rows as i64).map(|r| (r * 7919) % 1_000_003),
                ));
                let v: ArrayRef = Arc::new(Int64Array::from_iter_values(
                    (start..start + rows as i64).map(|r| r % 100),
                ));
                produced.fetch_add(1, Ordering::Relaxed);
                Some((
                    RecordBatch::try_new(schema, vec![k, v]).map_err(Into::into),
                    i + 1,
                ))
            }
        });
        Box::pin(RecordBatchStreamAdapter::new(schema, stream))
    }
}

/// A session with a table `t` of `parts` partitions, each `batches` batches of `rows` rows.
fn session(
    parts: usize,
    batches: usize,
    rows: usize,
    wait: Wait,
    produced: &Arc<AtomicUsize>,
) -> Result<SessionContext> {
    let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(parts));
    ctx.register_udf(burn());
    let sources: Vec<Arc<dyn PartitionStream>> = (0..parts)
        .map(|part| {
            Arc::new(Source {
                schema: schema(),
                part,
                batches,
                rows,
                wait,
                produced: Arc::clone(produced),
            }) as Arc<dyn PartitionStream>
        })
        .collect();
    ctx.register_table("t", Arc::new(StreamingTable::try_new(schema(), sources)?))?;
    Ok(ctx)
}

const SUM: &str = "SELECT count(*) AS n, sum(v) AS s FROM t";
const GROUP: &str = "SELECT k, sum(v) AS s FROM t GROUP BY k";
/// The same scan, with a UDF that spends about 20 ms on each batch of 8,192 rows.
const SLOW: &str = "SELECT sum(burn(v)) AS s FROM t";

/// `burn(v)`: a deliberately slow function, a chain of 2,500 dependent multiply-adds per value.
fn burn() -> ScalarUDF {
    create_udf(
        "burn",
        vec![DataType::Int64],
        DataType::Int64,
        Volatility::Immutable,
        Arc::new(|args: &[ColumnarValue]| {
            let arrays = ColumnarValue::values_to_arrays(args)?;
            let v = arrays[0]
                .as_any()
                .downcast_ref::<Int64Array>()
                .expect("Int64");
            let out = Int64Array::from_iter_values(v.values().iter().map(|&x| {
                let mut h = x as u64;
                for _ in 0..2500 {
                    h = h
                        .wrapping_mul(6_364_136_223_846_793_005)
                        .wrapping_add(1_442_695_040_888_963_407);
                }
                (h >> 1) as i64
            }));
            Ok(ColumnarValue::Array(Arc::new(out) as ArrayRef))
        }),
    )
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("runtime")
}

fn main() -> Result<()> {
    let rt = runtime();
    let runs = 7;

    // 1. Waiting: 200 batches in all, 4 ms of waiting before each, spread over more and more partitions.
    let total_batches = 200;
    let wait = Duration::from_millis(4);
    println!(
        "== waiting: {total_batches} batches of 8,192 rows, {} ms of waiting per batch, 2 runtime threads",
        ms(wait)
    );
    for parts in [1, 2, 4, 8, 20, 50] {
        let mut row = Vec::new();
        for (label, w) in [
            ("await", Wait::Async(wait)),
            ("block", Wait::Blocking(wait)),
        ] {
            let mut times = Vec::new();
            for _ in 0..runs.min(5) {
                let produced = Arc::new(AtomicUsize::new(0));
                let t = rt.block_on(async {
                    let ctx = session(parts, total_batches / parts, 8192, w, &produced)?;
                    let df = ctx.sql(SUM).await?;
                    let t = Instant::now();
                    df.collect().await?;
                    Ok::<_, datafusion::error::DataFusionError>(t.elapsed())
                })?;
                assert_eq!(produced.load(Ordering::Relaxed), total_batches);
                times.push(t);
            }
            row.push(format!("{label} {:.1} ms", ms(Summary::of(&times).median)));
        }
        println!("WAIT partitions {parts} | {}", row.join(" | "));
    }
    // One traced run of each with 8 partitions: when each partition was waiting.
    for (label, w) in [
        ("await", Wait::Async(wait)),
        ("block", Wait::Blocking(wait)),
    ] {
        let produced = Arc::new(AtomicUsize::new(0));
        let ctx = session(8, total_batches / 8, 8192, w, &produced)?;
        rt.block_on(async {
            let df = ctx.sql(SUM).await?;
            *TRACE.lock().expect("lock") = Some((Instant::now(), Vec::new()));
            df.collect().await?;
            Ok::<_, datafusion::error::DataFusionError>(())
        })?;
        let (_, events) = TRACE.lock().expect("lock").take().expect("trace");
        for (part, a, b) in events {
            println!("TRACE {label} {part} {a:.2} {b:.2}");
        }
    }
    println!();

    // 2 and 3. Cancellation and fairness. A heartbeat task wants to run every millisecond; a query runs at the
    //    same time and is aborted after 100 ms. Measured: the longest gap between heartbeats while the query ran,
    //    how long the abort took to take effect, and how many batches the source produced after it.
    println!(
        "== cancelling and sharing: abort the query after 100 ms; a heartbeat task sleeps 1 ms in a loop"
    );
    let query_rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .expect("runtime");
    let cases: [(&str, &str, bool); 3] = [
        ("GROUP BY, same runtime", GROUP, false),
        ("slow UDF, same runtime", SLOW, false),
        ("slow UDF, on its own 1-thread runtime", SLOW, true),
    ];
    for (label, sql, separate) in cases {
        let (mut gaps, mut stops, mut extras) = (Vec::new(), Vec::new(), Vec::new());
        for _ in 0..runs {
            let produced = Arc::new(AtomicUsize::new(0));
            let done = Arc::new(AtomicBool::new(false));
            let (gap, stop, extra) = rt.block_on(async {
                let ctx = session(2, 1500, 8192, Wait::None, &produced)?;
                let df = ctx.sql(sql).await?;
                let d2 = Arc::clone(&done);
                let beat = tokio::spawn(async move {
                    let mut worst = Duration::ZERO;
                    let mut last = Instant::now();
                    while !d2.load(Ordering::Relaxed) {
                        tokio::time::sleep(Duration::from_millis(1)).await;
                        let now = Instant::now();
                        worst = worst.max(now - last);
                        last = now;
                    }
                    worst
                });
                let query = async move { df.collect().await.map(|b| b.len()) };
                let handle = if separate {
                    query_rt.spawn(query)
                } else {
                    tokio::spawn(query)
                };
                tokio::time::sleep(Duration::from_millis(100)).await;
                let at_abort = produced.load(Ordering::Relaxed);
                handle.abort();
                let t = Instant::now();
                let _ = handle.await;
                let stop = t.elapsed();
                // Spawned partition tasks stop at their own next yield; wait until the source goes quiet.
                let mut last = produced.load(Ordering::Relaxed);
                loop {
                    tokio::time::sleep(Duration::from_millis(30)).await;
                    let now = produced.load(Ordering::Relaxed);
                    if now == last {
                        break;
                    }
                    last = now;
                }
                done.store(true, Ordering::Relaxed);
                let gap = beat.await.expect("join");
                Ok::<_, datafusion::error::DataFusionError>((gap, stop, last - at_abort))
            })?;
            gaps.push(gap);
            stops.push(stop);
            extras.push(extra);
        }
        extras.sort_unstable();
        let (g, st) = (Summary::of(&gaps), Summary::of(&stops));
        println!(
            "SHARE {label} | longest heartbeat gap {:.1} ms (min {:.1}, max {:.1}) | abort took effect after {:.2} ms (min {:.2}, max {:.2}) | batches after the abort: {}",
            ms(g.median),
            ms(g.min),
            ms(g.max),
            ms(st.median),
            ms(st.min),
            ms(st.max),
            extras[extras.len() / 2]
        );
    }
    // How long one batch takes in each query, for reference: run each to completion on 1 partition.
    for (label, sql, batches) in [("GROUP BY", GROUP, 200), ("slow UDF", SLOW, 20)] {
        let mut times = Vec::new();
        for _ in 0..3 {
            let produced = Arc::new(AtomicUsize::new(0));
            times.push(rt.block_on(async {
                let ctx = session(1, batches, 8192, Wait::None, &produced)?;
                let df = ctx.sql(sql).await?;
                let t = Instant::now();
                df.collect().await?;
                Ok::<_, datafusion::error::DataFusionError>(t.elapsed())
            })?);
        }
        println!(
            "BATCH {label} | {:.2} ms per batch of 8,192 rows on one thread",
            ms(Summary::of(&times).median) / batches as f64
        );
    }
    Ok(())
}
