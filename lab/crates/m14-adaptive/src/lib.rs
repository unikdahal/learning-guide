//! Module 14: Adaptive and runtime query optimization primitives.
//!
//! Zero-dependency Rust 2024 implementations of:
//! - Post-shuffle partition coalescing (Spark AQE style)
//! - Runtime skew detection and partition splitting
//! - Runtime min/max and Bloom filters for probe-side pushdown
//! - Adaptive partial-aggregation bypass decisions

/// Coalesces adjacent shuffle partitions until each coalesced group reaches
/// `target_bytes` (or exceeds it on the first partition if a single partition
/// is already larger than `target_bytes`).
pub fn coalesce_shuffle_partitions(partition_bytes: &[u64], target_bytes: u64) -> Vec<Vec<usize>> {
    assert!(target_bytes > 0, "target_bytes must be positive");
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut current: Vec<usize> = Vec::new();
    let mut acc: u64 = 0;

    for (idx, &bytes) in partition_bytes.iter().enumerate() {
        if bytes == 0 {
            continue;
        }
        if !current.is_empty() && acc.saturating_add(bytes) > target_bytes {
            groups.push(std::mem::take(&mut current));
            acc = 0;
        }
        current.push(idx);
        acc = acc.saturating_add(bytes);
    }
    if !current.is_empty() {
        groups.push(current);
    }
    groups
}

/// Result of inspecting a single shuffle partition for skew.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkewSplitPlan {
    pub partition_id: usize,
    pub total_bytes: u64,
    pub split_count: usize,
}

/// Detects skewed partitions whose size exceeds both `median * skew_factor`
/// and `min_skew_bytes`, returning the number of sub-splits for each skewed
/// partition targeting `target_split_bytes`.
pub fn detect_and_split_skew(
    partition_bytes: &[u64],
    skew_factor: f64,
    min_skew_bytes: u64,
    target_split_bytes: u64,
) -> Vec<SkewSplitPlan> {
    if partition_bytes.is_empty() || target_split_bytes == 0 {
        return Vec::new();
    }
    let mut sorted = partition_bytes.to_vec();
    sorted.sort_unstable();
    let median = sorted[sorted.len() / 2];
    let threshold = ((median as f64) * skew_factor).ceil() as u64;
    let effective_threshold = threshold.max(min_skew_bytes);

    partition_bytes
        .iter()
        .enumerate()
        .filter_map(|(pid, &bytes)| {
            if bytes > effective_threshold {
                let splits = bytes.div_ceil(target_split_bytes).max(2) as usize;
                Some(SkewSplitPlan {
                    partition_id: pid,
                    total_bytes: bytes,
                    split_count: splits,
                })
            } else {
                None
            }
        })
        .collect()
}

/// Compact runtime min/max filter built on the join build side and pushed to
/// probe-side row-group pruning and scan filters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuntimeMinMaxFilter {
    min: i64,
    max: i64,
    count: u64,
}

impl Default for RuntimeMinMaxFilter {
    fn default() -> Self {
        Self::new()
    }
}

impl RuntimeMinMaxFilter {
    pub fn new() -> Self {
        Self {
            min: i64::MAX,
            max: i64::MIN,
            count: 0,
        }
    }

    pub fn insert(&mut self, value: i64) {
        if value < self.min {
            self.min = value;
        }
        if value > self.max {
            self.max = value;
        }
        self.count += 1;
    }

    pub fn may_contain(&self, value: i64) -> bool {
        self.count > 0 && value >= self.min && value <= self.max
    }

    /// Returns `true` if a Parquet row group with `[rg_min, rg_max]` overlaps
    /// the build-side key range.
    pub fn overlaps_row_group(&self, rg_min: i64, rg_max: i64) -> bool {
        self.count > 0 && rg_max >= self.min && rg_min <= self.max
    }
}

/// Blocked-style lightweight runtime Bloom filter using SplitMix64 double hashing.
#[derive(Debug, Clone)]
pub struct RuntimeBloomFilter {
    bits: Vec<u64>,
    num_bits: usize,
    k: u32,
}

