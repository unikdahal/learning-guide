//! Article: "The iterator (Volcano) model" (programs from its "Worked example" and "In Rust" sections).
//! A small iterator engine written from scratch: every operator implements open, next and close, and
//! hands back one row per call to next. A tracing wrapper records every call and every row that comes
//! back, so the article can replay how rows are pulled up the tree, one at a time.
//! Run: cargo run -p m05-execution --example volcano
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::rc::Rc;

// ---------------------------------------------------------------- rows

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Int(i64),
    Text(&'static str),
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Value::Int(v) => write!(f, "{v}"),
            Value::Text(s) => write!(f, "{s}"),
        }
    }
}

pub type Row = Vec<Value>;

fn int(row: &Row, i: usize) -> i64 {
    match row[i] {
        Value::Int(v) => v,
        Value::Text(_) => panic!("column {i} is not an integer"),
    }
}

fn show(row: &Row) -> String {
    let cells: Vec<String> = row.iter().map(|v| v.to_string()).collect();
    format!("({})", cells.join(", "))
}

// ---------------------------------------------------------------- the interface

/// The iterator interface. Every operator, whatever its algorithm, looks the same to its parent.
pub trait Operator {
    /// Prepare to produce rows: open children, allocate state.
    fn open(&mut self);
    /// Produce the next row, or None when there are no more.
    fn next(&mut self) -> Option<Row>;
    /// Release state and close children.
    fn close(&mut self);
}

pub type BoxedOp = Box<dyn Operator>;

// ---------------------------------------------------------------- operators

pub struct Scan {
    rows: Vec<Row>,
    pos: usize,
}

impl Scan {
    pub fn new(rows: Vec<Row>) -> Self {
        Scan { rows, pos: 0 }
    }
}

impl Operator for Scan {
    fn open(&mut self) {
        self.pos = 0;
    }
    fn next(&mut self) -> Option<Row> {
        let row = self.rows.get(self.pos).cloned();
        self.pos += 1;
        row
    }
    fn close(&mut self) {}
}

pub struct Filter {
    child: BoxedOp,
    predicate: Box<dyn Fn(&Row) -> bool>,
}

impl Operator for Filter {
    fn open(&mut self) {
        self.child.open();
    }
    fn next(&mut self) -> Option<Row> {
        // Keep pulling until a row passes, or the input ends.
        while let Some(row) = self.child.next() {
            if (self.predicate)(&row) {
                return Some(row);
            }
        }
        None
    }
    fn close(&mut self) {
        self.child.close();
    }
}

pub struct Project {
    child: BoxedOp,
    exprs: Box<dyn Fn(&Row) -> Row>,
}

impl Operator for Project {
    fn open(&mut self) {
        self.child.open();
    }
    fn next(&mut self) -> Option<Row> {
        self.child.next().map(|row| (self.exprs)(&row))
    }
    fn close(&mut self) {
        self.child.close();
    }
}

pub struct Limit {
    child: BoxedOp,
    limit: usize,
    produced: usize,
}

impl Operator for Limit {
    fn open(&mut self) {
        self.produced = 0;
        self.child.open();
    }
    fn next(&mut self) -> Option<Row> {
        // Once the limit is reached, stop asking: the child is never called again.
        if self.produced == self.limit {
            return None;
        }
        let row = self.child.next()?;
        self.produced += 1;
        Some(row)
    }
    fn close(&mut self) {
        self.child.close();
    }
}

/// GROUP BY key, sum(value). It cannot return its first group until it has seen every input row.
pub struct HashAggregate {
    child: BoxedOp,
    key: usize,
    value: usize,
    output: Option<std::vec::IntoIter<Row>>,
}

impl Operator for HashAggregate {
    fn open(&mut self) {
        self.child.open();
        self.output = None;
    }
    fn next(&mut self) -> Option<Row> {
        if self.output.is_none() {
            // The first call drains the whole input.
            let mut groups: Vec<(i64, i64)> = Vec::new();
            let mut index: HashMap<i64, usize> = HashMap::new();
            while let Some(row) = self.child.next() {
                let k = int(&row, self.key);
                let slot = *index.entry(k).or_insert_with(|| {
                    groups.push((k, 0));
                    groups.len() - 1
                });
                groups[slot].1 += int(&row, self.value);
            }
            let rows = groups
                .into_iter()
                .map(|(k, s)| vec![Value::Int(k), Value::Int(s)]);
            self.output = Some(rows.collect::<Vec<_>>().into_iter());
        }
        self.output.as_mut().unwrap().next()
    }
    fn close(&mut self) {
        self.output = None;
        self.child.close();
    }
}

