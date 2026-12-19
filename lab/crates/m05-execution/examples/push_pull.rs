//! Article: "Push vs pull execution" (programs from its "Worked example" and "In Rust" sections).
//! One plan, scan → filter → project → hash aggregate, executed two ways over the same kernels:
//!   pull: each operator calls next() on its child, and a breaker drains its input inside one call;
//!   push: a pipeline loop takes a chunk from the source, passes it through the operators and into a sink,
//!         and returns to its caller after every chunk.
//! It prints a call trace of both on a tiny input, then measures speed, how long each style keeps
//! control before returning to its scheduler, and what that means for a short query sharing a thread
//! with a long one.
//!
//! Run: cargo run --release -p m05-execution --example push_pull
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::rc::Rc;
use std::time::{Duration, Instant};

use labkit::timing::Summary;

/// Rows per chunk, as in DuckDB.
const CHUNK: usize = 2048;

// ---------------------------------------------------------------- data and shared kernels

/// A chunk of columns, each `len` values long.
#[derive(Clone, Default)]
struct Chunk {
    cols: Vec<Vec<i64>>,
}

impl Chunk {
    fn len(&self) -> usize {
        self.cols.first().map_or(0, Vec::len)
    }
}

/// A table stored as columns: customer_id and amount.
struct Table {
    customer: Vec<i64>,
    amount: Vec<i64>,
}

impl Table {
    fn new(rows: usize, customers: i64) -> Table {
        let customer = (0..rows as i64).map(|i| (i * 7919) % customers).collect();
        let amount = (0..rows as i64).map(|i| 1 + (i * 31) % 100).collect();
        Table { customer, amount }
    }
    fn chunk(&self, start: usize) -> Chunk {
        let end = (start + CHUNK).min(self.customer.len());
        SCANNED.with(|s| s.set(s.get() + end - start));
        Chunk {
            cols: vec![
                self.customer[start..end].to_vec(),
                self.amount[start..end].to_vec(),
            ],
        }
    }
}

/// WHERE amount > threshold: copies the matching rows.
fn filter_kernel(c: &Chunk, threshold: i64) -> Chunk {
    let (cust, amt) = (&c.cols[0], &c.cols[1]);
    let mut out = Chunk {
        cols: vec![
            Vec::with_capacity(cust.len()),
            Vec::with_capacity(cust.len()),
        ],
    };
    for i in 0..cust.len() {
        if amt[i] > threshold {
            out.cols[0].push(cust[i]);
            out.cols[1].push(amt[i]);
        }
    }
    out
}

/// SELECT customer_id, amount * 2.
fn project_kernel(c: &Chunk) -> Chunk {
    Chunk {
        cols: vec![c.cols[0].clone(), c.cols[1].iter().map(|a| a * 2).collect()],
    }
}

