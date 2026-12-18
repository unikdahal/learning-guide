//! Article: "Expression trees and canonical form" (program from the "Correctness boundaries" section).
//! Does a guard protect a cast that would fail? Rewrites can change which rows an expression sees.
//! Run: cargo run -p m04-frontend --example guards
use datafusion::prelude::*;
#[tokio::main]
async fn main() -> datafusion::error::Result<()> {
    let ctx = SessionContext::new();
    ctx.sql("CREATE TABLE s (v VARCHAR) AS VALUES ('12'), ('abc'), ('7')")
        .await?;
    for q in [
        "SELECT v FROM s WHERE v <> 'abc' AND CAST(v AS INT) > 5",
        "SELECT v FROM s WHERE CAST(v AS INT) > 5 AND v <> 'abc'",
        "SELECT v FROM s WHERE regexp_like(v, '^[0-9]+$') AND CAST(v AS INT) > 5",
        "SELECT v FROM s WHERE CASE WHEN regexp_like(v, '^[0-9]+$') THEN CAST(v AS INT) > 5 ELSE false END",
        "SELECT v FROM s WHERE TRY_CAST(v AS INT) > 5",
    ] {
        let df = ctx.sql(q).await?;
        let plan = df
            .clone()
            .into_optimized_plan()?
            .display_indent()
            .to_string();
        let f = plan
            .lines()
            .find(|l| l.contains("Filter"))
            .unwrap_or("")
            .trim()
            .to_string();
        let r = match df.collect().await {
            Ok(b) => format!("{} rows", b.iter().map(|x| x.num_rows()).sum::<usize>()),
            Err(e) => format!("ERROR {}", e.strip_backtrace().lines().last().unwrap_or("")),
        };
        println!("{q}\n   {f}\n   {r}");
    }
    // Which pass rewrote the CASE?
    let df = ctx.sql("EXPLAIN VERBOSE SELECT v FROM s WHERE CASE WHEN regexp_like(v, '^[0-9]+$') THEN CAST(v AS INT) > 5 ELSE false END").await?;
    let text =
        datafusion::arrow::util::pretty::pretty_format_batches(&df.collect().await?)?.to_string();
    let mut stage = String::new();
    for l in text.lines() {
        let cells: Vec<&str> = l.split('|').map(|c| c.trim()).collect();
        if cells.len() > 2 && !cells[1].is_empty() {
            stage = cells[1].to_string();
        }
        if cells.len() > 2 && cells[2].starts_with("Filter") && !stage.contains("physical") {
            println!("{stage:<55} {}", cells[2]);
        }
    }
    Ok(())
}
