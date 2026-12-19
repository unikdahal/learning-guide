//! Article: "Morsel-driven parallelism" (programs from its "Worked example" and "In Rust" sections).
//! One pipeline, scan → filter → hash aggregate, run by worker threads in three ways:
//!   static:  each thread gets one fixed, contiguous share of the input up front;
//!   morsels: threads repeatedly take the next small range (a morsel) from a shared counter;
//!   elastic: as morsels, but a second query that arrives later gets the next morsels first.
//! The input is skewed: rows in the second half pass the filter and cost far more than the rows in the
//! first half. Every morsel's thread, start and end time is recorded for the timeline.
//!
//! Run: cargo run --release -p m05-execution --example morsels
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use labkit::timing::Summary;

/// A multiplicative hash for integer keys.
#[derive(Default)]
struct IntHasher(u64);
impl Hasher for IntHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, _: &[u8]) {
        unreachable!("only u64 keys")
    }
    fn write_u64(&mut self, v: u64) {
        self.0 = v.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
}
type Groups = HashMap<u64, u64, BuildHasherDefault<IntHasher>>;

/// The input: a key and a value column. `skewed` puts all the rows that pass the filter in the second half.
struct Input {
    key: Vec<u64>,
    val: Vec<u64>,
}

const ROWS: usize = 1 << 24; // 16,777,216
const GROUPS: u64 = 1 << 20; // 1,048,576 distinct keys among the rows that pass
const THRESHOLD: u64 = 900;

fn input(rows: usize, skewed: bool) -> Input {
    let mut key = Vec::with_capacity(rows);
    let mut val = Vec::with_capacity(rows);
    for i in 0..rows as u64 {
        key.push(i.wrapping_mul(0x9E37_79B9_7F4A_7C15) % GROUPS);
        // Skewed: rows in the first half are below the threshold (filtered out cheaply), rows in the second
        // half all pass and go into a hash table larger than the cache. Uniform: every 2nd row passes.
        let passes = if skewed {
            i >= rows as u64 / 2
        } else {
            i % 2 == 1
        };
        val.push(if passes {
            THRESHOLD + 1 + i % 97
        } else {
            i % THRESHOLD
        });
    }
    Input { key, val }
}

/// The pipeline's work for rows [start, end): WHERE val > THRESHOLD, then sum(val) GROUP BY key.
fn process(inp: &Input, start: usize, end: usize, groups: &mut Groups) {
    for i in start..end {
        let v = inp.val[i];
        if v > THRESHOLD {
            *groups.entry(inp.key[i]).or_insert(0) += v;
        }
    }
}

/// One morsel as it ran: which thread, which query, which rows, and when (µs from the start).
#[derive(Clone, Copy)]
struct Event {
    thread: usize,
    query: usize,
    start_row: usize,
    rows: usize,
    t0: f64,
    t1: f64,
}

struct Run {
    wall: Duration,
    /// Time each thread spent processing, and when it finished its last morsel.
    busy: Vec<Duration>,
    finished: Vec<Duration>,
    merge: Duration,
    events: Vec<Event>,
    checksum: u64,
    /// For the elastic run: when the second query arrived and finished.
    second: Option<(Duration, Duration)>,
}

/// Merges the threads' partial aggregates into one (the pipeline's final step).
fn merge(parts: Vec<Groups>) -> (u64, Duration) {
    let t = Instant::now();
    // Merge the smaller tables into the largest one.
    let mut parts = parts;
    parts.sort_by_key(|p| std::cmp::Reverse(p.len()));
    let mut it = parts.into_iter();
    let mut all = it.next().unwrap_or_default();
    for p in it {
        for (k, v) in p {
            *all.entry(k).or_insert(0) += v;
        }
    }
    let checksum = all
        .iter()
        .fold(0u64, |a, (k, v)| a.wrapping_add(k.wrapping_mul(31) ^ v));
    (checksum, t.elapsed())
}

