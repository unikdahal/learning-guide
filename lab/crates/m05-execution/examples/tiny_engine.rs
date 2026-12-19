//! Article: "Lab: a tiny vectorized engine in Rust" (the whole lab).
//! A pull-based engine over Arrow record batches, with scan, filter, project and limit, and a tuple-at-a-time
//! engine with the same operators over rows. Both run
//!     SELECT a, b * 2 + c FROM t WHERE a > 500 AND b < 700 [LIMIT n]
//! over 4,000,000 rows (c has 5% nulls), with the vectorized engine at several batch sizes, and DataFusion 56
//! runs the same SQL for reference. The results are compared, and the tests check edge cases.
//!
//! Run: cargo run --release -p m05-execution --example tiny_engine
//! Test: cargo test -p m05-execution --example tiny_engine
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use datafusion::arrow::array::{Array, ArrayRef, BooleanArray, Datum, Int64Array, Scalar};
use datafusion::arrow::compute::filter_record_batch;
use datafusion::arrow::compute::kernels::{boolean, cmp, numeric};
use datafusion::arrow::datatypes::{DataType, Field, Schema, SchemaRef};
use datafusion::arrow::error::ArrowError;
use datafusion::arrow::record_batch::RecordBatch;

type Result<T> = std::result::Result<T, ArrowError>;

// ================================================================ expressions

/// A tiny expression language over i64 columns.
#[derive(Clone, Debug)]
enum Expr {
    Col(usize),
    Lit(i64),
    Add(Box<Expr>, Box<Expr>),
    Mul(Box<Expr>, Box<Expr>),
    Gt(Box<Expr>, Box<Expr>),
    Lt(Box<Expr>, Box<Expr>),
    And(Box<Expr>, Box<Expr>),
}

fn col(i: usize) -> Expr {
    Expr::Col(i)
}
fn lit(v: i64) -> Expr {
    Expr::Lit(v)
}
fn bin(f: fn(Box<Expr>, Box<Expr>) -> Expr, l: Expr, r: Expr) -> Expr {
    f(Box::new(l), Box::new(r))
}

/// The result of evaluating an expression on a batch: a column, or one value for every row.
enum Columnar {
    Array(ArrayRef),
    Scalar(Scalar<Int64Array>),
}

impl Columnar {
    fn datum(&self) -> &dyn Datum {
        match self {
            Columnar::Array(a) => a,
            Columnar::Scalar(s) => s,
        }
    }
    fn into_array(self, rows: usize) -> ArrayRef {
        match self {
            Columnar::Array(a) => a,
            Columnar::Scalar(s) => {
                let v = s.into_inner();
                Arc::new(Int64Array::from(vec![v.value(0); rows]))
            }
        }
    }
}

/// Vectorized evaluation: each operator is one Arrow kernel over the whole batch. Literals stay scalars,
/// so `b * 2` uses the array-by-scalar kernel instead of a column of 2s.
fn eval(e: &Expr, batch: &RecordBatch) -> Result<Columnar> {
    Ok(match e {
        Expr::Col(i) => Columnar::Array(Arc::clone(batch.column(*i))),
        Expr::Lit(v) => Columnar::Scalar(Scalar::new(Int64Array::from(vec![*v]))),
        Expr::Add(l, r) => Columnar::Array(numeric::add(
            eval(l, batch)?.datum(),
            eval(r, batch)?.datum(),
        )?),
        Expr::Mul(l, r) => Columnar::Array(numeric::mul(
            eval(l, batch)?.datum(),
            eval(r, batch)?.datum(),
        )?),
        Expr::Gt(l, r) => Columnar::Array(Arc::new(cmp::gt(
            eval(l, batch)?.datum(),
            eval(r, batch)?.datum(),
        )?)),
        Expr::Lt(l, r) => Columnar::Array(Arc::new(cmp::lt(
            eval(l, batch)?.datum(),
            eval(r, batch)?.datum(),
        )?)),
        Expr::And(l, r) => {
            let (l, r) = (
                eval(l, batch)?.into_array(batch.num_rows()),
                eval(r, batch)?.into_array(batch.num_rows()),
            );
            let (l, r) = (as_bool(&l)?, as_bool(&r)?);
            Columnar::Array(Arc::new(boolean::and_kleene(l, r)?))
        }
    })
}

