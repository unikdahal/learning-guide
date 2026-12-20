//! Article: "Null-aware anti join" (programs from its "Worked example", "Measured" and "In real engines" sections).
//! 1. `x NOT IN (SELECT y FROM r)` against four small subqueries ({2, 3}, {2, NULL}, {NULL}, {}): the answer from the
//!    SQL definition (an AND of `x <> y`), from NOT EXISTS, from two hand-written null-aware anti joins (one builds on
//!    the subquery, one on the outer table), and from DataFusion 56, both from SQL and from HashJoinExec with
//!    `null_aware` set on each side. Every decision of the hand-written joins is traced.
//! 2. A correlated NOT IN, where a NULL only matters inside its own group, and a two-column NOT IN, checked the same way.
//! 3. At scale: 4,194,304 outer rows (1% NULL) against 1,048,576 subquery rows, with and without one NULL, in Rust and
//!    in DataFusion 56 (which plan it picks, whether it is null-aware, which side it builds on, and its time).
//!
//! Run: cargo run --release -p m08-joins --example null_aware_anti
use std::hint::black_box;
use std::sync::Arc;
use std::time::{Duration, Instant};

use datafusion::arrow::array::{Array, ArrayRef, Int64Array, StringArray};
use datafusion::arrow::datatypes::{DataType, Field, Schema};
use datafusion::arrow::record_batch::RecordBatch;
use datafusion::datasource::MemTable;
use datafusion::error::Result;
use datafusion::logical_expr::JoinType;
use datafusion::physical_expr::expressions::col as physical_col;
use datafusion::physical_plan::joins::{HashJoinExecBuilder, PartitionMode};
use datafusion::physical_plan::{ExecutionPlan, collect, displayable};
use datafusion::prelude::*;
use labkit::timing::Summary;

const L_ROWS: usize = 4_194_304;
const R_ROWS: usize = 1_048_576;
const RANGE: u64 = 1 << 24;
const GROUPS: u64 = 1024;
const SUB: i64 = 16_384;

/// splitmix64 of (i, k): a well-mixed 64-bit value for row i of stream k.
fn rand(i: u64, k: u64) -> u64 {
    let mut z = i
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(k.wrapping_mul(0xD1B5_4A32_D192_ED03));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn time<F: FnMut()>(runs: usize, mut f: F) -> Duration {
    let v: Vec<Duration> = (0..runs)
        .map(|_| {
            let t = Instant::now();
            f();
            t.elapsed()
        })
        .collect();
    Summary::of(&v).median
}

// ---------------------------------------------------------------- SQL's three-valued logic, by definition

#[derive(Clone, Copy, PartialEq, Debug)]
enum Tv {
    True,
    False,
    Unknown,
}

impl Tv {
    fn and(self, o: Tv) -> Tv {
        match (self, o) {
            (Tv::False, _) | (_, Tv::False) => Tv::False,
            (Tv::Unknown, _) | (_, Tv::Unknown) => Tv::Unknown,
            _ => Tv::True,
        }
    }
    fn not(self) -> Tv {
        match self {
            Tv::True => Tv::False,
            Tv::False => Tv::True,
            Tv::Unknown => Tv::Unknown,
        }
    }
    fn name(self) -> &'static str {
        match self {
            Tv::True => "TRUE",
            Tv::False => "FALSE",
            Tv::Unknown => "UNKNOWN",
        }
    }
}

fn eq(a: Option<i64>, b: Option<i64>) -> Tv {
    match (a, b) {
        (Some(a), Some(b)) if a == b => Tv::True,
        (Some(_), Some(_)) => Tv::False,
        _ => Tv::Unknown,
    }
}

/// `(x1, .., xn) NOT IN (rows)`: NOT (row1 = x OR row2 = x OR ..), where a tuple equals another when every element
/// does. Quadratic: this is the definition, used to check the joins.
fn not_in(x: &[Option<i64>], rows: &[Vec<Option<i64>>]) -> Tv {
    rows.iter().fold(Tv::True, |acc, r| {
        let row_eq = x
            .iter()
            .zip(r)
            .fold(Tv::True, |e, (a, b)| e.and(eq(*a, *b)));
        acc.and(row_eq.not())
    })
}

// ---------------------------------------------------------------- a chained hash table on i64 keys

struct Table {
    bits: u32,
    heads: Vec<u32>,
    next: Vec<u32>,
    keys: Vec<i64>,
}

fn bucket(k: i64, bits: u32) -> usize {
    ((k as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> (64 - bits)) as usize
}

impl Table {
    /// Inserts every non-NULL key; row i is stored as i + 1 so that 0 can end a chain.
    fn build(keys: &[Option<i64>]) -> Self {
        let bits = keys.len().next_power_of_two().trailing_zeros().max(2);
        let mut t = Table {
            bits,
            heads: vec![0; 1 << bits],
            next: vec![0; keys.len()],
            keys: vec![0; keys.len()],
        };
        for (i, k) in keys.iter().enumerate() {
            if let Some(k) = *k {
                let b = bucket(k, bits);
                t.keys[i] = k;
                t.next[i] = t.heads[b];
                t.heads[b] = i as u32 + 1;
            }
        }
        t
    }
    fn contains(&self, k: i64) -> bool {
        let mut c = self.heads[bucket(k, self.bits)];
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

/// Names for traced runs.
struct Tr<'a> {
    form: &'a str,
    case: &'a str,
    l: &'a [&'a str],
    r: &'a [&'a str],
}

