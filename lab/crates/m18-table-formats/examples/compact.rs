//! Article: Compaction and table maintenance. Pack small files into rewrite groups.
//! Run from lab/: cargo run -p m18-table-formats --example compact

#[derive(Clone, Copy, Debug, PartialEq)]
struct DataFile {
    mb: u32,
    /// Position deletes or deletion vectors mean every read of this file does extra work.
    deleted_share: f64,
}

const TARGET_MB: u32 = 512;

/// Rewrite files far from the target size or with many deleted rows. Leave healthy files alone.
fn needs_rewrite(file: &DataFile) -> bool {
    file.mb < TARGET_MB * 3 / 4 || file.mb > TARGET_MB * 9 / 5 || file.deleted_share >= 0.3
}

/// First-fit decreasing bin packing. A lone healthy-sized leftover gains nothing, so drop it.
fn plan(files: &[DataFile]) -> Vec<Vec<DataFile>> {
    let mut candidates: Vec<_> = files.iter().copied().filter(needs_rewrite).collect();
    candidates.sort_by_key(|f| std::cmp::Reverse(f.mb));
    let mut groups: Vec<Vec<DataFile>> = vec![];
    for file in candidates {
        let fits =
            |g: &&mut Vec<DataFile>| g.iter().map(|f| f.mb).sum::<u32>() + file.mb <= TARGET_MB;
        match groups.iter_mut().find(fits) {
            Some(group) => group.push(file),
            None => groups.push(vec![file]),
        }
    }
    groups.retain(|g| g.len() > 1 || g[0].deleted_share >= 0.3 || g[0].mb > TARGET_MB);
    groups
}

fn main() {
    let small = DataFile {
        mb: 16,
        deleted_share: 0.0,
    };
    let healthy = DataFile {
        mb: 500,
        deleted_share: 0.01,
    };
    let worn = DataFile {
        mb: 480,
        deleted_share: 0.4,
    };
    let mut files = vec![small; 100];
    files.extend([healthy; 20]);
    files.push(worn);
    let groups = plan(&files);
    let read: u32 = groups.iter().flatten().map(|f| f.mb).sum();
    println!(
        "{} files, {} groups, {read} MB to rewrite of {}",
        files.len(),
        groups.len(),
        files.iter().map(|f| f.mb).sum::<u32>()
    );
    for g in &groups {
        println!(
            "  {} files, {} MB",
            g.len(),
            g.iter().map(|f| f.mb).sum::<u32>()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn healthy_files_are_left_alone() {
        let healthy = DataFile {
            mb: 500,
            deleted_share: 0.0,
        };
        assert!(plan(&[healthy; 5]).is_empty());
        // One small file cannot be merged with anything, so rewriting it would be wasted work.
        assert!(
            plan(&[DataFile {
                mb: 10,
                deleted_share: 0.0
            }])
            .is_empty()
        );
        let groups = plan(
            &[DataFile {
                mb: 16,
                deleted_share: 0.0,
            }; 64],
        );
        assert_eq!(groups.iter().map(Vec::len).collect::<Vec<_>>(), [32, 32]);
    }
}