fn as_bool(a: &ArrayRef) -> Result<&BooleanArray> {
    a.as_any()
        .downcast_ref::<BooleanArray>()
        .ok_or_else(|| ArrowError::ComputeError("expected a boolean".into()))
}

// ================================================================ the vectorized engine

/// Every operator produces batches on request. `None` means the end.
trait Operator {
    fn schema(&self) -> SchemaRef;
    fn next(&mut self) -> Option<Result<RecordBatch>>;
}

/// Hands out a table, already in Arrow batches, one batch at a time, and counts the rows it handed out.
struct Scan {
    batches: Rc<Vec<RecordBatch>>,
    pos: usize,
    scanned: Rc<Cell<usize>>,
}

impl Operator for Scan {
    fn schema(&self) -> SchemaRef {
        self.batches[0].schema()
    }
    fn next(&mut self) -> Option<Result<RecordBatch>> {
        let b = self.batches.get(self.pos)?.clone(); // cheap: the arrays are reference-counted
        self.pos += 1;
        self.scanned.set(self.scanned.get() + b.num_rows());
        Some(Ok(b))
    }
}

/// Keeps the rows where the predicate is true. NULL counts as false, as in SQL's WHERE.
struct Filter {
    input: Box<dyn Operator>,
    predicate: Expr,
}

impl Operator for Filter {
    fn schema(&self) -> SchemaRef {
        self.input.schema()
    }
    fn next(&mut self) -> Option<Result<RecordBatch>> {
        loop {
            let batch = match self.input.next()? {
                Ok(b) => b,
                Err(e) => return Some(Err(e)),
            };
            let out = eval(&self.predicate, &batch)
                .map(|m| m.into_array(batch.num_rows()))
                .and_then(|m| filter_record_batch(&batch, as_bool(&m)?));
            match out {
                Ok(b) if b.num_rows() == 0 => continue, // nothing passed: ask for the next batch
                other => return Some(other),
            }
        }
    }
}

/// Computes a list of expressions into a new batch.
struct Project {
    input: Box<dyn Operator>,
    exprs: Vec<Expr>,
    schema: SchemaRef,
}

impl Project {
    fn new(input: Box<dyn Operator>, exprs: Vec<(&str, Expr)>) -> Project {
        let fields: Vec<Field> = exprs
            .iter()
            .map(|(n, _)| Field::new(*n, DataType::Int64, true))
            .collect();
        Project {
            input,
            exprs: exprs.into_iter().map(|(_, e)| e).collect(),
            schema: Arc::new(Schema::new(fields)),
        }
    }
}

impl Operator for Project {
    fn schema(&self) -> SchemaRef {
        Arc::clone(&self.schema)
    }
    fn next(&mut self) -> Option<Result<RecordBatch>> {
        let batch = match self.input.next()? {
            Ok(b) => b,
            Err(e) => return Some(Err(e)),
        };
        let columns: Result<Vec<ArrayRef>> = self
            .exprs
            .iter()
            .map(|e| eval(e, &batch).map(|c| c.into_array(batch.num_rows())))
            .collect();
        Some(columns.and_then(|c| RecordBatch::try_new(Arc::clone(&self.schema), c)))
    }
}

/// Passes on at most `remaining` rows, then stops pulling from its input.
struct Limit {
    input: Box<dyn Operator>,
    remaining: usize,
}

impl Operator for Limit {
    fn schema(&self) -> SchemaRef {
        self.input.schema()
    }
    fn next(&mut self) -> Option<Result<RecordBatch>> {
        if self.remaining == 0 {
            return None; // never calls next() again: everything below stops
        }
        let batch = match self.input.next()? {
            Ok(b) => b,
            Err(e) => return Some(Err(e)),
        };
        let n = batch.num_rows().min(self.remaining);
        self.remaining -= n;
        Some(Ok(batch.slice(0, n))) // zero-copy: a view of the first n rows
    }
}