macro_rules! say {
    ($tr:expr, $($arg:tt)*) => {
        if let Some(t) = $tr {
            println!("TRACE {} | {} | {}", t.form, t.case, format!($($arg)*));
        }
    };
}

fn show(v: Option<i64>) -> String {
    v.map_or("NULL".to_string(), |v| v.to_string())
}

// ---------------------------------------------------------------- the two null-aware anti joins

/// `l.x NOT IN (r.y)`, building on the subquery and streaming the outer rows: what DataFusion calls a null-aware
/// RightAnti. Returns the outer rows kept.
fn naaj_build_subquery(l: &[Option<i64>], r: &[Option<i64>], tr: Option<&Tr>) -> Vec<u32> {
    let t = Table::build(r);
    let has_null = r.iter().any(|y| y.is_none());
    say!(
        tr,
        "build on R: {} row{}, {}",
        r.len(),
        if r.len() == 1 { "" } else { "s" },
        if has_null {
            "one of them NULL"
        } else {
            "no NULL"
        }
    );
    if r.is_empty() {
        say!(
            tr,
            "R is empty: every row of L qualifies, NULL keys included"
        );
        return (0..l.len() as u32).collect();
    }
    if has_null {
        say!(
            tr,
            "R has a NULL: x NOT IN R can never be TRUE, so stop without reading L"
        );
        return Vec::new();
    }
    let mut out = Vec::new();
    for (j, x) in l.iter().enumerate() {
        let name = tr.map(|t| t.l[j]).unwrap_or_default();
        match *x {
            None => say!(tr, "{name} is NULL and R is not empty: UNKNOWN, drop it"),
            Some(k) if t.contains(k) => say!(tr, "{name} = {k} is in R: FALSE, drop it"),
            Some(k) => {
                say!(tr, "{name} = {k} is not in R: TRUE, emit it");
                out.push(j as u32);
            }
        }
    }
    out
}

/// `l.x NOT IN (r.y)`, building on the outer table and streaming the subquery: DataFusion's null-aware LeftAnti.
/// A visited bitmap records which outer rows matched; whether R had any row, and any NULL, decides the rest.
fn naaj_build_outer(l: &[Option<i64>], r: &[Option<i64>], tr: Option<&Tr>) -> Vec<u32> {
    let t = Table::build(l);
    let mut visited = vec![false; l.len()];
    say!(tr, "build on L: {} rows; one visited bit per row", l.len());
    let (mut saw_row, mut saw_null) = (false, false);
    for (j, y) in r.iter().enumerate() {
        saw_row = true;
        let name = tr.map(|t| t.r[j]).unwrap_or_default();
        let Some(k) = *y else {
            saw_null = true;
            say!(
                tr,
                "{name} is NULL: no row of L can be TRUE now, so stop reading R"
            );
            break;
        };
        let mut c = t.heads[bucket(k, t.bits)];
        let mut any = false;
        while c != 0 {
            let i = c as usize - 1;
            if t.keys[i] == k {
                visited[i] = true;
                any = true;
                say!(
                    tr,
                    "{name} = {k} matches {}: mark it visited",
                    tr.map(|t| t.l[i]).unwrap_or_default()
                );
            }
            c = t.next[i];
        }
        if !any {
            say!(tr, "{name} = {k} matches no row of L");
        }
    }
    if saw_null {
        say!(tr, "R had a NULL: emit nothing");
        return Vec::new();
    }
    say!(tr, "R is exhausted: scan the bitmap");
    let mut out = Vec::new();
    for (i, x) in l.iter().enumerate() {
        let name = tr.map(|t| t.l[i]).unwrap_or_default();
        match *x {
            None if !saw_row => {
                say!(tr, "{name} is NULL, but R was empty: TRUE, emit it");
                out.push(i as u32);
            }
            None => say!(tr, "{name} is NULL and R had rows: UNKNOWN, drop it"),
            Some(_) if visited[i] => say!(tr, "{name} was visited: FALSE, drop it"),
            Some(_) => {
                say!(tr, "{name} was never visited: TRUE, emit it");
                out.push(i as u32);
            }
        }
    }
    out
}

/// The ordinary anti join that NOT EXISTS needs: a NULL key matches nothing, so it is kept.
fn anti(l: &[Option<i64>], r: &[Option<i64>]) -> Vec<u32> {
    let t = Table::build(r);
    let mut out = Vec::new();
    for (j, x) in l.iter().enumerate() {
        match *x {
            Some(k) if t.contains(k) => {}
            _ => out.push(j as u32),
        }
    }
    out
}

