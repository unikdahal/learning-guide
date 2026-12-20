//! Article: Coalescing range reads. Fetch real Parquet chunks through object_store.
//! Run from lab/: cargo run -p m07-scans --example ranges
mod common;
#[path = "common/counters.rs"]
mod counters;
use common::{Fixture, Result, observe, orders};
use datafusion::object_store::{OBJECT_STORE_COALESCE_DEFAULT, coalesce_ranges};
use datafusion::parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use datafusion::parquet::file::properties::WriterProperties;
use datafusion::prelude::*;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::sync::Mutex;

#[tokio::main]
async fn main() -> Result<()> {
    let props = WriterProperties::builder()
        .set_max_row_group_row_count(Some(4))
        .build();
    let file = Fixture::new(orders(), props)?;
    let ctx = file.session(SessionConfig::new()).await?;
    let reader = ParquetRecordBatchReaderBuilder::try_new(File::open(&file.path)?)?;
    let mut wanted = vec![];
    let mut gaps = vec![];
    for group in reader.metadata().row_groups() {
        for i in [2, 0] {
            let (start, len) = group.column(i).byte_range();
            wanted.push(start..start + len);
        }
        gaps.push(group.column(1).byte_range().1);
    }
    gaps.sort_unstable();
    let reference = std::fs::read(&file.path)?;
    for (name, limit) in [
        ("Touch", 0),
        ("Below", gaps[0] - 1),
        ("First", gaps[0]),
        ("Middle", gaps[2] - 1),
        ("All", gaps[2]),
        ("Default", OBJECT_STORE_COALESCE_DEFAULT),
    ] {
        observe(
            &ctx,
            name,
            "SELECT city, id FROM orders ORDER BY id",
            counters::counters,
        )
        .await?;
        let requests = Mutex::new(vec![]);
        let chunks = coalesce_ranges(
            &wanted,
            |range| async {
                let mut input = File::open(&file.path)?;
                input.seek(SeekFrom::Start(range.start))?;
                let mut buf = vec![0; (range.end - range.start) as usize];
                input.read_exact(&mut buf)?;
                requests.lock().unwrap().push(range);
                Ok::<_, std::io::Error>(buf.into())
            },
            limit,
        )
        .await?;
        assert_eq!(chunks.len(), wanted.len());
        for (bytes, range) in chunks.iter().zip(&wanted) {
            assert_eq!(
                &bytes[..],
                &reference[range.start as usize..range.end as usize]
            );
        }
        let reads = requests.into_inner().unwrap();
        println!("Gap limit: {limit} bytes");
        println!("Returned: {} verified slices", chunks.len());
        println!("Requests: {}", reads.len());
        println!(
            "Fetched: {} bytes",
            reads.iter().map(|r| r.end - r.start).sum::<u64>()
        );
        for r in reads {
            println!("Read [{}, {})", r.start, r.end);
        }
        for r in &wanted {
            println!("Want [{}, {})", r.start, r.end);
        }
    }
    Ok(())
}
