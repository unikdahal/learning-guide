//! Comparison sorts vs radix sort. Benchmark both algorithms on the same signed keys.
//! Run from lab/: cargo run --release -p m10-sorting-windows --example digits -- --bench
use std::{hint::black_box, time::Instant};

pub trait Signed: Copy + Ord + std::fmt::Debug + std::fmt::Display {
    fn from_bits(x: u64) -> Self;
    fn digit(self, pass: usize) -> usize;
}
impl Signed for i32 {
    fn from_bits(x: u64) -> Self {
        x as i32
    }
    fn digit(self, pass: usize) -> usize {
        let ordered = (self as u32) ^ (1 << 31);
        ((ordered >> (8 * pass)) & 255) as usize
    }
}
impl Signed for i64 {
    fn from_bits(x: u64) -> Self {
        x as i64
    }
    fn digit(self, pass: usize) -> usize {
        let ordered = (self as u64) ^ (1 << 63);
        ((ordered >> (8 * pass)) & 255) as usize
    }
}

pub fn radix<T: Signed>(values: &mut [T], scratch: &mut [T], trace: bool) {
    assert_eq!(values.len(), scratch.len());
    let (mut src, mut dst) = (&mut *values, &mut *scratch);
    for pass in 0..size_of::<T>() {
        let mut next = [0usize; 256];
        for &key in src.iter() {
            next[key.digit(pass)] += 1;
        }
        let mut offset = 0;
        for slot in &mut next {
            let count = *slot;
            *slot = offset;
            offset += count;
        }
        for &key in src.iter() {
            let pos = &mut next[key.digit(pass)];
            dst[*pos] = key;
            *pos += 1;
        }
        std::mem::swap(&mut src, &mut dst);
        if trace {
            println!(
                "Byte {pass}: {}",
                src.iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(" ")
            );
        }
    }
    assert!(size_of::<T>().is_multiple_of(2));
}

fn measure<T: Signed>(name: &str, input: &[T]) {
    let mut expected = input.to_vec();
    expected.sort_unstable();
    let mut scratch = input.to_vec();
    let mut values = input.to_vec();
    radix(&mut values, &mut scratch, false);
    assert_eq!(values, expected);
    let mut times = [Vec::with_capacity(21), Vec::with_capacity(21)];
    for trial in 0..21 {
        for turn in 0..2 {
            let method = (trial + turn) % 2;
            values.copy_from_slice(input);
            let start = Instant::now();
            if method == 0 {
                black_box(&mut values).sort_unstable();
            } else {
                radix(black_box(&mut values), black_box(&mut scratch), false);
            }
            times[method].push(start.elapsed().as_nanos());
            assert_eq!(values, expected);
        }
    }
    for row in &mut times {
        row.sort_unstable();
    }
    println!(
        "{name} | {} | {} | {}",
        size_of::<T>(),
        times[0][10],
        times[1][10]
    );
}

fn suite<T: Signed>() {
    let mut x = 42u64;
    let mut values = (0..1048576)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            T::from_bits(x)
        })
        .collect::<Vec<_>>();
    measure("Mixed", &values);
    values.sort_unstable();
    measure("Ordered", &values);
    values.reverse();
    measure("Reverse", &values);
    println!(
        "Adjacent equal pairs at width {}: {}",
        size_of::<T>(),
        values.windows(2).filter(|pair| pair[0] == pair[1]).count()
    );
    for (i, key) in values.iter_mut().enumerate() {
        *key = T::from_bits((1048576 - i) as u64);
    }
    measure("Strict", &values);
    values[1] = values[0];
    measure("One tie", &values);
    for (i, key) in values.iter_mut().enumerate() {
        *key = T::from_bits((i % 8) as u64);
    }
    measure("Repeats", &values);
}

pub fn bench() {
    if cfg!(debug_assertions) {
        panic!("run with --release");
    }
    println!("Keys: 1048576, median of 21 trials");
    println!("Input | Bytes | Comparison ns | Radix ns");
    suite::<i32>();
    suite::<i64>();
}