/// Correlated `l.v NOT IN (SELECT w FROM r WHERE r.g = l.g)`: the subquery is a different set for every group, so
/// "is it empty" and "does it hold a NULL" are kept per group, and the table is keyed by (g, w).
fn naaj_correlated(lg: &[i64], lv: &[Option<i64>], rg: &[i64], rw: &[Option<i64>]) -> Vec<u32> {
    let groups = lg.iter().chain(rg).copied().max().unwrap_or(0) as usize + 1;
    let (mut rows, mut nulls) = (vec![0u32; groups], vec![false; groups]);
    let keys: Vec<Option<i64>> = rg
        .iter()
        .zip(rw)
        .map(|(&g, &w)| {
            rows[g as usize] += 1;
            if w.is_none() {
                nulls[g as usize] = true;
            }
            w.map(|w| g * SUB + w)
        })
        .collect();
    let t = Table::build(&keys);
    let mut out = Vec::new();
    for (j, (&g, &v)) in lg.iter().zip(lv).enumerate() {
        let g = g as usize;
        let keep = if rows[g] == 0 {
            true
        } else {
            match v {
                None => false,
                Some(v) => !t.contains(g as i64 * SUB + v) && !nulls[g],
            }
        };
        if keep {
            out.push(j as u32);
        }
    }
    out
}

/// Correlated NOT EXISTS (r.g = l.g AND r.w = l.v): an ordinary anti join on the pair.
fn anti_correlated(lg: &[i64], lv: &[Option<i64>], rg: &[i64], rw: &[Option<i64>]) -> Vec<u32> {
    let rk: Vec<Option<i64>> = rg
        .iter()
        .zip(rw)
        .map(|(&g, w)| w.map(|w| g * SUB + w))
        .collect();
    let lk: Vec<Option<i64>> = lg
        .iter()
        .zip(lv)
        .map(|(&g, v)| v.map(|v| g * SUB + v))
        .collect();
    anti(&lk, &rk)
}

// ---------------------------------------------------------------- DataFusion helpers

fn find<'a>(plan: &'a Arc<dyn ExecutionPlan>, name: &str) -> Option<&'a Arc<dyn ExecutionPlan>> {
    if plan.name() == name {
        return Some(plan);
    }
    plan.children().into_iter().find_map(|c| find(c, name))
}

fn names_batch(
    name_col: &str,
    names: &[&str],
    cols: &[(&str, Vec<Option<i64>>)],
) -> Result<RecordBatch> {
    let mut fields = Vec::new();
    let mut arrays: Vec<ArrayRef> = Vec::new();
    if !name_col.is_empty() {
        fields.push(Field::new(name_col, DataType::Utf8, false));
        arrays.push(Arc::new(StringArray::from(names.to_vec())));
    }
    for (c, v) in cols {
        fields.push(Field::new(*c, DataType::Int64, true));
        arrays.push(Arc::new(Int64Array::from(v.clone())));
    }
    Ok(RecordBatch::try_new(Arc::new(Schema::new(fields)), arrays)?)
}

/// Runs SQL and returns the first column as strings, sorted, plus a description of its hash join.
async fn sql_names(ctx: &SessionContext, sql: &str) -> Result<(Vec<String>, String)> {
    let plan = ctx.sql(sql).await?.create_physical_plan().await?;
    let mut names = Vec::new();
    for b in collect(Arc::clone(&plan), ctx.task_ctx()).await? {
        let a = b.column(0);
        for r in 0..b.num_rows() {
            if let Some(s) = a.as_any().downcast_ref::<StringArray>() {
                names.push(s.value(r).to_string());
            } else {
                let i = a.as_any().downcast_ref::<Int64Array>().expect("int64");
                names.push(if i.is_valid(r) {
                    i.value(r).to_string()
                } else {
                    "NULL".to_string()
                });
            }
        }
    }
    names.sort();
    Ok((names, join_desc(&plan)))
}

fn join_desc(plan: &Arc<dyn ExecutionPlan>) -> String {
    match find(plan, "HashJoinExec") {
        Some(hj) => {
            let line = displayable(hj.as_ref()).one_line().to_string();
            let jt = line
                .split("join_type=")
                .nth(1)
                .and_then(|s| s.split([',', ' ']).next())
                .unwrap_or("?");
            format!(
                "HashJoinExec {jt}{}",
                if line.contains("null_aware") {
                    ", null_aware"
                } else {
                    ""
                }
            )
        }
        None => {
            let line = displayable(plan.as_ref()).indent(false).to_string();
            let first = line
                .lines()
                .find(|l| l.contains("Join"))
                .unwrap_or("no join");
            first.trim().split(':').next().unwrap_or("?").to_string()
        }
    }
}

// ---------------------------------------------------------------- 1 and 2: the small cases

const L_NAMES: [&str; 3] = ["l1", "l2", "l3"];
const L_KEYS: [Option<i64>; 3] = [Some(1), Some(2), None];

