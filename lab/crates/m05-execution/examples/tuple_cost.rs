//! Article: "The cost of tuple-at-a-time execution" (programs from its "Worked example" and "In Rust" sections).
//! Runs one query, SELECT sum(amount * 2) FROM orders WHERE amount > 20, over 10,000,000 rows in several
//! single-threaded implementations. Each removes one source of per-row overhead from the textbook iterator
//! engine: heap-allocated rows, interpreted expressions, virtual calls, and wide rows. The last one runs the
//! same query in DataFusion 56 on one partition.
//! Run: cargo run --release -p m05-execution --example tuple_cost
use std::hint::black_box;
use std::sync::Arc;
use std::time::{Duration, Instant};

use datafusion::arrow::array::{Int64Array, RecordBatch};
use datafusion::arrow::datatypes::{DataType, Field, Schema};
use datafusion::datasource::MemTable;
use datafusion::prelude::*;
use labkit::timing::Summary;

const N: usize = 10_000_000;
const WIDE: usize = 16;

/// Column store: the three columns the query could touch, as plain vectors.
struct Columns {
    id: Vec<i64>,
    customer_id: Vec<i64>,
    amount: Vec<i64>,
}

fn columns() -> Columns {
    let n = N as i64;
    Columns {
        id: (0..n).collect(),
        customer_id: (0..n).map(|i| (i * 7919) % 100_000).collect(),
        amount: (0..n).map(|i| 1 + (i * 31) % 100).collect(),
    }
}

/// The answer every implementation must produce.
fn expected(c: &Columns) -> i64 {
    c.amount.iter().filter(|&&a| a > 20).map(|a| a * 2).sum()
}

// ---------------------------------------------------------------- 1. the textbook engine

/// A value of any type, as a general-purpose engine stores it.
#[derive(Clone, Debug)]
enum Value {
    Int(i64),
    Bool(bool),
}

type HeapRow = Vec<Value>;

/// Expressions as a tree, evaluated by walking it for every row.
enum Expr {
    Column(usize),
    Literal(Value),
    Gt(Box<Expr>, Box<Expr>),
    Mul(Box<Expr>, Box<Expr>),
}

fn eval(e: &Expr, row: &HeapRow) -> Value {
    match e {
        Expr::Column(i) => row[*i].clone(),
        Expr::Literal(v) => v.clone(),
        Expr::Gt(a, b) => match (eval(a, row), eval(b, row)) {
            (Value::Int(x), Value::Int(y)) => Value::Bool(x > y),
            _ => panic!("type error"),
        },
        Expr::Mul(a, b) => match (eval(a, row), eval(b, row)) {
            (Value::Int(x), Value::Int(y)) => Value::Int(x * y),
            _ => panic!("type error"),
        },
    }
}

trait HeapOp {
    fn next(&mut self) -> Option<HeapRow>;
}

struct HeapScan<'a> {
    c: &'a Columns,
    pos: usize,
}
impl HeapOp for HeapScan<'_> {
    fn next(&mut self) -> Option<HeapRow> {
        let i = self.pos;
        if i == self.c.id.len() {
            return None;
        }
        self.pos += 1;
        // A new heap-allocated row for every tuple.
        Some(vec![
            Value::Int(self.c.id[i]),
            Value::Int(self.c.customer_id[i]),
            Value::Int(self.c.amount[i]),
        ])
    }
}

struct HeapFilter<'a> {
    child: Box<dyn HeapOp + 'a>,
    pred: Expr,
}
impl HeapOp for HeapFilter<'_> {
    fn next(&mut self) -> Option<HeapRow> {
        while let Some(row) = self.child.next() {
            if let Value::Bool(true) = eval(&self.pred, &row) {
                return Some(row);
            }
        }
        None
    }
}

struct HeapProject<'a> {
    child: Box<dyn HeapOp + 'a>,
    expr: Expr,
}
impl HeapOp for HeapProject<'_> {
    fn next(&mut self) -> Option<HeapRow> {
        let row = self.child.next()?;
        Some(vec![eval(&self.expr, &row)])
    }
}

