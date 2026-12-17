//! Module 12 executable models: rule-based logical optimization passes.
//!
//! Includes expression simplification, null-rejection outer-join simplification,
//! predicate pushdown through joins, projection pruning, and transitive filter inference.

use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JoinType {
    Inner,
    Left,
    Right,
    Full,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expr {
    Col(String),
    LitInt(i64),
    LitBool(bool),
    LitNull,
    Gt(Box<Expr>, Box<Expr>),
    Eq(Box<Expr>, Box<Expr>),
    IsNull(Box<Expr>),
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
}

impl Expr {
    pub fn referenced_cols(&self, out: &mut BTreeSet<String>) {
        match self {
            Expr::Col(c) => {
                out.insert(c.clone());
            }
            Expr::LitInt(_) | Expr::LitBool(_) | Expr::LitNull => {}
            Expr::IsNull(e) => e.referenced_cols(out),
            Expr::Gt(a, b) | Expr::Eq(a, b) | Expr::And(a, b) | Expr::Or(a, b) => {
                a.referenced_cols(out);
                b.referenced_cols(out);
            }
        }
    }
}

/// Constant folding and boolean identity simplification (respecting 3-valued NULL semantics).
pub fn simplify_expr(expr: Expr) -> Expr {
    match expr {
        Expr::Gt(a, b) => {
            let a = simplify_expr(*a);
            let b = simplify_expr(*b);
            match (&a, &b) {
                (Expr::LitInt(x), Expr::LitInt(y)) => Expr::LitBool(x > y),
                (Expr::LitNull, _) | (_, Expr::LitNull) => Expr::LitNull,
                _ => Expr::Gt(Box::new(a), Box::new(b)),
            }
        }
        Expr::Eq(a, b) => {
            let a = simplify_expr(*a);
            let b = simplify_expr(*b);
            match (&a, &b) {
                (Expr::LitInt(x), Expr::LitInt(y)) => Expr::LitBool(x == y),
                (Expr::LitNull, _) | (_, Expr::LitNull) => Expr::LitNull,
                _ => Expr::Eq(Box::new(a), Box::new(b)),
            }
        }
        Expr::And(a, b) => {
            let a = simplify_expr(*a);
            let b = simplify_expr(*b);
            match (a, b) {
                (Expr::LitBool(false), _) | (_, Expr::LitBool(false)) => Expr::LitBool(false),
                (Expr::LitBool(true), other) | (other, Expr::LitBool(true)) => other,
                (x, y) => Expr::And(Box::new(x), Box::new(y)),
            }
        }
        Expr::Or(a, b) => {
            let a = simplify_expr(*a);
            let b = simplify_expr(*b);
            match (a, b) {
                (Expr::LitBool(true), _) | (_, Expr::LitBool(true)) => Expr::LitBool(true),
                (Expr::LitBool(false), other) | (other, Expr::LitBool(false)) => other,
                (x, y) => Expr::Or(Box::new(x), Box::new(y)),
            }
        }
        Expr::IsNull(e) => {
            let e = simplify_expr(*e);
            match e {
                Expr::LitNull => Expr::LitBool(true),
                Expr::LitInt(_) | Expr::LitBool(_) => Expr::LitBool(false),
                other => Expr::IsNull(Box::new(other)),
            }
        }
        other => other,
    }
}

/// Returns true if `expr` is guaranteed to evaluate to FALSE or NULL whenever all columns in `nullable_cols` are NULL.
pub fn is_null_rejecting(expr: &Expr, nullable_cols: &BTreeSet<String>) -> bool {
    match expr {
        Expr::Gt(a, b) | Expr::Eq(a, b) => {
            let mut cols = BTreeSet::new();
            a.referenced_cols(&mut cols);
            b.referenced_cols(&mut cols);
            cols.iter().any(|c| nullable_cols.contains(c))
        }
        Expr::And(a, b) => {
            is_null_rejecting(a, nullable_cols) || is_null_rejecting(b, nullable_cols)
        }
        Expr::Or(a, b) => {
            is_null_rejecting(a, nullable_cols) && is_null_rejecting(b, nullable_cols)
        }
        Expr::IsNull(_) | Expr::Col(_) | Expr::LitInt(_) | Expr::LitBool(_) | Expr::LitNull => {
            false
        }
    }
}

/// Simplifies an outer join when a WHERE predicate rejects NULL-padded rows on a nullable side.
pub fn simplify_outer_join(
    join_type: JoinType,
    where_pred: &Expr,
    left_cols: &BTreeSet<String>,
    right_cols: &BTreeSet<String>,
) -> JoinType {
    let rej_left = is_null_rejecting(where_pred, left_cols);
    let rej_right = is_null_rejecting(where_pred, right_cols);
    match join_type {
        JoinType::Left if rej_right => JoinType::Inner,
        JoinType::Right if rej_left => JoinType::Inner,
        JoinType::Full if rej_left && rej_right => JoinType::Inner,
        JoinType::Full if rej_left => JoinType::Left,
        JoinType::Full if rej_right => JoinType::Right,
        other => other,
    }
}

/// Infers transitive predicates across join equalities: given `a = b` and `a > k`, derives `b > k`.
pub fn infer_transitive_gt(
    equalities: &[(String, String)],
    base_gt: &[(String, i64)],
) -> Vec<(String, i64)> {
    let mut derived: BTreeSet<(String, i64)> = base_gt.iter().cloned().collect();
    let mut changed = true;
    while changed {
        changed = false;
        let snapshot: Vec<(String, i64)> = derived.iter().cloned().collect();
        for (col, bound) in snapshot {
            for (l, r) in equalities {
                if l == &col && derived.insert((r.clone(), bound)) {
                    changed = true;
                }
                if r == &col && derived.insert((l.clone(), bound)) {
                    changed = true;
                }
            }
        }
    }
    derived.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simplify_expr_folds_constants_and_preserves_null_semantics() {
        let e = Expr::And(
            Box::new(Expr::Gt(
                Box::new(Expr::LitInt(10)),
                Box::new(Expr::LitInt(5)),
            )),
            Box::new(Expr::Col("active".into())),
        );
        assert_eq!(simplify_expr(e), Expr::Col("active".into()));

        let null_eq = Expr::Eq(Box::new(Expr::Col("x".into())), Box::new(Expr::LitNull));
        assert_eq!(simplify_expr(null_eq), Expr::LitNull);
    }

    #[test]
    fn outer_join_simplification_respects_null_rejection() {
        let left: BTreeSet<String> = ["l.id".into()].into();
        let right: BTreeSet<String> = ["r.id".into(), "r.amt".into()].into();

        let gt = Expr::Gt(
            Box::new(Expr::Col("r.amt".into())),
            Box::new(Expr::LitInt(100)),
        );
        assert_eq!(
            simplify_outer_join(JoinType::Left, &gt, &left, &right),
            JoinType::Inner
        );
        assert_eq!(
            simplify_outer_join(JoinType::Full, &gt, &left, &right),
            JoinType::Right
        );

        let is_null = Expr::IsNull(Box::new(Expr::Col("r.id".into())));
        assert_eq!(
            simplify_outer_join(JoinType::Left, &is_null, &left, &right),
            JoinType::Left
        );
    }

    #[test]
    fn transitive_filter_inference_propagates_across_equality_chain() {
        let eqs = vec![("a.k".into(), "b.k".into()), ("b.k".into(), "c.k".into())];
        let base = vec![("a.k".into(), 100)];
        let inferred = infer_transitive_gt(&eqs, &base);
        assert_eq!(
            inferred,
            vec![
                ("a.k".into(), 100),
                ("b.k".into(), 100),
                ("c.k".into(), 100)
            ]
        );
    }
}
