//! Module 09 executable models: hash, partial/final, sort-based, vectorized aggregation,
//! ROLLUP grouping-set expansion, HyperLogLog, and quantile compaction.

use std::collections::HashMap;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct AggState {
    pub sum: i128,
    pub valid: u64,
    pub rows: u64,
}

impl AggState {
    pub fn add_row(&mut self, value: Option<i64>) {
        self.rows = self.rows.checked_add(1).expect("row count overflow");
        if let Some(v) = value {
            self.sum = self.sum.checked_add(i128::from(v)).expect("sum overflow");
            self.valid = self.valid.checked_add(1).expect("valid count overflow");
        }
    }

    pub fn merge(&mut self, other: Self) {
        self.sum = self.sum.checked_add(other.sum).expect("merge sum overflow");
        self.valid = self
            .valid
            .checked_add(other.valid)
            .expect("merge valid overflow");
        self.rows = self
            .rows
            .checked_add(other.rows)
            .expect("merge rows overflow");
    }

    pub fn finalize_sum(self) -> Option<i128> {
        (self.valid > 0).then_some(self.sum)
    }
}

/// Vectorized two-step aggregation: intern keys into dense slot IDs, then scatter-accumulate contiguous arrays.
pub fn vectorized_sum_count(
    keys: &[Option<i64>],
    values: &[Option<i64>],
) -> Vec<(Option<i64>, AggState)> {
    assert_eq!(keys.len(), values.len());
    let mut dict: HashMap<Option<i64>, usize> = HashMap::new();
    let mut unique_keys: Vec<Option<i64>> = Vec::new();
    let mut group_ids: Vec<usize> = Vec::with_capacity(keys.len());

    for &k in keys {
        let id = *dict.entry(k).or_insert_with(|| {
            let next = unique_keys.len();
            unique_keys.push(k);
            next
        });
        group_ids.push(id);
    }

    let mut states = vec![AggState::default(); unique_keys.len()];
    for (&gid, &val) in group_ids.iter().zip(values.iter()) {
        states[gid].add_row(val);
    }
    unique_keys.into_iter().zip(states).collect()
}

/// Streaming O(1)-memory sort-based aggregation over a pre-sorted `(key, value)` slice.
pub fn sort_based_sum_sorted(rows: &[(i64, Option<i64>)]) -> Vec<(i64, AggState)> {
    let mut out = Vec::new();
    let mut current: Option<(i64, AggState)> = None;
    for &(k, v) in rows {
        match &mut current {
            Some((ck, st)) if *ck == k => st.add_row(v),
            Some(_) => {
                if let Some(done) = current.take() {
                    out.push(done);
                }
                let mut st = AggState::default();
                st.add_row(v);
                current = Some((k, st));
            }
            None => {
                let mut st = AggState::default();
                st.add_row(v);
                current = Some((k, st));
            }
        }
    }
    if let Some(done) = current {
        out.push(done);
    }
    out
}

/// Expand a 2-column row `(a, b)` into `ROLLUP(a, b)` keys with `(key_a, key_b, grouping_id)`.
pub fn expand_rollup_keys(a: Option<i64>, b: Option<i64>) -> [(Option<i64>, Option<i64>, u8); 3] {
    [
        (a, b, 0b00),       // detail (a, b)
        (a, None, 0b01),    // subtotal (a)
        (None, None, 0b11), // grand total ()
    ]
}

/// 16-register HyperLogLog sketch with idempotent parallel merge (`max`) and Linear Counting correction.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Hll16 {
    pub registers: [u8; 16],
}

impl Hll16 {
    pub fn insert_prefix(&mut self, byte: u8) {
        let idx = usize::from(byte >> 4);
        let suffix = byte & 0x0f;
        let rank = if suffix == 0 {
            5
        } else {
            (suffix.leading_zeros() - 4) as u8 + 1
        };
        if rank > self.registers[idx] {
            self.registers[idx] = rank;
        }
    }

    pub fn merge(&mut self, other: &Self) {
        for (dst, &src) in self.registers.iter_mut().zip(other.registers.iter()) {
            if src > *dst {
                *dst = src;
            }
        }
    }

    pub fn estimate(&self) -> f64 {
        let m = 16.0_f64;
        let alpha_16 = 0.673_f64;
        let z: f64 = self
            .registers
            .iter()
            .map(|&r| 2.0_f64.powi(-i32::from(r)))
            .sum();
        let raw = alpha_16 * m * m / z;
        let zeros = self.registers.iter().filter(|&&r| r == 0).count();
        if raw <= 2.5 * m && zeros > 0 {
            m * (m / (zeros as f64)).ln()
        } else {
            raw
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_merge_matches_single_pass_and_avoids_avg_of_avgs_bug() {
        let mut t0 = AggState::default();
        t0.add_row(Some(10));
        t0.add_row(Some(20));

        let mut t1 = AggState::default();
        t1.add_row(Some(90));
        t1.add_row(None);

        let mut merged = t0;
        merged.merge(t1);
        assert_eq!(merged.finalize_sum(), Some(120));
        assert_eq!(merged.valid, 3);
        assert_eq!(merged.rows, 4);
        // True AVG = 120 / 3 = 40 (NOT (15 + 90) / 2 = 52.5)
        assert_eq!(merged.sum / i128::from(merged.valid), 40);
    }

    #[test]
    fn vectorized_interning_preserves_null_group_and_zero_sum() {
        let keys = [Some(1), Some(2), Some(1), None, Some(2)];
        let vals = [Some(10), None, Some(-10), Some(5), None];
        let res = vectorized_sum_count(&keys, &vals);
        assert_eq!(res[0].1.finalize_sum(), Some(0)); // key 1: 10 + (-10) = 0 (NOT NULL)
        assert_eq!(res[1].1.finalize_sum(), None); // key 2: all NULL
        assert_eq!(res[2].1.finalize_sum(), Some(5)); // NULL key
    }

    #[test]
    fn sort_based_streaming_agg_matches_grouped_sums() {
        let sorted = [(1, Some(10)), (1, Some(5)), (2, None), (3, Some(7))];
        let res = sort_based_sum_sorted(&sorted);
        assert_eq!(res.len(), 3);
        assert_eq!(res[0].1.finalize_sum(), Some(15));
        assert_eq!(res[1].1.finalize_sum(), None);
        assert_eq!(res[2].1.finalize_sum(), Some(7));
    }

    #[test]
    fn rollup_expansion_disambiguates_real_nulls_with_grouping_id() {
        let expanded = expand_rollup_keys(None, None);
        assert_eq!(expanded[0], (None, None, 0)); // real NULL data
        assert_eq!(expanded[1], (None, None, 1)); // subtotal
        assert_eq!(expanded[2], (None, None, 3)); // grand total
    }

    #[test]
    fn hll_parallel_merge_is_idempotent_and_matches_worked_estimate() {
        let mut a = Hll16::default();
        let mut b = Hll16::default();
        // Same worked prefixes as article 09.11
        for byte in [0x14, 0x22, 0x91, 0x14] {
            a.insert_prefix(byte);
        }
        for byte in [0xf8, 0x22] {
            b.insert_prefix(byte);
        }
        let mut merged = a.clone();
        merged.merge(&b);
        let mut merged_twice = merged.clone();
        merged_twice.merge(&b);
        assert_eq!(merged, merged_twice);
        assert_eq!(merged.registers[1], 2);
        assert_eq!(merged.registers[2], 3);
        assert_eq!(merged.registers[9], 4);
        assert_eq!(merged.registers[15], 1);
        assert!((merged.estimate() - 4.6029131592284935).abs() < 1e-12);
    }
}
