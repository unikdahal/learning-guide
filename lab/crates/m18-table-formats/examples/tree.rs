//! Article: The Apache Iceberg metadata tree. Walk a table that PyIceberg wrote, pointer by pointer.
//! Run from lab/: cargo run -p m18-table-formats --example tree
use m18_table_formats::{Table, fixture, name};
use std::io::{Error, Result};

fn main() -> Result<()> {
    // A catalog would hand us this file name. The fixture keeps a copy under a fixed one.
    let table = Table::open(fixture("orders"), "current.metadata.json")?;
    let meta = &table.metadata;
    println!("format version {}", meta["format-version"]);
    let snapshot = table
        .current_snapshot()
        .ok_or_else(|| Error::other("the table has no snapshot"))?;
    println!(
        "snapshot {} of {}, sequence number {}",
        table.snapshots().len(),
        table.snapshots().len(),
        snapshot["sequence-number"]
    );
    let (mut files, mut rows, mut opened) = (0, 0, 2);
    for manifest in table.manifests(snapshot)? {
        println!(
            "manifest {} ({} bytes), added at sequence {}",
            name(&manifest.path).split('-').next().unwrap_or("?"),
            manifest.bytes,
            manifest.sequence
        );
        opened += 1;
        for entry in table.entries(&manifest)? {
            println!(
                "  data file with {} rows, {} bytes, sequence {}",
                entry.rows, entry.bytes, entry.sequence
            );
            files += 1;
            rows += entry.rows;
        }
    }
    println!("{files} data files, {rows} rows, found by opening {opened} metadata files");
    Ok(())
}