fn textbook(c: &Columns) -> i64 {
    let scan: Box<dyn HeapOp> = Box::new(HeapScan { c, pos: 0 });
    let pred = Expr::Gt(
        Box::new(Expr::Column(2)),
        Box::new(Expr::Literal(Value::Int(20))),
    );
    let filter: Box<dyn HeapOp> = Box::new(HeapFilter { child: scan, pred });
    let expr = Expr::Mul(
        Box::new(Expr::Column(2)),
        Box::new(Expr::Literal(Value::Int(2))),
    );
    let mut project: Box<dyn HeapOp> = Box::new(HeapProject {
        child: filter,
        expr,
    });
    let mut sum = 0;
    while let Some(row) = project.next() {
        if let Value::Int(v) = row[0] {
            sum += v;
        }
    }
    sum
}

// ---------------------------------------------------------------- 2-3. fixed-size rows, still dynamic

/// A row that lives on the stack: no allocation per tuple.
type Row = [i64; 3];

trait RowOp {
    fn next(&mut self) -> Option<Row>;
}

struct Scan<'a> {
    c: &'a Columns,
    pos: usize,
}
impl RowOp for Scan<'_> {
    fn next(&mut self) -> Option<Row> {
        let i = self.pos;
        if i == self.c.id.len() {
            return None;
        }
        self.pos += 1;
        Some([self.c.id[i], self.c.customer_id[i], self.c.amount[i]])
    }
}

/// A tiny interpreter over fixed rows: the expression tree is still walked per row.
enum IExpr {
    Column(usize),
    Literal(i64),
    Gt(Box<IExpr>, Box<IExpr>),
    Mul(Box<IExpr>, Box<IExpr>),
}
fn ieval(e: &IExpr, row: &Row) -> i64 {
    match e {
        IExpr::Column(i) => row[*i],
        IExpr::Literal(v) => *v,
        IExpr::Gt(a, b) => (ieval(a, row) > ieval(b, row)) as i64,
        IExpr::Mul(a, b) => ieval(a, row) * ieval(b, row),
    }
}

struct IFilter<'a> {
    child: Box<dyn RowOp + 'a>,
    pred: IExpr,
}
impl RowOp for IFilter<'_> {
    fn next(&mut self) -> Option<Row> {
        while let Some(row) = self.child.next() {
            if ieval(&self.pred, &row) != 0 {
                return Some(row);
            }
        }
        None
    }
}
struct IProject<'a> {
    child: Box<dyn RowOp + 'a>,
    expr: IExpr,
}
impl RowOp for IProject<'_> {
    fn next(&mut self) -> Option<Row> {
        let row = self.child.next()?;
        Some([ieval(&self.expr, &row), 0, 0])
    }
}

fn fixed_rows_interpreted(c: &Columns) -> i64 {
    let scan: Box<dyn RowOp> = Box::new(Scan { c, pos: 0 });
    let pred = IExpr::Gt(Box::new(IExpr::Column(2)), Box::new(IExpr::Literal(20)));
    let filter: Box<dyn RowOp> = Box::new(IFilter { child: scan, pred });
    let expr = IExpr::Mul(Box::new(IExpr::Column(2)), Box::new(IExpr::Literal(2)));
    let mut project: Box<dyn RowOp> = Box::new(IProject {
        child: filter,
        expr,
    });
    let mut sum = 0;
    while let Some(row) = project.next() {
        sum += row[0];
    }
    sum
}

/// Expressions compiled into closures: no tree walk, but still a call through a pointer per row.
struct CFilter<'a> {
    child: Box<dyn RowOp + 'a>,
    pred: Box<dyn Fn(&Row) -> bool>,
}
impl RowOp for CFilter<'_> {
    fn next(&mut self) -> Option<Row> {
        while let Some(row) = self.child.next() {
            if (self.pred)(&row) {
                return Some(row);
            }
        }
        None
    }
}
struct CProject<'a> {
    child: Box<dyn RowOp + 'a>,
    expr: Box<dyn Fn(&Row) -> i64>,
}
impl RowOp for CProject<'_> {
    fn next(&mut self) -> Option<Row> {
        let row = self.child.next()?;
        Some([(self.expr)(&row), 0, 0])
    }
}