async fn cases() -> Result<()> {
    let subqueries: [(&str, Vec<Option<i64>>); 4] = [
        ("{2, 3}", vec![Some(2), Some(3)]),
        ("{2, NULL}", vec![Some(2), None]),
        ("{NULL}", vec![None]),
        ("{}", vec![]),
    ];
    let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
    ctx.register_batch(
        "l",
        names_batch("name", &L_NAMES, &[("x", L_KEYS.to_vec())])?,
    )?;
    println!("== Small cases: l = {{l1: 1, l2: 2, l3: NULL}}");
    for (case, r) in &subqueries {
        let r_names: Vec<String> = (1..=r.len()).map(|i| format!("r{i}")).collect();
        let r_names: Vec<&str> = r_names.iter().map(|s| s.as_str()).collect();
        let rows: Vec<Vec<Option<i64>>> = r.iter().map(|y| vec![*y]).collect();
        let pick = |v: &[u32]| {
            v.iter()
                .map(|&i| L_NAMES[i as usize].to_string())
                .collect::<Vec<_>>()
        };
        for (j, x) in L_KEYS.iter().enumerate() {
            println!(
                "TRUTH {case} | {} = {} | {}",
                L_NAMES[j],
                show(*x),
                not_in(&[*x], &rows).name()
            );
        }
        let truth: Vec<String> = L_KEYS
            .iter()
            .enumerate()
            .filter(|(_, x)| not_in(&[**x], &rows) == Tv::True)
            .map(|(j, _)| L_NAMES[j].to_string())
            .collect();
        let exists = pick(&anti(&L_KEYS, r));
        let tr = Tr {
            form: "build on R",
            case,
            l: &L_NAMES,
            r: &r_names,
        };
        let a = pick(&naaj_build_subquery(&L_KEYS, r, Some(&tr)));
        let tr = Tr {
            form: "build on L",
            case,
            l: &L_NAMES,
            r: &r_names,
        };
        let b = pick(&naaj_build_outer(&L_KEYS, r, Some(&tr)));
        assert_eq!(a, truth, "{case}");
        assert_eq!(b, truth, "{case}");
        println!("CASE {case} | NOT IN, by definition | {}", truth.join(" "));
        println!("CASE {case} | NOT EXISTS | {}", exists.join(" "));

        // DataFusion from SQL.
        let _ = ctx.deregister_table("r");
        ctx.register_batch("r", names_batch("", &[], &[("y", r.clone())])?)?;
        let (got, plan) =
            sql_names(&ctx, "SELECT name FROM l WHERE x NOT IN (SELECT y FROM r)").await?;
        assert_eq!(got, truth, "DataFusion NOT IN {case}");
        println!(
            "DATAFUSION SQL {case} | NOT IN | {} | {plan}",
            got.join(" ")
        );
        let (got, plan) = sql_names(
            &ctx,
            "SELECT name FROM l WHERE NOT EXISTS (SELECT 1 FROM r WHERE r.y = l.x)",
        )
        .await?;
        assert_eq!(got, exists, "DataFusion NOT EXISTS {case}");
        println!(
            "DATAFUSION SQL {case} | NOT EXISTS | {} | {plan}",
            got.join(" ")
        );

        // DataFusion's HashJoinExec with null_aware set, built on each side.
        for (label, outer_left) in [
            ("LeftAnti, null_aware, builds on l", true),
            ("RightAnti, null_aware, builds on r", false),
        ] {
            let lp = ctx
                .sql("SELECT name, x FROM l")
                .await?
                .create_physical_plan()
                .await?;
            let rp = ctx
                .sql("SELECT y FROM r")
                .await?
                .create_physical_plan()
                .await?;
            let (left, right, jt) = if outer_left {
                (lp, rp, JoinType::LeftAnti)
            } else {
                (rp, lp, JoinType::RightAnti)
            };
            let on = if outer_left {
                vec![(
                    physical_col("x", &left.schema())?,
                    physical_col("y", &right.schema())?,
                )]
            } else {
                vec![(
                    physical_col("y", &left.schema())?,
                    physical_col("x", &right.schema())?,
                )]
            };
            let plan = HashJoinExecBuilder::new(left, right, on, jt)
                .with_partition_mode(PartitionMode::CollectLeft)
                .with_null_aware(true)
                .build_exec()?;
            let schema = plan.schema();
            let i = schema.index_of("name")?;
            let mut got: Vec<String> = Vec::new();
            for b in collect(plan, ctx.task_ctx()).await? {
                let a = b
                    .column(i)
                    .as_any()
                    .downcast_ref::<StringArray>()
                    .expect("utf8");
                got.extend((0..b.num_rows()).map(|r| a.value(r).to_string()));
            }
            got.sort();
            assert_eq!(got, truth, "{label} {case}");
            println!("CHECK {case} | {label} | {} | agrees", got.join(" "));
        }
    }
    Ok(())
}

