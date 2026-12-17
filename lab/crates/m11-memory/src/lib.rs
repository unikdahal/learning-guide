//! Module 11 executable models: FairSpillPool, RAII MemoryReservation, and a memory-limited spilling hash join.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Debug, Default)]
struct PoolState {
    limit: usize,
    used: usize,
    spillable_consumers: usize,
}

/// Fair-spill memory pool modeled after Apache DataFusion's `FairSpillPool`.
#[derive(Debug, Clone)]
pub struct FairSpillPool {
    inner: Arc<Mutex<PoolState>>,
}

impl FairSpillPool {
    pub fn new(limit: usize) -> Self {
        Self {
            inner: Arc::new(Mutex::new(PoolState {
                limit,
                used: 0,
                spillable_consumers: 0,
            })),
        }
    }

    pub fn used(&self) -> usize {
        self.inner.lock().unwrap().used
    }

    pub fn register_spillable(&self) -> MemoryReservation {
        let mut st = self.inner.lock().unwrap();
        st.spillable_consumers += 1;
        MemoryReservation {
            pool: self.clone(),
            size: 0,
            spillable: true,
        }
    }
}

/// RAII reservation handle that automatically releases reserved bytes on `Drop`.
#[derive(Debug)]
pub struct MemoryReservation {
    pool: FairSpillPool,
    size: usize,
    spillable: bool,
}

impl MemoryReservation {
    pub fn size(&self) -> usize {
        self.size
    }

    /// Reserve `additional` bytes before allocating, enforcing equal fair share across active spillable consumers.
    pub fn try_grow(&mut self, additional: usize) -> Result<(), &'static str> {
        let mut st = self.pool.inner.lock().unwrap();
        let cap = if self.spillable && st.spillable_consumers > 0 {
            st.limit / st.spillable_consumers
        } else {
            st.limit
        };
        if self.size.saturating_add(additional) > cap
            || st.used.saturating_add(additional) > st.limit
        {
            return Err("memory pool fair-share limit exceeded; spill required");
        }
        st.used += additional;
        self.size += additional;
        Ok(())
    }

    pub fn shrink(&mut self, bytes: usize) {
        let actual = bytes.min(self.size);
        let mut st = self.pool.inner.lock().unwrap();
        st.used -= actual;
        self.size -= actual;
    }
}

impl Drop for MemoryReservation {
    fn drop(&mut self) {
        let mut st = self.pool.inner.lock().unwrap();
        st.used -= self.size;
        if self.spillable {
            st.spillable_consumers = st.spillable_consumers.saturating_sub(1);
        }
    }
}

/// Statistics returned by `spilling_hash_join`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpillJoinStats {
    pub partitions_spilled: usize,
    pub spilled_build_rows: usize,
    pub spilled_probe_rows: usize,
}

/// Joined rows plus the spilling counters for [`spilling_hash_join`].
pub type SpillJoinOutput = (Vec<(i64, i64, i64)>, SpillJoinStats);

