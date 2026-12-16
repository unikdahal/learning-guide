//! Logical pruning model for Article 03.15, not an ORC/Parquet decoder.
use std::ops::Range;

const IDS: [i32; 8] = [1, 2, 3, 4, 5, 6, 7, 8];
const AMOUNTS: [i32; 8] = [10, 20, 30, 40, 50, 60, 70, 80];

fn may_match(bounds: Option<(i32, i32)>, lo: i32, hi: i32) -> bool {
    bounds.is_none_or(|(min, max)| min <= hi && max >= lo)
}

fn candidates(groups: &[Range<usize>], lo: i32, hi: i32, stats: bool) -> Vec<usize> {
    groups
        .iter()
        .filter(|g| {
            let values = &IDS[g.start..g.end];
            let bounds = if stats {
                values
                    .iter()
                    .min()
                    .zip(values.iter().max())
                    .map(|(&a, &b)| (a, b))
            } else {
                None
            };
            may_match(bounds, lo, hi)
        })
        .flat_map(|g| g.clone())
        .collect()
}

fn exact(rows: &[usize], lo: i32, hi: i32) -> Vec<i32> {
    rows.iter()
        .copied()
        .filter(|&i| (lo..=hi).contains(&IDS[i]))
        .map(|i| AMOUNTS[i])
        .collect()
}

fn coarse() -> [Range<usize>; 2] {
    [0..4, 4..8]
}

fn orc() -> [Range<usize>; 4] {
    [0..2, 2..4, 4..6, 6..8]
}

fn parquet() -> [Range<usize>; 4] {
    [0..3, 3..4, 4..7, 7..8]
}

fn main() {
    let coarse = candidates(&coarse(), 5, 6, true);
    let orc = candidates(&orc(), 5, 6, true);
    let parquet = candidates(&parquet(), 5, 6, true);
    assert_eq!(coarse.len(), 4);
    assert_eq!(orc.len(), 2);
    assert_eq!(parquet.len(), 3);
    assert_eq!(exact(&orc, 5, 6), vec![50, 60]);
    assert_eq!(exact(&parquet, 5, 6), vec![50, 60]);
    println!("Candidates: coarse 4, ORC 2, Parquet 3; exact amounts [50, 60]");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_matches_diagram() {
        main();
    }

    #[test]
    fn all_inclusive_ranges_preserve_exact_results() {
        let all: Vec<usize> = (0..IDS.len()).collect();
        for lo in -1..=10 {
            for hi in lo..=10 {
                let expected = exact(&all, lo, hi);
                for groups in [&coarse()[..], &orc()[..], &parquet()[..]] {
                    let kept = candidates(groups, lo, hi, true);
                    assert_eq!(exact(&kept, lo, hi), expected, "range {lo}..={hi}");
                }
            }
        }
    }

    #[test]
    fn absent_stats_keep_every_row() {
        let kept = candidates(&orc(), 5, 6, false);
        assert_eq!(kept, (0..IDS.len()).collect::<Vec<_>>());
        assert_eq!(exact(&kept, 5, 6), vec![50, 60]);
    }
}
