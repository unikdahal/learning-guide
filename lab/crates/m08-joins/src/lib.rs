//! Module 08 executable models: block nested loop, index nested loop, sort-merge join,
//! open-addressing hash join, null-aware anti join, ASOF join, and range sweep join.

use std::cmp::Ordering;
use std::collections::HashSet;

/// Block nested loop equi-join returning `(outer_id, inner_id)` pairs and inner-scan pass count.
pub fn block_nested_loop_eq(
    outer: &[(char, Option<i64>)],
    inner: &[(char, Option<i64>)],
    block_cap: usize,
) -> (Vec<(char, char)>, usize) {
    let cap = block_cap.max(1);
    let mut out = Vec::new();
    let mut passes = 0_usize;
    for chunk in outer.chunks(cap) {
        if inner.is_empty() {
            continue;
        }
        passes += 1;
        for &(oid, okey) in chunk {
            if let Some(ok) = okey {
                for &(iid, ikey) in inner {
                    if ikey == Some(ok) {
                        out.push((oid, iid));
                    }
                }
            }
        }
    }
    (out, passes)
}

/// Index nested loop LEFT JOIN using lower-bound binary search on a sorted inner index `(key, id, amount)`.
pub fn index_left_join(
    outer: &[(&str, Option<i64>)],
    sorted_inner: &[(i64, &str, i64)],
    min_amount: i64,
) -> Vec<(String, Option<String>)> {
    let mut out = Vec::new();
    for &(oid, okey) in outer {
        let mut matched = false;
        if let Some(k) = okey {
            let start = sorted_inner.partition_point(|&(ik, _, _)| ik < k);
            for &(ik, iid, amt) in &sorted_inner[start..] {
                if ik != k {
                    break;
                }
                if amt >= min_amount {
                    out.push((oid.to_owned(), Some(iid.to_owned())));
                    matched = true;
                }
            }
        }
        if !matched {
            out.push((oid.to_owned(), None));
        }
    }
    out
}

/// Sort-merge inner equi-join over `(key, id)` slices with duplicate-group mark-and-rewind.
pub fn sort_merge_join_eq(left: &[(i64, char)], right: &[(i64, char)]) -> Vec<(char, char)> {
    let mut l = left.to_vec();
    let mut r = right.to_vec();
    l.sort_by_key(|&(k, _)| k);
    r.sort_by_key(|&(k, _)| k);

    let mut out = Vec::new();
    let (mut i, mut j) = (0_usize, 0_usize);
    while i < l.len() && j < r.len() {
        match l[i].0.cmp(&r[j].0) {
            Ordering::Less => i += 1,
            Ordering::Greater => j += 1,
            Ordering::Equal => {
                let key = l[i].0;
                let mut r_end = j;
                while r_end < r.len() && r[r_end].0 == key {
                    r_end += 1;
                }
                while i < l.len() && l[i].0 == key {
                    for &(_, rid) in &r[j..r_end] {
                        out.push((l[i].1, rid));
                    }
                    i += 1;
                }
                j = r_end;
            }
        }
    }
    out
}