// ================================================================ the tuple-at-a-time engine

/// A row of up to three nullable i64 values, kept on the stack: no allocation per row.
type Row = [Option<i64>; 3];

trait RowOperator {
    fn next(&mut self) -> Option<Row>;
}

struct RowScan {
    rows: Rc<Vec<Row>>,
    pos: usize,
    scanned: Rc<Cell<usize>>,
}
impl RowOperator for RowScan {
    fn next(&mut self) -> Option<Row> {
        let r = *self.rows.get(self.pos)?;
        self.pos += 1;
        self.scanned.set(self.scanned.get() + 1);
        Some(r)
    }
}

/// Interprets an expression for one row. NULL in, NULL out; comparisons give 1 or 0.
fn eval_row(e: &Expr, row: &Row) -> Option<i64> {
    match e {
        Expr::Col(i) => row[*i],
        Expr::Lit(v) => Some(*v),
        Expr::Add(l, r) => Some(eval_row(l, row)?.wrapping_add(eval_row(r, row)?)),
        Expr::Mul(l, r) => Some(eval_row(l, row)?.wrapping_mul(eval_row(r, row)?)),
        Expr::Gt(l, r) => Some(i64::from(eval_row(l, row)? > eval_row(r, row)?)),
        Expr::Lt(l, r) => Some(i64::from(eval_row(l, row)? < eval_row(r, row)?)),
        // SQL's three-valued AND: false wins over NULL.
        Expr::And(l, r) => match (eval_row(l, row), eval_row(r, row)) {
            (Some(0), _) | (_, Some(0)) => Some(0),
            (Some(_), Some(_)) => Some(1),
            _ => None,
        },
    }
}

struct RowFilter {
    input: Box<dyn RowOperator>,
    predicate: Expr,
}
impl RowOperator for RowFilter {
    fn next(&mut self) -> Option<Row> {
        loop {
            let r = self.input.next()?;
            if eval_row(&self.predicate, &r) == Some(1) {
                return Some(r);
            }
        }
    }
}

struct RowProject {
    input: Box<dyn RowOperator>,
    exprs: Vec<Expr>,
}
impl RowOperator for RowProject {
    fn next(&mut self) -> Option<Row> {
        let r = self.input.next()?;
        let mut out = [None; 3];
        for (o, e) in out.iter_mut().zip(&self.exprs) {
            *o = eval_row(e, &r);
        }
        Some(out)
    }
}

struct RowLimit {
    input: Box<dyn RowOperator>,
    remaining: usize,
}
impl RowOperator for RowLimit {
    fn next(&mut self) -> Option<Row> {
        if self.remaining == 0 {
            return None;
        }
        self.remaining -= 1;
        self.input.next()
    }
}

// ================================================================ the query, three ways

/// WHERE a > 500 AND b < 700
fn predicate() -> Expr {
    bin(
        Expr::And,
        bin(Expr::Gt, col(0), lit(500)),
        bin(Expr::Lt, col(1), lit(700)),
    )
}
/// SELECT a, b * 2 + c
fn projection() -> Vec<(&'static str, Expr)> {
    vec![
        ("a", col(0)),
        ("x", bin(Expr::Add, bin(Expr::Mul, col(1), lit(2)), col(2))),
    ]
}

fn vectorized_plan(
    batches: &Rc<Vec<RecordBatch>>,
    limit: Option<usize>,
    scanned: &Rc<Cell<usize>>,
) -> Box<dyn Operator> {
    let scan = Box::new(Scan {
        batches: Rc::clone(batches),
        pos: 0,
        scanned: Rc::clone(scanned),
    });
    let filter = Box::new(Filter {
        input: scan,
        predicate: predicate(),
    });
    let project: Box<dyn Operator> = Box::new(Project::new(filter, projection()));
    match limit {
        Some(n) => Box::new(Limit {
            input: project,
            remaining: n,
        }),
        None => project,
    }
}

