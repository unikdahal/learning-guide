//! Article: "Query compilation with produce/consume" (programs from its "Worked example" and "In Rust" sections).
//! A query compiler in the style of HyPer: each operator has produce() and consume() methods that emit C code
//! instead of processing rows. Pipelines become loops, operators become statements inside them, and values stay
//! in local variables. The program prints every produce and consume call with the code it emitted, writes the
//! generated C program, compiles it with the system C compiler, runs it on 10,000,000 orders, and runs the
//! same queries in DataFusion 56 on one partition for comparison.
//! Run: cargo run --release -p m05-execution --example codegen
use std::fmt::Write as _;
use std::process::Command;
use std::sync::Arc;
use std::time::Instant;

use datafusion::arrow::array::{Int64Array, RecordBatch};
use datafusion::arrow::datatypes::{DataType, Field, Schema};
use datafusion::arrow::util::pretty::pretty_format_batches;
use datafusion::datasource::MemTable;
use datafusion::prelude::*;
use labkit::timing::Summary;

// ---------------------------------------------------------------- plans

/// A physical plan node. Expressions are written directly in C, over the column variables in scope.
enum Node {
    Scan {
        table: &'static str,
        cols: Vec<&'static str>,
    },
    Filter {
        pred: &'static str,
    },
    Project {
        name: &'static str,
        expr: &'static str,
    },
    /// Inner hash join: child 0 is the build side, child 1 the probe side. `payload` is carried from build to probe.
    HashJoin {
        build_key: &'static str,
        probe_key: &'static str,
        payload: &'static str,
    },
    /// GROUP BY key, sum(value); `key` None means one group.
    Aggregate {
        key: Option<&'static str>,
        value: &'static str,
    },
    /// The root: hands each result row to the caller.
    Output {
        cols: Vec<&'static str>,
    },
}

struct Op {
    node: Node,
    children: Vec<usize>,
    parent: Option<usize>,
}

struct Plan {
    ops: Vec<Op>,
}

impl Plan {
    fn add(&mut self, node: Node, children: Vec<usize>) -> usize {
        let id = self.ops.len();
        for &c in &children {
            self.ops[c].parent = Some(id);
        }
        self.ops.push(Op {
            node,
            children,
            parent: None,
        });
        id
    }

    fn name(&self, i: usize) -> String {
        match &self.ops[i].node {
            Node::Scan { table, .. } => format!("Scan {table}"),
            Node::Filter { pred } => format!("Filter {pred}"),
            Node::Project { name, expr } => format!("Project {name} = {expr}"),
            Node::HashJoin {
                build_key,
                probe_key,
                ..
            } => format!("HashJoin {build_key} = {probe_key}"),
            Node::Aggregate {
                key: Some(k),
                value,
            } => format!("Aggregate by {k}, sum({value})"),
            Node::Aggregate { key: None, value } => format!("Aggregate sum({value})"),
            Node::Output { .. } => "Output".into(),
        }
    }
}

// ---------------------------------------------------------------- the code generator

/// Emits C code. Every produce and consume call is recorded with the code it emitted.
struct Codegen<'p> {
    plan: &'p Plan,
    code: String,
    indent: usize,
    trace: Vec<(usize, String, String)>,
    depth: usize,
}

