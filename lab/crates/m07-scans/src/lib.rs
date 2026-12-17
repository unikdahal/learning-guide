//! Module 07 executable models: projection pushdown, zone maps, branchless filters, caching, limit pushdown,
//! range coalescing, and Bloom filter FPR estimation.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

/// Branchless selection-vector compaction: always writes `i`, advances cursor only when `pred` is true.
pub fn branchless_filter_gt(values: &[i64], threshold: i64) -> Vec<u32> {
    let mut sel = vec![0_u32; values.len()];
    let mut out = 0_usize;
    for (i, &v) in values.iter().enumerate() {
        sel[out] = i as u32;
        out += usize::from(v > threshold);
    }
    sel.truncate(out);
    sel
}

/// Converts a 32-bit selection vector into a packed 1-bit validity bitmap (LSB-first per byte).
pub fn selvec_to_bitmap(len: usize, sel: &[u32]) -> Vec<u8> {
    let mut bits = vec![0_u8; len.div_ceil(8)];
    for &idx in sel {
        let i = idx as usize;
        if i < len {
            bits[i / 8] |= 1_u8 << (i % 8);
        }
    }
    bits
}

/// Zone-map overlap check: missing bounds are conservatively kept (`true`).
pub fn zone_may_overlap(bounds: Option<(i64, i64)>, lo: i64, hi: i64) -> bool {
    match bounds {
        None => true,
        Some((min, max)) => !(max < lo || min > hi),
    }
}

/// Generation-pinned object cache key preventing stale-metadata corruption after overwrites.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CacheKey {
    pub path: String,
    pub generation: u64,
    pub start: u64,
    pub len: u64,
}

/// Bounded Top-K heap (`ORDER BY amount DESC, id ASC LIMIT k`) over nullable rows.
pub fn top_k_desc(rows: &[(u32, Option<i64>)], threshold: i64, k: usize) -> Vec<(u32, i64)> {
    if k == 0 {
        return Vec::new();
    }
    // Min-heap of `(amount, Reverse(id))` so the smallest qualifying amount (or largest tie ID) is evicted first.
    let mut heap: BinaryHeap<Reverse<(i64, Reverse<u32>)>> = BinaryHeap::with_capacity(k + 1);
    for &(id, amt) in rows {
        if let Some(v) = amt
            && v >= threshold
        {
            heap.push(Reverse((v, Reverse(id))));
            if heap.len() > k {
                heap.pop();
            }
        }
    }
    let mut out: Vec<(u32, i64)> = heap
        .into_iter()
        .map(|Reverse((v, Reverse(id)))| (id, v))
        .collect();
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    out
}

/// Projection pushdown byte accounting for a set of column chunks.
pub fn projection_bytes_read(chunks: &[(&str, usize)], required: &[&str], pushdown: bool) -> usize {
    chunks
        .iter()
        .filter(|(name, _)| !pushdown || required.contains(name))
        .map(|(_, bytes)| *bytes)
        .sum()
}

pub fn lookup_pinned_cache<'a>(
    cache: &'a HashMap<CacheKey, Vec<u8>>,
    path: &str,
    generation: u64,
    start: u64,
    len: u64,
) -> Option<&'a [u8]> {
    cache
        .get(&CacheKey {
            path: path.to_owned(),
            generation,
            start,
            len,
        })
        .map(Vec::as_slice)
}

/// Half-open byte range `[start, end)` for object-storage range coalescing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ByteRange {
    pub start: u64,
    pub end: u64,
}

/// Merge adjacent or nearby byte ranges when `gap <= max_gap` and merged span `<= max_span`.
pub fn coalesce_byte_ranges(
    mut ranges: Vec<ByteRange>,
    max_gap: u64,
    max_span: u64,
) -> Vec<ByteRange> {
    if ranges.is_empty() {
        return Vec::new();
    }
    ranges.sort_by_key(|r| (r.start, r.end));
    let mut out = Vec::with_capacity(ranges.len());
    let mut cur = ranges[0].clone();
    for next in ranges.into_iter().skip(1) {
        let gap = next.start.saturating_sub(cur.end);
        let merged_end = cur.end.max(next.end);
        let merged_span = merged_end.saturating_sub(cur.start);
        if gap <= max_gap && merged_span <= max_span {
            cur.end = merged_end;
        } else {
            out.push(cur);
            cur = next;
        }
    }
    out.push(cur);
    out
}

