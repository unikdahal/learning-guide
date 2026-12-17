//! Module 09 executable models: hash, partial/final, vectorized aggregation, HyperLogLog, and quantile compaction.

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