/// Open-addressing linear-probe hash join (build on `build`, probe with `probe`).
/// Returns `(matched_pairs, total_slot_probes)`.
pub fn linear_probe_join(
    build: &[(i64, char)],
    probe: &[(i64, char)],
) -> (Vec<(char, char)>, usize) {
    let cap = (build.len().max(1) * 2).next_power_of_two();
    let mask = cap - 1;
    let mut table: Vec<Option<(i64, char)>> = vec![None; cap];

    let hash_key = |k: i64| -> usize {
        let x = (k as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        ((x ^ (x >> 32)) as usize) & mask
    };

    for &(k, bid) in build {
        let mut slot = hash_key(k);
        while table[slot].is_some() {
            slot = (slot + 1) & mask;
        }
        table[slot] = Some((k, bid));
    }

    let mut out = Vec::new();
    let mut probes = 0_usize;
    for &(k, pid) in probe {
        let mut slot = hash_key(k);
        loop {
            probes += 1;
            match table[slot] {
                None => break,
                Some((bk, bid)) => {
                    if bk == k {
                        out.push((pid, bid));
                    }
                    slot = (slot + 1) & mask;
                }
            }
        }
    }
    (out, probes)
}

/// Single-column Null-Aware Anti Join (`probe.k NOT IN (SELECT build.k)`).
pub fn null_aware_anti_join(probe: &[Option<i64>], build: &[Option<i64>]) -> Vec<Option<i64>> {
    if build.is_empty() {
        return probe.to_vec();
    }
    let mut set = HashSet::with_capacity(build.len());
    for &b in build {
        match b {
            None => return Vec::new(), // Any NULL in build short-circuits NOT IN to 0 rows
            Some(v) => {
                set.insert(v);
            }
        }
    }
    probe
        .iter()
        .copied()
        .filter(|p| match p {
            None => false, // NULL probe key is suppressed when build is non-empty
            Some(v) => !set.contains(v),
        })
        .collect()
}

/// Backward ASOF join on pre-sorted ascending timestamps: matches each trade to the latest quote
/// with `quote <= trade` and `trade - quote <= tolerance`.
pub fn asof_join_backward(trades: &[i64], quotes: &[i64], tolerance: i64) -> Vec<Option<usize>> {
    let mut out = Vec::with_capacity(trades.len());
    let mut j = 0_usize;
    for &t in trades {
        while j + 1 < quotes.len() && quotes[j + 1] <= t {
            j += 1;
        }
        if !quotes.is_empty() && quotes[j] <= t && t - quotes[j] <= tolerance {
            out.push(Some(j));
        } else {
            out.push(None);
        }
    }
    out
}

/// Sorted-interval range join: matches point `t` against half-open `[lo, hi)` or closed `[lo, hi]` intervals.
pub fn range_sweep_join(
    points: &[(&str, Option<i64>)],
    intervals: &[(&str, i64, i64)],
    inclusive: bool,
) -> Vec<(String, String)> {
    let mut by_start: Vec<(&str, i64, i64)> = intervals.to_vec();
    by_start.sort_by_key(|&(_, lo, _)| lo);
    let mut out = Vec::new();
    for &(pid, pt) in points {
        let Some(t) = pt else { continue };
        for &(wid, lo, hi) in &by_start {
            if lo > t {
                break;
            }
            let ok = if inclusive { hi >= t } else { hi > t };
            if ok {
                out.push((pid.to_owned(), wid.to_owned()));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_nested_loop_reduces_passes_with_identical_bag() {
        let l = [('A', Some(2)), ('B', Some(1)), ('C', None)];
        let r = [('X', Some(2)), ('Y', Some(2)), ('Z', Some(3))];
        let (p1, passes1) = block_nested_loop_eq(&l, &r, 1);
        let (p2, passes2) = block_nested_loop_eq(&l, &r, 2);
        assert_eq!(p1, vec![('A', 'X'), ('A', 'Y')]);
        assert_eq!(p1, p2);
        assert_eq!(passes1, 3);
        assert_eq!(passes2, 2);
    }

    #[test]
    fn index_left_join_enumerates_duplicates_and_null_pads_misses() {
        let outer = [
            ("O1", Some(20)),
            ("O2", Some(10)),
            ("O3", Some(30)),
            ("O4", None),
            ("O5", Some(40)),
        ];
        let inner = [
            (10, "I1", 90),
            (20, "I2", 40),
            (20, "I3", 70),
            (40, "I4", 20),
        ];
        let res = index_left_join(&outer, &inner, 50);
        assert_eq!(
            res,
            vec![
                ("O1".into(), Some("I3".into())),
                ("O2".into(), Some("I1".into())),
                ("O3".into(), None),
                ("O4".into(), None),
                ("O5".into(), None),
            ]
        );
    }

    #[test]
    fn sort_merge_join_emits_full_duplicate_cartesian_product() {
        let l = [(2, 'A'), (2, 'B'), (1, 'C')];
        let r = [(2, 'X'), (2, 'Y'), (3, 'Z')];
        let res = sort_merge_join_eq(&l, &r);
        assert_eq!(res, vec![('A', 'X'), ('A', 'Y'), ('B', 'X'), ('B', 'Y')]);
    }

    #[test]
    fn linear_probe_hash_join_matches_duplicates_and_counts_probes() {
        let build = [(10, 'X'), (10, 'Y'), (20, 'Z')];
        let probe = [(10, 'A'), (30, 'B'), (20, 'C')];
        let (pairs, probes) = linear_probe_join(&build, &probe);
        assert_eq!(pairs, vec![('A', 'X'), ('A', 'Y'), ('C', 'Z')]);
        assert!(probes >= probe.len());
    }

    #[test]
    fn null_aware_anti_join_matches_sql_not_in_semantics() {
        let probe = [Some(1), Some(2), None, Some(3)];
        assert_eq!(null_aware_anti_join(&probe, &[]), probe.to_vec());
        assert_eq!(
            null_aware_anti_join(&probe, &[Some(2), None]),
            Vec::<Option<i64>>::new()
        );
        assert_eq!(
            null_aware_anti_join(&probe, &[Some(2)]),
            vec![Some(1), Some(3)]
        );
    }

    #[test]
    fn asof_join_backward_respects_tolerance_and_monotonic_cursor() {
        let trades = [10, 15, 22];
        let quotes = [8, 12, 21];
        assert_eq!(
            asof_join_backward(&trades, &quotes, 5),
            vec![Some(0), Some(1), Some(2)]
        );
        assert_eq!(
            asof_join_backward(&trades, &quotes, 1),
            vec![None, None, Some(2)]
        );
    }

    #[test]
    fn range_sweep_distinguishes_half_open_and_closed_boundaries() {
        let pts = [("P2", Some(5)), ("P5", None)];
        let wins = [
            ("A", 1, 5),
            ("B", 3, 12),
            ("C", 5, 10),
            ("D", 5, 10),
            ("E", 8, 9),
        ];
        let half = range_sweep_join(&pts, &wins, false);
        assert_eq!(half.len(), 3); // B, C, D
        let closed = range_sweep_join(&pts, &wins, true);
        assert_eq!(closed.len(), 4); // A, B, C, D
    }
}