fn row_plan(
    rows: &Rc<Vec<Row>>,
    limit: Option<usize>,
    scanned: &Rc<Cell<usize>>,
) -> Box<dyn RowOperator> {
    let scan = Box::new(RowScan {
        rows: Rc::clone(rows),
        pos: 0,
        scanned: Rc::clone(scanned),
    });
    let filter = Box::new(RowFilter {
        input: scan,
        predicate: predicate(),
    });
    let project: Box<dyn RowOperator> = Box::new(RowProject {
        input: filter,
        exprs: projection().into_iter().map(|(_, e)| e).collect(),
    });
    match limit {
        Some(n) => Box::new(RowLimit {
            input: project,
            remaining: n,
        }),
        None => project,
    }
}

/// A checksum of a result, the same for rows and batches: number of rows, sum of a, sum and null count of x.
#[derive(Debug, PartialEq, Default, Clone, Copy)]
struct Check {
    rows: usize,
    sum_a: i64,
    sum_x: i64,
    nulls_x: usize,
}

fn drain(mut op: Box<dyn Operator>) -> Result<Check> {
    let schema = op.schema();
    let mut c = Check::default();
    while let Some(b) = op.next() {
        let b = b?;
        assert_eq!(
            b.schema(),
            schema,
            "an operator produced a batch that doesn't match its schema"
        );
        let a = b
            .column(0)
            .as_any()
            .downcast_ref::<Int64Array>()
            .expect("a");
        let x = b
            .column(1)
            .as_any()
            .downcast_ref::<Int64Array>()
            .expect("x");
        c.rows += b.num_rows();
        c.sum_a = c
            .sum_a
            .wrapping_add(a.iter().flatten().fold(0i64, |s, v| s.wrapping_add(v)));
        c.sum_x = c
            .sum_x
            .wrapping_add(x.iter().flatten().fold(0i64, |s, v| s.wrapping_add(v)));
        c.nulls_x += x.null_count();
    }
    Ok(c)
}

fn drain_rows(mut op: Box<dyn RowOperator>) -> Check {
    let mut c = Check::default();
    while let Some(r) = op.next() {
        c.rows += 1;
        c.sum_a = c.sum_a.wrapping_add(r[0].unwrap_or(0));
        match r[1] {
            Some(v) => c.sum_x = c.sum_x.wrapping_add(v),
            None => c.nulls_x += 1,
        }
    }
    c
}

// ================================================================ data

/// The table as three nullable columns: a, b and c.
type Columns = (Vec<Option<i64>>, Vec<Option<i64>>, Vec<Option<i64>>);

fn schema() -> SchemaRef {
    Arc::new(Schema::new(vec![
        Field::new("a", DataType::Int64, false),
        Field::new("b", DataType::Int64, false),
        Field::new("c", DataType::Int64, true),
    ]))
}

/// `rows` rows: a and b uniform over [0, 1000), c over [0, 100) with about 5% nulls.
fn table(rows: usize) -> Columns {
    let h = |i: usize, k: u64| {
        (i as u64)
            .wrapping_mul(k)
            .rotate_left(17)
            .wrapping_mul(0x9E37_79B9_7F4A_7C15)
            >> 11
    };
    let a = (0..rows).map(|i| Some((h(i, 3) % 1000) as i64)).collect();
    let b = (0..rows).map(|i| Some((h(i, 5) % 1000) as i64)).collect();
    let c = (0..rows)
        .map(|i| {
            if h(i, 7) % 20 == 0 {
                None
            } else {
                Some((h(i, 11) % 100) as i64)
            }
        })
        .collect();
    (a, b, c)
}

fn as_batches(t: &Columns, batch: usize) -> Result<Vec<RecordBatch>> {
    let n = t.0.len();
    (0..n)
        .step_by(batch)
        .map(|s| {
            let e = (s + batch).min(n);
            RecordBatch::try_new(
                schema(),
                vec![
                    Arc::new(Int64Array::from(t.0[s..e].to_vec())) as ArrayRef,
                    Arc::new(Int64Array::from(t.1[s..e].to_vec())),
                    Arc::new(Int64Array::from(t.2[s..e].to_vec())),
                ],
            )
        })
        .collect()
}

