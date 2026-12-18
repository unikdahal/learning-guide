//! Article: "Lexing and parsing SQL" (program from the "Worked example" section).
//! Prints the tree each dialect builds, fully parenthesised, so precedence is visible.
//! Run: cargo run -p m04-frontend --example precedence
use datafusion::sql::sqlparser::ast::{BinaryOperator, Expr, UnaryOperator};
use datafusion::sql::sqlparser::dialect::{
    Dialect, GenericDialect, MySqlDialect, PostgreSqlDialect,
};
use datafusion::sql::sqlparser::parser::Parser;
use datafusion::sql::sqlparser::tokenizer::{Token, Tokenizer};

/// Render an expression as an S-expression: (op left right).
fn sexpr(e: &Expr) -> String {
    match e {
        // `^` prints the same in every dialect, so name what it actually became.
        Expr::BinaryOp {
            left,
            op: BinaryOperator::BitwiseXor,
            right,
        } => {
            format!("(xor {} {})", sexpr(left), sexpr(right))
        }
        Expr::BinaryOp {
            left,
            op: BinaryOperator::PGExp,
            right,
        } => {
            format!("(power {} {})", sexpr(left), sexpr(right))
        }
        Expr::BinaryOp { left, op, right } => format!("({op} {} {})", sexpr(left), sexpr(right)),
        Expr::UnaryOp {
            op: UnaryOperator::Not,
            expr,
        } => format!("(NOT {})", sexpr(expr)),
        Expr::UnaryOp { op, expr } => format!("({op}{})", sexpr(expr)),
        Expr::Nested(inner) => sexpr(inner),
        Expr::Like {
            negated: false,
            expr,
            pattern,
            ..
        } => {
            format!("(LIKE {} {})", sexpr(expr), sexpr(pattern))
        }
        Expr::Between {
            expr,
            low,
            high,
            negated: false,
        } => {
            format!("(BETWEEN {} {} {})", sexpr(expr), sexpr(low), sexpr(high))
        }
        Expr::IsTrue(inner) => format!("(IS-TRUE {})", sexpr(inner)),
        Expr::Cast {
            expr, data_type, ..
        } => format!("(CAST {} {data_type})", sexpr(expr)),
        other => other.to_string(),
    }
}

fn parse(dialect: &dyn Dialect, sql: &str) -> String {
    match Parser::new(dialect)
        .try_with_sql(sql)
        .and_then(|mut p| p.parse_expr())
    {
        Ok(expr) => sexpr(&expr),
        Err(e) => format!("error: {e}"),
    }
}

/// The lexer's view: each token with a coarse kind.
fn tokens(sql: &str) -> String {
    let toks = Tokenizer::new(&GenericDialect {}, sql).tokenize().unwrap();
    toks.iter()
        .filter(|t| !matches!(t, Token::Whitespace(_)))
        .map(|t| match t {
            Token::Word(w)
                if w.keyword != datafusion::sql::sqlparser::keywords::Keyword::NoKeyword =>
            {
                format!("keyword:{}", w.value)
            }
            Token::Word(w) => format!("ident:{}", w.value),
            Token::Number(n, _) => format!("number:{n}"),
            other => format!("op:{other}"),
        })
        .collect::<Vec<_>>()
        .join("  ")
}

fn main() {
    let dialects: [(&str, &dyn Dialect); 3] = [
        ("generic", &GenericDialect {}),
        ("postgres", &PostgreSqlDialect {}),
        ("mysql", &MySqlDialect {}),
    ];
    for sql in [
        "2 + 3 * 4",
        "a OR b AND c",
        "NOT a = b",
        "- x ^ 2",
        "2 ^ 3 ^ 2",
        "a = b LIKE c",
        "x::int + 1",
    ] {
        println!("{sql}");
        println!("  tokens   {}", tokens(sql));
        for (name, d) in dialects {
            println!("  {name:<9}{}", parse(d, sql));
        }
    }
}
