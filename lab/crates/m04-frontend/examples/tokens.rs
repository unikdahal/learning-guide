//! Article: "Lexing and parsing SQL" (program from the "In Rust" section).
//! Run: cargo run -p m04-frontend --example tokens
use datafusion::sql::sqlparser::dialect::GenericDialect;
use datafusion::sql::sqlparser::tokenizer::{Token, Tokenizer};

fn main() {
    let sql =
        "SELECT o.id, \"Total\" * 1.5 AS amt -- note\nFROM orders o WHERE o.ts >= '2026-01-01'";
    let tokens = Tokenizer::new(&GenericDialect {}, sql)
        .tokenize_with_location()
        .expect("lex");
    for t in tokens {
        // Spaces and newlines are dropped; comments are kept so tools can see them.
        if let Token::Whitespace(w) = &t.token
            && w.to_string().trim().is_empty()
        {
            continue;
        }
        println!("{:>5}  {:?}", fmt_pos(&t), t.token);
    }
}

fn fmt_pos(t: &datafusion::sql::sqlparser::tokenizer::TokenWithSpan) -> String {
    format!("{}:{}", t.span.start.line, t.span.start.column)
}