async fn correlated_and_tuples() -> Result<()> {
    let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
    // Correlated: groups A=0, B=1, C=2.
    let gname = ["A", "B", "C"];
    let l: [(i64, Option<i64>); 6] = [
        (0, Some(1)),
        (0, Some(2)),
        (1, Some(1)),
        (1, None),
        (2, Some(5)),
        (2, None),
    ];
    let r: [(i64, Option<i64>); 3] = [(0, Some(2)), (1, Some(3)), (1, None)];
    let lg: Vec<i64> = l.iter().map(|x| x.0).collect();
    let lv: Vec<Option<i64>> = l.iter().map(|x| x.1).collect();
    let rg: Vec<i64> = r.iter().map(|x| x.0).collect();
    let rw: Vec<Option<i64>> = r.iter().map(|x| x.1).collect();
    let lnames: Vec<String> = l
        .iter()
        .map(|(g, v)| format!("({}, {})", gname[*g as usize], show(*v)))
        .collect();
    let lref: Vec<&str> = lnames.iter().map(|s| s.as_str()).collect();
    let kept = naaj_correlated(&lg, &lv, &rg, &rw);
    println!("\n== Correlated: l.v NOT IN (SELECT w FROM r WHERE r.g = l.g)");
    for (j, (g, v)) in l.iter().enumerate() {
        let scope: Vec<Vec<Option<i64>>> =
            r.iter().filter(|x| x.0 == *g).map(|x| vec![x.1]).collect();
        let scope_s: Vec<String> = scope.iter().map(|s| show(s[0])).collect();
        let tv = not_in(&[*v], &scope);
        assert_eq!(tv == Tv::True, kept.contains(&(j as u32)), "{}", lnames[j]);
        println!(
            "CORR {} | scope {{{}}} | {} | {}",
            lnames[j],
            scope_s.join(", "),
            tv.name(),
            if tv == Tv::True { "emit" } else { "drop" }
        );
    }
    ctx.register_batch(
        "cl",
        names_batch(
            "name",
            &lref,
            &[
                ("g", lg.iter().map(|&g| Some(g)).collect()),
                ("v", lv.clone()),
            ],
        )?,
    )?;
    ctx.register_batch(
        "cr",
        names_batch(
            "",
            &[],
            &[
                ("g", rg.iter().map(|&g| Some(g)).collect()),
                ("w", rw.clone()),
            ],
        )?,
    )?;
    let (got, plan) = sql_names(
        &ctx,
        "SELECT name FROM cl WHERE v NOT IN (SELECT w FROM cr WHERE cr.g = cl.g)",
    )
    .await?;
    let mut want: Vec<String> = kept.iter().map(|&i| lnames[i as usize].clone()).collect();
    want.sort();
    assert_eq!(got, want);
    println!(
        "DATAFUSION SQL correlated | NOT IN | {} | {plan}",
        got.join(" ")
    );
    let ex: Vec<String> = {
        let mut v: Vec<String> = anti_correlated(&lg, &lv, &rg, &rw)
            .iter()
            .map(|&i| lnames[i as usize].clone())
            .collect();
        v.sort();
        v
    };
    let (got, plan) = sql_names(
        &ctx,
        "SELECT name FROM cl WHERE NOT EXISTS (SELECT 1 FROM cr WHERE cr.g = cl.g AND cr.w = cl.v)",
    )
    .await?;
    assert_eq!(got, ex);
    println!(
        "DATAFUSION SQL correlated | NOT EXISTS | {} | {plan}",
        got.join(" ")
    );

    // Two columns: (a, b) NOT IN (SELECT c, d FROM r).
    println!("\n== Two columns: (a, b) NOT IN (SELECT c, d FROM r), r = {{(2, 3), (5, NULL)}}");
    let tl: [(Option<i64>, Option<i64>); 5] = [
        (Some(1), None),
        (Some(2), None),
        (Some(2), Some(3)),
        (Some(5), Some(7)),
        (Some(4), Some(4)),
    ];
    let tr: Vec<Vec<Option<i64>>> = vec![vec![Some(2), Some(3)], vec![Some(5), None]];
    let tnames: Vec<String> = tl
        .iter()
        .map(|(a, b)| format!("({}, {})", show(*a), show(*b)))
        .collect();
    let mut want = Vec::new();
    for (j, (a, b)) in tl.iter().enumerate() {
        let per: Vec<String> = tr
            .iter()
            .map(|r| {
                let e = eq(*a, r[0]).and(eq(*b, r[1]));
                format!("= ({}, {}) is {}", show(r[0]), show(r[1]), e.name())
            })
            .collect();
        let tv = not_in(&[*a, *b], &tr);
        if tv == Tv::True {
            want.push(tnames[j].clone());
        }
        println!("MULTI {} | {} | {}", tnames[j], per.join("; "), tv.name());
    }
    want.sort();
    let tref: Vec<&str> = tnames.iter().map(|s| s.as_str()).collect();
    ctx.register_batch(
        "tl",
        names_batch(
            "name",
            &tref,
            &[
                ("a", tl.iter().map(|x| x.0).collect()),
                ("b", tl.iter().map(|x| x.1).collect()),
            ],
        )?,
    )?;
    ctx.register_batch(
        "tr",
        names_batch(
            "",
            &[],
            &[
                ("c", tr.iter().map(|x| x[0]).collect()),
                ("d", tr.iter().map(|x| x[1]).collect()),
            ],
        )?,
    )?;
    let (got, plan) = sql_names(
        &ctx,
        "SELECT name FROM tl WHERE (a, b) NOT IN (SELECT c, d FROM tr)",
    )
    .await?;
    assert_eq!(got, want);
    println!(
        "DATAFUSION SQL two columns | NOT IN | {} | {plan}",
        got.join(" ")
    );
    Ok(())
}

