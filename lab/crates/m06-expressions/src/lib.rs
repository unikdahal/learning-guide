//! Module 06 executable models: recursive expression-tree interpreter,
//! constant folding, fixed-point decimal arithmetic, and NULL-safe kernels.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScalarExpr {
    Lit(i64),
    Col(usize),
    Add(Box<ScalarExpr>, Box<ScalarExpr>),
    Sub(Box<ScalarExpr>, Box<ScalarExpr>),
    Mul(Box<ScalarExpr>, Box<ScalarExpr>),
}

/// Evaluates an expression tree recursively on one row while counting node dispatches.
pub fn eval_row_counted(expr: &ScalarExpr, row: &[Option<i64>], calls: &mut usize) -> Option<i64> {
    *calls += 1;
    match expr {
        ScalarExpr::Lit(v) => Some(*v),
        ScalarExpr::Col(idx) => *row.get(*idx)?,
        ScalarExpr::Add(l, r) => {
            Some(eval_row_counted(l, row, calls)? + eval_row_counted(r, row, calls)?)
        }
        ScalarExpr::Sub(l, r) => {
            Some(eval_row_counted(l, row, calls)? - eval_row_counted(r, row, calls)?)
        }
        ScalarExpr::Mul(l, r) => {
            Some(eval_row_counted(l, row, calls)? * eval_row_counted(r, row, calls)?)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FoldExpr {
    Lit(Option<i64>),
    Col(String),
    Add(Box<FoldExpr>, Box<FoldExpr>),
    Div(Box<FoldExpr>, Box<FoldExpr>),
}

/// Folds pure constant subexpressions without triggering compile-time panics on division by zero.
pub fn constant_fold(expr: FoldExpr) -> FoldExpr {
    match expr {
        FoldExpr::Add(a, b) => match (constant_fold(*a), constant_fold(*b)) {
            (FoldExpr::Lit(None), _) | (_, FoldExpr::Lit(None)) => FoldExpr::Lit(None),
            (FoldExpr::Lit(Some(x)), FoldExpr::Lit(Some(y))) => match x.checked_add(y) {
                Some(sum) => FoldExpr::Lit(Some(sum)),
                None => FoldExpr::Add(
                    Box::new(FoldExpr::Lit(Some(x))),
                    Box::new(FoldExpr::Lit(Some(y))),
                ),
            },
            (ca, cb) => FoldExpr::Add(Box::new(ca), Box::new(cb)),
        },
        FoldExpr::Div(a, b) => match (constant_fold(*a), constant_fold(*b)) {
            (FoldExpr::Lit(None), _) | (_, FoldExpr::Lit(None)) => FoldExpr::Lit(None),
            (FoldExpr::Lit(Some(x)), FoldExpr::Lit(Some(y))) if y != 0 => match x.checked_div(y) {
                Some(q) => FoldExpr::Lit(Some(q)),
                None => FoldExpr::Div(
                    Box::new(FoldExpr::Lit(Some(x))),
                    Box::new(FoldExpr::Lit(Some(y))),
                ),
            },
            (ca, cb) => FoldExpr::Div(Box::new(ca), Box::new(cb)),
        },
        other => other,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Decimal {
    pub unscaled: i128,
    pub scale: u32,
}

impl Decimal {
    pub fn checked_add_aligned(
        self,
        other: Self,
        max_precision: u32,
    ) -> Result<Self, &'static str> {
        let target_scale = self.scale.max(other.scale);
        let a = scale_up(self.unscaled, target_scale - self.scale)?;
        let b = scale_up(other.unscaled, target_scale - other.scale)?;
        let sum = a.checked_add(b).ok_or("i128 overflow")?;
        check_precision(sum, max_precision)?;
        Ok(Self {
            unscaled: sum,
            scale: target_scale,
        })
    }
}

fn scale_up(val: i128, delta: u32) -> Result<i128, &'static str> {
    let factor = 10_i128.checked_pow(delta).ok_or("scale overflow")?;
    val.checked_mul(factor).ok_or("alignment overflow")
}

fn check_precision(val: i128, precision: u32) -> Result<(), &'static str> {
    let limit = 10_i128.checked_pow(precision).ok_or("precision overflow")?;
    if val.abs() >= limit {
        return Err("precision exceeded");
    }
    Ok(())
}

/// Safe 8-lane integer division that sanitizes NULL-lane divisors before dividing.
pub fn safe_div_lanes(
    num: [i64; 8],
    den: [i64; 8],
    num_valid: u8,
    den_valid: u8,
) -> ([i64; 8], u8) {
    let mut out = [0_i64; 8];
    let mut valid = num_valid & den_valid;
    for i in 0..8 {
        let bit = 1_u8 << i;
        if (valid & bit) != 0 {
            if den[i] == 0 {
                valid &= !bit;
            } else {
                out[i] = num[i] / den[i];
            }
        }
    }
    (out, valid)
}

/// SQL 3-valued logic AND across 8 lanes: FALSE AND NULL => valid FALSE.
pub fn sql_and_3vl(l_val: u8, l_valid: u8, r_val: u8, r_valid: u8) -> (u8, u8) {
    let l_false = l_valid & !l_val;
    let r_false = r_valid & !r_val;
    let out_valid = (l_valid & r_valid) | l_false | r_false;
    let out_val = l_val & r_val & l_valid & r_valid;
    (out_val, out_valid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recursive_tree_eval_counts_every_ast_node_per_row() {
        // (col0 * col1) + (col2 - 10) => 7 AST nodes
        let expr = ScalarExpr::Add(
            Box::new(ScalarExpr::Mul(
                Box::new(ScalarExpr::Col(0)),
                Box::new(ScalarExpr::Col(1)),
            )),
            Box::new(ScalarExpr::Sub(
                Box::new(ScalarExpr::Col(2)),
                Box::new(ScalarExpr::Lit(10)),
            )),
        );
        let mut calls = 0;
        let val = eval_row_counted(&expr, &[Some(12), Some(4), Some(30)], &mut calls);
        assert_eq!(val, Some(68));
        assert_eq!(calls, 7);
    }

    #[test]
    fn fold_evaluates_pure_ops_and_defers_div_zero() {
        let ok = FoldExpr::Add(
            Box::new(FoldExpr::Lit(Some(10))),
            Box::new(FoldExpr::Lit(Some(5))),
        );
        assert_eq!(constant_fold(ok), FoldExpr::Lit(Some(15)));

        let dz = FoldExpr::Div(
            Box::new(FoldExpr::Lit(Some(10))),
            Box::new(FoldExpr::Lit(Some(0))),
        );
        assert!(matches!(constant_fold(dz), FoldExpr::Div(_, _)));
    }

    #[test]
    fn decimal_alignment_and_precision_bounds() {
        let a = Decimal {
            unscaled: 1234,
            scale: 2,
        };
        let b = Decimal {
            unscaled: 567,
            scale: 3,
        };
        let sum = a.checked_add_aligned(b, 5).expect("fits DECIMAL(5,3)");
        assert_eq!(
            sum,
            Decimal {
                unscaled: 12907,
                scale: 3
            }
        );
        assert!(a.checked_add_aligned(b, 4).is_err());
    }

    #[test]
    fn null_lane_zero_divisor_does_not_panic_and_3vl_short_circuits() {
        let (out, valid) = safe_div_lanes(
            [10, 20, 30, 0, 0, 0, 0, 0],
            [2, 0, 5, 1, 1, 1, 1, 1],
            0b111,
            0b101,
        );
        assert_eq!(valid, 0b101);
        assert_eq!(out[0], 5);
        assert_eq!(out[2], 6);

        let (and_val, and_valid) = sql_and_3vl(0b0, 0b1, 0b0, 0b0);
        assert_eq!(and_valid, 0b1);
        assert_eq!(and_val, 0b0);
    }
}
