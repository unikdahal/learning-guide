//! Article: "Lexing and parsing SQL" (program from the "Costs and trade-offs" section).
//! Two limits every SQL front end has: nesting depth and input size.
//! Run: cargo run --release -p m04-frontend --example limits
use datafusion::prelude::*;
use datafusion::sql::sqlparser::dialect::GenericDialect;
use datafusion::sql::sqlparser::parser::Parser;
use std::time::Instant;

fn nested(depth: usize) -> String {
    format!("SELECT {}1{}", "(".repeat(depth), ")".repeat(depth))
}

fn parses(sql: &str, limit: usize) -> bool {
    Parser::new(&GenericDialect {})
        .with_recursion_limit(limit)
        .try_with_sql(sql)
        .and_then(|mut p| p.parse_statements())
        .is_ok()
}

fn best_of<T>(runs: usize, mut f: impl FnMut() -> T) -> f64 {
    (0..runs)
        .map(|_| {
            let t = Instant::now();
            std::hint::black_box(f());
            t.elapsed().as_secs_f64() * 1e3
        })
        .fold(f64::MAX, f64::min)
}

#[tokio::main]
async fn main() -> datafusion::error::Result<()> {
    // 1. Nesting. sqlparser counts recursion and stops at a limit (50 by default)
    //    instead of letting a hostile query overflow the thread's stack.
    for limit in [50, 100, 1000] {
        let deepest = (1..2000)
            .take_while(|&d| parses(&nested(d), limit))
            .last()
            .unwrap_or(0);
        println!(
            "recursion limit {limit:>4}: deepest parenthesised expression that parses = {deepest}"
        );
    }
    let err = Parser::parse_sql(&GenericDialect {}, &nested(48)).unwrap_err();
    println!("error at depth 48: {err}");

    // 2. Size. Parse time vs. full planning time for a generated IN list,
    //    the classic "ORM sent 100k ids" query.
    let ctx = SessionContext::new();
    ctx.sql("CREATE TABLE t (id BIGINT)").await?;
    for n in [1_000usize, 10_000, 100_000] {
        let list: Vec<String> = (0..n).map(|i| i.to_string()).collect();
        let sql = format!("SELECT * FROM t WHERE id IN ({})", list.join(", "));
        let parse_ms = best_of(5, || Parser::parse_sql(&GenericDialect {}, &sql).unwrap());
        let state = ctx.state();
        let mut plan_ms = f64::MAX;
        let mut opt_ms = f64::MAX;
        for _ in 0..5 {
            let t = Instant::now();
            let plan = state.create_logical_plan(&sql).await?;
            plan_ms = plan_ms.min(t.elapsed().as_secs_f64() * 1e3);
            let t = Instant::now();
            std::hint::black_box(state.optimize(&plan)?);
            opt_ms = opt_ms.min(t.elapsed().as_secs_f64() * 1e3);
        }
        println!(
            "IN list of {n:>7} ({:>7} bytes): parse {parse_ms:>7.2} ms | parse+bind {plan_ms:>7.2} ms | optimize {opt_ms:>7.2} ms",
            sql.len()
        );
    }
    Ok(())
}
