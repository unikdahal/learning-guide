//! Article: "Lexing and parsing SQL" (program from the "In real engines" section).
//! Feeds the same strings to several sqlparser dialects and reports what each makes of them.
//! Run: cargo run -p m04-frontend --example dialects
use datafusion::sql::sqlparser::ast::{Expr, SelectItem, SetExpr, Statement};
use datafusion::sql::sqlparser::dialect::dialect_from_str;
use datafusion::sql::sqlparser::parser::Parser;

/// What did the first SELECT item become?
fn first_item(stmt: &Statement) -> String {
    let Statement::Query(q) = stmt else {
        return "not a query".into();
    };
    let SetExpr::Select(s) = q.body.as_ref() else {
        return "not a SELECT".into();
    };
    match &s.projection[0] {
        SelectItem::UnnamedExpr(Expr::Identifier(id)) => format!("column {}", id.value),
        SelectItem::UnnamedExpr(Expr::Value(v)) => format!("string literal {}", v.value),
        SelectItem::UnnamedExpr(e) => format!("expr {e}"),
        other => other.to_string(),
    }
}

fn main() {
    let names = [
        "generic",
        "postgres",
        "mysql",
        "mssql",
        "duckdb",
        "bigquery",
        "snowflake",
    ];
    println!("== What is \"region\"?  SELECT \"region\" FROM sales");
    for name in names {
        let d = dialect_from_str(name).unwrap();
        let out = match Parser::parse_sql(d.as_ref(), "SELECT \"region\" FROM sales") {
            Ok(stmts) => first_item(&stmts[0]),
            Err(e) => format!("error: {e}"),
        };
        println!("  {name:<10}{out}");
    }

    let cases = [
        "SELECT `region` FROM sales",
        "SELECT a FROM t LIMIT 2, 10",
        "SELECT TOP 3 a FROM t",
        "SELECT 7 // 2",
        "SELECT a FROM t QUALIFY row_number() OVER (ORDER BY a) = 1",
        "SELECT a::int FROM t",
    ];
    for sql in cases {
        println!("== {sql}");
        let verdicts: Vec<String> = names
            .iter()
            .map(|name| {
                let d = dialect_from_str(name).unwrap();
                let ok = Parser::parse_sql(d.as_ref(), sql).is_ok();
                format!("{name} {}", if ok { "ok" } else { "ERR" })
            })
            .collect();
        println!("  {}", verdicts.join(" | "));
        if sql.contains("//") {
            // Snowflake treats `//` as the start of a comment, so it saw only `SELECT 7`.
            let d = dialect_from_str("snowflake").unwrap();
            let stmts = Parser::parse_sql(d.as_ref(), sql).unwrap();
            println!("  snowflake read it as: {}", stmts[0]);
        }
    }
}
