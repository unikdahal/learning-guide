//! Article: "General-purpose compression" (program from the "In Rust" section).
//!
//!     cargo run --release -p m03-representation --example crossover

struct Codec {
    name: &'static str,
    file_mb: f64,   // size of the lab's file with this codec
    decode_ms: f64, // decompress + decode, file already in memory, one core
}

const MEASURED: [Codec; 6] = [
    Codec {
        name: "none",
        file_mb: 39.68,
        decode_ms: 37.3,
    },
    Codec {
        name: "snappy",
        file_mb: 24.80,
        decode_ms: 94.9,
    },
    Codec {
        name: "lz4_raw",
        file_mb: 24.80,
        decode_ms: 73.7,
    },
    Codec {
        name: "zstd(1)",
        file_mb: 12.78,
        decode_ms: 84.8,
    },
    Codec {
        name: "zstd(9)",
        file_mb: 12.71,
        decode_ms: 84.6,
    },
    Codec {
        name: "gzip(6)",
        file_mb: 14.78,
        decode_ms: 116.8,
    },
];

/// Time to fetch the file at `mb_per_s` and decode it with `cores` cores working in parallel.
fn read_ms(c: &Codec, mb_per_s: f64, cores: f64) -> f64 {
    c.file_mb / mb_per_s * 1000.0 + c.decode_ms / cores
}

/// Bandwidth above which `a` (larger, cheaper to decode) beats `b` (smaller, costlier).
fn crossover_mb_per_s(a: &Codec, b: &Codec, cores: f64) -> f64 {
    (a.file_mb - b.file_mb) / ((b.decode_ms - a.decode_ms) / cores) * 1000.0
}

fn main() {
    for (bw, cores) in [(100.0, 1.0), (2000.0, 1.0), (2000.0, 8.0)] {
        let best = MEASURED
            .iter()
            .min_by(|a, b| read_ms(a, bw, cores).total_cmp(&read_ms(b, bw, cores)))
            .unwrap();
        println!(
            "{bw:>5} MB/s, {cores} core(s): fastest is {:<8} at {:.0} ms",
            best.name,
            read_ms(best, bw, cores)
        );
    }
    let (none, zstd) = (&MEASURED[0], &MEASURED[3]);
    for cores in [1.0, 8.0] {
        println!(
            "uncompressed beats zstd(1) above {:.0} MB/s with {cores} core(s)",
            crossover_mb_per_s(none, zstd, cores)
        );
    }
}