/// A multiplicative hash for integer keys; std's default SipHash would dominate the timings.
#[derive(Default)]
struct IntHasher(u64);
impl Hasher for IntHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, _: &[u8]) {
        unreachable!("only i64 keys")
    }
    fn write_i64(&mut self, v: i64) {
        self.0 = (v as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
}
type Groups = HashMap<i64, i64, BuildHasherDefault<IntHasher>>;

fn agg_kernel(groups: &mut Groups, c: &Chunk) {
    for (k, v) in c.cols[0].iter().zip(&c.cols[1]) {
        *groups.entry(*k).or_insert(0) += v;
    }
}

/// The aggregate's result as chunks, sorted by key so both styles can be compared.
fn groups_to_chunks(groups: &Groups) -> Vec<Chunk> {
    let mut rows: Vec<(i64, i64)> = groups.iter().map(|(k, v)| (*k, *v)).collect();
    rows.sort_unstable();
    rows.chunks(CHUNK)
        .map(|r| Chunk {
            cols: vec![
                r.iter().map(|x| x.0).collect(),
                r.iter().map(|x| x.1).collect(),
            ],
        })
        .collect()
}

// ---------------------------------------------------------------- tracing (tiny input only)

thread_local! {
    /// Rows the scans have produced, to show where LIMIT stops them.
    static SCANNED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static TRACE: RefCell<Option<Vec<(usize, String)>>> = const { RefCell::new(None) };
}

/// Records one event at a call depth, if tracing is on.
fn trace(depth: usize, f: impl FnOnce() -> String) {
    TRACE.with(|t| {
        if let Some(v) = t.borrow_mut().as_mut() {
            v.push((depth, f()));
        }
    });
}

// ---------------------------------------------------------------- pull: next() on the child

trait PullOp {
    /// The next chunk of output, or None at the end. Each operator calls its child's next().
    fn next(&mut self) -> Option<Chunk>;
}

struct PullScan {
    table: Rc<Table>,
    pos: usize,
    depth: usize,
}
impl PullOp for PullScan {
    fn next(&mut self) -> Option<Chunk> {
        if self.pos >= self.table.customer.len() {
            trace(self.depth, || "Scan: no more rows, returns None".into());
            return None;
        }
        let c = self.table.chunk(self.pos);
        self.pos += c.len();
        trace(self.depth, || {
            format!("Scan: returns a chunk of {} rows", c.len())
        });
        Some(c)
    }
}

struct PullFilter {
    child: Box<dyn PullOp>,
    threshold: i64,
    depth: usize,
}
impl PullOp for PullFilter {
    fn next(&mut self) -> Option<Chunk> {
        // The filter owns this loop: it keeps pulling until a chunk has at least one match.
        loop {
            trace(self.depth, || "Filter: calls Scan.next()".into());
            let c = self.child.next()?;
            let out = filter_kernel(&c, self.threshold);
            if out.len() > 0 {
                trace(self.depth, || {
                    format!("Filter: returns {} matching rows", out.len())
                });
                return Some(out);
            }
            trace(self.depth, || "Filter: no matches, pulls again".into());
        }
    }
}

struct PullProject {
    child: Box<dyn PullOp>,
    depth: usize,
}
impl PullOp for PullProject {
    fn next(&mut self) -> Option<Chunk> {
        trace(self.depth, || "Project: calls Filter.next()".into());
        let c = self.child.next()?;
        trace(self.depth, || format!("Project: returns {} rows", c.len()));
        Some(project_kernel(&c))
    }
}

struct PullAggregate {
    child: Box<dyn PullOp>,
    out: Option<std::vec::IntoIter<Chunk>>,
    depth: usize,
}
impl PullOp for PullAggregate {
    fn next(&mut self) -> Option<Chunk> {
        if self.out.is_none() {
            // A breaker: the first call drains the whole input before returning anything.
            let mut groups = Groups::default();
            loop {
                trace(self.depth, || "Aggregate: calls Project.next()".into());
                let Some(c) = self.child.next() else { break };
                agg_kernel(&mut groups, &c);
                trace(self.depth, || {
                    format!("Aggregate: adds {} rows to its hash table", c.len())
                });
            }
            self.out = Some(groups_to_chunks(&groups).into_iter());
        }
        let c = self.out.as_mut().and_then(Iterator::next);
        match &c {
            Some(c) => trace(self.depth, || {
                format!("Aggregate: returns {} groups", c.len())
            }),
            None => trace(self.depth, || "Aggregate: returns None".into()),
        }
        c
    }
}

/// The plan as a tree of pull operators, outermost first.
fn pull_plan(table: Rc<Table>, threshold: i64, aggregate: bool) -> Box<dyn PullOp> {
    let d = usize::from(aggregate);
    let scan = Box::new(PullScan {
        table,
        pos: 0,
        depth: d + 3,
    });
    let filter = Box::new(PullFilter {
        child: scan,
        threshold,
        depth: d + 2,
    });
    let project = Box::new(PullProject {
        child: filter,
        depth: d + 1,
    });
    if aggregate {
        Box::new(PullAggregate {
            child: project,
            out: None,
            depth: 1,
        })
    } else {
        project
    }
}

// ---------------------------------------------------------------- push: a loop drives the pipeline

trait Source {
    /// The next chunk of this pipeline's input, or None at the end.
    fn get(&mut self) -> Option<Chunk>;
}
trait Operator {
    /// Transforms one chunk. The operator never calls anyone: the pipeline loop calls it.
    fn execute(&mut self, input: &Chunk) -> Chunk;
}
#[derive(PartialEq)]
enum SinkResult {
    NeedMore,
    Finished,
}
trait Sink {
    fn sink(&mut self, input: Chunk) -> SinkResult;
    /// Called once, after the last chunk.
    fn finalize(&mut self);
}

struct PushScan {
    table: Rc<Table>,
    pos: usize,
}
impl Source for PushScan {
    fn get(&mut self) -> Option<Chunk> {
        if self.pos >= self.table.customer.len() {
            return None;
        }
        let c = self.table.chunk(self.pos);
        self.pos += c.len();
        Some(c)
    }
}
struct PushFilter(i64);
impl Operator for PushFilter {
    fn execute(&mut self, input: &Chunk) -> Chunk {
        filter_kernel(input, self.0)
    }
}
struct PushProject;
impl Operator for PushProject {
    fn execute(&mut self, input: &Chunk) -> Chunk {
        project_kernel(input)
    }
}

/// The aggregate's hash table, shared by its sink (pipeline 1) and its source (pipeline 2).
#[derive(Default)]
struct AggState {
    groups: Groups,
    out: Vec<Chunk>,
}
struct AggSink(Rc<RefCell<AggState>>);
impl Sink for AggSink {
    fn sink(&mut self, input: Chunk) -> SinkResult {
        agg_kernel(&mut self.0.borrow_mut().groups, &input);
        SinkResult::NeedMore
    }
    fn finalize(&mut self) {
        let mut s = self.0.borrow_mut();
        s.out = groups_to_chunks(&s.groups);
        s.out.reverse(); // so pop() returns them in order
    }
}
struct AggSource(Rc<RefCell<AggState>>);
impl Source for AggSource {
    fn get(&mut self) -> Option<Chunk> {
        self.0.borrow_mut().out.pop()
    }
}
/// Collects the query's result; stops the pipeline once it has `limit` rows.
struct Collect {
    rows: usize,
    limit: usize,
    checksum: i64,
}
impl Sink for Collect {
    fn sink(&mut self, input: Chunk) -> SinkResult {
        let take = input.len().min(self.limit - self.rows);
        self.rows += take;
        let rows = input.cols[0].iter().zip(&input.cols[1]).take(take);
        self.checksum = self.checksum.wrapping_add(rows.map(|(a, b)| a ^ b).sum());
        if self.rows >= self.limit {
            SinkResult::Finished
        } else {
            SinkResult::NeedMore
        }
    }
    fn finalize(&mut self) {}
}

struct Pipeline {
    name: &'static str,
    source: Box<dyn Source>,
    ops: Vec<(&'static str, Box<dyn Operator>)>,
    sink: (&'static str, Box<dyn Sink>),
}

impl Pipeline {
    /// Pushes one source chunk through the pipeline, then returns. Returns false once the pipeline is done.
    fn step(&mut self) -> bool {
        trace(1, || {
            format!("{}: loop asks the source for a chunk", self.name)
        });
        let Some(mut c) = self.source.get() else {
            trace(1, || {
                format!(
                    "{}: source exhausted; loop calls {}.finalize()",
                    self.name, self.sink.0
                )
            });
            self.sink.1.finalize();
            return false;
        };
        trace(2, || format!("source returns {} rows", c.len()));
        for (name, op) in &mut self.ops {
            c = op.execute(&c);
            trace(2, || {
                format!("loop passes it to {name}.execute(): {} rows out", c.len())
            });
            if c.len() == 0 {
                trace(1, || {
                    format!("{}: chunk empty; loop returns to the scheduler", self.name)
                });
                return true;
            }
        }
        let rows = c.len();
        let done = self.sink.1.sink(c) == SinkResult::Finished;
        trace(2, || {
            format!("loop calls {}.sink() with {rows} rows", self.sink.0)
        });
        if done {
            trace(1, || {
                format!(
                    "{}: sink has enough; loop calls {}.finalize()",
                    self.name, self.sink.0
                )
            });
            self.sink.1.finalize();
            return false;
        }
        trace(1, || {
            format!("{}: loop returns to the scheduler", self.name)
        });
        true
    }
}

/// A query as pipelines in dependency order. `step` advances the current pipeline by one chunk.
struct PushQuery {
    pipelines: Vec<Pipeline>,
    current: usize,
}
impl PushQuery {
    fn step(&mut self) -> bool {
        while self.current < self.pipelines.len() {
            if self.pipelines[self.current].step() {
                return true;
            }
            self.current += 1;
            if self.current < self.pipelines.len() {
                return true; // the next pipeline starts on the next step
            }
        }
        false
    }
}

fn push_plan(
    table: Rc<Table>,
    threshold: i64,
    aggregate: bool,
    result: Rc<RefCell<Collect>>,
) -> PushQuery {
    struct Shared(Rc<RefCell<Collect>>);
    impl Sink for Shared {
        fn sink(&mut self, input: Chunk) -> SinkResult {
            self.0.borrow_mut().sink(input)
        }
        fn finalize(&mut self) {}
    }
    let ops: Vec<(&'static str, Box<dyn Operator>)> = vec![
        ("Filter", Box::new(PushFilter(threshold))),
        ("Project", Box::new(PushProject)),
    ];
    let scan = Box::new(PushScan { table, pos: 0 });
    let pipelines = if aggregate {
        let state = Rc::new(RefCell::new(AggState::default()));
        vec![
            Pipeline {
                name: "P1",
                source: scan,
                ops,
                sink: ("Aggregate", Box::new(AggSink(Rc::clone(&state)))),
            },
            Pipeline {
                name: "P2",
                source: Box::new(AggSource(state)),
                ops: vec![],
                sink: ("Output", Box::new(Shared(result))),
            },
        ]
    } else {
        vec![Pipeline {
            name: "P1",
            source: scan,
            ops,
            sink: ("Output", Box::new(Shared(result))),
        }]
    };
    PushQuery {
        pipelines,
        current: 0,
    }
}

// ---------------------------------------------------------------- one interface for the scheduler

/// What the scheduler sees of a query: one step at a time, and whether it has finished.
enum Query {
    Pull {
        root: Box<dyn PullOp>,
        result: Collect,
        done: bool,
    },
    Push {
        query: PushQuery,
        result: Rc<RefCell<Collect>>,
        done: bool,
    },
}

impl Query {
    fn pull(table: &Rc<Table>, threshold: i64, aggregate: bool, limit: usize) -> Query {
        Query::Pull {
            root: pull_plan(Rc::clone(table), threshold, aggregate),
            result: Collect {
                rows: 0,
                limit,
                checksum: 0,
            },
            done: false,
        }
    }
    fn push(table: &Rc<Table>, threshold: i64, aggregate: bool, limit: usize) -> Query {
        let result = Rc::new(RefCell::new(Collect {
            rows: 0,
            limit,
            checksum: 0,
        }));
        Query::Push {
            query: push_plan(Rc::clone(table), threshold, aggregate, Rc::clone(&result)),
            result,
            done: false,
        }
    }
    /// The scheduler's one call. Pull: ask the root for one chunk. Push: advance one pipeline by one chunk.
    fn step(&mut self) {
        match self {
            Query::Pull { root, result, done } => {
                trace(0, || "Scheduler: calls the root's next()".into());
                match root.next() {
                    Some(c) => *done = result.sink(c) == SinkResult::Finished,
                    None => *done = true,
                }
            }
            Query::Push { query, done, .. } => {
                trace(0, || "Scheduler: steps the query".into());
                *done = !query.step();
            }
        }
    }
    fn done(&self) -> bool {
        match self {
            Query::Pull { done, .. } | Query::Push { done, .. } => *done,
        }
    }
    fn result(&self) -> (usize, i64) {
        match self {
            Query::Pull { result, .. } => (result.rows, result.checksum),
            Query::Push { result, .. } => (result.borrow().rows, result.borrow().checksum),
        }
    }
}

/// One query run alone: its result, the total time, and how long each scheduler step took.
struct Alone {
    result: (usize, i64),
    total: Duration,
    steps: Vec<Duration>,
}

fn run_alone(mut q: Query) -> Alone {
    let start = Instant::now();
    let mut steps = Vec::new();
    while !q.done() {
        let t = Instant::now();
        q.step();
        steps.push(t.elapsed());
    }
    Alone {
        result: q.result(),
        total: start.elapsed(),
        steps,
    }
}

/// One thread, two queries, round robin: one step of each in turn. Returns when the short query finished.
fn run_shared(mut long: Query, mut short: Query) -> Duration {
    let start = Instant::now();
    loop {
        if !short.done() {
            short.step();
            if short.done() {
                return start.elapsed();
            }
        }
        if !long.done() {
            long.step();
        }
    }
}

fn us(d: &[Duration]) -> String {
    let s = Summary::of(d);
    format!(
        "{:.1} µs (min {:.1}, max {:.1})",
        s.median.as_secs_f64() * 1e6,
        s.min.as_secs_f64() * 1e6,
        s.max.as_secs_f64() * 1e6
    )
}

fn ms(d: &[Duration]) -> String {
    let s = Summary::of(d);
    format!(
        "{:.3} ms (min {:.3}, max {:.3})",
        s.median.as_secs_f64() * 1e3,
        s.min.as_secs_f64() * 1e3,
        s.max.as_secs_f64() * 1e3
    )
}

fn main() {
    // ---- 1. A call trace on a tiny input: 3 chunks of 4 rows, 2 customers.
    {
        // Small chunks just for the trace: rebuild the table with CHUNK-sized pieces of 4 rows.
        let tiny = Rc::new(Table {
            customer: vec![0, 1, 0, 1, 1, 0, 1, 0, 0, 0, 1, 1],
            amount: vec![5, 60, 70, 8, 9, 3, 2, 7, 80, 90, 4, 55],
        });
        println!(
            "== trace: SELECT customer_id, sum(amount * 2) FROM t WHERE amount > 50 GROUP BY customer_id"
        );
        println!(
            "   12 rows; chunks of {CHUNK} rows hold them all, so the trace uses chunks of 4 (see tiny_chunks)\n"
        );
        for style in ["pull", "push"] {
            TRACE.with(|t| *t.borrow_mut() = Some(Vec::new()));
            let result = run_alone(tiny_chunks(&tiny, style)).result;
            let events = TRACE.with(|t| t.borrow_mut().take().unwrap_or_default());
            println!(
                "-- {style}: {} events, {} result rows",
                events.len(),
                result.0
            );
            for (depth, e) in events {
                println!("TRACE {style} {depth} {e}");
            }
            println!();
        }
    }

    // ---- 2. Speed, longest step, and a short query sharing the thread.
    let rows = 4_000_000;
    let big = Rc::new(Table::new(rows, 100_000));
    let small = Rc::new(Table::new(20_000, 100_000));
    println!(
        "== {rows} rows, chunks of {CHUNK}; long query: the aggregate above; short query: a filter over 20,000 rows"
    );
    let runs = 9;
    /// Everything recorded for one style.
    #[derive(Default)]
    struct Samples {
        totals: Vec<Duration>,
        longest: Vec<Duration>,
        typical: Vec<Duration>,
        short_alone: Vec<Duration>,
        short_shared: Vec<Duration>,
        steps: usize,
        longest_at: usize,
        result: (usize, i64),
    }
    let make = |style: &str, t: &Rc<Table>, agg: bool| {
        if style == "pull" {
            Query::pull(t, 50, agg, usize::MAX)
        } else {
            Query::push(t, 50, agg, usize::MAX)
        }
    };
    let styles = ["pull", "push"];
    let mut samples: [Samples; 2] = Default::default();
    // The styles alternate within each round, so a change in machine speed affects both alike.
    for _ in 0..runs {
        for (style, s) in styles.iter().zip(samples.iter_mut()) {
            let a = run_alone(make(style, &big, true));
            (s.result, s.steps) = (a.result, a.steps.len());
            s.longest_at = (0..a.steps.len()).max_by_key(|&i| a.steps[i]).unwrap_or(0);
            s.totals.push(a.total);
            s.longest
                .push(*a.steps.iter().max().unwrap_or(&Duration::ZERO));
            s.typical.push(Summary::of(&a.steps).median);
            s.short_alone
                .push(run_alone(make(style, &small, false)).total);
            s.short_shared.push(run_shared(
                make(style, &big, true),
                make(style, &small, false),
            ));
        }
    }
    for (style, s) in styles.iter().zip(&samples) {
        let ns_per_row = Summary::of(&s.totals).median.as_secs_f64() * 1e9 / rows as f64;
        println!("STYLE {style}");
        println!("  result: {} groups, checksum {}", s.result.0, s.result.1);
        println!(
            "  long query alone: {} = {ns_per_row:.2} ns per input row",
            ms(&s.totals)
        );
        println!(
            "  scheduler steps: {}; median step: {}; longest step: {} (step {} in the last run)",
            s.steps,
            us(&s.typical),
            ms(&s.longest),
            s.longest_at + 1
        );
        println!("  short query alone: {}", ms(&s.short_alone));
        println!(
            "  short query sharing the thread with the long one: {}",
            ms(&s.short_shared)
        );
    }
    let ratio: Vec<f64> = samples[1]
        .totals
        .iter()
        .zip(&samples[0].totals)
        .map(|(push, pull)| push.as_secs_f64() / pull.as_secs_f64())
        .collect();
    let mut sorted = ratio.clone();
    sorted.sort_by(f64::total_cmp);
    println!(
        "RATIO push/pull time, same round: median {:.3} (min {:.3}, max {:.3})",
        sorted[sorted.len() / 2],
        sorted[0],
        sorted[sorted.len() - 1]
    );

    // ---- 3. LIMIT: both styles stop the scan early, by different mechanisms.
    for style in ["pull", "push"] {
        let q = if style == "pull" {
            Query::pull(&big, 50, false, 10)
        } else {
            Query::push(&big, 50, false, 10)
        };
        SCANNED.with(|s| s.set(0));
        let a = run_alone(q);
        println!(
            "LIMIT {style}: {} rows returned after {} steps; the scan produced {} of {rows} rows",
            a.result.0,
            a.steps.len(),
            SCANNED.with(std::cell::Cell::get)
        );
    }
}

/// The traced query, built with 4-row chunks so that the trace shows several chunks.
fn tiny_chunks(t: &Rc<Table>, style: &str) -> Query {
    struct Small {
        t: Rc<Table>,
        pos: usize,
    }
    impl Small {
        fn take(&mut self) -> Option<Chunk> {
            if self.pos >= self.t.customer.len() {
                return None;
            }
            let end = (self.pos + 4).min(self.t.customer.len());
            let c = Chunk {
                cols: vec![
                    self.t.customer[self.pos..end].to_vec(),
                    self.t.amount[self.pos..end].to_vec(),
                ],
            };
            self.pos = end;
            Some(c)
        }
    }
    struct PullSmall(Small);
    impl PullOp for PullSmall {
        fn next(&mut self) -> Option<Chunk> {
            let c = self.0.take();
            match &c {
                Some(c) => trace(4, || format!("Scan: returns a chunk of {} rows", c.len())),
                None => trace(4, || "Scan: no more rows, returns None".into()),
            }
            c
        }
    }
    impl Source for Small {
        fn get(&mut self) -> Option<Chunk> {
            self.take()
        }
    }
    let small = Small {
        t: Rc::clone(t),
        pos: 0,
    };
    if style == "pull" {
        let filter = Box::new(PullFilter {
            child: Box::new(PullSmall(small)),
            threshold: 50,
            depth: 3,
        });
        let project = Box::new(PullProject {
            child: filter,
            depth: 2,
        });
        let root = Box::new(PullAggregate {
            child: project,
            out: None,
            depth: 1,
        });
        Query::Pull {
            root,
            result: Collect {
                rows: 0,
                limit: usize::MAX,
                checksum: 0,
            },
            done: false,
        }
    } else {
        let result = Rc::new(RefCell::new(Collect {
            rows: 0,
            limit: usize::MAX,
            checksum: 0,
        }));
        let mut query = push_plan(Rc::clone(t), 50, true, Rc::clone(&result));
        query.pipelines[0].source = Box::new(small);
        Query::Push {
            query,
            result,
            done: false,
        }
    }
}
