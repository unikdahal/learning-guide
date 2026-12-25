//! Module 18: a small Iceberg metadata reader, built from scratch.
//!
//! It follows the pointers of a v2 table: table metadata (JSON), manifest list (Avro), manifests
//! (Avro), data files. It stops at file names and statistics, which is what scan planning needs.
//! Each article's program lives in `examples/`; tables written by real engines are in `fixtures/`.

pub mod avro;

use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::io::{Error, Result};
use std::path::{Path, PathBuf};

/// One row of a manifest list.
#[derive(Debug, Clone)]
pub struct Manifest {
    pub path: String,
    pub bytes: i64,
    pub spec_id: i64,
    /// 0 lists data files, 1 lists delete files.
    pub content: i64,
    pub sequence: i64,
    pub added_snapshot: i64,
    pub live_files: i64,
    /// Lower and upper bound for each partition field, still in binary form.
    pub partitions: Vec<Summary>,
}

#[derive(Debug, Clone, Default)]
pub struct Summary {
    pub contains_null: bool,
    pub lower: Option<Vec<u8>>,
    pub upper: Option<Vec<u8>>,
}

/// One row of a manifest, after sequence number inheritance.
#[derive(Debug, Clone)]
pub struct Entry {
    /// 0 existing, 1 added, 2 deleted.
    pub status: i64,
    pub sequence: i64,
    /// 0 data, 1 position deletes, 2 equality deletes.
    pub content: i64,
    pub path: String,
    pub partition: Value,
    pub rows: i64,
    pub bytes: i64,
    pub nulls: BTreeMap<i64, i64>,
    pub lower: BTreeMap<i64, Vec<u8>>,
    pub upper: BTreeMap<i64, Vec<u8>>,
    pub equality_ids: Vec<i64>,
}

pub struct Table {
    root: PathBuf,
    pub metadata: Value,
}

fn long(value: &Value) -> i64 {
    value.as_i64().unwrap_or(0)
}

fn raw(value: &Value) -> Option<Vec<u8>> {
    let items = value.as_array()?;
    Some(items.iter().map(|b| long(b) as u8).collect())
}

/// Iceberg stores integer-keyed maps in Avro as arrays of key and value records.
fn pairs<T>(value: &Value, read: impl Fn(&Value) -> Option<T>) -> BTreeMap<i64, T> {
    let rows = value.as_array().into_iter().flatten();
    rows.filter_map(|p| Some((long(&p["key"]), read(&p["value"])?)))
        .collect()
}

impl Table {
    /// Open a table from a directory and the name of one metadata file inside `metadata/`.
    pub fn open(root: impl AsRef<Path>, metadata_file: &str) -> Result<Self> {
        let root = root.as_ref().to_path_buf();
        let bytes = fs::read(root.join("metadata").join(metadata_file))?;
        let metadata = serde_json::from_slice(&bytes)?;
        Ok(Self { root, metadata })
    }

    /// Metadata stores full URIs. Fixtures have moved, so swap the recorded location for ours.
    pub fn resolve(&self, uri: &str) -> PathBuf {
        let location = self.metadata["location"].as_str().unwrap_or_default();
        let relative = uri.strip_prefix(location).unwrap_or(uri);
        self.root.join(relative.trim_start_matches('/'))
    }

    pub fn snapshots(&self) -> &[Value] {
        self.metadata["snapshots"].as_array().map_or(&[], |s| s)
    }

    pub fn current_snapshot(&self) -> Option<&Value> {
        self.snapshot(long(&self.metadata["current-snapshot-id"]))
    }

    pub fn snapshot(&self, id: i64) -> Option<&Value> {
        self.snapshots()
            .iter()
            .find(|s| long(&s["snapshot-id"]) == id)
    }

    pub fn manifests(&self, snapshot: &Value) -> Result<Vec<Manifest>> {
        let uri = snapshot["manifest-list"].as_str().unwrap_or_default();
        let rows = avro::read(&fs::read(self.resolve(uri))?)?;
        let summary = |s: &Value| Summary {
            contains_null: s["contains_null"].as_bool().unwrap_or(true),
            lower: raw(&s["lower_bound"]),
            upper: raw(&s["upper_bound"]),
        };
        Ok(rows
            .iter()
            .map(|r| Manifest {
                path: r["manifest_path"].as_str().unwrap_or_default().to_owned(),
                bytes: long(&r["manifest_length"]),
                spec_id: long(&r["partition_spec_id"]),
                content: long(&r["content"]),
                sequence: long(&r["sequence_number"]),
                added_snapshot: long(&r["added_snapshot_id"]),
                live_files: long(&r["added_files_count"]) + long(&r["existing_files_count"]),
                partitions: r["partitions"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(summary)
                    .collect(),
            })
            .collect())
    }

    /// Every entry of one manifest, including those marked deleted.
    pub fn entries(&self, manifest: &Manifest) -> Result<Vec<Entry>> {
        let rows = avro::read(&fs::read(self.resolve(&manifest.path))?)?;
        rows.iter()
            .map(|r| {
                let file = &r["data_file"];
                let path = file["file_path"].as_str();
                Ok(Entry {
                    status: long(&r["status"]),
                    // A new entry stores null and inherits the manifest's number.
                    sequence: r["sequence_number"].as_i64().unwrap_or(manifest.sequence),
                    content: long(&file["content"]),
                    path: path
                        .ok_or_else(|| Error::other("entry has no path"))?
                        .to_owned(),
                    partition: file["partition"].clone(),
                    rows: long(&file["record_count"]),
                    bytes: long(&file["file_size_in_bytes"]),
                    nulls: pairs(&file["null_value_counts"], Value::as_i64),
                    lower: pairs(&file["lower_bounds"], raw),
                    upper: pairs(&file["upper_bounds"], raw),
                    equality_ids: file["equality_ids"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(long)
                        .collect(),
                })
            })
            .collect()
    }

    /// Every live file of a snapshot.
    pub fn live(&self, snapshot: &Value) -> Result<Vec<Entry>> {
        let mut out = vec![];
        for manifest in self.manifests(snapshot)? {
            out.extend(
                self.entries(&manifest)?
                    .into_iter()
                    .filter(|e| e.status != 2),
            );
        }
        Ok(out)
    }
}

/// Decode a 4-byte (int, date) or 8-byte (long, timestamp) little-endian bound.
pub fn int_bound(bytes: &[u8]) -> Option<i64> {
    match bytes.len() {
        4 => Some(i32::from_le_bytes(bytes.try_into().ok()?).into()),
        8 => Some(i64::from_le_bytes(bytes.try_into().ok()?)),
        _ => None,
    }
}

/// The last path component, which is all a reader of a trace needs.
pub fn name(uri: &str) -> &str {
    uri.rsplit('/').next().unwrap_or(uri)
}

/// Where the checked-in tables live.
pub fn fixture(table: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join(table)
}