/// Theoretical Bloom filter false-positive rate `(1 - exp(-k * n / m))^k`.
pub fn bloom_false_positive_rate(bits_m: usize, distinct_n: usize, hashes_k: usize) -> f64 {
    if bits_m == 0 || hashes_k == 0 {
        return 1.0;
    }
    if distinct_n == 0 {
        return 0.0;
    }
    let exponent = -(hashes_k as f64) * (distinct_n as f64) / (bits_m as f64);
    (1.0 - exponent.exp()).powi(hashes_k as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn branchless_filter_and_bitmap_roundtrip() {
        let vals = [10, 55, 20, 80, 30, 95, 40, 50];
        let sel = branchless_filter_gt(&vals, 50);
        assert_eq!(sel, vec![1, 3, 5]);
        assert_eq!(selvec_to_bitmap(vals.len(), &sel), vec![0b0010_1010]);
    }

    #[test]
    fn zone_maps_prune_disjoint_and_keep_unknown() {
        assert!(!zone_may_overlap(Some((1, 4)), 6, 7));
        assert!(zone_may_overlap(Some((5, 8)), 6, 7));
        assert!(zone_may_overlap(None, 6, 7));
    }

    #[test]
    fn generation_pinned_cache_rejects_stale_overwrite() {
        let mut cache = HashMap::new();
        cache.insert(
            CacheKey {
                path: "orders.parquet".into(),
                generation: 1,
                start: 0,
                len: 64,
            },
            vec![1, 2, 3],
        );
        assert!(lookup_pinned_cache(&cache, "orders.parquet", 1, 0, 64).is_some());
        assert!(lookup_pinned_cache(&cache, "orders.parquet", 2, 0, 64).is_none());
    }

    #[test]
    fn top_k_heap_matches_article_fixture() {
        let rows = [
            (1, Some(5)),
            (2, None),
            (3, Some(40)),
            (4, Some(8)),
            (5, Some(70)),
            (6, Some(60)),
            (7, Some(100)),
            (8, Some(0)),
        ];
        assert_eq!(top_k_desc(&rows, 30, 3), vec![(7, 100), (5, 70), (6, 60)]);
    }

    #[test]
    fn projection_pushdown_skips_unused_chunks() {
        let chunks = [("id", 16), ("amount", 16), ("status", 8), ("note", 80)];
        assert_eq!(
            projection_bytes_read(&chunks, &["amount", "status"], true),
            24
        );
        assert_eq!(
            projection_bytes_read(&chunks, &["amount", "status"], false),
            120
        );
    }

    #[test]
    fn coalescing_merges_small_gaps_and_respects_max_span() {
        let input = vec![
            ByteRange {
                start: 1000,
                end: 1200,
            },
            ByteRange {
                start: 100,
                end: 300,
            },
            ByteRange {
                start: 350,
                end: 500,
            },
            ByteRange {
                start: 540,
                end: 950,
            },
        ];
        let merged = coalesce_byte_ranges(input, 64, 500);
        assert_eq!(
            merged,
            vec![
                ByteRange {
                    start: 100,
                    end: 500
                },
                ByteRange {
                    start: 540,
                    end: 950
                },
                ByteRange {
                    start: 1000,
                    end: 1200
                },
            ]
        );
    }

    #[test]
    fn bloom_fpr_decreases_with_more_bits_per_key() {
        let fpr_8 = bloom_false_positive_rate(8_000, 1_000, 6);
        let fpr_12 = bloom_false_positive_rate(12_000, 1_000, 8);
        assert!(fpr_8 > 0.01 && fpr_8 < 0.03);
        assert!(fpr_12 < fpr_8);
    }
}