/// Static partitioning: thread t processes rows [t*n/T, (t+1)*n/T) as one block.
fn run_static(inp: &Input, threads: usize) -> Run {
    let start = Instant::now();
    let n = inp.key.len();
    let results: Vec<(Groups, Duration, Duration, Event)> = std::thread::scope(|s| {
        let handles: Vec<_> = (0..threads)
            .map(|t| {
                s.spawn(move || {
                    let (a, b) = (t * n / threads, (t + 1) * n / threads);
                    let t0 = start.elapsed();
                    let mut g = Groups::default();
                    process(inp, a, b, &mut g);
                    let t1 = start.elapsed();
                    let ev = Event {
                        thread: t,
                        query: 0,
                        start_row: a,
                        rows: b - a,
                        t0: us(t0),
                        t1: us(t1),
                    };
                    (g, t1 - t0, t1, ev)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("worker panicked"))
            .collect()
    });
    finish(start, results, None)
}

/// Morsel-driven: every thread takes the next `morsel` rows from a shared counter until none are left.
fn run_morsels(inp: &Input, threads: usize, morsel: usize) -> Run {
    let start = Instant::now();
    let next = AtomicUsize::new(0);
    let n = inp.key.len();
    let results: Vec<(Groups, Duration, Duration, Vec<Event>)> = std::thread::scope(|s| {
        let handles: Vec<_> = (0..threads)
            .map(|t| {
                let next = &next;
                s.spawn(move || {
                    let mut g = Groups::default();
                    let mut events = Vec::new();
                    let mut busy = Duration::ZERO;
                    loop {
                        let a = next.fetch_add(morsel, Ordering::Relaxed);
                        if a >= n {
                            break;
                        }
                        let b = (a + morsel).min(n);
                        let t0 = start.elapsed();
                        process(inp, a, b, &mut g);
                        let t1 = start.elapsed();
                        busy += t1 - t0;
                        events.push(Event {
                            thread: t,
                            query: 0,
                            start_row: a,
                            rows: b - a,
                            t0: us(t0),
                            t1: us(t1),
                        });
                    }
                    (g, busy, start.elapsed(), events)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("worker panicked"))
            .collect()
    });
    finish_many(start, results, None)
}

/// Elastic: the long query runs morsel by morsel; at `arrive`, a short query is registered, and from then on
/// each thread takes its next morsel from the short query first, until the short query is done.
fn run_elastic(
    long: &Input,
    short: &Input,
    threads: usize,
    morsel: usize,
    arrive: Duration,
    elastic: bool,
) -> Run {
    let start = Instant::now();
    let next_long = AtomicUsize::new(0);
    let next_short = AtomicUsize::new(0);
    let short_open = AtomicBool::new(false);
    let short_left = AtomicUsize::new(short.key.len());
    let short_done_at: Mutex<Option<Duration>> = Mutex::new(None);
    let short_parts: Mutex<Vec<Groups>> = Mutex::new(Vec::new());
    let (nl, ns) = (long.key.len(), short.key.len());
    let results: Vec<(Groups, Duration, Duration, Vec<Event>)> = std::thread::scope(|s| {
        // The "client": registers the short query when its time comes.
        s.spawn(|| {
            std::thread::sleep(arrive.saturating_sub(start.elapsed()));
            short_open.store(true, Ordering::Release);
        });
        let handles: Vec<_> = (0..threads)
            .map(|t| {
                let (next_long, next_short, short_open, short_left) =
                    (&next_long, &next_short, &short_open, &short_left);
                let (short_done_at, short_parts) = (&short_done_at, &short_parts);
                s.spawn(move || {
                    let mut g = Groups::default();
                    let mut gs = Groups::default();
                    let mut events = Vec::new();
                    let mut busy = Duration::ZERO;
                    let mut long_done = false;
                    loop {
                        // Between morsels, the thread may switch queries. In the elastic policy it looks at the
                        // short query first; otherwise it finishes the long query before turning to the short one.
                        let short_ready = short_open.load(Ordering::Acquire);
                        let try_short = short_ready && (elastic || long_done);
                        let mut job = None;
                        if try_short {
                            let a = next_short.fetch_add(morsel, Ordering::Relaxed);
                            if a < ns {
                                job = Some((1, a, (a + morsel).min(ns)));
                            }
                        }
                        if job.is_none() && !long_done {
                            let a = next_long.fetch_add(morsel, Ordering::Relaxed);
                            if a < nl {
                                job = Some((0, a, (a + morsel).min(nl)));
                            } else {
                                long_done = true;
                                continue;
                            }
                        }
                        let Some((q, a, b)) = job else {
                            if !short_ready {
                                std::hint::spin_loop(); // long query done; the short one hasn't arrived yet
                                continue;
                            }
                            break;
                        };
                        let t0 = start.elapsed();
                        if q == 0 {
                            process(long, a, b, &mut g);
                        } else {
                            process(short, a, b, &mut gs);
                        }
                        let t1 = start.elapsed();
                        busy += t1 - t0;
                        events.push(Event {
                            thread: t,
                            query: q,
                            start_row: a,
                            rows: b - a,
                            t0: us(t0),
                            t1: us(t1),
                        });
                        if q == 1 {
                            // The last thread to finish a short-query morsel completes the short query.
                            if short_left.fetch_sub(b - a, Ordering::AcqRel) == b - a {
                                let mut parts = short_parts.lock().expect("lock");
                                parts.push(std::mem::take(&mut gs));
                                *short_done_at.lock().expect("lock") = Some(start.elapsed());
                            }
                        }
                    }
                    if !gs.is_empty() {
                        short_parts.lock().expect("lock").push(gs);
                    }
                    (g, busy, start.elapsed(), events)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("worker panicked"))
            .collect()
    });
    let done = short_done_at.lock().expect("lock").unwrap_or_default();
    finish_many(start, results, Some((arrive, done)))
}

fn us(d: Duration) -> f64 {
    (d.as_secs_f64() * 1e6 * 10.0).round() / 10.0
}

fn finish(
    start: Instant,
    results: Vec<(Groups, Duration, Duration, Event)>,
    second: Option<(Duration, Duration)>,
) -> Run {
    let many = results
        .into_iter()
        .map(|(g, b, f, e)| (g, b, f, vec![e]))
        .collect();
    finish_many(start, many, second)
}

fn finish_many(
    start: Instant,
    results: Vec<(Groups, Duration, Duration, Vec<Event>)>,
    second: Option<(Duration, Duration)>,
) -> Run {
    let mut parts = Vec::new();
    let (mut busy, mut finished, mut events) = (Vec::new(), Vec::new(), Vec::new());
    for (g, b, f, e) in results {
        parts.push(g);
        busy.push(b);
        finished.push(f);
        events.extend(e);
    }
    let (checksum, merge) = merge(parts);
    events.sort_by(|a, b| a.t0.total_cmp(&b.t0));
    Run {
        wall: start.elapsed(),
        busy,
        finished,
        merge,
        events,
        checksum,
        second,
    }
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

/// All runs of one configuration. The run with the median wall time supplies the per-thread figures and timeline.
struct Config {
    name: String,
    runs: Vec<Run>,
}

impl Config {
    fn median(&self) -> &Run {
        let mut idx: Vec<usize> = (0..self.runs.len()).collect();
        idx.sort_by_key(|&i| self.runs[i].wall);
        &self.runs[idx[idx.len() / 2]]
    }
    fn report(&self) {
        let walls: Vec<Duration> = self.runs.iter().map(|r| r.wall).collect();
        let s = Summary::of(&walls);
        let r = self.median();
        let busy: Vec<String> = r.busy.iter().map(|b| format!("{:.1}", ms(*b))).collect();
        let fin: Vec<String> = r
            .finished
            .iter()
            .map(|b| format!("{:.1}", ms(*b)))
            .collect();
        println!(
            "RUN {} | wall {:.1} ms (min {:.1}, max {:.1}) | busy per thread {} ms | done at {} ms | merge {:.1} ms | morsels {} | checksum {}",
            self.name,
            ms(s.median),
            ms(s.min),
            ms(s.max),
            busy.join(" / "),
            fin.join(" / "),
            ms(r.merge),
            r.events.len(),
            r.checksum
        );
        let lat: Vec<Duration> = self
            .runs
            .iter()
            .filter_map(|r| r.second.map(|(a, d)| d - a))
            .collect();
        if !lat.is_empty() {
            let l = Summary::of(&lat);
            println!(
                "  second query latency: {:.1} ms (min {:.1}, max {:.1}), from arrival to its last morsel",
                ms(l.median),
                ms(l.min),
                ms(l.max)
            );
        }
    }
}

fn timeline(name: &str, r: &Run) {
    for e in &r.events {
        println!(
            "EVENT {name} {} {} {} {} {} {}",
            e.thread, e.query, e.start_row, e.rows, e.t0, e.t1
        );
    }
}

// ---------------------------------------------------------------- the same skew in DataFusion 56

const DF_DIR: &str = "/tmp/m05-morsels";
static PRINT_PLAN: AtomicBool = AtomicBool::new(true);

/// Eight Parquet files of 2,097,152 rows each. In files 0–3 no row passes the filter; in files 4–7 every row does.
async fn df_write() -> datafusion::error::Result<()> {
    use datafusion::prelude::*;
    std::fs::create_dir_all(DF_DIR)?;
    let ctx = SessionContext::new();
    let per = ROWS as u64 / 8;
    for f in 0..8u64 {
        let val = if f < 4 {
            format!("value % {THRESHOLD}")
        } else {
            format!("{} + value % 97", THRESHOLD + 1)
        };
        let sql = format!(
            "COPY (SELECT (value * 11400714819323198485) % {GROUPS} AS key, {val} AS val \
             FROM generate_series({}, {}) ) TO '{DF_DIR}/part-{f}.parquet' STORED AS PARQUET",
            f * per,
            (f + 1) * per - 1
        );
        ctx.sql(&sql).await?.collect().await?;
    }
    Ok(())
}

/// Runs the pipeline's query on 2 partitions, with the scan's work stealing on or off; returns the time.
async fn df_run(stealing: bool) -> datafusion::error::Result<(Duration, String)> {
    use datafusion::prelude::*;
    let config = SessionConfig::new()
        .with_target_partitions(2)
        .set_bool(
            "datafusion.execution.enable_file_stream_work_stealing",
            stealing,
        )
        // Keep each file whole, so the plan assigns files 0-3 to one partition and 4-7 to the other.
        .set_bool("datafusion.optimizer.repartition_file_scans", false);
    let ctx = SessionContext::new_with_config(config);
    ctx.register_parquet("t", DF_DIR, ParquetReadOptions::default())
        .await?;
    let sql = format!("SELECT key, sum(val) AS total FROM t WHERE val > {THRESHOLD} GROUP BY key");
    let df = ctx.sql(&sql).await?;
    if !stealing && PRINT_PLAN.swap(false, Ordering::Relaxed) {
        let plan = df.clone().create_physical_plan().await?;
        let text = datafusion::physical_plan::displayable(plan.as_ref())
            .indent(false)
            .to_string();
        println!("DATAFUSION PLAN\n{text}");
    }
    let t = Instant::now();
    let out = df.collect().await?;
    let elapsed = t.elapsed();
    let rows: usize = out.iter().map(|b| b.num_rows()).sum();
    Ok((elapsed, format!("{rows} groups")))
}

fn datafusion_part(runs: usize) {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("runtime");
    rt.block_on(async {
        if !std::path::Path::new(&format!("{DF_DIR}/part-7.parquet")).exists() {
            df_write().await.expect("write");
        }
        let (mut off, mut on) = (Vec::new(), Vec::new());
        let mut groups = String::new();
        for _ in 0..runs {
            off.push(df_run(false).await.expect("run").0);
            let (t, g) = df_run(true).await.expect("run");
            on.push(t);
            groups = g;
        }
        let (a, b) = (Summary::of(&off), Summary::of(&on));
        println!(
            "DATAFUSION 56, 8 files on 2 partitions ({groups}): work stealing off {:.1} ms (min {:.1}, max {:.1}); on {:.1} ms (min {:.1}, max {:.1})",
            ms(a.median), ms(a.min), ms(a.max), ms(b.median), ms(b.min), ms(b.max)
        );
    });
}

fn main() {
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get());
    let runs = 9;
    println!("{ROWS} rows; {threads} worker threads; each figure is the median of {runs} runs");
    println!(
        "(the configurations take turns, so a change in the machine's speed affects them alike)\n"
    );

    let skewed = input(ROWS, true);
    let uniform = input(ROWS, false);
    let short = input(1 << 21, false); // 2,097,152 rows
    let arrive = Duration::from_millis(40);
    let sizes = [8, 10, 12, 14, 17, 19, 21, 22, 23].map(|s| 1usize << s);

    type Job<'a> = Box<dyn Fn() -> Run + 'a>;
    let mut jobs: Vec<(String, Job)> = vec![
        (
            "skewed, 1 thread".into(),
            Box::new(|| run_morsels(&skewed, 1, 100_000)),
        ),
        (
            "uniform, static".into(),
            Box::new(|| run_static(&uniform, threads)),
        ),
        (
            "uniform, morsels of 100000".into(),
            Box::new(|| run_morsels(&uniform, threads, 100_000)),
        ),
        (
            "skewed, static".into(),
            Box::new(|| run_static(&skewed, threads)),
        ),
        (
            "skewed, morsels of 100000".into(),
            Box::new(|| run_morsels(&skewed, threads, 100_000)),
        ),
    ];
    for m in sizes {
        let skewed = &skewed;
        jobs.push((
            format!("size {m}"),
            Box::new(move || run_morsels(skewed, threads, m)),
        ));
    }
    jobs.push((
        "finish the long query first".into(),
        Box::new(|| run_elastic(&skewed, &short, threads, 100_000, arrive, false)),
    ));
    jobs.push((
        "elastic".into(),
        Box::new(|| run_elastic(&skewed, &short, threads, 100_000, arrive, true)),
    ));
    jobs.push((
        "short query alone".into(),
        Box::new(|| run_morsels(&short, threads, 100_000)),
    ));

    let mut configs: Vec<Config> = jobs
        .iter()
        .map(|(n, _)| Config {
            name: n.clone(),
            runs: vec![],
        })
        .collect();
    for _ in 0..runs {
        for (c, (_, job)) in configs.iter_mut().zip(&jobs) {
            c.runs.push(job());
        }
    }

    let reference = configs[0].runs[0].checksum;
    for c in &configs {
        if !c.name.contains("uniform") && c.name != "short query alone" {
            assert!(
                c.runs.iter().all(|r| r.checksum == reference),
                "{} gave a different result",
                c.name
            );
        }
        c.report();
    }
    for (name, label) in [
        ("skewed, static", "static"),
        ("skewed, morsels of 100000", "morsels"),
        ("finish the long query first", "fifo"),
        ("elastic", "elastic"),
    ] {
        let c = configs.iter().find(|c| c.name == name).expect("config");
        timeline(label, c.median());
    }
    println!();
    datafusion_part(runs);
}
