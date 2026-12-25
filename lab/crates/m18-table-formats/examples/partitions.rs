//! Article: Hidden partitioning and partition evolution. The partition transforms from scratch.
//! Run from lab/: cargo run -p m18-table-formats --example partitions

/// 32-bit Murmur3, x86 variant, seed 0. The spec fixes this so every engine agrees on buckets.
fn murmur3(bytes: &[u8]) -> u32 {
    let mix = |mut k: u32| {
        k = k.wrapping_mul(0xcc9e_2d51).rotate_left(15);
        k.wrapping_mul(0x1b87_3593)
    };
    let mut hash = 0_u32;
    let mut words = bytes.chunks_exact(4);
    for word in &mut words {
        hash ^= mix(u32::from_le_bytes(word.try_into().expect("four bytes")));
        hash = hash
            .rotate_left(13)
            .wrapping_mul(5)
            .wrapping_add(0xe654_6b64);
    }
    let tail = words.remainder();
    if !tail.is_empty() {
        let mut word = [0; 4];
        word[..tail.len()].copy_from_slice(tail);
        hash ^= mix(u32::from_le_bytes(word));
    }
    hash ^= bytes.len() as u32;
    hash = (hash ^ (hash >> 16)).wrapping_mul(0x85eb_ca6b);
    hash = (hash ^ (hash >> 13)).wrapping_mul(0xc2b2_ae35);
    hash ^ (hash >> 16)
}

/// Drop the sign bit before the remainder, so the bucket is never negative.
fn bucket(bytes: &[u8], n: u32) -> u32 {
    (murmur3(bytes) & 0x7fff_ffff) % n
}

/// An int is hashed as a long, which is what lets an int column grow into a long later.
fn bucket_long(value: i64, n: u32) -> u32 {
    bucket(&value.to_le_bytes(), n)
}

fn truncate(value: i64, width: i64) -> i64 {
    value - value.rem_euclid(width)
}

/// Days since 1970-01-01 to (year, month), by Howard Hinnant's civil calendar algorithm.
fn year_month(days: i64) -> (i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month)
}

fn day(micros: i64) -> i64 {
    micros.div_euclid(86_400_000_000)
}

fn month(micros: i64) -> i64 {
    let (y, m) = year_month(day(micros));
    (y - 1970) * 12 + m - 1
}

fn main() {
    // 2026-03-05 18:30:00 UTC
    let ts = (20_517 * 86_400 + 18 * 3600 + 30 * 60) * 1_000_000;
    println!("month {}  day {}", month(ts), day(ts));
    println!("bucket[16](34) = {}", bucket_long(34, 16));
    println!("bucket[16]('iceberg') = {}", bucket(b"iceberg", 16));
    println!("truncate[10](-1) = {}", truncate(-1, 10));
    // One predicate, two specs. Each file is tested with the rule it was written under.
    let since = (20_491 * 86_400) * 1_000_000; // 2026-02-07
    println!(
        "ts >= 2026-02-07 becomes month >= {} or day >= {}",
        month(since),
        day(since)
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Test values from Appendix B of the Iceberg spec.
    #[test]
    fn hashes_match_the_spec() {
        assert_eq!(murmur3(&34_i64.to_le_bytes()), 2_017_239_379);
        assert_eq!(murmur3(b"iceberg"), 1_210_000_089);
    }

    /// Values printed by PyIceberg 0.12.0 in recordings/partitions.txt.
    #[test]
    fn transforms_match_pyiceberg() {
        let ts = (20_517 * 86_400 + 18 * 3600 + 30 * 60) * 1_000_000;
        assert_eq!((month(ts), day(ts)), (674, 20_517));
        assert_eq!((bucket_long(34, 4), bucket_long(34, 16)), (3, 3));
        assert_eq!(bucket(b"iceberg", 16), 9);
        assert_eq!(truncate(-1, 10), -10);
        // One microsecond before 1970 belongs to the day before.
        assert_eq!((month(-1), day(-1)), (-1, -1));
    }
}