fn fixed_rows_compiled_exprs(c: &Columns) -> i64 {
    let scan: Box<dyn RowOp> = Box::new(Scan { c, pos: 0 });
    let filter: Box<dyn RowOp> = Box::new(CFilter {
        child: scan,
        pred: Box::new(|r| r[2] > 20),
    });
    let mut project: Box<dyn RowOp> = Box::new(CProject {
        child: filter,
        expr: Box::new(|r| r[2] * 2),
    });
    let mut sum = 0;
    while let Some(row) = project.next() {
        sum += row[0];
    }
    sum
}

// ---------------------------------------------------------------- 4. static dispatch

/// The same operators with the child's type known at compile time: the compiler can inline every call.
struct SFilter<C, P> {
    child: C,
    pred: P,
}
impl<C: RowOp, P: Fn(&Row) -> bool> RowOp for SFilter<C, P> {
    #[inline]
    fn next(&mut self) -> Option<Row> {
        while let Some(row) = self.child.next() {
            if (self.pred)(&row) {
                return Some(row);
            }
        }
        None
    }
}
struct SProject<C, F> {
    child: C,
    expr: F,
}
impl<C: RowOp, F: Fn(&Row) -> i64> RowOp for SProject<C, F> {
    #[inline]
    fn next(&mut self) -> Option<Row> {
        let row = self.child.next()?;
        Some([(self.expr)(&row), 0, 0])
    }
}

fn static_dispatch(c: &Columns) -> i64 {
    let scan = Scan { c, pos: 0 };
    let filter = SFilter {
        child: scan,
        pred: |r: &Row| r[2] > 20,
    };
    let mut project = SProject {
        child: filter,
        expr: |r: &Row| r[2] * 2,
    };
    let mut sum = 0;
    while let Some(row) = project.next() {
        sum += row[0];
    }
    sum
}

// ---------------------------------------------------------------- 5. the hand-written loop

fn hand_written(c: &Columns) -> i64 {
    let mut sum = 0;
    for &a in &c.amount {
        if a > 20 {
            sum += a * 2;
        }
    }
    sum
}

// ---------------------------------------------------------------- 6. wide rows

/// The same table stored row by row, 16 columns of 8 bytes each: 128 bytes per row.
fn wide_rows(c: &Columns) -> Vec<[i64; WIDE]> {
    (0..N)
        .map(|i| {
            let mut r = [0i64; WIDE];
            r[0] = c.id[i];
            r[1] = c.customer_id[i];
            r[2] = c.amount[i];
            for (k, v) in r.iter_mut().enumerate().skip(3) {
                *v = (i as i64) ^ (k as i64);
            }
            r
        })
        .collect()
}

fn hand_written_wide(rows: &[[i64; WIDE]]) -> i64 {
    let mut sum = 0;
    for r in rows {
        if r[2] > 20 {
            sum += r[2] * 2;
        }
    }
    sum
}

/// The fixed-row iterator again, but each tuple carries all 16 columns through the pipeline.
type WideRow = [i64; WIDE];

trait WideOp {
    fn next(&mut self) -> Option<WideRow>;
}
struct WideScan<'a> {
    rows: &'a [[i64; WIDE]],
    pos: usize,
}
impl WideOp for WideScan<'_> {
    fn next(&mut self) -> Option<[i64; WIDE]> {
        let r = self.rows.get(self.pos).copied();
        self.pos += 1;
        r
    }
}
struct WideFilter<'a> {
    child: Box<dyn WideOp + 'a>,
    pred: Box<dyn Fn(&WideRow) -> bool>,
}
impl WideOp for WideFilter<'_> {
    fn next(&mut self) -> Option<[i64; WIDE]> {
        while let Some(row) = self.child.next() {
            if (self.pred)(&row) {
                return Some(row);
            }
        }
        None
    }
}

fn wide_iterator(rows: &[[i64; WIDE]]) -> i64 {
    let scan: Box<dyn WideOp> = Box::new(WideScan { rows, pos: 0 });
    let mut filter: Box<dyn WideOp> = Box::new(WideFilter {
        child: scan,
        pred: Box::new(|r| r[2] > 20),
    });
    let mut sum = 0;
    while let Some(row) = filter.next() {
        sum += row[2] * 2;
    }
    sum
}

