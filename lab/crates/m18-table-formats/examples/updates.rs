//! Article: Copy-on-write vs merge-on-read. Count the bytes each strategy writes and reads.
//! Run from lab/: cargo run -p m18-table-formats --example updates

/// A table of equal files with changed rows spread at random over some share of them.
struct Workload {
    files: f64,
    file_bytes: f64,
    rows_per_file: f64,
    changed: f64,
    /// 1.0 means any file can hold a changed row, 0.1 means one file in ten.
    spread: f64,
}

impl Workload {
    /// Expected files that hold at least one changed row.
    fn touched(&self) -> f64 {
        let candidates = (self.files * self.spread).max(1.0);
        candidates * (1.0 - (1.0 - 1.0 / candidates).powf(self.changed))
    }

    fn copy_on_write(&self) -> f64 {
        self.touched() * self.file_bytes
    }

    /// The new versions of the rows. Delete files add a little that this model leaves out.
    fn merge_on_read(&self) -> f64 {
        self.changed * self.file_bytes / self.rows_per_file
    }
}

fn main() {
    println!(
        "{:>10}{:>8}{:>10}{:>14}{:>14}",
        "changed", "spread", "touched", "COW MB", "MOR MB"
    );
    for (changed, spread) in [
        (100.0, 1.0),
        (100.0, 0.1),
        (10_000.0, 1.0),
        (10_000.0, 0.01),
    ] {
        let w = Workload {
            files: 1000.0,
            file_bytes: 256e6,
            rows_per_file: 5e6,
            changed,
            spread,
        };
        println!(
            "{changed:>10}{spread:>8}{:>10.0}{:>14.0}{:>14.3}",
            w.touched(),
            w.copy_on_write() / 1e6,
            w.merge_on_read() / 1e6
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shape measured in recordings/updates.txt: ten files of 1.5 MB, 100 random rows.
    #[test]
    fn scattered_changes_touch_every_file() {
        let w = Workload {
            files: 10.0,
            file_bytes: 1.5e6,
            rows_per_file: 1e5,
            changed: 100.0,
            spread: 1.0,
        };
        assert!(w.touched() > 9.99);
        assert!(w.copy_on_write() / w.merge_on_read() > 9000.0);
    }
}
