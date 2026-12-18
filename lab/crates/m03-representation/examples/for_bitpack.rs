//! Article: "Lightweight encodings" (program from the "In Rust" section).
//!
//!     cargo run --release -p m03-representation --example for_bitpack

/// Encodes a block: subtract the minimum, then pack each difference in `width` bits.
fn for_encode(values: &[u64]) -> (u64, u32, Vec<u64>) {
    let min = values.iter().copied().min().unwrap_or(0);
    let max = values.iter().copied().max().unwrap_or(0);
    let width = 64 - (max - min).leading_zeros(); // bits for the largest difference
    let mut words = vec![0u64; (values.len() * width as usize).div_ceil(64)];
    if width > 0 {
        for (i, v) in values.iter().enumerate() {
            let (d, bit) = (v - min, i * width as usize);
            let (w, s) = (bit / 64, bit % 64);
            words[w] |= d << s;
            if s + width as usize > 64 {
                words[w + 1] |= d >> (64 - s); // the high bits spill into the next word
            }
        }
    }
    (min, width, words)
}

/// Decodes value i alone: random access is arithmetic, no scan from the block start.
fn for_get(min: u64, width: u32, words: &[u64], i: usize) -> u64 {
    if width == 0 {
        return min; // every value equals the minimum
    }
    let (bit, w) = (i * width as usize, i * width as usize / 64);
    let s = bit % 64;
    let mut d = words[w] >> s;
    if s + width as usize > 64 {
        d |= words[w + 1] << (64 - s);
    }
    let mask = if width == 64 {
        u64::MAX
    } else {
        (1 << width) - 1
    };
    min + (d & mask)
}

fn main() {
    // Prices in cents between 10,000 and 10,500: 501 possible values.
    let prices: Vec<u64> = (0..1024).map(|i| 10_000 + (i * 37) % 501).collect();
    let (min, width, words) = for_encode(&prices);
    assert_eq!((min, width), (10_000, 9));
    assert_eq!(words.len(), 144); // 1,024 values x 9 bits = 9,216 bits, against 1,024 words plain
    for (i, &p) in prices.iter().enumerate() {
        assert_eq!(for_get(min, width, &words, i), p);
    }
    println!(
        "1024 prices in {} bytes instead of {}",
        words.len() * 8,
        prices.len() * 8
    );
}
