//! Article: Row-level deletes. Which delete files apply to which data files, and in what order.
//! Run from lab/: cargo run -p m18-table-formats --example deletes
use std::collections::BTreeSet;

struct DataFile {
    path: &'static str,
    sequence: u32,
    rows: Vec<(u32, &'static str)>,
}

enum Delete {
    /// (sequence number, data file, row positions)
    Positions(u32, &'static str, Vec<usize>),
    /// (sequence number, order IDs)
    Ids(u32, Vec<u32>),
}

/// Rows of one data file that survive every delete in scope.
fn live(file: &DataFile, deletes: &[Delete]) -> Vec<(u32, &'static str)> {
    let mut positions = BTreeSet::new();
    let mut ids: BTreeSet<u32> = BTreeSet::new();
    for delete in deletes {
        match delete {
            // Position deletes may target a file from the same commit.
            Delete::Positions(sequence, path, rows)
                if *path == file.path && file.sequence <= *sequence =>
            {
                positions.extend(rows.iter().copied());
            }
            // Equality deletes only reach strictly older files.
            Delete::Ids(sequence, values) if file.sequence < *sequence => ids.extend(values),
            _ => {}
        }
    }
    let rows = file.rows.iter().enumerate();
    rows.filter(|(at, (id, _))| !positions.contains(at) && !ids.contains(id))
        .map(|(_, row)| *row)
        .collect()
}

fn table() -> (Vec<DataFile>, Vec<Delete>) {
    let file = |path, sequence, rows| DataFile {
        path,
        sequence,
        rows,
    };
    (
        vec![
            file(
                "A",
                1,
                vec![(1, "Pune"), (2, "Delhi"), (3, "Pune"), (4, "Agra")],
            ),
            file("B", 3, vec![(3, "Surat")]),
            file("C", 4, vec![(3, "Delhi"), (5, "Pune")]),
        ],
        vec![Delete::Positions(2, "A", vec![1]), Delete::Ids(3, vec![3])],
    )
}

fn main() {
    let (files, deletes) = table();
    for file in &files {
        println!(
            "{} (sequence {}): {:?}",
            file.path,
            file.sequence,
            live(file, &deletes)
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rows DuckDB 2.0.0 returned for commit 4 in recordings/deletes.txt.
    #[test]
    fn matches_the_recorded_table() {
        let (files, deletes) = table();
        let mut rows: Vec<_> = files.iter().flat_map(|f| live(f, &deletes)).collect();
        rows.sort_unstable();
        assert_eq!(
            rows,
            [
                (1, "Pune"),
                (3, "Delhi"),
                (3, "Surat"),
                (4, "Agra"),
                (5, "Pune")
            ]
        );
    }

    #[test]
    fn scope_rules_differ_at_equal_sequence() {
        let file = DataFile {
            path: "A",
            sequence: 5,
            rows: vec![(7, "Agra")],
        };
        assert!(live(&file, &[Delete::Positions(5, "A", vec![0])]).is_empty());
        assert_eq!(live(&file, &[Delete::Ids(5, vec![7])]).len(), 1);
        assert!(live(&file, &[Delete::Ids(6, vec![7])]).is_empty());
    }
}