// ---------------------------------------------------------------- measuring

fn measure(name: &str, expected: i64, mut f: impl FnMut() -> i64) {
    assert_eq!(black_box(f()), expected, "{name} gave a wrong answer");
    let samples: Vec<Duration> = (0..7)
        .map(|_| {
            let t = Instant::now();
            let v = black_box(f());
            let d = t.elapsed();
            assert_eq!(v, expected);
            d
        })
        .collect();
    let s = Summary::of(&samples);
    let ns = s.median.as_secs_f64() * 1e9 / N as f64;
    println!(
        "{name}|{:.1}|{:.2}|{:.1}|{:.1}",
        s.median.as_secs_f64() * 1e3,
        ns,
        s.min.as_secs_f64() * 1e3,
        s.max.as_secs_f64() * 1e3
    );
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> datafusion::error::Result<()> {
    let c = black_box(columns());
    let want = expected(&c);
    println!(
        "rows: {N}, passing amount > 20: {}",
        c.amount.iter().filter(|&&a| a > 20).count()
    );
    println!("answer: {want}");
    println!("-- name|median ms|ns per row|min ms|max ms");
    measure(
        "Textbook iterator: heap rows, interpreted expressions, virtual calls",
        want,
        || textbook(&c),
    );
    measure(
        "Fixed-size rows, interpreted expressions, virtual calls",
        want,
        || fixed_rows_interpreted(&c),
    );
    measure(
        "Fixed-size rows, compiled expressions, virtual calls",
        want,
        || fixed_rows_compiled_exprs(&c),
    );
    measure(
        "Fixed-size rows, compiled expressions, static dispatch",
        want,
        || static_dispatch(&c),
    );
    measure("Hand-written loop over the amount column", want, || {
        hand_written(&c)
    });
    let wide = black_box(wide_rows(&c));
    measure("Hand-written loop over 128-byte rows", want, || {
        hand_written_wide(&wide)
    });
    measure("Iterator over 128-byte rows, virtual calls", want, || {
        wide_iterator(&wide)
    });
    drop(wide);

    // The same query in a real engine: DataFusion 56, one partition, data already in memory as Arrow.
    let schema = Arc::new(Schema::new(vec![
        Field::new("id", DataType::Int64, false),
        Field::new("customer_id", DataType::Int64, false),
        Field::new("amount", DataType::Int64, false),
    ]));
    let batches: Vec<RecordBatch> = (0..N)
        .step_by(8192)
        .map(|start| {
            let end = (start + 8192).min(N);
            RecordBatch::try_new(
                schema.clone(),
                vec![
                    Arc::new(Int64Array::from(c.id[start..end].to_vec())),
                    Arc::new(Int64Array::from(c.customer_id[start..end].to_vec())),
                    Arc::new(Int64Array::from(c.amount[start..end].to_vec())),
                ],
            )
            .unwrap()
        })
        .collect();
    let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
    ctx.register_table(
        "orders",
        Arc::new(MemTable::try_new(schema, vec![batches])?),
    )?;
    let sql = "SELECT sum(amount * 2) AS s FROM orders WHERE amount > 20";
    let run = || async {
        let b = ctx.sql(sql).await.unwrap().collect().await.unwrap();
        b[0].column(0)
            .as_any()
            .downcast_ref::<Int64Array>()
            .unwrap()
            .value(0)
    };
    assert_eq!(run().await, want);
    let mut samples = Vec::new();
    for _ in 0..7 {
        let t = Instant::now();
        let v = run().await;
        samples.push(t.elapsed());
        assert_eq!(v, want);
    }
    let s = Summary::of(&samples);
    println!(
        "DataFusion 56, one partition (8,192-row batches)|{:.1}|{:.2}|{:.1}|{:.1}",
        s.median.as_secs_f64() * 1e3,
        s.median.as_secs_f64() * 1e9 / N as f64,
        s.min.as_secs_f64() * 1e3,
        s.max.as_secs_f64() * 1e3
    );
    Ok(())
}