// ---------------------------------------------------------------- 3. at scale

struct Data {
    lx: Vec<Option<i64>>,
    /// The outer v column with no NULLs: what the NULL rows would have held.
    lv_full: Vec<Option<i64>>,
    lg: Vec<i64>,
    lv: Vec<Option<i64>>,
    ry: Vec<Option<i64>>,
    rg: Vec<i64>,
    rw: Vec<Option<i64>>,
}

fn data(with_null: bool) -> Data {
    let lx: Vec<Option<i64>> = (0..L_ROWS as u64)
        .map(|i| (!rand(i, 2).is_multiple_of(100)).then(|| (rand(i, 1) % RANGE) as i64))
        .collect();
    let lg = (0..L_ROWS as u64)
        .map(|i| (rand(i, 4) % GROUPS) as i64)
        .collect();
    let lv = lx.iter().map(|x| x.map(|x| x % SUB)).collect();
    let lv_full = (0..L_ROWS as u64)
        .map(|i| Some((rand(i, 1) % RANGE) as i64 % SUB))
        .collect();
    let mut ry: Vec<Option<i64>> = (0..R_ROWS as u64)
        .map(|i| Some((rand(i, 3) % RANGE) as i64))
        .collect();
    if with_null {
        ry[R_ROWS / 2] = None;
    }
    let rg = (0..R_ROWS as u64)
        .map(|i| (rand(i, 5) % GROUPS) as i64)
        .collect();
    let rw = ry.iter().map(|y| y.map(|y| y % SUB)).collect();
    Data {
        lx,
        lv_full,
        lg,
        lv,
        ry,
        rg,
        rw,
    }
}

struct Counts {
    exists: usize,
    not_in: usize,
    exists_null: usize,
    corr_in_null: usize,
    corr_exists_null: usize,
    not_in_nn: usize,
    corr_in: usize,
    corr_in_full_null: usize,
}

fn scale(runs: usize) -> Counts {
    let clean = data(false);
    let nulls = data(true);
    println!(
        "\n== At scale: {L_ROWS} outer rows (1% NULL), {R_ROWS} subquery rows, keys in [0, 2^24), one thread"
    );
    let line = |label: &str, rows: usize, d: Duration| {
        println!(
            "SCALE {label} | rows {rows} | {:.1} ms",
            d.as_secs_f64() * 1e3
        );
    };
    let exists = anti(&clean.lx, &clean.ry).len();
    line(
        "NOT EXISTS (plain anti join)",
        exists,
        time(runs, || {
            black_box(anti(black_box(&clean.lx), black_box(&clean.ry)).len());
        }),
    );
    let not_in = naaj_build_subquery(&clean.lx, &clean.ry, None).len();
    assert_eq!(not_in, naaj_build_outer(&clean.lx, &clean.ry, None).len());
    line(
        "NOT IN, build on R",
        not_in,
        time(runs, || {
            black_box(naaj_build_subquery(black_box(&clean.lx), black_box(&clean.ry), None).len());
        }),
    );
    line(
        "NOT IN, build on L",
        not_in,
        time(runs, || {
            black_box(naaj_build_outer(black_box(&clean.lx), black_box(&clean.ry), None).len());
        }),
    );
    assert_eq!(naaj_build_subquery(&nulls.lx, &nulls.ry, None).len(), 0);
    assert_eq!(naaj_build_outer(&nulls.lx, &nulls.ry, None).len(), 0);
    line(
        "NOT IN, build on R, R has a NULL",
        0,
        time(runs, || {
            black_box(naaj_build_subquery(black_box(&nulls.lx), black_box(&nulls.ry), None).len());
        }),
    );
    line(
        "NOT IN, build on L, R has a NULL",
        0,
        time(runs, || {
            black_box(naaj_build_outer(black_box(&nulls.lx), black_box(&nulls.ry), None).len());
        }),
    );
    let exists_null = anti(&nulls.lx, &nulls.ry).len();
    let corr_in_null = naaj_correlated(&nulls.lg, &nulls.lv, &nulls.rg, &nulls.rw).len();
    line(
        "correlated NOT IN, R has a NULL",
        corr_in_null,
        time(runs, || {
            black_box(
                naaj_correlated(
                    black_box(&nulls.lg),
                    black_box(&nulls.lv),
                    &nulls.rg,
                    &nulls.rw,
                )
                .len(),
            );
        }),
    );
    let corr_exists_null = anti_correlated(&nulls.lg, &nulls.lv, &nulls.rg, &nulls.rw).len();
    line(
        "correlated NOT EXISTS, R has a NULL",
        corr_exists_null,
        time(runs, || {
            black_box(
                anti_correlated(
                    black_box(&nulls.lg),
                    black_box(&nulls.lv),
                    &nulls.rg,
                    &nulls.rw,
                )
                .len(),
            );
        }),
    );
    // The NULL's own group: how many outer rows it removed from the correlated NOT IN.
    let g = nulls.rg[R_ROWS / 2];
    let lost = naaj_correlated(&clean.lg, &clean.lv, &clean.rg, &clean.rw).len() - corr_in_null;
    let in_group = nulls.lg.iter().filter(|&&x| x == g).count();
    println!(
        "GROUP the NULL is in group {g} | {in_group} outer rows in that group | {lost} rows lost from the correlated NOT IN"
    );
    // With the NULL rows removed and both columns declared NOT NULL, NOT IN keeps the same rows.
    let not_in_nn = not_in;
    let corr_in = naaj_correlated(&clean.lg, &clean.lv, &clean.rg, &clean.rw).len();
    line(
        "correlated NOT IN",
        corr_in,
        time(runs, || {
            black_box(
                naaj_correlated(
                    black_box(&clean.lg),
                    black_box(&clean.lv),
                    &clean.rg,
                    &clean.rw,
                )
                .len(),
            );
        }),
    );
    let corr_in_full_null = naaj_correlated(&clean.lg, &clean.lv_full, &nulls.rg, &nulls.rw).len();
    line(
        "correlated NOT IN, no NULL in L, R has a NULL",
        corr_in_full_null,
        time(runs, || {
            black_box(
                naaj_correlated(
                    black_box(&clean.lg),
                    black_box(&clean.lv_full),
                    &nulls.rg,
                    &nulls.rw,
                )
                .len(),
            );
        }),
    );
    Counts {
        corr_in,
        corr_in_full_null,
        exists,
        not_in,
        exists_null,
        corr_in_null,
        corr_exists_null,
        not_in_nn,
    }
}

