//! Article: Snapshots and time travel. Decide which files an expiry leaves without an owner.
//! Run from lab/: cargo run -p m18-table-formats --example history
use std::collections::BTreeSet;

struct Snapshot {
    id: u32,
    at: u32,
    files: &'static [&'static str],
}

/// The versions recorded in recordings/history.txt.
const HISTORY: [Snapshot; 4] = [
    Snapshot {
        id: 1,
        at: 100,
        files: &["data-1"],
    },
    Snapshot {
        id: 2,
        at: 200,
        files: &["data-1", "data-2"],
    },
    Snapshot {
        id: 3,
        at: 300,
        files: &["data-3", "data-2"],
    },
    Snapshot {
        id: 4,
        at: 400,
        files: &["data-4", "data-3", "data-2"],
    },
];

/// Time travel by timestamp: the last snapshot committed at or before that moment.
fn as_of(history: &[Snapshot], time: u32) -> Option<&Snapshot> {
    history.iter().rev().find(|s| s.at <= time)
}

/// A file may go only when no retained snapshot reaches it.
fn unreferenced<'a>(history: &'a [Snapshot], expire: &[u32]) -> BTreeSet<&'a str> {
    let files = |keep: bool| {
        history
            .iter()
            .filter(move |s| expire.contains(&s.id) != keep)
            .flat_map(|s| s.files.iter().copied())
            .collect::<BTreeSet<_>>()
    };
    files(false).difference(&files(true)).copied().collect()
}

fn main() {
    for time in [50, 250, 400] {
        let found = as_of(&HISTORY, time).map(|s| s.id);
        println!("as of {time}: version {found:?}");
    }
    for expire in [&[1][..], &[1, 2], &[1, 2, 3]] {
        println!(
            "expire {expire:?}: may delete {:?}",
            unreferenced(&HISTORY, expire)
        );
    }
    assert!(unreferenced(&HISTORY, &[1]).is_empty());
    assert_eq!(unreferenced(&HISTORY, &[1, 2]), BTreeSet::from(["data-1"]));
}