impl Codegen<'_> {
    fn line(&mut self, s: &str) {
        let _ = writeln!(self.code, "{}{s}", "    ".repeat(self.indent));
    }

    fn record(&mut self, what: &str, op: usize, start: usize) {
        let emitted = self.code[start..].to_string();
        let name = format!("{what} {}", self.plan.name(op));
        self.trace.push((self.depth, name, emitted));
    }

    /// produce(): "generate code that will produce this operator's rows, and push each into its parent".
    fn produce(&mut self, op: usize) {
        self.depth += 1;
        let start = self.code.len();
        let me = &self.plan.ops[op];
        match &me.node {
            Node::Scan { table, cols } => {
                // A pipeline starts here: one loop over the table.
                self.line(&format!("for (long i = 0; i < {table}_rows; i++) {{"));
                self.indent += 1;
                for c in cols {
                    self.line(&format!("long {c} = {table}_{c}[i];"));
                }
                self.record("produce", op, start);
                self.consume(me.parent.unwrap(), op);
                let start = self.code.len();
                self.indent -= 1;
                self.line("}");
                self.record("end of loop in", op, start);
            }
            Node::Filter { .. } | Node::Project { .. } | Node::Output { .. } => {
                self.record("produce", op, start);
                self.produce(me.children[0]);
            }
            Node::HashJoin { .. } => {
                self.line("ht_clear(&join_ht);");
                self.record("produce", op, start);
                // Build side first: its pipeline ends by inserting into the hash table.
                self.produce(me.children[0]);
                // Then the probe side: its pipeline continues through the join to the parent.
                self.produce(me.children[1]);
            }
            Node::Aggregate { key: None, .. } => {
                // With no GROUP BY there is one group: a local variable instead of a hash table.
                self.line("long sum = 0;");
                self.record("produce", op, start);
                self.produce(me.children[0]);
                let start = self.code.len();
                self.line("long key = 0;");
                self.record("produce the one group of", op, start);
                self.consume(me.parent.unwrap(), op);
            }
            Node::Aggregate { .. } => {
                self.line("ht_clear(&agg_ht);");
                self.record("produce", op, start);
                // The input pipeline ends by updating the hash table ...
                self.produce(me.children[0]);
                // ... and a new pipeline starts by looping over the groups.
                let start = self.code.len();
                self.line("for (long g = 0; g < agg_ht.used; g++) {");
                self.indent += 1;
                self.line("long key = agg_ht.slots[agg_ht.order[g]].key;");
                self.line("long sum = agg_ht.slots[agg_ht.order[g]].val;");
                self.record("produce groups of", op, start);
                self.consume(me.parent.unwrap(), op);
                let start = self.code.len();
                self.indent -= 1;
                self.line("}");
                self.record("end of loop in", op, start);
            }
        }
        self.depth -= 1;
    }

    /// consume(): "generate the code that handles one row arriving from this child", inside the child's loop.
    fn consume(&mut self, op: usize, from: usize) {
        self.depth += 1;
        let start = self.code.len();
        let me = &self.plan.ops[op];
        match &me.node {
            Node::Filter { pred } => {
                self.line(&format!("if ({pred}) {{"));
                self.indent += 1;
                self.record("consume", op, start);
                self.consume(me.parent.unwrap(), op);
                let start = self.code.len();
                self.indent -= 1;
                self.line("}");
                self.record("close", op, start);
            }
            Node::Project { name, expr } => {
                self.line(&format!("long {name} = {expr};"));
                self.record("consume", op, start);
                self.consume(me.parent.unwrap(), op);
            }
            Node::HashJoin {
                build_key,
                probe_key,
                payload,
            } => {
                if from == me.children[0] {
                    // Row from the build side: materialize it in the hash table. The pipeline ends here.
                    self.line(&format!("ht_put(&join_ht, {build_key}, {payload});"));
                    self.record("consume (build side)", op, start);
                } else {
                    self.line(&format!("long {payload} = ht_get(&join_ht, {probe_key});"));
                    self.line(&format!("if ({payload} != HT_MISSING) {{"));
                    self.indent += 1;
                    self.record("consume (probe side)", op, start);
                    self.consume(me.parent.unwrap(), op);
                    let start = self.code.len();
                    self.indent -= 1;
                    self.line("}");
                    self.record("close", op, start);
                }
            }
            Node::Aggregate { key: None, value } => {
                self.line(&format!("sum += {value};"));
                self.record("consume", op, start);
            }
            Node::Aggregate {
                key: Some(k),
                value,
            } => {
                // Rows end their journey here: the pipeline ends in the aggregate's hash table.
                self.line(&format!("ht_add(&agg_ht, {k}, {value});"));
                self.record("consume", op, start);
            }
            Node::Output { cols } => {
                let args: Vec<String> = cols.iter().map(|c| c.to_string()).collect();
                self.line(&format!("emit({});", args.join(", ")));
                self.record("consume", op, start);
            }
            Node::Scan { .. } => unreachable!("a scan has no children"),
        }
        self.depth -= 1;
    }
}

// ---------------------------------------------------------------- the generated program

const PRELUDE: &str = r#"#include <stdio.h>
#include <stdlib.h>
#include <time.h>
#define HT_MISSING (-1L)
#define EMPTY (-9223372036854775807L - 1)
/* Open addressing with linear probing: each slot holds its key and value together, so a lookup usually
   touches one cache line. `order` remembers slots in insertion order for iterating over groups. */
