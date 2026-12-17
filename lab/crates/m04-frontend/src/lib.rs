//! Module 04 executable models: SQL precedence parser, lexical scope binder,
//! type coercion, catalog binding, canonical expression trees, logical schema
//! nullability, and 3-valued Mark Join (`NOT IN`) semantics.

use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relation {
    pub id: u32,
    pub has_amount: bool,
    pub rows: u64,
    pub selectivity_pct: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundPlan {
    pub relation_id: u32,
    pub nullable: bool,
    pub estimated_rows: Option<u64>,
}

pub fn bind_relation(
    catalog: &HashMap<&str, Relation>,
    active_schema: &str,
    name: &str,
    function: &str,
    use_stats: bool,
) -> Result<BoundPlan, &'static str> {
    let qualified = if name.contains('.') {
        name.to_owned()
    } else {
        format!("{active_schema}.{name}")
    };
    let rel = catalog.get(qualified.as_str()).ok_or("unknown relation")?;
    if !rel.has_amount {
        return Err("unknown column");
    }
    if function != "abs" {
        return Err("unknown function");
    }
    let estimated_rows =
        use_stats.then(|| ((u128::from(rel.rows) * u128::from(rel.selectivity_pct)) / 100) as u64);
    Ok(BoundPlan {
        relation_id: rel.id,
        nullable: true,
        estimated_rows,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Expr {
    Col(String),
    Lit(i64),
    Add(Box<Expr>, Box<Expr>),
    Sub(Box<Expr>, Box<Expr>),
    Mul(Box<Expr>, Box<Expr>),
}

/// Canonicalizes commutative binary nodes (`Add`, `Mul`) while preserving non-commutative `Sub`.
pub fn canonicalize(expr: Expr) -> Expr {
    match expr {
        Expr::Add(a, b) => {
            let ca = canonicalize(*a);
            let cb = canonicalize(*b);
            if ca <= cb {
                Expr::Add(Box::new(ca), Box::new(cb))
            } else {
                Expr::Add(Box::new(cb), Box::new(ca))
            }
        }
        Expr::Mul(a, b) => {
            let ca = canonicalize(*a);
            let cb = canonicalize(*b);
            if ca <= cb {
                Expr::Mul(Box::new(ca), Box::new(cb))
            } else {
                Expr::Mul(Box::new(cb), Box::new(ca))
            }
        }
        Expr::Sub(a, b) => Expr::Sub(Box::new(canonicalize(*a)), Box::new(canonicalize(*b))),
        other => other,
    }
}

/// Minimal Pratt (precedence-climbing) SQL expression parser producing S-expressions.
pub fn parse_sql_expr(input: &str) -> Result<String, String> {
    let tokens = lex_sql(input);
    let mut pos = 0usize;
    let out = parse_bp(&tokens, &mut pos, 0)?;
    if pos != tokens.len() {
        return Err(format!("unexpected trailing token '{}'", tokens[pos]));
    }
    Ok(out)
}

fn lex_sql(input: &str) -> Vec<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let c = bytes[i] as char;
        if c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if i + 1 < bytes.len() {
            let two = &input[i..i + 2];
            if matches!(two, "!=" | "<>" | "<=" | ">=") {
                out.push(two.to_owned());
                i += 2;
                continue;
            }
        }
        if matches!(c, '+' | '-' | '*' | '/' | '(' | ')' | '=' | '<' | '>') {
            out.push(c.to_string());
            i += 1;
            continue;
        }
        let start = i;
        while i < bytes.len() {
            let ch = bytes[i] as char;
            if ch.is_ascii_alphanumeric() || ch == '_' || ch == '.' {
                i += 1;
            } else {
                break;
            }
        }
        if i == start {
            i += 1;
        } else {
            out.push(input[start..i].to_owned());
        }
    }
    out
}

fn infix_bp(tok: &str) -> Option<(u8, u8)> {
    match tok.to_ascii_uppercase().as_str() {
        "OR" => Some((1, 2)),
        "AND" => Some((3, 4)),
        "=" | "!=" | "<>" | "<" | "<=" | ">" | ">=" => Some((7, 8)),
        "+" | "-" => Some((9, 10)),
        "*" | "/" => Some((11, 12)),
        _ => None,
    }
}

fn parse_bp(tokens: &[String], pos: &mut usize, min_bp: u8) -> Result<String, String> {
    let tok = tokens
        .get(*pos)
        .ok_or_else(|| "unexpected end of expression".to_owned())?;
    let mut lhs = if tok == "(" {
        *pos += 1;
        let inner = parse_bp(tokens, pos, 0)?;
        if tokens.get(*pos).map(String::as_str) != Some(")") {
            return Err("missing closing ')'".to_owned());
        }
        *pos += 1;
        inner
    } else if tok.eq_ignore_ascii_case("NOT") {
        *pos += 1;
        let rhs = parse_bp(tokens, pos, 5)?;
        format!("(NOT {rhs})")
    } else {
        *pos += 1;
        tok.clone()
    };

    while let Some(op) = tokens.get(*pos) {
        let Some((l_bp, r_bp)) = infix_bp(op) else {
            break;
        };
        if l_bp < min_bp {
            break;
        }
        let op_norm = if op.eq_ignore_ascii_case("AND") || op.eq_ignore_ascii_case("OR") {
            op.to_ascii_uppercase()
        } else {
            op.clone()
        };
        *pos += 1;
        let rhs = parse_bp(tokens, pos, r_bp)?;
        lhs = format!("({op_norm} {lhs} {rhs})");
    }
    Ok(lhs)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundColumn {
    pub depth: usize,
    pub alias: String,
    pub index: usize,
}

/// Resolves a column reference from innermost lexical scope (depth 0) outward.
pub fn resolve_column(
    scopes: &[Vec<(&str, Vec<&str>)>],
    qualifier: Option<&str>,
    col: &str,
) -> Result<BoundColumn, String> {
    for (depth, scope) in scopes.iter().enumerate() {
        let mut hits = Vec::new();
        for (alias, cols) in scope {
            if qualifier.is_none_or(|q| q == *alias)
                && let Some(idx) = cols.iter().position(|c| *c == col)
            {
                hits.push((*alias, idx));
            }
        }
        match hits.len() {
            0 => continue,
            1 => {
                return Ok(BoundColumn {
                    depth,
                    alias: hits[0].0.to_owned(),
                    index: hits[0].1,
                });
            }
            _ => return Err(format!("ambiguous column '{col}'")),
        }
    }
    Err(format!("unknown column '{col}'"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SqlType {
    Null,
    Int32,
    Int64,
    Float64,
    Decimal,
    Varchar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoercionOutcome {
    pub unified: SqlType,
    pub lossy: bool,
}

/// Computes common binary coercion type, rejecting implicit string-to-number coercion.
pub fn coerce_binary(left: SqlType, right: SqlType) -> Result<CoercionOutcome, &'static str> {
    use SqlType::*;
    match (left, right) {
        (Null, other) | (other, Null) => Ok(CoercionOutcome {
            unified: other,
            lossy: false,
        }),
        (Int32, Int32) | (Int64, Int64) | (Float64, Float64) | (Decimal, Decimal) => {
            Ok(CoercionOutcome {
                unified: left,
                lossy: false,
            })
        }
        (Int32, Int64) | (Int64, Int32) => Ok(CoercionOutcome {
            unified: Int64,
            lossy: false,
        }),
        (Int32 | Int64, Decimal) | (Decimal, Int32 | Int64) => Ok(CoercionOutcome {
            unified: Decimal,
            lossy: false,
        }),
        (Int64 | Decimal, Float64) | (Float64, Int64 | Decimal) => Ok(CoercionOutcome {
            unified: Float64,
            lossy: true,
        }),
        (Int32, Float64) | (Float64, Int32) => Ok(CoercionOutcome {
            unified: Float64,
            lossy: false,
        }),
        (Varchar, _) | (_, Varchar) => Err("implicit varchar-to-numeric coercion disallowed"),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaField {
    pub name: String,
    pub nullable: bool,
}

/// A Left Outer Join preserves left nullability and forces every right column nullable.
pub fn left_join_schema(left: &[SchemaField], right: &[SchemaField]) -> Vec<SchemaField> {
    let mut out = left.to_vec();
    out.extend(right.iter().map(|f| SchemaField {
        name: f.name.clone(),
        nullable: true,
    }));
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriBool {
    True,
    False,
    Unknown,
}

/// Exact SQL 3-valued Mark Join semantics for `outer NOT IN (inner...)`.
pub fn eval_not_in_mark(outer: Option<i64>, inner: &[Option<i64>]) -> TriBool {
    if inner.is_empty() {
        return TriBool::True;
    }
    let Some(x) = outer else {
        return TriBool::Unknown;
    };
    let mut saw_null = false;
    for y in inner {
        match y {
            Some(v) if *v == x => return TriBool::False,
            None => saw_null = true,
            _ => {}
        }
    }
    if saw_null {
        TriBool::Unknown
    } else {
        TriBool::True
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_resolves_qualified_and_unqualified_names() {
        let catalog = HashMap::from([
            (
                "sales.orders",
                Relation {
                    id: 42,
                    has_amount: true,
                    rows: 4,
                    selectivity_pct: 25,
                },
            ),
            (
                "archive.orders",
                Relation {
                    id: 84,
                    has_amount: false,
                    rows: 0,
                    selectivity_pct: 0,
                },
            ),
        ]);
        assert_eq!(
            bind_relation(&catalog, "sales", "orders", "abs", true),
            Ok(BoundPlan {
                relation_id: 42,
                nullable: true,
                estimated_rows: Some(1),
            })
        );
        assert_eq!(
            bind_relation(&catalog, "archive", "orders", "abs", true),
            Err("unknown column")
        );
        assert_eq!(
            bind_relation(&catalog, "archive", "sales.orders", "abs", false),
            Ok(BoundPlan {
                relation_id: 42,
                nullable: true,
                estimated_rows: None,
            })
        );
    }

    #[test]
    fn canonicalize_normalizes_commutative_ops_but_preserves_subtraction_order() {
        let e1 = Expr::Add(Box::new(Expr::Col("a".into())), Box::new(Expr::Lit(5)));
        let e2 = Expr::Add(Box::new(Expr::Lit(5)), Box::new(Expr::Col("a".into())));
        assert_eq!(canonicalize(e1), canonicalize(e2));

        let s1 = Expr::Sub(Box::new(Expr::Lit(2)), Box::new(Expr::Lit(5)));
        let s2 = Expr::Sub(Box::new(Expr::Lit(5)), Box::new(Expr::Lit(2)));
        assert_ne!(canonicalize(s1), canonicalize(s2));
    }

    #[test]
    fn pratt_parser_respects_sql_precedence_and_associativity() {
        assert_eq!(parse_sql_expr("a + b * c").unwrap(), "(+ a (* b c))");
        assert_eq!(parse_sql_expr("a - b - c").unwrap(), "(- (- a b) c)");
        assert_eq!(
            parse_sql_expr("x = 1 OR y = 2 AND z = 3").unwrap(),
            "(OR (= x 1) (AND (= y 2) (= z 3)))"
        );
    }

    #[test]
    fn lexical_scope_binder_handles_ambiguity_and_correlation() {
        let joined = vec![vec![
            ("orders", vec!["id", "amount"]),
            ("customers", vec!["id", "name"]),
        ]];
        assert!(resolve_column(&joined, None, "id").is_err());
        assert_eq!(
            resolve_column(&joined, Some("customers"), "id").unwrap(),
            BoundColumn {
                depth: 0,
                alias: "customers".into(),
                index: 0
            }
        );

        let nested = vec![
            vec![("o", vec!["id", "cust_id"])],
            vec![("c", vec!["id", "name"])],
        ];
        assert_eq!(
            resolve_column(&nested, Some("c"), "id").unwrap(),
            BoundColumn {
                depth: 1,
                alias: "c".into(),
                index: 0
            }
        );
    }

    #[test]
    fn type_coercion_flags_int64_float64_loss_and_rejects_varchar_numeric() {
        assert_eq!(
            coerce_binary(SqlType::Int32, SqlType::Int64),
            Ok(CoercionOutcome {
                unified: SqlType::Int64,
                lossy: false
            })
        );
        assert_eq!(
            coerce_binary(SqlType::Int64, SqlType::Float64),
            Ok(CoercionOutcome {
                unified: SqlType::Float64,
                lossy: true
            })
        );
        assert!(coerce_binary(SqlType::Varchar, SqlType::Int64).is_err());
    }

    #[test]
    fn left_join_makes_right_columns_nullable() {
        let left = [SchemaField {
            name: "o.id".into(),
            nullable: false,
        }];
        let right = [SchemaField {
            name: "c.tier".into(),
            nullable: false,
        }];
        let joined = left_join_schema(&left, &right);
        assert!(!joined[0].nullable);
        assert!(joined[1].nullable);
    }

    #[test]
    fn not_in_mark_join_preserves_three_valued_null_semantics() {
        assert_eq!(eval_not_in_mark(None, &[]), TriBool::True);
        assert_eq!(eval_not_in_mark(Some(20), &[Some(10)]), TriBool::True);
        assert_eq!(
            eval_not_in_mark(Some(10), &[Some(10), None]),
            TriBool::False
        );
        assert_eq!(
            eval_not_in_mark(Some(20), &[Some(10), None]),
            TriBool::Unknown
        );
        assert_eq!(eval_not_in_mark(None, &[Some(10)]), TriBool::Unknown);
    }
}