/// Inner hash join. open() reads the whole build side into a hash table; next() streams the probe side.
pub struct HashJoin {
    build: BoxedOp,
    probe: BoxedOp,
    build_key: usize,
    probe_key: usize,
    table: HashMap<i64, Vec<Row>>,
    pending: VecDeque<Row>,
}

impl Operator for HashJoin {
    fn open(&mut self) {
        self.build.open();
        self.table.clear();
        while let Some(row) = self.build.next() {
            self.table
                .entry(int(&row, self.build_key))
                .or_default()
                .push(row);
        }
        self.build.close();
        self.probe.open();
    }
    fn next(&mut self) -> Option<Row> {
        loop {
            if let Some(row) = self.pending.pop_front() {
                return Some(row);
            }
            let probe = self.probe.next()?;
            if let Some(matches) = self.table.get(&int(&probe, self.probe_key)) {
                for m in matches {
                    let mut joined = probe.clone();
                    joined.extend(m.iter().cloned());
                    self.pending.push_back(joined);
                }
            }
        }
    }
    fn close(&mut self) {
        self.table.clear();
        self.probe.close();
    }
}

// ---------------------------------------------------------------- tracing

/// One recorded event: which operator, how deep in the call stack, what happened.
pub struct Event {
    pub depth: usize,
    pub op: String,
    pub what: String,
}

#[derive(Default)]
pub struct Tracer {
    pub events: Vec<Event>,
    depth: usize,
}

pub type SharedTracer = Rc<RefCell<Tracer>>;

/// Wraps any operator and records each call and its result. The operators above don't know it is there.
pub struct Traced {
    name: String,
    inner: BoxedOp,
    tracer: SharedTracer,
}

impl Traced {
    fn call(&self, what: &str) {
        let mut t = self.tracer.borrow_mut();
        let depth = t.depth;
        t.events.push(Event {
            depth,
            op: self.name.clone(),
            what: format!("{what}()"),
        });
        t.depth += 1;
    }
    fn done(&self, what: String) {
        let mut t = self.tracer.borrow_mut();
        t.depth -= 1;
        let depth = t.depth;
        t.events.push(Event {
            depth,
            op: self.name.clone(),
            what,
        });
    }
}

impl Operator for Traced {
    fn open(&mut self) {
        self.call("open");
        self.inner.open();
        self.done("opened".into());
    }
    fn next(&mut self) -> Option<Row> {
        self.call("next");
        let row = self.inner.next();
        let what = match &row {
            Some(r) => format!("returns {}", show(r)),
            None => "returns end".into(),
        };
        self.done(what);
        row
    }
    fn close(&mut self) {
        self.call("close");
        self.inner.close();
        self.done("closed".into());
    }
}

/// Builds plans whose every operator is traced into the same tracer.
pub struct Builder {
    pub tracer: SharedTracer,
}