typedef struct { long key, val; } entry;
typedef struct { long cap, used; entry *slots; long *order; } ht;
static void ht_init(ht *h, long cap) {
    h->cap = cap; h->used = 0; h->slots = malloc(cap * sizeof(entry)); h->order = malloc(cap * sizeof(long));
}
static void ht_clear(ht *h) { h->used = 0; for (long i = 0; i < h->cap; i++) h->slots[i].key = EMPTY; }
static inline long ht_slot(ht *h, long k) {
    unsigned long s = ((unsigned long)k * 0x9E3779B97F4A7C15UL) >> 46;  /* top 18 bits: cap is 2^18 */
    while (h->slots[s].key != EMPTY && h->slots[s].key != k) s = (s + 1) & (h->cap - 1);
    return s;
}
static inline void ht_put(ht *h, long k, long v) {
    long s = ht_slot(h, k);
    if (h->slots[s].key == EMPTY) { h->slots[s].key = k; h->order[h->used++] = s; }
    h->slots[s].val = v;
}
static inline void ht_add(ht *h, long k, long v) {
    long s = ht_slot(h, k);
    if (h->slots[s].key == EMPTY) { h->slots[s].key = k; h->slots[s].val = 0; h->order[h->used++] = s; }
    h->slots[s].val += v;
}
static inline long ht_get(ht *h, long k) { long s = ht_slot(h, k); return h->slots[s].key == EMPTY ? HT_MISSING : h->slots[s].val; }

static long orders_rows, customers_rows;
static long *orders_customer_id, *orders_amount, *customers_id, *customers_region;
static ht join_ht, agg_ht;
static long result_rows, checksum;
static void emit(long a, long b) { result_rows++; checksum += a * 31 + b; }
"#;

fn program(queries: &[(&str, String)]) -> String {
    let mut c = String::from(PRELUDE);
    for (name, body) in queries {
        let _ = writeln!(c, "\nstatic void {name}(void) {{");
        for l in body.lines() {
            let _ = writeln!(c, "    {l}");
        }
        c.push_str("}\n");
    }
    c.push_str(
        r#"
static double now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec + t.tv_nsec * 1e-9; }
static int cmp(const void *a, const void *b) { double x = *(const double *)a, y = *(const double *)b; return (x > y) - (x < y); }
static void bench(const char *name, void (*q)(void)) {
    double t[9];
    for (int r = 0; r < 9; r++) { result_rows = 0; checksum = 0; double s = now(); q(); t[r] = now() - s; }
    qsort(t, 9, sizeof(double), cmp);
    printf("%s|%ld|%ld|%.2f|%.2f\n", name, result_rows, checksum, t[4] * 1e3, t[4] * 1e9 / orders_rows);
}
int main(void) {
    orders_rows = 10000000; customers_rows = 100000;
    orders_customer_id = malloc(orders_rows * sizeof(long)); orders_amount = malloc(orders_rows * sizeof(long));
    customers_id = malloc(customers_rows * sizeof(long)); customers_region = malloc(customers_rows * sizeof(long));
    for (long i = 0; i < orders_rows; i++) { orders_customer_id[i] = (i * 7919) % 100000; orders_amount[i] = 1 + (i * 31) % 100; }
    for (long i = 0; i < customers_rows; i++) { customers_id[i] = i; customers_region[i] = i % 5; }
    ht_init(&join_ht, 262144); ht_init(&agg_ht, 262144);
"#,
    );
    for (name, _) in queries {
        let _ = writeln!(c, "    bench(\"{name}\", {name});");
    }
    c.push_str("    return 0;\n}\n");
    c
}

fn sum_query() -> Plan {
    let mut p = Plan { ops: vec![] };
    let scan = p.add(
        Node::Scan {
            table: "orders",
            cols: vec!["customer_id", "amount"],
        },
        vec![],
    );
    let filter = p.add(
        Node::Filter {
            pred: "amount > 20",
        },
        vec![scan],
    );
    let project = p.add(
        Node::Project {
            name: "doubled",
            expr: "amount * 2",
        },
        vec![filter],
    );
    let agg = p.add(
        Node::Aggregate {
            key: None,
            value: "doubled",
        },
        vec![project],
    );
    p.add(
        Node::Output {
            cols: vec!["key", "sum"],
        },
        vec![agg],
    );
    p
}

fn join_query() -> Plan {
    let mut p = Plan { ops: vec![] };
    let customers = p.add(
        Node::Scan {
            table: "customers",
            cols: vec!["id", "region"],
        },
        vec![],
    );
    let orders = p.add(
        Node::Scan {
            table: "orders",
            cols: vec!["customer_id", "amount"],
        },
        vec![],
    );
    let filter = p.add(
        Node::Filter {
            pred: "amount > 20",
        },
        vec![orders],
    );
    let join = p.add(
        Node::HashJoin {
            build_key: "id",
            probe_key: "customer_id",
            payload: "region",
        },
        vec![customers, filter],
    );
    let agg = p.add(
        Node::Aggregate {
            key: Some("region"),
            value: "amount",
        },
        vec![join],
    );
    p.add(
        Node::Output {
            cols: vec!["key", "sum"],
        },
        vec![agg],
    );
    p
}

