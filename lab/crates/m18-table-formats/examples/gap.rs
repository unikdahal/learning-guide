//! Article: Why table formats exist. Readers that list a folder against readers that follow a pointer.
//! Run from lab/: cargo run -p m18-table-formats --example gap
use std::fs;
use std::io::Result;
use std::path::Path;

fn sum(files: impl IntoIterator<Item = std::path::PathBuf>) -> Result<i64> {
    let mut total = 0;
    for file in files {
        total += fs::read_to_string(file)?
            .lines()
            .filter_map(|l| l.parse::<i64>().ok())
            .sum::<i64>();
    }
    Ok(total)
}

/// Whatever is in the folder right now is the table.
fn by_listing(dir: &Path) -> Result<i64> {
    let entries = fs::read_dir(dir)?.filter_map(|e| Some(e.ok()?.path()));
    sum(entries.filter(|p| p.extension().is_some_and(|x| x == "txt")))
}

/// The table is what the current version file names.
fn by_pointer(dir: &Path) -> Result<i64> {
    let version = fs::read_to_string(dir.join("CURRENT"))?;
    let listed = fs::read_to_string(dir.join(version.trim()))?;
    sum(listed.lines().map(|name| dir.join(name)))
}

/// Write the new version beside the old one, then switch with one rename.
fn commit(dir: &Path, version: u32, files: &[&str]) -> Result<()> {
    let name = format!("v{version}.list");
    fs::write(dir.join(&name), files.join("\n"))?;
    fs::write(dir.join("CURRENT.tmp"), name)?;
    fs::rename(dir.join("CURRENT.tmp"), dir.join("CURRENT"))
}

fn main() -> Result<()> {
    let dir = std::env::temp_dir().join(format!("gap-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let report = |moment: &str| -> Result<()> {
        println!(
            "{moment:<28} listing {:>4}   pointer {:>4}",
            by_listing(&dir)?,
            by_pointer(&dir)?
        );
        Ok(())
    };
    fs::write(dir.join("day1.txt"), "10\n20\n30\n40")?;
    commit(&dir, 1, &["day1.txt"])?;
    report("day 1 committed")?;
    fs::write(dir.join("day2-a.txt"), "50\n60")?;
    report("day 2, first file written")?;
    fs::write(dir.join("day2-b.txt"), "70\n80")?;
    report("day 2, second file written")?;
    commit(&dir, 2, &["day1.txt", "day2-a.txt", "day2-b.txt"])?;
    report("day 2 committed")?;
    fs::write(dir.join("day1-fixed.txt"), "9\n18\n27\n36")?;
    report("replacement written")?;
    commit(&dir, 3, &["day1-fixed.txt", "day2-a.txt", "day2-b.txt"])?;
    report("replacement committed")?;
    fs::remove_dir_all(dir)
}
