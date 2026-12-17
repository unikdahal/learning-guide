//! Module 15: Partitioning, exchange, and sort-based shuffle primitives.
//!
//! Zero-dependency Rust 2024 implementations of:
//! - Hash, range, and round-robin partitioning schemes
//! - Sort-based shuffle writer producing a single contiguous `.data` file
//!   plus an 8-byte little-endian `.index` offset table (Spark layout)
//! - Push-based shuffle block merger (Magnet-style merged partition stream)

/// Deterministic hash partitioning using SplitMix64 mixing.
pub fn partition_hash(key: u64, num_partitions: usize) -> usize {
    assert!(num_partitions > 0, "num_partitions must be positive");
    let mut x = key.wrapping_add(0x9e3779b97f4a7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    let mixed = x ^ (x >> 31);
    (mixed as usize) % num_partitions
}

/// Range partitioning given sorted split points `boundaries` (length = P - 1).
/// Returns partition index in `0..=boundaries.len()`.
pub fn partition_range(key: i64, boundaries: &[i64]) -> usize {
    boundaries.partition_point(|&b| b < key)
}

/// Stateful round-robin partitioner guaranteeing near-perfect row balance.
#[derive(Debug, Clone)]
pub struct RoundRobinPartitioner {
    next: usize,
    num_partitions: usize,
}

impl RoundRobinPartitioner {
    pub fn new(num_partitions: usize) -> Self {
        assert!(num_partitions > 0, "num_partitions must be positive");
        Self {
            next: 0,
            num_partitions,
        }
    }

    pub fn next_partition(&mut self) -> usize {
        let p = self.next;
        self.next = (self.next + 1) % self.num_partitions;
        p
    }
}

/// Output of a sort-based map task: one contiguous data buffer and an index
/// containing `(num_partitions + 1)` 8-byte little-endian byte offsets.
#[derive(Debug, Clone)]
pub struct SortShuffleOutput {
    pub data: Vec<u8>,
    pub index: Vec<u8>,
    pub num_partitions: usize,
}

impl SortShuffleOutput {
    /// Reads the exact byte slice for `partition_id` in O(1) via the index table.
    pub fn read_partition(&self, partition_id: usize) -> &[u8] {
        assert!(partition_id < self.num_partitions);
        let start_off = u64::from_le_bytes(
            self.index[partition_id * 8..(partition_id + 1) * 8]
                .try_into()
                .unwrap(),
        ) as usize;
        let end_off = u64::from_le_bytes(
            self.index[(partition_id + 1) * 8..(partition_id + 2) * 8]
                .try_into()
                .unwrap(),
        ) as usize;
        &self.data[start_off..end_off]
    }
}

/// Sorts buffered `(partition_id, payload)` records by `partition_id` and writes
/// a single contiguous data stream + 8-byte offset index (Spark sort-shuffle layout).
pub fn write_sort_shuffle(
    records: &[(usize, Vec<u8>)],
    num_partitions: usize,
) -> SortShuffleOutput {
    assert!(num_partitions > 0);
    let mut sorted: Vec<(usize, &[u8])> = records
        .iter()
        .map(|(p, b)| {
            assert!(*p < num_partitions);
            (*p, b.as_slice())
        })
        .collect();
    sorted.sort_by_key(|(p, _)| *p);

    let mut data = Vec::new();
    let mut offsets: Vec<u64> = Vec::with_capacity(num_partitions + 1);
    offsets.push(0);

    let mut cursor = 0usize;
    for p in 0..num_partitions {
        while cursor < sorted.len() && sorted[cursor].0 == p {
            data.extend_from_slice(sorted[cursor].1);
            cursor += 1;
        }
        offsets.push(data.len() as u64);
    }

    let mut index = Vec::with_capacity((num_partitions + 1) * 8);
    for off in offsets {
        index.extend_from_slice(&off.to_le_bytes());
    }

    SortShuffleOutput {
        data,
        index,
        num_partitions,
    }
}

/// Simulates a push-based shuffle merger (Magnet-style) that appends pushed
/// blocks from multiple mappers into a single sequential merged partition file
/// and tracks how many mapper blocks were merged.
#[derive(Debug, Default)]
pub struct PushShuffleMerger {
    pub merged_bytes: Vec<u8>,
    pub merged_map_ids: Vec<usize>,
}

impl PushShuffleMerger {
    pub fn push_block(&mut self, map_id: usize, block: &[u8]) {
        if !block.is_empty() {
            self.merged_bytes.extend_from_slice(block);
            self.merged_map_ids.push(map_id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partitioning_schemes_behave_as_specified() {
        let p = partition_hash(42, 16);
        assert!(p < 16);
        assert_eq!(p, partition_hash(42, 16));

        let bounds = [10, 50, 100];
        assert_eq!(partition_range(5, &bounds), 0);
        assert_eq!(partition_range(10, &bounds), 0);
        assert_eq!(partition_range(11, &bounds), 1);
        assert_eq!(partition_range(101, &bounds), 3);

        let mut rr = RoundRobinPartitioner::new(3);
        let seq: Vec<usize> = (0..6).map(|_| rr.next_partition()).collect();
        assert_eq!(seq, vec![0, 1, 2, 0, 1, 2]);
    }

    #[test]
    fn sort_shuffle_layout_indexes_every_partition() {
        let recs = vec![
            (2, b"gamma".to_vec()),
            (0, b"alpha1".to_vec()),
            (2, b"-2".to_vec()),
            (0, b"+alpha2".to_vec()),
        ];
        let out = write_sort_shuffle(&recs, 4);
        assert_eq!(out.index.len(), 5 * 8);
        assert_eq!(out.read_partition(0), b"alpha1+alpha2");
        assert_eq!(out.read_partition(1), b"");
        assert_eq!(out.read_partition(2), b"gamma-2");
        assert_eq!(out.read_partition(3), b"");
    }

    #[test]
    fn push_merger_consolidates_mapper_blocks() {
        let mut merger = PushShuffleMerger::default();
        merger.push_block(0, b"m0:");
        merger.push_block(1, b"");
        merger.push_block(2, b"m2");
        assert_eq!(merger.merged_bytes, b"m0:m2");
        assert_eq!(merger.merged_map_ids, vec![0, 2]);
    }
}
