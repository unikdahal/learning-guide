//! Module 16: Distributed joins, aggregation, distinct counting, and global sort primitives.
//!
//! Zero-dependency Rust 2024 implementations of:
//! - Broadcast hash join & co-located bucket compatibility
//! - Key-salted skew join (splitting hot fact keys and replicating dimension keys)
//! - Two-phase (partial + final) distributed aggregation
//! - Multi-column exact distinct expansion
//! - Quantile range-splitter computation for distributed global sort

use std::collections::{HashMap, HashSet};

/// Checks whether two bucketed tables with `left_buckets` and `right_buckets`
/// can join with zero shuffle (exact match or integer multiple for coalescing).
pub fn bucket_join_compatible(left_buckets: usize, right_buckets: usize) -> bool {
    if left_buckets == 0 || right_buckets == 0 {
        return false;
    }
    let hi = left_buckets.max(right_buckets);
    let lo = left_buckets.min(right_buckets);
    hi.is_multiple_of(lo)
}

/// Simulates key salting for a skewed inner join:
/// - Each fact row `(key, payload)` receives deterministic salt `idx % salt_factor`.
/// - Each dimension row `(key, attr)` is replicated across all `0..salt_factor` salts.
///
/// Returns joined `(key, payload, attr)` tuples matching the exact unsalted join.
pub fn salted_skew_join(
    fact: &[(u64, i64)],
    dim: &[(u64, i64)],
    salt_factor: usize,
) -> Vec<(u64, i64, i64)> {
    assert!(salt_factor > 0, "salt_factor must be positive");
    let mut dim_map: HashMap<(u64, usize), Vec<i64>> = HashMap::new();
    for &(k, attr) in dim {
        for s in 0..salt_factor {
            dim_map.entry((k, s)).or_default().push(attr);
        }
    }
    let mut out = Vec::new();
    for (idx, &(k, payload)) in fact.iter().enumerate() {
        let salt = idx % salt_factor;
        if let Some(attrs) = dim_map.get(&(k, salt)) {
            for &attr in attrs {
                out.push((k, payload, attr));
            }
        }
    }
    out
}

/// Two-phase distributed SUM aggregation across `num_partitions` simulated mappers.
/// Phase 1 computes per-mapper partial sums; Phase 2 merges partial sums globally.
pub fn two_phase_distributed_sum(partitions: &[Vec<(u64, i64)>]) -> (usize, HashMap<u64, i64>) {
    let mut shuffled_partials: Vec<(u64, i64)> = Vec::new();
    for part in partitions {
        let mut local: HashMap<u64, i64> = HashMap::new();
        for &(k, v) in part {
            *local.entry(k).or_insert(0) += v;
        }
        shuffled_partials.extend(local);
    }
    let shuffled_count = shuffled_partials.len();
    let mut final_map: HashMap<u64, i64> = HashMap::new();
    for (k, v) in shuffled_partials {
        *final_map.entry(k).or_insert(0) += v;
    }
    (shuffled_count, final_map)
}

/// Computes exact `COUNT(DISTINCT col_a)` and `COUNT(DISTINCT col_b)` per group
/// using the Spark/Trino `Expand` operator strategy (tagging each expanded row
/// with its distinct-column group ID).
pub fn multi_distinct_expand(
    rows: &[(u64, u64, u64)], // (group_key, col_a, col_b)
) -> HashMap<u64, (usize, usize)> {
    // Expand: (group_key, gid, val)
    let mut dedup: HashSet<(u64, u8, u64)> = HashSet::new();
    for &(g, a, b) in rows {
        dedup.insert((g, 0, a));
        dedup.insert((g, 1, b));
    }
    let mut counts: HashMap<u64, (usize, usize)> = HashMap::new();
    for (g, gid, _) in dedup {
        let entry = counts.entry(g).or_insert((0, 0));
        if gid == 0 {
            entry.0 += 1;
        } else {
            entry.1 += 1;
        }
    }
    counts
}

/// Computes `num_partitions - 1` sorted quantile split boundaries from a sample
/// for globally ordered distributed range-partitioned sort.
pub fn compute_range_splitters(sample: &[i64], num_partitions: usize) -> Vec<i64> {
    assert!(num_partitions > 0);
    if num_partitions == 1 || sample.is_empty() {
        return Vec::new();
    }
    let mut sorted = sample.to_vec();
    sorted.sort_unstable();
    let mut splitters = Vec::with_capacity(num_partitions - 1);
    for i in 1..num_partitions {
        let idx = (i * sorted.len()) / num_partitions;
        splitters.push(sorted[idx.min(sorted.len() - 1)]);
    }
    splitters
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bucket_compatibility_checks_exact_and_multiples() {
        assert!(bucket_join_compatible(64, 64));
        assert!(bucket_join_compatible(64, 32));
        assert!(!bucket_join_compatible(64, 48));
    }

    #[test]
    fn salted_join_matches_unsalted_semantics() {
        let fact = vec![(1, 10), (1, 20), (1, 30), (2, 40)];
        let dim = vec![(1, 100), (2, 200)];
        let mut res = salted_skew_join(&fact, &dim, 4);
        res.sort_unstable();
        assert_eq!(
            res,
            vec![(1, 10, 100), (1, 20, 100), (1, 30, 100), (2, 40, 200)]
        );
    }

    #[test]
    fn two_phase_agg_reduces_shuffled_rows() {
        let parts = vec![
            vec![(1, 5), (1, 10), (2, 3), (1, 2)],
            vec![(1, 7), (2, 4), (2, 8)],
        ];
        let (shuffled, totals) = two_phase_distributed_sum(&parts);
        assert_eq!(shuffled, 4); // 2 keys × 2 mappers instead of 7 raw rows
        assert_eq!(totals[&1], 24);
        assert_eq!(totals[&2], 15);
    }

    #[test]
    fn multi_distinct_expand_counts_independently() {
        let rows = vec![(1, 10, 100), (1, 10, 200), (1, 20, 100), (2, 5, 50)];
        let counts = multi_distinct_expand(&rows);
        assert_eq!(counts[&1], (2, 2));
        assert_eq!(counts[&2], (1, 1));
    }

    #[test]
    fn range_splitters_divide_sample_evenly() {
        let sample: Vec<i64> = (0..100).collect();
        let splitters = compute_range_splitters(&sample, 4);
        assert_eq!(splitters, vec![25, 50, 75]);
    }
}
