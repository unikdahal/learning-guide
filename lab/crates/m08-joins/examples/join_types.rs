//! Article: "Join types: inner, outer, semi, anti, mark" (programs from its "Worked example" and "In Rust" sections).
//! Two small tables, customers and orders, with a duplicate key, unmatched rows on both sides and a NULL key on
//! both sides. Every join type is defined here as a nested loop over the two tables, following SQL's rules, and
//! the same joins and subqueries run in DataFusion 56. The program prints both results, checks that they agree,
//! and prints the join operator DataFusion chose for each subquery form.
//!
//! Run: cargo run -p m08-joins --example join_types
use std::sync::Arc;

use datafusion::arrow::array::Array;
use datafusion::arrow::util::display::array_value_to_string;
use datafusion::error::Result;
use datafusion::physical_plan::{ExecutionPlan, displayable};
use datafusion::prelude::*;

// ---------------------------------------------------------------- the tables

/// customers(id, name): id 3 has no orders; one customer has no id at all.
const CUSTOMERS: [(Option<i64>, &str); 4] = [
    (Some(1), "Ana"),
    (Some(2), "Bo"),
    (Some(3), "Cy"),
    (None, "Dee"),
];
/// orders(order_id, customer_id): Ana has two orders, order 13 belongs to no known customer, order 14 to none at all.
const ORDERS: [(i64, Option<i64>); 5] = [
    (10, Some(1)),
    (11, Some(1)),
    (12, Some(2)),
    (13, Some(5)),
    (14, None),
];

/// SQL equality: NULL = anything is unknown, which a join condition treats as false.
fn matches(a: Option<i64>, b: Option<i64>) -> bool {
    matches!((a, b), (Some(x), Some(y)) if x == y)
}

/// One output row, as text: a customer's name (or NULL) and an order id (or NULL), or a mark.
type Out = Vec<String>;

fn name(c: Option<&(Option<i64>, &str)>) -> String {
    c.map_or("NULL".into(), |c| c.1.to_string())
}
fn order(o: Option<&(i64, Option<i64>)>) -> String {
    o.map_or("NULL".into(), |o| o.0.to_string())
}

// ---------------------------------------------------------------- every join type as a nested loop

/// Pairs that satisfy the condition, plus, for outer joins, the unmatched rows of the preserved side(s).
fn outer_family(keep_left: bool, keep_right: bool) -> Vec<Out> {
    let mut out = Vec::new();
    let mut right_matched = [false; ORDERS.len()];
    for c in &CUSTOMERS {
        let mut any = false;
        for (j, o) in ORDERS.iter().enumerate() {
            if matches(c.0, o.1) {
                out.push(vec![name(Some(c)), order(Some(o))]);
                right_matched[j] = true;
                any = true;
            }
        }
        if keep_left && !any {
            out.push(vec![name(Some(c)), "NULL".into()]);
        }
    }
    if keep_right {
        for (j, o) in ORDERS.iter().enumerate() {
            if !right_matched[j] {
                out.push(vec!["NULL".into(), order(Some(o))]);
            }
        }
    }
    out
}

/// Semi: each customer with at least one match, once. Anti: each customer with none.
fn semi_anti(semi: bool) -> Vec<Out> {
    CUSTOMERS
        .iter()
        .filter(|c| ORDERS.iter().any(|o| matches(c.0, o.1)) == semi)
        .map(|c| vec![name(Some(c))])
        .collect()
}

/// Mark: every customer, with the three-valued result of `id IN (SELECT customer_id FROM orders)`:
/// true if some order matches; otherwise NULL if the comparison was unknown for some order (a NULL on
/// either side); otherwise false.
fn mark() -> Vec<Out> {
    CUSTOMERS
        .iter()
        .map(|c| {
            let m = if ORDERS.iter().any(|o| matches(c.0, o.1)) {
                "true"
            } else if c.0.is_none() || ORDERS.iter().any(|o| o.1.is_none()) {
                "NULL"
            } else {
                "false"
            };
            vec![name(Some(c)), m.into()]
        })
        .collect()
}

/// `WHERE id NOT IN (...)` keeps a row only if its mark is false: NULL marks are dropped too.
fn not_in() -> Vec<Out> {
    mark()
        .into_iter()
        .filter(|r| r[1] == "false")
        .map(|r| vec![r[0].clone()])
        .collect()
}

/// `WHERE name = 'Cy' OR id IN (...)`: a mark join followed by the rest of the predicate.
fn in_or() -> Vec<Out> {
    mark()
        .into_iter()
        .filter(|r| r[0] == "Cy" || r[1] == "true")
        .map(|r| vec![r[0].clone()])
        .collect()
}

// ---------------------------------------------------------------- the same in DataFusion

struct Case {
    name: &'static str,
    sql: &'static str,
    reference: fn() -> Vec<Out>,
}