fn generate(title: &str, sql: &str, plan: &Plan) -> String {
    let mut g = Codegen {
        plan,
        code: String::new(),
        indent: 0,
        trace: vec![],
        depth: 0,
    };
    g.produce(plan.ops.len() - 1);
    println!("=== {title}\n-- sql\n{sql}\n-- trace");
    for (depth, name, code) in &g.trace {
        println!("{depth}|{name}|{}", code.trim_end().replace('\n', "\\n"));
    }
    println!("-- code\n{}", g.code.trim_end());
    g.code
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> datafusion::error::Result<()> {
    let sum_sql = "SELECT sum(amount * 2) FROM orders WHERE amount > 20";
    let join_sql = "SELECT c.region, sum(o.amount) FROM orders o JOIN customers c ON o.customer_id = c.id \
                    WHERE o.amount > 20 GROUP BY c.region";
    let q1 = generate("Filter and sum: one pipeline", sum_sql, &sum_query());
    println!();
    let q2 = generate(
        "Join and group by: three pipelines",
        join_sql,
        &join_query(),
    );

    // Compile the generated program and run it.
    let dir = std::env::temp_dir().join("m05-codegen");
    std::fs::create_dir_all(&dir)?;
    let src = dir.join("query.c");
    std::fs::write(&src, program(&[("q_sum", q1), ("q_join", q2)]))?;
    let exe = dir.join("query");
    let cc = Command::new("cc").arg("--version").output()?;
    let version = String::from_utf8_lossy(&cc.stdout)
        .lines()
        .next()
        .unwrap_or("")
        .to_string();
    println!("\n=== Compile and run\n-- compiler\n{version}");
    for opt in ["-O0", "-O2"] {
        let t = Instant::now();
        let status = Command::new("cc")
            .args([opt, "-o"])
            .arg(&exe)
            .arg(&src)
            .status()?;
        assert!(status.success(), "the C compiler failed");
        println!(
            "-- compile {opt}: {:.0} ms",
            t.elapsed().as_secs_f64() * 1e3
        );
        let out = Command::new(&exe).output()?;
        // name|result rows|checksum|median ms|ns per order row
        for l in String::from_utf8_lossy(&out.stdout).lines() {
            println!("{opt}|{l}");
        }
    }

    // The same queries in DataFusion 56, one partition, in-memory Arrow data.
    let n = 10_000_000usize;
    let o_schema = Arc::new(Schema::new(vec![
        Field::new("customer_id", DataType::Int64, false),
        Field::new("amount", DataType::Int64, false),
    ]));
    let o_batches: Vec<RecordBatch> = (0..n)
        .step_by(8192)
        .map(|s| {
            let e = (s + 8192).min(n) as i64;
            let s = s as i64;
            RecordBatch::try_new(
                o_schema.clone(),
                vec![
                    Arc::new(Int64Array::from_iter_values(
                        (s..e).map(|i| (i * 7919) % 100_000),
                    )),
                    Arc::new(Int64Array::from_iter_values(
                        (s..e).map(|i| 1 + (i * 31) % 100),
                    )),
                ],
            )
            .unwrap()
        })
        .collect();
    let c_schema = Arc::new(Schema::new(vec![
        Field::new("id", DataType::Int64, false),
        Field::new("region", DataType::Int64, false),
    ]));
    let c_batch = RecordBatch::try_new(
        c_schema.clone(),
        vec![
            Arc::new(Int64Array::from_iter_values(0..100_000)),
            Arc::new(Int64Array::from_iter_values((0..100_000).map(|i| i % 5))),
        ],
    )?;
    let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
    ctx.register_table(
        "orders",
        Arc::new(MemTable::try_new(o_schema, vec![o_batches])?),
    )?;
    ctx.register_table(
        "customers",
        Arc::new(MemTable::try_new(c_schema, vec![vec![c_batch]])?),
    )?;
    println!("\n=== DataFusion 56, one partition");
    for (name, sql) in [("q_sum", sum_sql), ("q_join", join_sql)] {
        let result = ctx.sql(sql).await?.collect().await?;
        println!("-- {name} result\n{}", pretty_format_batches(&result)?);
        let mut samples = Vec::new();
        for _ in 0..9 {
            let t = Instant::now();
            ctx.sql(sql).await?.collect().await?;
            samples.push(t.elapsed());
        }
        let d = Summary::of(&samples).median;
        println!(
            "{name}|{:.2}|{:.2}",
            d.as_secs_f64() * 1e3,
            d.as_secs_f64() * 1e9 / n as f64
        );
    }
    Ok(())
}
