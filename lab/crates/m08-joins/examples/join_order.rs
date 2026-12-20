//! Article: "Join ordering basics" (programs from its "Worked example", "Measured" and "In real engines" sections).
//! 1. How many join orders there are: left-deep orders (n!) and bushy trees ((2n - 2)! / (n - 1)!) for n tables.
//! 2. A star query: a fact table of 4,194,304 rows and three dimensions, a (1,024 rows, a filter keeps 1%),
//!    b (65,536 rows, a filter keeps 50%) and c (1,048,576 rows, no filter). Every left-deep order without a cross
//!    product, executed with hash joins: the size of every intermediate result, their sum, and the time.
//! 3. DataFusion 56 on the same data, with the joins written in the best and in the worst order: the plan it runs
//!    (its join order follows the query text) and its time.
//!
//! Run: cargo run --release -p m08-joins --example join_order
use std::hint::black_box;
use std::sync::Arc;
use std::time::{Duration, Instant};

use datafusion::arrow::array::{ArrayRef, Int64Array};
use datafusion::arrow::datatypes::{DataType, Field, Schema};
use datafusion::arrow::record_batch::RecordBatch;
use datafusion::datasource::MemTable;
use datafusion::error::Result;
use datafusion::physical_plan::{collect, displayable};
use datafusion::prelude::*;
use labkit::timing::Summary;

const FACT: usize = 4_194_304;
const DIMS: [(&str, usize, u64); 3] = [("a", 1_024, 1), ("b", 65_536, 50), ("c", 1_048_576, 100)];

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

fn factorial(n: u32) -> u128 {
    (1..=n as u128).product()
}

struct Data {
    /// fact.a_id, fact.b_id, fact.c_id
    fk: [Vec<i64>; 3],
    /// For each dimension, whether row id passes its filter.
    pass: [Vec<bool>; 3],
}

fn data() -> Data {
    let fk = [0, 1, 2].map(|d| {
        (0..FACT as u64)
            .map(|i| (rand(i, 10 + d as u64) % DIMS[d].1 as u64) as i64)
            .collect()
    });
    let pass = [0, 1, 2].map(|d| {
        (0..DIMS[d].1 as u64)
            .map(|i| rand(i, 20 + d as u64) % 100 < DIMS[d].2)
            .collect()
    });
    Data { fk, pass }
}

/// A chained hash table from dimension id to presence, built from the ids that passed the filter, as a hash join
/// would build it on a filtered dimension.
struct IdSet {
    bits: u32,
    heads: Vec<u32>,
    next: Vec<u32>,
    keys: Vec<i64>,
}

impl IdSet {
    fn build(keys: Vec<i64>) -> Self {
        let bits = keys.len().next_power_of_two().trailing_zeros().max(2);
        let mut t = IdSet {
            bits,
            heads: vec![0; 1 << bits],
            next: vec![0; keys.len()],
            keys,
        };
        for i in 0..t.keys.len() {
            let b = t.slot(t.keys[i]);
            t.next[i] = t.heads[b];
            t.heads[b] = i as u32 + 1;
        }
        t
    }
    fn slot(&self, k: i64) -> usize {
        ((k as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> (64 - self.bits)) as usize
    }
    fn contains(&self, k: i64) -> bool {
        let mut c = self.heads[self.slot(k)];
        while c != 0 {
            let i = c as usize - 1;
            if self.keys[i] == k {
                return true;
            }
            c = self.next[i];
        }
        false
    }
}

/// Executes one left-deep order: tables are 0 = fact, 1..=3 = dimensions a, b, c. Returns the size of each
/// intermediate result, in order.
fn run_order(d: &Data, order: &[usize]) -> Vec<usize> {
    let filtered = |dim: usize| -> Vec<i64> {
        (0..DIMS[dim].1)
            .filter(|&i| d.pass[dim][i])
            .map(|i| i as i64)
            .collect()
    };
    let mut sizes = Vec::new();
    // Before the fact table joins, the intermediate result is one dimension's filtered ids.
    let mut rows: Vec<u32>;
    let mut pos = 0;
    if order[0] == 0 {
        rows = (0..FACT as u32).collect();
        pos = 1;
    } else {
        let dim = order[0] - 1;
        let ids = IdSet::build(filtered(dim));
        let fkd = &d.fk[dim];
        // Join with the fact table, building on the (small) dimension side and probing the fact rows.
        assert_eq!(order[1], 0);
        rows = (0..FACT as u32)
            .filter(|&i| ids.contains(fkd[i as usize]))
            .collect();
        sizes.push(ids.keys.len());
        pos = pos.max(2);
    }
    sizes.push(rows.len());
    for &t in &order[pos..] {
        let dim = t - 1;
        let ids = IdSet::build(filtered(dim));
        let fkd = &d.fk[dim];
        rows.retain(|&i| ids.contains(fkd[i as usize]));
        sizes.push(rows.len());
    }
    sizes
}

fn name(t: usize) -> &'static str {
    ["fact", "a", "b", "c"][t]
}