async fn datafusion_scale(c: &Counts, runs: usize) -> Result<()> {
    let clean = data(false);
    let nulls = data(true);
    // Random keys rarely trigger DataFusion's perfect hash join, but building on the outer table could; turn it off so
    // that every plan uses the general hash table.
    let mut config = SessionConfig::new().with_target_partitions(1);
    config
        .options_mut()
        .execution
        .perfect_hash_join_min_key_density = f64::MAX;
    config
        .options_mut()
        .execution
        .perfect_hash_join_small_build_threshold = 0;
    let ctx = SessionContext::new_with_config(config);
    let table = |cols: Vec<(&str, Vec<Option<i64>>, bool)>| -> Result<Arc<MemTable>> {
        let schema = Arc::new(Schema::new(
            cols.iter()
                .map(|(n, _, nullable)| Field::new(*n, DataType::Int64, *nullable))
                .collect::<Vec<_>>(),
        ));
        let rows = cols[0].1.len();
        let mut batches = Vec::new();
        for s in (0..rows).step_by(8192) {
            let e = (s + 8192).min(rows);
            let arrays: Vec<ArrayRef> = cols
                .iter()
                .map(|(_, v, _)| Arc::new(Int64Array::from(v[s..e].to_vec())) as ArrayRef)
                .collect();
            batches.push(RecordBatch::try_new(Arc::clone(&schema), arrays)?);
        }
        Ok(Arc::new(MemTable::try_new(schema, vec![batches])?))
    };
    let some = |v: &[i64]| v.iter().map(|&x| Some(x)).collect::<Vec<_>>();
    ctx.register_table(
        "l",
        table(vec![
            ("x", clean.lx.clone(), true),
            ("g", some(&clean.lg), false),
            ("v", clean.lv.clone(), true),
        ])?,
    )?;
    ctx.register_table(
        "r",
        table(vec![
            ("y", clean.ry.clone(), true),
            ("g", some(&clean.rg), false),
            ("w", clean.rw.clone(), true),
        ])?,
    )?;
    ctx.register_table(
        "l_full",
        table(vec![
            ("g", some(&clean.lg), false),
            ("v", clean.lv_full.clone(), true),
        ])?,
    )?;
    ctx.register_table(
        "rn",
        table(vec![
            ("y", nulls.ry.clone(), true),
            ("g", some(&nulls.rg), false),
            ("w", nulls.rw.clone(), true),
        ])?,
    )?;
    let l_nn: Vec<Option<i64>> = clean.lx.iter().filter(|x| x.is_some()).copied().collect();
    ctx.register_table("l_nn", table(vec![("x", l_nn, false)])?)?;
    ctx.register_table("r_nn", table(vec![("y", clean.ry.clone(), false)])?)?;
    let queries = [
        (
            "NOT EXISTS",
            "SELECT count(*) FROM l WHERE NOT EXISTS (SELECT 1 FROM r WHERE r.y = l.x)",
            c.exists,
        ),
        (
            "NOT IN",
            "SELECT count(*) FROM l WHERE x NOT IN (SELECT y FROM r)",
            c.not_in,
        ),
        (
            "NOT IN, R has a NULL",
            "SELECT count(*) FROM l WHERE x NOT IN (SELECT y FROM rn)",
            0,
        ),
        (
            "NOT EXISTS, R has a NULL",
            "SELECT count(*) FROM l WHERE NOT EXISTS (SELECT 1 FROM rn WHERE rn.y = l.x)",
            c.exists_null,
        ),
        (
            "NOT IN, both columns NOT NULL",
            "SELECT count(*) FROM l_nn WHERE x NOT IN (SELECT y FROM r_nn)",
            c.not_in_nn,
        ),
        (
            "NOT EXISTS, both columns NOT NULL",
            "SELECT count(*) FROM l_nn WHERE NOT EXISTS (SELECT 1 FROM r_nn WHERE r_nn.y = l_nn.x)",
            c.not_in_nn,
        ),
        (
            "correlated NOT IN",
            "SELECT count(*) FROM l WHERE v NOT IN (SELECT w FROM r WHERE r.g = l.g)",
            c.corr_in,
        ),
        (
            "correlated NOT IN, no NULL in L, R has a NULL",
            "SELECT count(*) FROM l_full l WHERE v NOT IN (SELECT w FROM rn WHERE rn.g = l.g)",
            c.corr_in_full_null,
        ),
        (
            "correlated NOT IN, R has a NULL",
            "SELECT count(*) FROM l WHERE v NOT IN (SELECT w FROM rn WHERE rn.g = l.g)",
            c.corr_in_null,
        ),
        (
            "correlated NOT EXISTS, R has a NULL",
            "SELECT count(*) FROM l WHERE NOT EXISTS (SELECT 1 FROM rn WHERE rn.g = l.g AND rn.w = l.v)",
            c.corr_exists_null,
        ),
    ];
    println!("\n== DataFusion 56 at scale, one partition, general hash table");
    for (label, sql, expect) in queries {
        let mut times = Vec::new();
        let mut last = None;
        for _ in 0..runs {
            let plan = ctx.sql(sql).await?.create_physical_plan().await?;
            let t = Instant::now();
            let out = collect(Arc::clone(&plan), ctx.task_ctx()).await?;
            times.push(t.elapsed());
            let n = out[0]
                .column(0)
                .as_any()
                .downcast_ref::<Int64Array>()
                .expect("count")
                .value(0);
            assert_eq!(n as usize, expect, "{label}");
            last = Some(plan);
        }
        let plan = last.expect("a run");
        let hj = find(&plan, "HashJoinExec").expect("a hash join");
        let build_rows = hj
            .metrics()
            .and_then(|m| m.sum_by_name("build_input_rows"))
            .map(|v| v.as_usize())
            .unwrap_or(0);
        let probe_rows = hj
            .metrics()
            .and_then(|m| m.sum_by_name("input_rows"))
            .map(|v| v.as_usize())
            .unwrap_or(0);
        println!(
            "DATAFUSION {label} | {} | build rows {build_rows} | probe rows {probe_rows} | rows {expect} | {:.1} ms",
            join_desc(&plan),
            Summary::of(&times).median.as_secs_f64() * 1e3
        );
    }
    // The other null-aware form, LeftAnti built on the outer table, which the planner did not pick.
    for (label, rname, expect) in [
        ("NOT IN, forced to build on l", "r", c.not_in),
        ("NOT IN, forced to build on l, R has a NULL", "rn", 0),
    ] {
        let mut times = Vec::new();
        let mut probe_rows = 0;
        for _ in 0..runs {
            let lp = ctx
                .sql("SELECT x FROM l")
                .await?
                .create_physical_plan()
                .await?;
            let rp = ctx
                .sql(&format!("SELECT y FROM {rname}"))
                .await?
                .create_physical_plan()
                .await?;
            let on = vec![(
                physical_col("x", &lp.schema())?,
                physical_col("y", &rp.schema())?,
            )];
            let plan: Arc<dyn ExecutionPlan> =
                HashJoinExecBuilder::new(lp, rp, on, JoinType::LeftAnti)
                    .with_partition_mode(PartitionMode::CollectLeft)
                    .with_null_aware(true)
                    .build_exec()?;
            let t = Instant::now();
            let out = collect(Arc::clone(&plan), ctx.task_ctx()).await?;
            times.push(t.elapsed());
            let n: usize = out.iter().map(|b| b.num_rows()).sum();
            assert_eq!(n, expect, "{label}");
            probe_rows = plan
                .metrics()
                .and_then(|m| m.sum_by_name("input_rows"))
                .map(|v| v.as_usize())
                .unwrap_or(0);
        }
        println!(
            "DATAFUSION {label} | HashJoinExec LeftAnti, null_aware | build rows {L_ROWS} | probe rows {probe_rows} | rows {expect} | {:.1} ms",
            Summary::of(&times).median.as_secs_f64() * 1e3
        );
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    cases().await?;
    correlated_and_tuples().await?;
    let runs = 5;
    let counts = scale(runs);
    datafusion_scale(&counts, runs).await?;
    Ok(())
}
