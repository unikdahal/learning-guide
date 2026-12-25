//! Article: Commits and optimistic concurrency. Eight writers, one pointer, no lost updates.
//! Run from lab/: cargo run -p m18-table-formats --example races
use std::collections::BTreeSet;
use std::sync::{Arc, Barrier, Mutex};
use std::thread;

type Files = BTreeSet<String>;

/// Table metadata is immutable. A commit makes a new version and swaps the pointer.
#[derive(Debug)]
struct Version {
    number: u32,
    files: Files,
}

struct Catalog {
    current: Mutex<Arc<Version>>,
}

#[derive(Debug, PartialEq)]
enum Outcome {
    Committed {
        attempts: u32,
    },
    /// A file this change wants to replace is no longer in the table.
    Conflict,
}

impl Catalog {
    fn new(files: &[&str]) -> Self {
        let files = files.iter().map(|f| (*f).to_owned()).collect();
        Self {
            current: Mutex::new(Arc::new(Version { number: 1, files })),
        }
    }

    fn load(&self) -> Arc<Version> {
        self.current.lock().unwrap().clone()
    }

    /// Compare and swap: succeeds only if nobody committed since `base` was loaded.
    fn swap(&self, base: &Version, next: Version) -> bool {
        let mut current = self.current.lock().unwrap();
        let same = current.number == base.number;
        if same {
            *current = Arc::new(next);
        }
        same
    }

    fn commit(&self, mut base: Arc<Version>, remove: &[&str], add: &[&str]) -> Outcome {
        for attempts in 1.. {
            // Check again on every attempt: the version underneath may have changed.
            if remove.iter().any(|f| !base.files.contains(*f)) {
                return Outcome::Conflict;
            }
            let mut files = base.files.clone();
            files.retain(|f| !remove.contains(&f.as_str()));
            files.extend(add.iter().map(|f| (*f).to_owned()));
            if self.swap(
                &base,
                Version {
                    number: base.number + 1,
                    files,
                },
            ) {
                return Outcome::Committed { attempts };
            }
            base = self.load();
        }
        unreachable!()
    }
}

fn main() {
    let catalog = Catalog::new(&["a"]);
    let start = Barrier::new(8);
    let mut attempts = vec![];
    thread::scope(|s| {
        let writers: Vec<_> = (0..8)
            .map(|n| {
                let (catalog, start) = (&catalog, &start);
                s.spawn(move || {
                    let base = catalog.load();
                    start.wait(); // everyone has read version 1 before anyone commits
                    catalog.commit(base, &[], &[&format!("w{n}")])
                })
            })
            .collect();
        for writer in writers {
            if let Outcome::Committed { attempts: n } = writer.join().unwrap() {
                attempts.push(n);
            }
        }
    });
    attempts.sort_unstable();
    let end = catalog.load();
    println!(
        "version {}, {} files, attempts {attempts:?}",
        end.number,
        end.files.len()
    );
    assert_eq!((end.number, end.files.len()), (9, 9));

    let base = catalog.load();
    println!(
        "delete, rewrites a: {:?}",
        catalog.commit(base.clone(), &["a"], &["a2"])
    );
    println!(
        "delete, rewrites a too: {:?}",
        catalog.commit(base, &["a"], &["a3"])
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appends_retry_and_rewrites_of_one_file_conflict() {
        let catalog = Catalog::new(&["a", "b"]);
        let base = catalog.load();
        assert_eq!(
            catalog.commit(base.clone(), &["a"], &["a2"]),
            Outcome::Committed { attempts: 1 }
        );
        assert_eq!(
            catalog.commit(base.clone(), &[], &["c"]),
            Outcome::Committed { attempts: 2 }
        );
        assert_eq!(
            catalog.commit(base.clone(), &["b"], &["b2"]),
            Outcome::Committed { attempts: 2 }
        );
        assert_eq!(catalog.commit(base, &["a"], &["a3"]), Outcome::Conflict);
        assert_eq!(
            catalog.load().files,
            ["a2", "b2", "c"].map(String::from).into()
        );
    }
}
