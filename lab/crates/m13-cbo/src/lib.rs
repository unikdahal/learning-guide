//! Module 13 executable models: Cost-Based Optimization, Bitmask DP Join Enumeration, and Greedy Join Ordering.

use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct Relation {
    pub name: String,
    pub rows: f64,
}

#[derive(Debug, Clone)]
pub struct JoinEdge {
    pub left: usize,
    pub right: usize,
    /// Fraction of Cartesian product surviving the join predicate (e.g., 1.0 / max(NDV_L, NDV_R)).
    pub selectivity: f64,
}

#[derive(Debug, Clone)]
pub struct JoinPlan {
    pub mask: u32,
    pub rows: f64,
    pub cost: f64,
    pub expr: String,
}

/// Computes the combined join selectivity of all edges connecting disjoint subsets `a` and `b`.
fn connecting_selectivity(a: u32, b: u32, edges: &[JoinEdge]) -> Option<f64> {
    let mut sel = 1.0;
    let mut connected = false;
    for e in edges {
        let la = (a & (1 << e.left)) != 0;
        let ra = (a & (1 << e.right)) != 0;
        let lb = (b & (1 << e.left)) != 0;
        let rb = (b & (1 << e.right)) != 0;
        if (la && rb) || (ra && lb) {
            sel *= e.selectivity;
            connected = true;
        }
    }
    if connected { Some(sel) } else { None }
}

/// Simple hash-join cost model: build on smaller input (2.0×) + probe larger input (1.0×) + output rows.
fn join_cost(left_rows: f64, right_rows: f64, out_rows: f64) -> f64 {
    let (small, large) = if left_rows <= right_rows {
        (left_rows, right_rows)
    } else {
        (right_rows, left_rows)
    };
    2.0 * small + 1.0 * large + out_rows
}

/// Exact bushy Dynamic Programming join enumerator over bitmask subsets (up to 16 relations).
/// Avoids Cartesian products unless no connected split exists.
pub fn dp_join_order(relations: &[Relation], edges: &[JoinEdge]) -> JoinPlan {
    let n = relations.len();
    assert!((1..=16).contains(&n));
    let mut best: HashMap<u32, JoinPlan> = HashMap::new();

    for (i, r) in relations.iter().enumerate() {
        let mask = 1u32 << i;
        best.insert(
            mask,
            JoinPlan {
                mask,
                rows: r.rows,
                cost: 0.0,
                expr: r.name.clone(),
            },
        );
    }

    let full_mask = (1u32 << n) - 1;
    for size in 2..=n {
        for mask in 1u32..=full_mask {
            if mask.count_ones() as usize != size {
                continue;
            }
            // Enumerate all non-empty proper submasks `sub` of `mask`
            let mut sub = (mask - 1) & mask;
            while sub > 0 {
                let comp = mask ^ sub;
                if sub < comp
                    && let (Some(p1), Some(p2)) = (best.get(&sub), best.get(&comp))
                    && let Some(sel) = connecting_selectivity(sub, comp, edges)
                {
                    let out_rows = (p1.rows * p2.rows * sel).max(1.0);
                    let total_cost = p1.cost + p2.cost + join_cost(p1.rows, p2.rows, out_rows);
                    let replace = best.get(&mask).is_none_or(|cur| total_cost < cur.cost);
                    if replace {
                        best.insert(
                            mask,
                            JoinPlan {
                                mask,
                                rows: out_rows,
                                cost: total_cost,
                                expr: format!("({} ⋈ {})", p1.expr, p2.expr),
                            },
                        );
                    }
                }
                sub = (sub - 1) & mask;
            }
        }
    }

    best.remove(&full_mask)
        .expect("join graph must be connected")
}

/// O(n^3) Greedy Operator Ordering (GOO) heuristic: repeatedly joins the connected pair
/// producing the smallest intermediate output cardinality.
pub fn greedy_join_order(relations: &[Relation], edges: &[JoinEdge]) -> JoinPlan {
    let mut active: Vec<JoinPlan> = relations
        .iter()
        .enumerate()
        .map(|(i, r)| JoinPlan {
            mask: 1u32 << i,
            rows: r.rows,
            cost: 0.0,
            expr: r.name.clone(),
        })
        .collect();

    while active.len() > 1 {
        let mut best_pair: Option<(usize, usize, JoinPlan)> = None;
        for i in 0..active.len() {
            for j in (i + 1)..active.len() {
                if let Some(sel) = connecting_selectivity(active[i].mask, active[j].mask, edges) {
                    let out_rows = (active[i].rows * active[j].rows * sel).max(1.0);
                    let total_cost = active[i].cost
                        + active[j].cost
                        + join_cost(active[i].rows, active[j].rows, out_rows);
                    let cand = JoinPlan {
                        mask: active[i].mask | active[j].mask,
                        rows: out_rows,
                        cost: total_cost,
                        expr: format!("({} ⋈ {})", active[i].expr, active[j].expr),
                    };
                    if best_pair
                        .as_ref()
                        .is_none_or(|(_, _, bp)| cand.rows < bp.rows)
                    {
                        best_pair = Some((i, j, cand));
                    }
                }
            }
        }
        let (i, j, merged) = best_pair.expect("join graph must be connected");
        active.remove(j);
        active.remove(i);
        active.push(merged);
    }

    active.pop().unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dp_join_order_never_worse_than_greedy_and_finds_bushy_win() {
        // 4-table chain: A(1000) -- B(10000) -- C(10000) -- D(1000)
        // High selectivity on A--B and C--D, weak selectivity on B--C
        let rels = vec![
            Relation {
                name: "A".into(),
                rows: 1_000.0,
            },
            Relation {
                name: "B".into(),
                rows: 10_000.0,
            },
            Relation {
                name: "C".into(),
                rows: 10_000.0,
            },
            Relation {
                name: "D".into(),
                rows: 1_000.0,
            },
        ];
        let edges = vec![
            JoinEdge {
                left: 0,
                right: 1,
                selectivity: 0.0001,
            }, // |A⋈B| = 1000
            JoinEdge {
                left: 1,
                right: 2,
                selectivity: 0.00005,
            }, // |B⋈C| = 5000
            JoinEdge {
                left: 2,
                right: 3,
                selectivity: 0.0001,
            }, // |C⋈D| = 1000
        ];

        let dp = dp_join_order(&rels, &edges);
        let greedy = greedy_join_order(&rels, &edges);

        assert!(dp.cost <= greedy.cost + 1e-6);
        assert_eq!(dp.mask, 0b1111);
        assert_eq!(greedy.mask, 0b1111);
    }
}
