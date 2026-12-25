//! Article: The Delta Lake transaction log. Replay JSON commits that delta-rs wrote.
//! Run from lab/: cargo run -p m18-table-formats --example delta_log
use m18_table_formats::fixture;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::io::{Error, Result};

#[derive(Default, Debug)]
struct State {
    /// Live data files and their row counts.
    files: BTreeMap<String, i64>,
    schema: Option<String>,
    reader_version: i64,
}

/// Apply one commit. Within a version, each file is added or removed at most once.
fn apply(state: &mut State, commit: &str) -> Result<()> {
    for line in commit.lines().filter(|l| !l.is_empty()) {
        let action: Value = serde_json::from_str(line)?;
        if let Some(add) = action.get("add") {
            let stats: Value = serde_json::from_str(add["stats"].as_str().unwrap_or("{}"))?;
            let rows = stats["numRecords"].as_i64().unwrap_or(-1);
            state
                .files
                .insert(add["path"].as_str().unwrap_or_default().to_owned(), rows);
        } else if let Some(remove) = action.get("remove") {
            state
                .files
                .remove(remove["path"].as_str().unwrap_or_default());
        } else if let Some(meta) = action.get("metaData") {
            state.schema = meta["schemaString"].as_str().map(str::to_owned);
        } else if let Some(protocol) = action.get("protocol") {
            state.reader_version = protocol["minReaderVersion"].as_i64().unwrap_or(0);
            if state.reader_version > 1 {
                return Err(Error::other("this reader only understands version 1"));
            }
        }
    }
    Ok(())
}

fn at(version: u32) -> Result<State> {
    let mut state = State::default();
    for v in 0..=version {
        // Versions have no gaps. A missing file means the log is damaged or was cleaned up.
        apply(
            &mut state,
            &fs::read_to_string(fixture("delta_log").join(format!("{v:020}.json")))?,
        )?;
    }
    Ok(state)
}

fn main() -> Result<()> {
    for version in 0..=4 {
        let state = at(version)?;
        println!(
            "version {version}: {} files, rows {:?}",
            state.files.len(),
            state.files.values().collect::<Vec<_>>()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_follows_the_recorded_history() {
        let rows = |v| at(v).unwrap().files.values().sum::<i64>();
        assert_eq!(
            [rows(0), rows(1), rows(2), rows(3), rows(4)],
            [4, 6, 5, 5, 6]
        );
        assert_eq!(at(3).unwrap().files.len(), 1);
        assert!(at(3).unwrap().schema.unwrap().contains("amount"));
        assert!(at(5).is_err());
    }
}
