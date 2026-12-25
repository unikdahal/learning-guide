//! Article: Reading Iceberg from a native engine. Plan and read a table with iceberg-rust.
//! Run from lab/: python3 crates/m18-table-formats/python/native.py
//! That script writes the tables and calls this program with a metadata file and a filter.
use arrow_cast::pretty::pretty_format_batches;
use futures::TryStreamExt;
use iceberg::expr::Reference;
use iceberg::io::FileIO;
use iceberg::spec::Datum;
use iceberg::table::StaticTable;
use iceberg::{Result, TableIdent};

fn name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

#[tokio::main]
async fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let metadata = args
        .next()
        .expect("usage: iceberg-native METADATA_FILE [MIN_ID]");
    let io = FileIO::new_with_fs();
    let ident = TableIdent::from_strs(["shop", "orders"])?;
    let table = StaticTable::from_metadata_file(&metadata, ident, io).await?;

    let mut scan = table.scan().select(["id", "city"]);
    if let Some(min) = args.next().and_then(|v| v.parse::<i64>().ok()) {
        scan = scan.with_filter(Reference::new("id").greater_than_or_equal_to(Datum::long(min)));
    }
    let scan = scan.build()?;

    // Planning: one task per data file, with the delete files that apply to it.
    let mut tasks: Vec<_> = scan.plan_files().await?.try_collect().await?;
    tasks.sort_by(|a, b| a.data_file_path().cmp(b.data_file_path()));
    for task in &tasks {
        let mut deletes: Vec<_> = task.deletes().iter().map(|d| name(&d.file_path)).collect();
        deletes.sort_unstable();
        println!("task {} deletes {deletes:?}", name(task.data_file_path()));
    }

    // Reading: a stream of Arrow record batches with the deletes already applied.
    let batches: Vec<_> = scan.to_arrow().await?.try_collect().await?;
    println!("batches {}", batches.len());
    let table = pretty_format_batches(&batches)?;
    println!("{table}");
    Ok(())
}
