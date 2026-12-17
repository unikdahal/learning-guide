//! Module 18: Open table format metadata tree, snapshot time travel, and manifest pruning.

use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataFileEntry {
    pub path: String,
    pub partition_day: i32,
    pub min_key: i64,
    pub max_key: i64,
}

#[derive(Debug, Clone)]
pub struct ManifestFile {
    pub id: u64,
    pub min_partition_day: i32,
    pub max_partition_day: i32,
    pub entries: Vec<DataFileEntry>,
}

/// Two-stage Iceberg-style manifest pruning:
/// 1) Skip entire manifests whose `[min_partition_day, max_partition_day]` misses `[day_lo, day_hi]`.
/// 2) Within surviving manifests, skip data files whose `[min_key, max_key]` misses `[key_lo, key_hi]`.
pub fn prune_manifest_tree(
    manifests: &[ManifestFile],
    day_lo: i32,
    day_hi: i32,
    key_lo: i64,
    key_hi: i64,
) -> (usize, Vec<String>) {
    let mut manifests_read = 0usize;
    let mut surviving_files = Vec::new();

    for m in manifests {
        if m.max_partition_day < day_lo || m.min_partition_day > day_hi {
            continue;
        }
        manifests_read += 1;
        for f in &m.entries {
            let day_ok = f.partition_day >= day_lo && f.partition_day <= day_hi;
            let key_ok = f.max_key >= key_lo && f.min_key <= key_hi;
            if day_ok && key_ok {
                surviving_files.push(f.path.clone());
            }
        }
    }
    (manifests_read, surviving_files)
}

#[derive(Debug, Clone)]
pub struct Snapshot {
    pub snapshot_id: u64,
    pub timestamp_ms: u64,
    pub data_files: Vec<String>,
}

/// Simulates Iceberg snapshot expiration: retains all snapshots with
/// `timestamp_ms >= older_than_ms` (and always keeps the latest snapshot),
/// returning `(retained_snapshot_ids, orphan_files_safe_to_delete)`.
pub fn expire_snapshots(snapshots: &[Snapshot], older_than_ms: u64) -> (Vec<u64>, Vec<String>) {
    if snapshots.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let latest_id = snapshots.iter().map(|s| s.snapshot_id).max().unwrap();
    let mut retained_ids = Vec::new();
    let mut live_files: HashSet<&str> = HashSet::new();
    let mut all_files: HashSet<&str> = HashSet::new();

    for s in snapshots {
        for f in &s.data_files {
            all_files.insert(f.as_str());
        }
        if s.timestamp_ms >= older_than_ms || s.snapshot_id == latest_id {
            retained_ids.push(s.snapshot_id);
            for f in &s.data_files {
                live_files.insert(f.as_str());
            }
        }
    }

    let mut deletable: Vec<String> = all_files
        .difference(&live_files)
        .map(|s| (*s).to_string())
        .collect();
    deletable.sort();
    (retained_ids, deletable)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_pruning_skips_disjoint_manifests_and_files() {
        let m1 = ManifestFile {
            id: 1,
            min_partition_day: 1,
            max_partition_day: 10,
            entries: vec![DataFileEntry {
                path: "p1.parquet".into(),
                partition_day: 5,
                min_key: 1,
                max_key: 500,
            }],
        };
        let m2 = ManifestFile {
            id: 2,
            min_partition_day: 11,
            max_partition_day: 20,
            entries: vec![
                DataFileEntry {
                    path: "p2_a.parquet".into(),
                    partition_day: 15,
                    min_key: 1,
                    max_key: 99,
                },
                DataFileEntry {
                    path: "p2_b.parquet".into(),
                    partition_day: 15,
                    min_key: 100,
                    max_key: 200,
                },
            ],
        };
        let (read_cnt, files) = prune_manifest_tree(&[m1, m2], 14, 16, 150, 160);
        assert_eq!(read_cnt, 1);
        assert_eq!(files, vec!["p2_b.parquet".to_string()]);
    }

    #[test]
    fn snapshot_expiry_only_deletes_unreferenced_files() {
        let snaps = vec![
            Snapshot {
                snapshot_id: 1,
                timestamp_ms: 1000,
                data_files: vec!["f1.parquet".into(), "shared.parquet".into()],
            },
            Snapshot {
                snapshot_id: 2,
                timestamp_ms: 5000,
                data_files: vec!["shared.parquet".into(), "f2.parquet".into()],
            },
        ];
        let (retained, deletable) = expire_snapshots(&snaps, 3000);
        assert_eq!(retained, vec![2]);
        assert_eq!(deletable, vec!["f1.parquet".to_string()]);
    }
}