/// Memory-limited partitioned Grace hash join backed by `FairSpillPool`.
///
/// Each `(key, payload)` row costs `row_bytes` in the memory pool. When reserving a build row fails,
/// the largest resident partition is flushed to a simulated spill store, freeing its reservation.
/// During probe, rows hitting a spilled partition are buffered in that partition's probe spill store
/// and replayed one partition at a time after the resident partitions finish.
pub fn spilling_hash_join(
    build_rows: &[(i64, i64)],
    probe_rows: &[(i64, i64)],
    num_partitions: usize,
    pool: &FairSpillPool,
    row_bytes: usize,
) -> Result<SpillJoinOutput, &'static str> {
    assert!(num_partitions > 0);
    let mut reservation = pool.register_spillable();
    let mut resident_build: Vec<Vec<(i64, i64)>> = vec![Vec::new(); num_partitions];
    let mut spilled_build: Vec<Vec<(i64, i64)>> = vec![Vec::new(); num_partitions];
    let mut is_spilled = vec![false; num_partitions];
    let mut stats = SpillJoinStats {
        partitions_spilled: 0,
        spilled_build_rows: 0,
        spilled_probe_rows: 0,
    };

    let part_of = |k: i64| -> usize {
        ((k.unsigned_abs() as usize).wrapping_mul(11400714819323198485)) % num_partitions
    };

    // Phase 1: Build with reserve-before-allocate and largest-partition spilling
    for &(k, v) in build_rows {
        let p = part_of(k);
        if is_spilled[p] {
            spilled_build[p].push((k, v));
            stats.spilled_build_rows += 1;
            continue;
        }
        if reservation.try_grow(row_bytes).is_err() {
            // Spill the largest resident partition to reclaim memory
            let victim = (0..num_partitions)
                .filter(|&i| !is_spilled[i] && !resident_build[i].is_empty())
                .max_by_key(|&i| resident_build[i].len());
            if let Some(vp) = victim {
                let rows = std::mem::take(&mut resident_build[vp]);
                let freed = rows.len() * row_bytes;
                reservation.shrink(freed);
                stats.spilled_build_rows += rows.len();
                spilled_build[vp].extend(rows);
                is_spilled[vp] = true;
                stats.partitions_spilled += 1;
            }
            if is_spilled[p] {
                spilled_build[p].push((k, v));
                stats.spilled_build_rows += 1;
                continue;
            }
            if reservation.try_grow(row_bytes).is_err() {
                // Even after spilling victim, mark current partition spilled
                is_spilled[p] = true;
                stats.partitions_spilled += 1;
                spilled_build[p].push((k, v));
                stats.spilled_build_rows += 1;
                continue;
            }
        }
        resident_build[p].push((k, v));
    }

    // Build hash maps for resident partitions
    let mut resident_maps: Vec<HashMap<i64, Vec<i64>>> = vec![HashMap::new(); num_partitions];
    for p in 0..num_partitions {
        if !is_spilled[p] {
            for &(k, v) in &resident_build[p] {
                resident_maps[p].entry(k).or_default().push(v);
            }
        }
    }

    // Phase 2: Probe resident partitions immediately; spool probe rows for spilled partitions
    let mut output = Vec::new();
    let mut spilled_probe: Vec<Vec<(i64, i64)>> = vec![Vec::new(); num_partitions];
    for &(k, pv) in probe_rows {
        let p = part_of(k);
        if is_spilled[p] {
            spilled_probe[p].push((k, pv));
            stats.spilled_probe_rows += 1;
        } else if let Some(bvals) = resident_maps[p].get(&k) {
            for &bv in bvals {
                output.push((k, bv, pv));
            }
        }
    }

    // Release resident build memory before replaying spilled partitions one by one
    drop(resident_maps);
    for rows in &mut resident_build {
        let freed = rows.len() * row_bytes;
        rows.clear();
        reservation.shrink(freed);
    }

    // Phase 3: Replay each spilled partition independently within the pool budget
    for p in 0..num_partitions {
        if !is_spilled[p] {
            continue;
        }
        let needed = spilled_build[p].len() * row_bytes;
        reservation.try_grow(needed)?;
        let mut map: HashMap<i64, Vec<i64>> = HashMap::new();
        for &(k, bv) in &spilled_build[p] {
            map.entry(k).or_default().push(bv);
        }
        for &(k, pv) in &spilled_probe[p] {
            if let Some(bvals) = map.get(&k) {
                for &bv in bvals {
                    output.push((k, bv, pv));
                }
            }
        }
        drop(map);
        reservation.shrink(needed);
    }

    Ok((output, stats))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fair_spill_pool_prevents_starvation_and_releases_on_drop() {
        let pool = FairSpillPool::new(512);
        {
            let mut op_a = pool.register_spillable();
            let mut op_b = pool.register_spillable();

            assert!(op_a.try_grow(256).is_ok());
            assert!(op_a.try_grow(1).is_err());
            assert!(op_b.try_grow(256).is_ok());
            assert_eq!(pool.used(), 512);

            op_a.shrink(128);
            assert_eq!(op_a.size(), 128);
            assert_eq!(pool.used(), 384);
        }
        assert_eq!(pool.used(), 0);
    }

    #[test]
    fn spilling_hash_join_matches_unspilled_results_under_tight_limit() {
        let build: Vec<(i64, i64)> = (0..120).map(|i| (i % 40, i * 10)).collect();
        let probe: Vec<(i64, i64)> = (0..80).map(|i| (i % 40, i)).collect();

        // Tight pool: 64 bytes/row * 120 rows = 7680 bytes total; limit = 3072 forces spilling
        let tight_pool = FairSpillPool::new(3072);
        let (mut spilled_out, stats) =
            spilling_hash_join(&build, &probe, 8, &tight_pool, 64).unwrap();
        assert!(stats.partitions_spilled > 0);
        assert_eq!(tight_pool.used(), 0);

        // Generous pool: zero spilling
        let big_pool = FairSpillPool::new(65536);
        let (mut clean_out, clean_stats) =
            spilling_hash_join(&build, &probe, 8, &big_pool, 64).unwrap();
        assert_eq!(clean_stats.partitions_spilled, 0);

        spilled_out.sort();
        clean_out.sort();
        assert_eq!(spilled_out, clean_out);
    }
}