impl Builder {
    fn wrap(&self, name: &str, op: impl Operator + 'static) -> BoxedOp {
        Box::new(Traced {
            name: name.into(),
            inner: Box::new(op),
            tracer: self.tracer.clone(),
        })
    }
    pub fn scan(&self, name: &str, rows: Vec<Row>) -> BoxedOp {
        self.wrap(name, Scan::new(rows))
    }
    pub fn filter(
        &self,
        name: &str,
        child: BoxedOp,
        p: impl Fn(&Row) -> bool + 'static,
    ) -> BoxedOp {
        self.wrap(
            name,
            Filter {
                child,
                predicate: Box::new(p),
            },
        )
    }
    pub fn project(
        &self,
        name: &str,
        child: BoxedOp,
        f: impl Fn(&Row) -> Row + 'static,
    ) -> BoxedOp {
        self.wrap(
            name,
            Project {
                child,
                exprs: Box::new(f),
            },
        )
    }
    pub fn limit(&self, name: &str, child: BoxedOp, limit: usize) -> BoxedOp {
        self.wrap(
            name,
            Limit {
                child,
                limit,
                produced: 0,
            },
        )
    }
    pub fn aggregate(&self, name: &str, child: BoxedOp, key: usize, value: usize) -> BoxedOp {
        self.wrap(
            name,
            HashAggregate {
                child,
                key,
                value,
                output: None,
            },
        )
    }
    pub fn join(
        &self,
        name: &str,
        build: BoxedOp,
        probe: BoxedOp,
        bk: usize,
        pk: usize,
    ) -> BoxedOp {
        let op = HashJoin {
            build,
            probe,
            build_key: bk,
            probe_key: pk,
            table: HashMap::new(),
            pending: VecDeque::new(),
        };
        self.wrap(name, op)
    }
}

/// Runs a plan the way an engine's top level does: open, call next until the end, close.
pub fn run(plan: &mut BoxedOp) -> Vec<Row> {
    plan.open();
    let mut out = Vec::new();
    while let Some(row) = plan.next() {
        out.push(row);
    }
    plan.close();
    out
}

// ---------------------------------------------------------------- the demo

/// orders(id, customer_id, amount)
fn orders() -> Vec<Row> {
    use Value::Int;
    [
        (1, 1, 30),
        (2, 2, 10),
        (3, 1, 50),
        (4, 3, 5),
        (5, 2, 25),
        (6, 3, 40),
    ]
    .into_iter()
    .map(|(a, b, c)| vec![Int(a), Int(b), Int(c)])
    .collect()
}

/// customers(id, name)
fn customers() -> Vec<Row> {
    use Value::{Int, Text};
    vec![
        vec![Int(1), Text("Asha")],
        vec![Int(2), Text("Bo")],
        vec![Int(3), Text("Cy")],
    ]
}

type PlanFn = fn(&Builder) -> BoxedOp;

fn cases() -> Vec<(&'static str, &'static str, PlanFn)> {
    vec![
        (
            "Filter and project",
            "SELECT id, amount * 2 FROM orders WHERE amount > 20",
            |b| {
                let scan = b.scan("Scan orders", orders());
                let filter = b.filter("Filter amount > 20", scan, |r| int(r, 2) > 20);
                b.project("Project id, amount * 2", filter, |r| {
                    vec![r[0].clone(), Value::Int(int(r, 2) * 2)]
                })
            },
        ),
        (
            "LIMIT stops the pulling",
            "SELECT id, amount * 2 FROM orders WHERE amount > 20 LIMIT 2",
            |b| {
                let scan = b.scan("Scan orders", orders());
                let filter = b.filter("Filter amount > 20", scan, |r| int(r, 2) > 20);
                let project = b.project("Project id, amount * 2", filter, |r| {
                    vec![r[0].clone(), Value::Int(int(r, 2) * 2)]
                });
                b.limit("Limit 2", project, 2)
            },
        ),
        (
            "GROUP BY must see everything",
            "SELECT customer_id, sum(amount) FROM orders GROUP BY customer_id",
            |b| {
                let scan = b.scan("Scan orders", orders());
                b.aggregate("HashAggregate customer_id, sum(amount)", scan, 1, 2)
            },
        ),
        (
            "Hash join builds in open()",
            "SELECT o.id, c.name FROM orders o JOIN customers c ON o.customer_id = c.id WHERE o.amount > 20",
            |b| {
                let build = b.scan("Scan customers", customers());
                let scan = b.scan("Scan orders", orders());
                let probe = b.filter("Filter amount > 20", scan, |r| int(r, 2) > 20);
                let join = b.join("HashJoin customer_id = id", build, probe, 0, 1);
                b.project("Project o.id, c.name", join, |r| {
                    vec![r[0].clone(), r[4].clone()]
                })
            },
        ),
    ]
}

