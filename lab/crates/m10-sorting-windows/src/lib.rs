//! Module 10 executable models: normalized keys, loser-tree K-way merge, Top-K heaps,
//! segment trees for window aggregates, and ranking functions.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// Encode a signed `i64` into 8 big-endian bytes whose unsigned `memcmp` matches `ASC` or `DESC` order.
pub fn encode_i64_sortable(value: i64, desc: bool) -> [u8; 8] {
    let flipped = (value as u64) ^ (1_u64 << 63);
    let ordered = if desc { !flipped } else { flipped };
    ordered.to_be_bytes()
}

/// K-way merge of pre-sorted ascending `i64` runs using a Tournament Tree of Losers.
pub fn loser_tree_merge(runs: &[Vec<i64>]) -> Vec<i64> {
    if runs.is_empty() {
        return Vec::new();
    }
    let k = runs.len().next_power_of_two();
    let mut pos = vec![0_usize; k];
    let mut tree = vec![usize::MAX; k];

    let key_of = |run_idx: usize, pos: &[usize]| -> Option<(i64, usize)> {
        if run_idx < runs.len() && pos[run_idx] < runs[run_idx].len() {
            Some((runs[run_idx][pos[run_idx]], run_idx))
        } else {
            None
        }
    };

    let is_better = |a: Option<(i64, usize)>, b: Option<(i64, usize)>| -> bool {
        match (a, b) {
            (Some(x), Some(y)) => x < y,
            (Some(_), None) => true,
            (None, _) => false,
        }
    };

    let adjust = |mut winner: usize, tree: &mut [usize], pos: &[usize]| {
        let mut p = (k + winner) / 2;
        while p > 0 {
            if tree[p] == usize::MAX {
                tree[p] = winner;
                return;
            }
            if is_better(key_of(tree[p], pos), key_of(winner, pos)) {
                std::mem::swap(&mut winner, &mut tree[p]);
            }
            p /= 2;
        }
        tree[0] = winner;
    };

    for r in 0..k {
        adjust(r, &mut tree, &pos);
    }

    let total: usize = runs.iter().map(Vec::len).sum();
    let mut out = Vec::with_capacity(total);
    while let Some((val, _)) = key_of(tree[0], &pos) {
        let w = tree[0];
        out.push(val);
        pos[w] += 1;
        adjust(w, &mut tree, &pos);
    }
    out
}

/// Bounded Top-K largest values using a min-heap of capacity `k`.
pub fn top_k_largest(values: &[i64], k: usize) -> Vec<i64> {
    if k == 0 {
        return Vec::new();
    }
    let mut heap: BinaryHeap<Reverse<i64>> = BinaryHeap::with_capacity(k + 1);
    for &v in values {
        if heap.len() < k {
            heap.push(Reverse(v));
        } else if let Some(&Reverse(min_top)) = heap.peek()
            && v > min_top
        {
            heap.pop();
            heap.push(Reverse(v));
        }
    }
    let mut out: Vec<i64> = heap.into_iter().map(|Reverse(v)| v).collect();
    out.sort_by(|a, b| b.cmp(a));
    out
}

/// Bottom-up Segment Tree supporting O(N) build and O(log N) range-MAX window frame queries.
pub struct SegmentTreeMax {
    n: usize,
    tree: Vec<Option<i64>>,
}

impl SegmentTreeMax {
    pub fn build(values: &[Option<i64>]) -> Self {
        let n = values.len();
        let mut tree = vec![None; 2 * n];
        tree[n..2 * n].copy_from_slice(values);
        for i in (1..n).rev() {
            tree[i] = Self::combine(tree[2 * i], tree[2 * i + 1]);
        }
        Self { n, tree }
    }

    fn combine(a: Option<i64>, b: Option<i64>) -> Option<i64> {
        match (a, b) {
            (Some(x), Some(y)) => Some(x.max(y)),
            (Some(x), None) | (None, Some(x)) => Some(x),
            (None, None) => None,
        }
    }

    /// Query maximum over half-open range `[l, r)`.
    pub fn query(&self, mut l: usize, mut r: usize) -> Option<i64> {
        if l >= r || self.n == 0 {
            return None;
        }
        l += self.n;
        r += self.n;
        let mut acc = None;
        while l < r {
            if l & 1 == 1 {
                acc = Self::combine(acc, self.tree[l]);
                l += 1;
            }
            if r & 1 == 1 {
                r -= 1;
                acc = Self::combine(acc, self.tree[r]);
            }
            l >>= 1;
            r >>= 1;
        }
        acc
    }
}

/// Compute `(row_number, rank, dense_rank)` in a single O(N) pass over a sorted partition.
pub fn compute_rankings(sorted_scores: &[i64]) -> Vec<(usize, usize, usize)> {
    let mut out: Vec<(usize, usize, usize)> = Vec::with_capacity(sorted_scores.len());
    let mut dense = 0_usize;
    for (i, &score) in sorted_scores.iter().enumerate() {
        let rn = i + 1;
        let rank = if i > 0 && sorted_scores[i - 1] == score {
            out[i - 1].1
        } else {
            dense += 1;
            rn
        };
        out.push((rn, rank, dense));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalized_i64_preserves_signed_order_under_unsigned_memcmp() {
        let vals = [i64::MIN, -100, -1, 0, 1, 100, i64::MAX];
        let asc: Vec<[u8; 8]> = vals
            .iter()
            .map(|&v| encode_i64_sortable(v, false))
            .collect();
        for w in asc.windows(2) {
            assert!(w[0] < w[1]);
        }
        let desc: Vec<[u8; 8]> = vals.iter().map(|&v| encode_i64_sortable(v, true)).collect();
        for w in desc.windows(2) {
            assert!(w[0] > w[1]);
        }
    }

    #[test]
    fn loser_tree_merges_k_sorted_runs_globally() {
        let runs = vec![vec![1, 5, 9], vec![2, 3, 10], vec![0, 5, 8], vec![]];
        assert_eq!(loser_tree_merge(&runs), vec![0, 1, 2, 3, 5, 5, 8, 9, 10]);
    }

    #[test]
    fn top_k_heap_returns_k_largest_descending() {
        assert_eq!(top_k_largest(&[5, 1, 9, 3, 7, 9, 2], 3), vec![9, 9, 7]);
    }

    #[test]
    fn segment_tree_matches_sliding_window_max() {
        let vals = [Some(10), None, Some(40), Some(20), Some(35)];
        let st = SegmentTreeMax::build(&vals);
        assert_eq!(st.query(0, 2), Some(10));
        assert_eq!(st.query(1, 2), None);
        assert_eq!(st.query(0, 5), Some(40));
        assert_eq!(st.query(3, 5), Some(35));
    }

    #[test]
    fn ranking_functions_handle_ties_with_and_without_gaps() {
        let r = compute_rankings(&[100, 90, 90, 80]);
        assert_eq!(r, vec![(1, 1, 1), (2, 2, 2), (3, 2, 2), (4, 4, 3)]);
    }
}