fn orders() -> Vec<Vec<usize>> {
    let mut out = Vec::new();
    let perms = |v: Vec<usize>| -> Vec<Vec<usize>> {
        let mut all = vec![];
        fn go(cur: &mut Vec<usize>, rest: &mut Vec<usize>, all: &mut Vec<Vec<usize>>) {
            if rest.is_empty() {
                all.push(cur.clone());
                return;
            }
            for i in 0..rest.len() {
                let x = rest.remove(i);
                cur.push(x);
                go(cur, rest, all);
                cur.pop();
                rest.insert(i, x);
            }
        }
        go(&mut vec![], &mut v.clone(), &mut all);
        all
    };
    // Without cross products, a dimension can only be followed by the fact table, and every later step joins a
    // dimension to an intermediate result that already contains the fact table.
    for p in perms(vec![0, 1, 2, 3]) {
        if p[0] == 0 || p[1] == 0 {
            out.push(p);
        }
    }
    out
}

fn star(runs: usize) {
    println!("== How many join orders");
    for n in 2..=12u32 {
        println!(
            "COUNT tables {n} | left-deep {} | bushy {}",
            factorial(n),
            factorial(2 * n - 2) / factorial(n - 1)
        );
    }
    let d = data();
    println!(
        "\n== Star query: fact {FACT} rows; a 1,024 rows (1% pass), b 65,536 (50%), c 1,048,576 (all)"
    );
    let mut result = None;
    for order in orders() {
        let sizes = run_order(&d, &order);
        let last = *sizes.last().expect("sizes");
        assert!(result.is_none_or(|r| r == last));
        result = Some(last);
        let t = Summary::of(
            &(0..runs)
                .map(|_| {
                    let t0 = Instant::now();
                    black_box(run_order(black_box(&d), &order));
                    t0.elapsed()
                })
                .collect::<Vec<_>>(),
        )
        .median;
        let names: Vec<&str> = order.iter().map(|&t| name(t)).collect();
        println!(
            "ORDER {} | intermediates {:?} | sum {} | {:.1} ms",
            names.join(" "),
            sizes,
            sizes.iter().sum::<usize>(),
            ms(t)
        );
    }
}

async fn datafusion(runs: usize) -> Result<()> {
    let d = data();
    let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
    let table = |cols: Vec<(&str, Vec<i64>)>| -> Result<Arc<MemTable>> {
        let schema = Arc::new(Schema::new(
            cols.iter()
                .map(|(n, _)| Field::new(*n, DataType::Int64, false))
                .collect::<Vec<_>>(),
        ));
        let rows = cols[0].1.len();
        let mut batches = Vec::new();
        for s in (0..rows).step_by(8192) {
            let e = (s + 8192).min(rows);
            batches.push(RecordBatch::try_new(
                Arc::clone(&schema),
                cols.iter()
                    .map(|(_, v)| Arc::new(Int64Array::from(v[s..e].to_vec())) as ArrayRef)
                    .collect(),
            )?);
        }
        Ok(Arc::new(MemTable::try_new(schema, vec![batches])?))
    };
    ctx.register_table(
        "fact",
        table(vec![
            ("a_id", d.fk[0].clone()),
            ("b_id", d.fk[1].clone()),
            ("c_id", d.fk[2].clone()),
        ])?,
    )?;
    for (i, (n, rows, _)) in DIMS.iter().enumerate() {
        let ids: Vec<i64> = (0..*rows as i64).collect();
        let flag: Vec<i64> = d.pass[i].iter().map(|&p| p as i64).collect();
        ctx.register_table(*n, table(vec![("id", ids), ("flag", flag)])?)?;
    }
    println!("\n== DataFusion 56, one partition");
    let filter = "WHERE a.flag = 1 AND b.flag = 1";
    for (label, from) in [
        (
            "written fact, a, b, c",
            "fact JOIN a ON fact.a_id = a.id JOIN b ON fact.b_id = b.id JOIN c ON fact.c_id = c.id",
        ),
        (
            "written fact, c, b, a",
            "fact JOIN c ON fact.c_id = c.id JOIN b ON fact.b_id = b.id JOIN a ON fact.a_id = a.id",
        ),
        ("written a, b, c, fact (comma joins)", "a, b, c, fact"),
    ] {
        let sql = if from.contains("JOIN") {
            format!("SELECT count(*) FROM {from} {filter}")
        } else {
            format!(
                "SELECT count(*) FROM {from} {filter} AND fact.a_id = a.id AND fact.b_id = b.id AND fact.c_id = c.id"
            )
        };
        let mut times = Vec::new();
        let mut rows = 0;
        let mut joins = String::new();
        for _ in 0..runs {
            let plan = ctx.sql(&sql).await?.create_physical_plan().await?;
            let t = Instant::now();
            let out = collect(Arc::clone(&plan), ctx.task_ctx()).await?;
            times.push(t.elapsed());
            rows = out[0]
                .column(0)
                .as_any()
                .downcast_ref::<Int64Array>()
                .expect("count")
                .value(0);
            // The join order, read off the plan: the joins' keys from the bottom of the plan to the top.
            let text = displayable(plan.as_ref()).indent(false).to_string();
            let mut keys: Vec<String> = text
                .lines()
                .filter(|l| l.contains("HashJoinExec"))
                .map(|l| {
                    let on = l
                        .split("on=[")
                        .nth(1)
                        .and_then(|x| x.split(']').next())
                        .unwrap_or("");
                    ["a", "b", "c"]
                        .iter()
                        .find(|d| on.contains(&format!("{d}_id@")))
                        .map_or("?".to_string(), |d| d.to_string())
                })
                .collect();
            keys.reverse();
            joins = keys.join(" then ");
        }
        println!(
            "DATAFUSION {label} | rows {rows} | joins {joins} | {:.1} ms",
            ms(Summary::of(&times).median)
        );
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    star(3);
    datafusion(3).await?;
    Ok(())
}