impl RuntimeBloomFilter {
    pub fn new(num_bits: usize, k: u32) -> Self {
        let bits_rounded = num_bits.max(64).next_power_of_two();
        Self {
            bits: vec![0u64; bits_rounded / 64],
            num_bits: bits_rounded,
            k: k.max(1),
        }
    }

    fn splitmix64(mut x: u64) -> u64 {
        x = x.wrapping_add(0x9e3779b97f4a7c15);
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        x ^ (x >> 31)
    }

    pub fn insert(&mut self, key: u64) {
        let h1 = Self::splitmix64(key);
        let h2 = Self::splitmix64(h1 ^ 0x517cc1b727220a95) | 1;
        let mask = self.num_bits - 1;
        for i in 0..self.k {
            let bit_idx = (h1.wrapping_add((i as u64).wrapping_mul(h2)) as usize) & mask;
            self.bits[bit_idx >> 6] |= 1u64 << (bit_idx & 63);
        }
    }

    pub fn might_contain(&self, key: u64) -> bool {
        let h1 = Self::splitmix64(key);
        let h2 = Self::splitmix64(h1 ^ 0x517cc1b727220a95) | 1;
        let mask = self.num_bits - 1;
        for i in 0..self.k {
            let bit_idx = (h1.wrapping_add((i as u64).wrapping_mul(h2)) as usize) & mask;
            if (self.bits[bit_idx >> 6] & (1u64 << (bit_idx & 63))) == 0 {
                return false;
            }
        }
        true
    }
}

/// Adaptive partial-aggregation mode decision based on observed reduction ratio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartialAggDecision {
    KeepAggregating,
    BypassToStreaming,
}

/// Decides whether a partial (map-side) hash aggregator should continue
/// aggregating or switch to streaming pass-through when distinct groups
/// approach input rows (`distinct_groups / input_rows > abandon_ratio`).
pub fn decide_partial_agg(
    input_rows: u64,
    distinct_groups: u64,
    min_probe_rows: u64,
    abandon_ratio: f64,
) -> PartialAggDecision {
    if input_rows < min_probe_rows || input_rows == 0 {
        return PartialAggDecision::KeepAggregating;
    }
    let ratio = (distinct_groups as f64) / (input_rows as f64);
    if ratio > abandon_ratio {
        PartialAggDecision::BypassToStreaming
    } else {
        PartialAggDecision::KeepAggregating
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coalesces_tiny_partitions_and_skips_empty() {
        let parts = [0, 10, 20, 25, 40, 0, 15, 60];
        let groups = coalesce_shuffle_partitions(&parts, 64);
        assert_eq!(groups, vec![vec![1, 2, 3], vec![4, 6], vec![7]]);
    }

    #[test]
    fn detects_and_splits_skewed_partition() {
        let parts = [10, 12, 11, 9, 10, 12, 480];
        let plans = detect_and_split_skew(&parts, 5.0, 64, 64);
        assert_eq!(plans.len(), 1);
        assert_eq!(plans[0].partition_id, 6);
        assert_eq!(plans[0].split_count, 8);
    }

    #[test]
    fn runtime_minmax_prunes_disjoint_row_groups() {
        let mut f = RuntimeMinMaxFilter::new();
        for k in [100, 150, 200] {
            f.insert(k);
        }
        assert!(f.may_contain(150));
        assert!(!f.may_contain(99));
        assert!(!f.overlaps_row_group(1, 99));
        assert!(f.overlaps_row_group(180, 300));
    }

    #[test]
    fn runtime_bloom_has_zero_false_negatives() {
        let mut bf = RuntimeBloomFilter::new(4096, 4);
        for k in 0..200u64 {
            bf.insert(k * 7);
        }
        for k in 0..200u64 {
            assert!(bf.might_contain(k * 7));
        }
    }

    #[test]
    fn adaptive_agg_bypasses_high_cardinality() {
        assert_eq!(
            decide_partial_agg(100_000, 92_000, 65_536, 0.75),
            PartialAggDecision::BypassToStreaming
        );
        assert_eq!(
            decide_partial_agg(100_000, 5_000, 65_536, 0.75),
            PartialAggDecision::KeepAggregating
        );
    }
}