const CASES: [Case; 10] = [
    Case {
        name: "inner",
        sql: "SELECT c.name, o.order_id FROM customers c JOIN orders o ON c.id = o.customer_id",
        reference: || outer_family(false, false),
    },
    Case {
        name: "left outer",
        sql: "SELECT c.name, o.order_id FROM customers c LEFT JOIN orders o ON c.id = o.customer_id",
        reference: || outer_family(true, false),
    },
    Case {
        name: "right outer",
        sql: "SELECT c.name, o.order_id FROM customers c RIGHT JOIN orders o ON c.id = o.customer_id",
        reference: || outer_family(false, true),
    },
    Case {
        name: "full outer",
        sql: "SELECT c.name, o.order_id FROM customers c FULL JOIN orders o ON c.id = o.customer_id",
        reference: || outer_family(true, true),
    },
    Case {
        name: "left semi",
        sql: "SELECT c.name FROM customers c LEFT SEMI JOIN orders o ON c.id = o.customer_id",
        reference: || semi_anti(true),
    },
    Case {
        name: "left anti",
        sql: "SELECT c.name FROM customers c LEFT ANTI JOIN orders o ON c.id = o.customer_id",
        reference: || semi_anti(false),
    },
    Case {
        name: "EXISTS",
        sql: "SELECT c.name FROM customers c WHERE EXISTS (SELECT 1 FROM orders o WHERE o.customer_id = c.id)",
        reference: || semi_anti(true),
    },
    Case {
        name: "NOT EXISTS",
        sql: "SELECT c.name FROM customers c WHERE NOT EXISTS (SELECT 1 FROM orders o WHERE o.customer_id = c.id)",
        reference: || semi_anti(false),
    },
    Case {
        name: "NOT IN",
        sql: "SELECT c.name FROM customers c WHERE c.id NOT IN (SELECT customer_id FROM orders)",
        reference: not_in,
    },
    Case {
        name: "IN inside OR",
        sql: "SELECT c.name FROM customers c WHERE c.name = 'Cy' OR c.id IN (SELECT customer_id FROM orders)",
        reference: in_or,
    },
];

/// The mark itself, as a column: `id IN (...)` in the select list.
const MARK_SQL: &str =
    "SELECT c.name, c.id IN (SELECT customer_id FROM orders) AS mark FROM customers c";

async fn context() -> Result<SessionContext> {
    let ctx = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(1));
    let c = CUSTOMERS
        .map(|c| {
            format!(
                "({}, '{}')",
                c.0.map_or("NULL".into(), |v| v.to_string()),
                c.1
            )
        })
        .join(", ");
    let o = ORDERS
        .map(|o| {
            format!(
                "({}, {})",
                o.0,
                o.1.map_or("NULL".into(), |v| v.to_string())
            )
        })
        .join(", ");
    ctx.sql(&format!(
        "CREATE TABLE customers (id BIGINT, name VARCHAR) AS VALUES {c}"
    ))
    .await?
    .collect()
    .await?;
    ctx.sql(&format!(
        "CREATE TABLE orders (order_id BIGINT, customer_id BIGINT) AS VALUES {o}"
    ))
    .await?
    .collect()
    .await?;
    Ok(ctx)
}

/// Runs a query and returns its rows as text, sorted, with NULL spelled out.
async fn rows(ctx: &SessionContext, sql: &str) -> Result<Vec<Out>> {
    let batches = ctx.sql(sql).await?.collect().await?;
    let mut out = Vec::new();
    for b in batches {
        for r in 0..b.num_rows() {
            out.push(
                b.columns()
                    .iter()
                    .map(|c| {
                        if c.is_null(r) {
                            "NULL".into()
                        } else {
                            array_value_to_string(c, r).expect("value")
                        }
                    })
                    .collect(),
            );
        }
    }
    out.sort();
    Ok(out)
}

/// The join operators in a plan, with their join type.
fn joins(plan: &Arc<dyn ExecutionPlan>, out: &mut Vec<String>) {
    if plan.name().contains("Join") {
        let line = displayable(plan.as_ref()).one_line().to_string();
        let kind = line
            .split("join_type=")
            .nth(1)
            .map_or("", |s| s.split([',', ' ']).next().unwrap_or(""));
        let null_aware = if line.contains("null_aware") {
            " null_aware"
        } else {
            ""
        };
        out.push(format!("{} join_type={kind}{null_aware}", plan.name()));
    }
    for c in plan.children() {
        joins(c, out);
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let ctx = context().await?;
    println!("customers(id, name): {CUSTOMERS:?}");
    println!("orders(order_id, customer_id): {ORDERS:?}\n");
    for case in &CASES {
        let mut expected = (case.reference)();
        expected.sort();
        let got = rows(&ctx, case.sql).await?;
        assert_eq!(
            got, expected,
            "{}: DataFusion and the nested-loop definition disagree",
            case.name
        );
        let plan = ctx.sql(case.sql).await?.create_physical_plan().await?;
        let mut j = Vec::new();
        joins(&plan, &mut j);
        println!("CASE {} | {}", case.name, case.sql);
        println!(
            "ROWS {} | {}",
            case.name,
            got.iter()
                .map(|r| r.join(" "))
                .collect::<Vec<_>>()
                .join(" ; ")
        );
        println!("PLAN {} | {}", case.name, j.join(" <- "));
        if std::env::var("M08_PLANS").is_ok() {
            println!("{}", displayable(plan.as_ref()).indent(false));
        }
    }
    // The mark column itself.
    let mut expected = mark();
    expected.sort();
    let got = rows(&ctx, MARK_SQL).await?;
    assert_eq!(
        got, expected,
        "mark: DataFusion and the definition disagree"
    );
    let plan = ctx.sql(MARK_SQL).await?.create_physical_plan().await?;
    let mut j = Vec::new();
    joins(&plan, &mut j);
    println!("CASE mark | {MARK_SQL}");
    println!(
        "ROWS mark | {}",
        got.iter()
            .map(|r| r.join(" "))
            .collect::<Vec<_>>()
            .join(" ; ")
    );
    println!("PLAN mark | {}", j.join(" <- "));
    println!(
        "\nAll {} queries agree with the nested-loop definitions.",
        CASES.len() + 1
    );

    Ok(())
}
