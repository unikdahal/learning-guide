//! Lab: a Parquet scanner with pruning. Count bytes returned by the reader and time release scans.
//! Run from lab/: python3 crates/m07-scans/python/scanner.py
extern crate parquet;
use arrow_array as array;
use bytes::Bytes;
use parquet::file::reader::{ChunkReader, Length};
use std::{
    fs::File,
    io::Read,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Instant,
};
mod prune;

struct Counted<T>(T, Arc<AtomicUsize>);

impl Length for Counted<File> {
    fn len(&self) -> u64 {
        self.0.len()
    }
}

impl<R: Read> Read for Counted<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.0.read(buf)?;
        self.1.fetch_add(n, Ordering::Relaxed);
        Ok(n)
    }
}

impl ChunkReader for Counted<File> {
    type T = Counted<<File as ChunkReader>::T>;
    fn get_read(&self, start: u64) -> parquet::errors::Result<Self::T> {
        Ok(Counted(self.0.get_read(start)?, self.1.clone()))
    }
    fn get_bytes(&self, start: u64, length: usize) -> parquet::errors::Result<Bytes> {
        let bytes = self.0.get_bytes(start, length)?;
        self.1.fetch_add(bytes.len(), Ordering::Relaxed);
        Ok(bytes)
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args().nth(1).unwrap();
    for (label, mode, lo, hi) in prune::CASES {
        let counter = Arc::new(AtomicUsize::new(0));
        let measured = Counted(File::open(&path)?, counter.clone());
        let reference = prune::scan(measured, mode, lo, hi)?;
        let mut times = vec![];
        for _ in 0..21 {
            let start = Instant::now();
            let result = prune::scan(File::open(&path)?, mode, lo, hi)?;
            times.push(start.elapsed().as_nanos());
            assert_eq!(reference.ids, result.ids);
        }
        println!("=== {label}");
        println!("Reader bytes: {}", counter.load(Ordering::Relaxed));
        println!("Release candidates: {}", reference.decoded);
        println!("Release groups: {:?}", reference.groups);
        println!(
            "Release count and sum: {:?}",
            (reference.ids.len(), reference.ids.iter().sum::<i64>())
        );
        println!("Samples ns: {times:?}");
        times.sort_unstable();
        println!("Median ns: {}", times[10]);
    }
    Ok(())
}