fn as_rows(t: &Columns) -> Vec<Row> {
    (0..t.0.len()).map(|i| [t.0[i], t.1[i], t.2[i]]).collect()
}

// ================================================================ main

fn median(mut v: Vec<Duration>) -> Duration {
    v.sort();
    v[v.len() / 2]
}

fn main() -> Result<()> {
    const ROWS: usize = 4_000_000;
    let runs = 7;
    let t = table(ROWS);
    let rows = Rc::new(as_rows(&t));
    let sizes = [16usize, 64, 256, 1024, 8192, 65536];
    let tables: Vec<Rc<Vec<RecordBatch>>> = sizes
        .iter()
        .map(|&b| as_batches(&t, b).map(Rc::new))
        .collect::<Result<_>>()?;
    println!(
        "{ROWS} rows; SELECT a, b * 2 + c FROM t WHERE a > 500 AND b < 700; medians of {runs} runs\n"
    );

    for limit in [None, Some(10)] {
        let label = limit.map_or("no limit".to_string(), |n| format!("LIMIT {n}"));
        let scanned = Rc::new(Cell::new(0));
        let mut times = Vec::new();
        let mut reference = Check::default();
        for _ in 0..runs {
            scanned.set(0);
            let t0 = Instant::now();
            reference = drain_rows(row_plan(&rows, limit, &scanned));
            times.push(t0.elapsed());
        }
        let ns = |d: Duration| d.as_secs_f64() * 1e9 / ROWS as f64;
        println!(
            "RUN {label} | tuple at a time | {:.2} ns per input row | {:.1} µs | rows out {} | rows scanned {} | {reference:?}",
            ns(median(times.clone())),
            median(times).as_secs_f64() * 1e6,
            reference.rows,
            scanned.get()
        );
        for (size, batches) in sizes.iter().zip(&tables) {
            let mut times = Vec::new();
            for _ in 0..runs {
                scanned.set(0);
                let t0 = Instant::now();
                let c = drain(vectorized_plan(batches, limit, &scanned))?;
                times.push(t0.elapsed());
                assert_eq!(
                    c, reference,
                    "vectorized result differs at batch size {size}"
                );
            }
            println!(
                "RUN {label} | batches of {size} | {:.2} ns per input row | {:.1} µs | rows out {} | rows scanned {}",
                ns(median(times.clone())),
                median(times).as_secs_f64() * 1e6,
                reference.rows,
                scanned.get()
            );
        }
        // DataFusion 56 on the same batches of 8,192 rows, one partition.
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("runtime");
        let mut times = Vec::new();
        for _ in 0..runs {
            let (check, d) = rt
                .block_on(datafusion_run(&tables[4], limit))
                .map_err(|e| ArrowError::ExternalError(Box::new(e)))?;
            if limit.is_none() {
                assert_eq!(check, reference, "DataFusion result differs");
            } else {
                assert_eq!(check.rows, reference.rows);
            }
            times.push(d);
        }
        println!(
            "RUN {label} | DataFusion 56 | {:.2} ns per input row | {:.1} µs | rows out {}",
            ns(median(times.clone())),
            median(times).as_secs_f64() * 1e6,
            reference.rows
        );
        println!();
    }
    Ok(())
}

async fn datafusion_run(
    batches: &[RecordBatch],
    limit: Option<usize>,
) -> datafusion::error::Result<(Check, Duration)> {
    use datafusion::datasource::MemTable;
    use datafusion::prelude::*;
    let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
    ctx.register_table(
        "t",
        Arc::new(MemTable::try_new(schema(), vec![batches.to_vec()])?),
    )?;
    let lim = limit.map_or(String::new(), |n| format!(" LIMIT {n}"));
    let df = ctx
        .sql(&format!(
            "SELECT a, b * 2 + c AS x FROM t WHERE a > 500 AND b < 700{lim}"
        ))
        .await?;
    let t = Instant::now();
    let out = df.collect().await?;
    let d = t.elapsed();
    let mut c = Check::default();
    for b in out {
        let a = b
            .column(0)
            .as_any()
            .downcast_ref::<Int64Array>()
            .expect("a");
        let x = b
            .column(1)
            .as_any()
            .downcast_ref::<Int64Array>()
            .expect("x");
        c.rows += b.num_rows();
        c.sum_a = c
            .sum_a
            .wrapping_add(a.iter().flatten().fold(0i64, |s, v| s.wrapping_add(v)));
        c.sum_x = c
            .sum_x
            .wrapping_add(x.iter().flatten().fold(0i64, |s, v| s.wrapping_add(v)));
        c.nulls_x += x.null_count();
    }
    Ok((c, d))
}