fn main() {
    for (title, sql, build) in cases() {
        let builder = Builder {
            tracer: Rc::new(RefCell::new(Tracer::default())),
        };
        let mut plan = build(&builder);
        let result = run(&mut plan);
        let tracer = builder.tracer.borrow();
        println!("=== {title}\n-- sql\n{sql}\n-- trace");
        for e in &tracer.events {
            println!("{}|{}|{}", e.depth, e.op, e.what);
        }
        // How often each operator was called, in the order operators first appear.
        let mut counts: Vec<(String, [usize; 3])> = Vec::new();
        for e in tracer.events.iter().filter(|e| e.what.ends_with("()")) {
            let i = match counts.iter().position(|(op, _)| *op == e.op) {
                Some(i) => i,
                None => {
                    counts.push((e.op.clone(), [0; 3]));
                    counts.len() - 1
                }
            };
            let k = ["open()", "next()", "close()"]
                .iter()
                .position(|w| *w == e.what)
                .unwrap();
            counts[i].1[k] += 1;
        }
        println!("-- calls");
        for (op, [o, n, c]) in &counts {
            println!("{op}|{o}|{n}|{c}");
        }
        println!("-- result");
        for row in &result {
            println!("{}", show(row));
        }
        println!();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn traced(i: usize) -> (Vec<Row>, Vec<Event>) {
        let builder = Builder {
            tracer: Rc::new(RefCell::new(Tracer::default())),
        };
        let mut plan = (cases()[i].2)(&builder);
        let rows = run(&mut plan);
        let events = std::mem::take(&mut builder.tracer.borrow_mut().events);
        (rows, events)
    }

    fn next_calls(events: &[Event], op: &str) -> usize {
        events
            .iter()
            .filter(|e| e.op == op && e.what == "next()")
            .count()
    }

    #[test]
    fn filter_and_project_give_the_right_rows() {
        let (rows, events) = traced(0);
        let ids: Vec<i64> = rows.iter().map(|r| int(r, 0)).collect();
        assert_eq!(ids, vec![1, 3, 5, 6]);
        // Every scan row plus the end marker: 6 rows + 1.
        assert_eq!(next_calls(&events, "Scan orders"), 7);
        // The projection is called once per output row, plus once to learn there are no more.
        assert_eq!(next_calls(&events, "Project id, amount * 2"), 5);
    }

    #[test]
    fn limit_stops_pulling_early() {
        let (rows, events) = traced(1);
        assert_eq!(rows.len(), 2);
        // Rows 1 and 3 are the first two that pass: the scan never reads past row 3.
        assert_eq!(next_calls(&events, "Scan orders"), 3);
    }

    #[test]
    fn aggregate_drains_its_input_on_the_first_call() {
        let (rows, events) = traced(2);
        assert_eq!(
            rows,
            vec![
                vec![Value::Int(1), Value::Int(80)],
                vec![Value::Int(2), Value::Int(35)],
                vec![Value::Int(3), Value::Int(45)],
            ]
        );
        let first_return = events
            .iter()
            .position(|e| e.op.starts_with("HashAggregate") && e.what.starts_with("returns"))
            .unwrap();
        let scans_before = events[..first_return]
            .iter()
            .filter(|e| e.op == "Scan orders" && e.what == "next()")
            .count();
        assert_eq!(scans_before, 7);
    }

    #[test]
    fn join_builds_during_open() {
        let (rows, events) = traced(3);
        let names: Vec<String> = rows.iter().map(|r| r[1].to_string()).collect();
        assert_eq!(names, vec!["Asha", "Asha", "Bo", "Cy"]);
        let opened = events
            .iter()
            .position(|e| e.op.starts_with("HashJoin") && e.what == "opened")
            .unwrap();
        let build_reads = events[..opened]
            .iter()
            .filter(|e| e.op == "Scan customers" && e.what == "next()")
            .count();
        assert_eq!(build_reads, 4);
    }

    #[test]
    fn calls_nest_properly() {
        for i in 0..cases().len() {
            let (_, events) = traced(i);
            let mut depth = 0usize;
            for e in &events {
                if e.what.ends_with("()") {
                    assert_eq!(e.depth, depth);
                    depth += 1;
                } else {
                    depth -= 1;
                    assert_eq!(e.depth, depth);
                }
            }
            assert_eq!(depth, 0);
        }
    }
}
