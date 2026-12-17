//! Module 20: Capstone mini vectorized columnar query engine (zero external dependencies).

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

/// Minimal columnar batch storing named i64 columns of equal length.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Batch {
    pub columns: Vec<(String, Vec<i64>)>,
}

impl Batch {
    pub fn num_rows(&self) -> usize {
        self.columns.first().map(|(_, v)| v.len()).unwrap_or(0)
    }

    pub fn col(&self, name: &str) -> &[i64] {
        self.columns
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_slice())
            .expect("column not found")
    }
}

/// Filter rows where `col_name > threshold`.
pub fn filter_gt(batch: &Batch, col_name: &str, threshold: i64) -> Batch {
    let pred = batch.col(col_name);
    let keep: Vec<usize> = pred
        .iter()
        .enumerate()
        .filter_map(|(i, &v)| (v > threshold).then_some(i))
        .collect();
    let columns = batch
        .columns
        .iter()
        .map(|(name, vals)| (name.clone(), keep.iter().map(|&i| vals[i]).collect()))
        .collect();
    Batch { columns }
}

/// Projection pruning: keep only requested columns.
pub fn project(batch: &Batch, keep_cols: &[&str]) -> Batch {
    let columns = keep_cols
        .iter()
        .map(|&name| (name.to_string(), batch.col(name).to_vec()))
        .collect();
    Batch { columns }
}

/// Hash aggregation: GROUP BY `key_col`, computing SUM(`val_col`) and COUNT(*).
pub fn hash_agg_sum_count(
    batch: &Batch,
    key_col: &str,
    val_col: &str,
) -> HashMap<i64, (i64, usize)> {
    let keys = batch.col(key_col);
    let vals = batch.col(val_col);
    let mut map: HashMap<i64, (i64, usize)> = HashMap::new();
    for (&k, &v) in keys.iter().zip(vals.iter()) {
        let entry = map.entry(k).or_insert((0, 0));
        entry.0 += v;
        entry.1 += 1;
    }
    map
}

/// Inner hash join on `left_key == right_key`, returning matched `(left_idx, right_idx)` pairs.
pub fn hash_join_inner(
    left: &Batch,
    left_key: &str,
    right: &Batch,
    right_key: &str,
) -> Vec<(usize, usize)> {
    let mut build: HashMap<i64, Vec<usize>> = HashMap::new();
    for (i, &k) in left.col(left_key).iter().enumerate() {
        build.entry(k).or_default().push(i);
    }
    let mut out = Vec::new();
    for (j, &k) in right.col(right_key).iter().enumerate() {
        if let Some(matches) = build.get(&k) {
            for &i in matches {
                out.push((i, j));
            }
        }
    }
    out
}

/// Bounded Top-K by descending score using an O(K) min-heap.
pub fn top_k_desc(items: &[(i64, i64)], k: usize) -> Vec<(i64, i64)> {
    if k == 0 {
        return Vec::new();
    }
    let mut heap: BinaryHeap<Reverse<(i64, i64)>> = BinaryHeap::with_capacity(k + 1);
    for &(key, score) in items {
        heap.push(Reverse((score, key)));
        if heap.len() > k {
            heap.pop();
        }
    }
    let mut res: Vec<(i64, i64)> = heap.into_iter().map(|Reverse((s, id))| (id, s)).collect();
    res.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capstone_end_to_end_filter_join_agg_topk() {
        let orders = Batch {
            columns: vec![
                ("cust_id".into(), vec![1, 2, 1, 3, 2, 1]),
                ("amount".into(), vec![50, 200, 150, 40, 300, 120]),
            ],
        };
        let customers = Batch {
            columns: vec![
                ("id".into(), vec![1, 2, 3]),
                ("tier".into(), vec![10, 20, 10]),
            ],
        };

        let filtered = filter_gt(&orders, "amount", 100);
        assert_eq!(filtered.num_rows(), 4);

        let joined_pairs = hash_join_inner(&customers, "id", &filtered, "cust_id");
        assert_eq!(joined_pairs.len(), 4);

        let proj = project(&filtered, &["cust_id", "amount"]);
        let agg = hash_agg_sum_count(&proj, "cust_id", "amount");
        assert_eq!(agg[&1], (270, 2));
        assert_eq!(agg[&2], (500, 2));

        let ranked: Vec<(i64, i64)> = agg.iter().map(|(&k, &(s, _))| (k, s)).collect();
        let top1 = top_k_desc(&ranked, 1);
        assert_eq!(top1, vec![(2, 500)]);
    }
}