// ================================================================ tests

#[cfg(test)]
mod tests {
    use super::*;

    fn small() -> Columns {
        table(10_000)
    }

    #[test]
    fn vectorized_matches_tuple_at_a_time_for_any_batch_size() {
        let t = small();
        let rows = Rc::new(as_rows(&t));
        let s = Rc::new(Cell::new(0));
        for limit in [None, Some(0), Some(1), Some(10), Some(5000)] {
            let expected = drain_rows(row_plan(&rows, limit, &s));
            for size in [1, 3, 7, 64, 1000, 10_000] {
                let batches = Rc::new(as_batches(&t, size).unwrap());
                let got = drain(vectorized_plan(&batches, limit, &s)).unwrap();
                assert_eq!(got, expected, "batch size {size}, limit {limit:?}");
            }
        }
    }

    #[test]
    fn limit_stops_the_scan() {
        let t = small();
        let batches = Rc::new(as_batches(&t, 100).unwrap());
        let scanned = Rc::new(Cell::new(0));
        let c = drain(vectorized_plan(&batches, Some(5), &scanned)).unwrap();
        assert_eq!(c.rows, 5);
        // About a quarter of rows pass, so one or two batches of 100 are enough.
        assert!(scanned.get() <= 300, "scanned {}", scanned.get());
        let scanned_rows = Rc::new(Cell::new(0));
        let c2 = drain_rows(row_plan(&Rc::new(as_rows(&t)), Some(5), &scanned_rows));
        assert_eq!(c2, c);
        assert!(scanned_rows.get() < 100);
    }

    #[test]
    fn null_semantics() {
        // c is NULL in row 1: x = b * 2 + c is NULL there, and the row still passes the filter on a and b.
        let t = (
            vec![Some(600), Some(700), Some(100)],
            vec![Some(1), Some(2), Some(3)],
            vec![Some(5), None, Some(7)],
        );
        let rows = Rc::new(as_rows(&t));
        let s = Rc::new(Cell::new(0));
        let expected = Check {
            rows: 2,
            sum_a: 1300,
            sum_x: 7,
            nulls_x: 1,
        };
        assert_eq!(drain_rows(row_plan(&rows, None, &s)), expected);
        assert_eq!(
            drain(vectorized_plan(
                &Rc::new(as_batches(&t, 2).unwrap()),
                None,
                &s
            ))
            .unwrap(),
            expected
        );
        // NULL AND false is false; NULL AND true is NULL, which WHERE treats as false.
        let r: Row = [None, Some(1), None];
        assert_eq!(eval_row(&predicate(), &r), None);
        let r: Row = [None, Some(900), None];
        assert_eq!(eval_row(&predicate(), &r), Some(0));
    }

    #[test]
    fn filter_skips_batches_where_nothing_passes() {
        // No row has a > 500 in the first two batches.
        let t = (
            vec![Some(1), Some(2), Some(3), Some(4), Some(900)],
            vec![Some(1); 5],
            vec![Some(1); 5],
        );
        let batches = Rc::new(as_batches(&t, 2).unwrap());
        let s = Rc::new(Cell::new(0));
        let mut op = vectorized_plan(&batches, None, &s);
        let first = op.next().unwrap().unwrap();
        assert_eq!(first.num_rows(), 1);
        assert_eq!(
            s.get(),
            5,
            "the filter pulled all three batches to find a passing row"
        );
        assert!(op.next().is_none());
    }
}
