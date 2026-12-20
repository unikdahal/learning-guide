//! Lab: a vectorized hash aggregate in Rust. Shared kernel and measurement loop.
//! Run from lab/: cargo run --release -p m09-aggregation --example vector -- --bench
use super::{ArrayRef, Int64Array, RecordBatch};
use std::collections::HashMap;
use std::hint::black_box;
use std::sync::Arc;
use std::time::Instant;

pub type Key = Option<i64>;
pub type Row = (Key, i64, Option<i64>);

#[derive(Default)]
pub struct Groups {
    ids: HashMap<Key, usize>,
    keys: Vec<Key>,
    counts: Vec<i64>,
    sums: Vec<i64>,
    scratch: Vec<usize>,
}

impl Groups {
    fn intern(&mut self, key: Key) -> usize {
        *self.ids.entry(key).or_insert_with(|| {
            let id = self.keys.len();
            self.keys.push(key);
            self.counts.push(0);
            self.sums.push(0);
            id
        })
    }

    fn add(&mut self, id: usize, count: i64, sum: i64) {
        self.counts[id] = self.counts[id].checked_add(count).unwrap();
        self.sums[id] = self.sums[id].checked_add(sum).unwrap();
    }

    pub fn update(&mut self, batch: &RecordBatch) {
        let keys = column(batch, 0);
        let values = column(batch, 1);
        self.scratch.clear();
        for key in keys {
            let id = self.intern(key);
            self.scratch.push(id);
        }
        for (row, value) in values.iter().enumerate() {
            if let Some(v) = value {
                self.add(self.scratch[row], 1, v);
            }
        }
    }

    pub fn merge(&mut self, partial: &Self) {
        for (local, &key) in partial.keys.iter().enumerate() {
            let id = self.intern(key);
            self.add(id, partial.counts[local], partial.sums[local]);
        }
    }

    pub fn rows(&self) -> impl Iterator<Item = Row> + '_ {
        self.keys.iter().enumerate().map(|(id, &key)| {
            let n = self.counts[id];
            (key, n, (n != 0).then_some(self.sums[id]))
        })
    }
}

pub fn column(batch: &RecordBatch, i: usize) -> &Int64Array {
    batch
        .column(i)
        .as_any()
        .downcast_ref::<Int64Array>()
        .unwrap()
}

pub fn batch(rows: &[(Key, Key)]) -> RecordBatch {
    let keys = Int64Array::from_iter(rows.iter().map(|r| r.0));
    let values = Int64Array::from_iter(rows.iter().map(|r| r.1));
    RecordBatch::try_from_iter_with_nullable([
        ("meter", Arc::new(keys) as ArrayRef, true),
        ("delta", Arc::new(values) as ArrayRef, true),
    ])
    .unwrap()
}

fn aggregate(parts: &[Vec<RecordBatch>]) -> Groups {
    let mut result = Groups::default();
    for part in parts {
        let mut local = Groups::default();
        for input in part {
            local.update(input);
        }
        result.merge(&local);
    }
    result
}

pub fn bench() {
    if cfg!(debug_assertions) {
        panic!("run with --release");
    }
    println!("Rows: 1048576, partitions: 4, batch rows: 8192");
    println!("Groups | Partial rows | Median ns (21 trials)");
    for groups in [8, 1024, 65536, 262144] {
        let mut parts = vec![vec![]; 4];
        for (p, part) in parts.iter_mut().enumerate() {
            for b in 0..32 {
                let start = (p as i64 * 32 + b) * 8192;
                let rows = (start..start + 8192)
                    .map(|i| (Some(i % groups), (i % 13 != 0).then_some(i % 17 - 8)))
                    .collect::<Vec<_>>();
                part.push(batch(&rows));
            }
        }
        let mut reference = vec![(0i64, 0i64); groups as usize];
        for i in 0..1048576i64 {
            if i % 13 != 0 {
                let state = &mut reference[(i % groups) as usize];
                state.0 += 1;
                state.1 += i % 17 - 8;
            }
        }
        let warm = aggregate(&parts);
        assert_eq!(warm.keys.len(), reference.len());
        for (key, count, sum) in warm.rows() {
            let expected = reference[key.unwrap() as usize];
            assert_eq!(
                (count, sum),
                (expected.0, (expected.0 > 0).then_some(expected.1))
            );
        }
        drop(warm);
        let partial_rows: usize = parts
            .iter()
            .map(|part| aggregate(std::slice::from_ref(part)).keys.len())
            .sum();
        let mut times = [0; 21];
        for elapsed in &mut times {
            let start = Instant::now();
            let result = black_box(aggregate(black_box(&parts)));
            *elapsed = start.elapsed().as_nanos();
            assert_eq!(result.keys.len(), groups as usize);
        }
        times.sort_unstable();
        println!("{groups} | {partial_rows} | {}", times[10]);
    }
}
