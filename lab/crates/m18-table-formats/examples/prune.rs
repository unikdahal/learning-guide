//! Article: Manifest-level pruning. Plan a scan over 24 files from metadata alone.
//! Run from lab/: cargo run -p m18-table-formats --example prune
use m18_table_formats::{Table, fixture, int_bound};
use std::io::{Error, Result};
use std::ops::RangeInclusive;

const MICROS_PER_DAY: i64 = 86_400_000_000;
/// March 1 2026, as days since 1970-01-01.
const MARCH_1: i64 = 20_513;
const TS: i64 = 2;
const AMOUNT: i64 = 4;

/// A conjunction of closed ranges. None means no condition on that column.
#[derive(Default, Clone)]
struct Filter {
    ts: Option<RangeInclusive<i64>>,
    amount: Option<RangeInclusive<i64>>,
}

#[derive(Debug, Default, PartialEq)]
struct Funnel {
    manifests: usize,
    opened: usize,
    entries: usize,
    by_partition: usize,
    by_bounds: usize,
}

/// Can any value in [low, high] fall inside the wanted range? Missing bounds mean maybe.
fn overlaps(want: &RangeInclusive<i64>, low: Option<i64>, high: Option<i64>) -> bool {
    high.is_none_or(|h| h >= *want.start()) && low.is_none_or(|l| l <= *want.end())
}

fn plan(table: &Table, filter: &Filter) -> Result<Funnel> {
    let snapshot = table
        .current_snapshot()
        .ok_or_else(|| Error::other("no snapshot"))?;
    // Inclusive projection: a row in this ts range must live in one of these days.
    let days = filter
        .ts
        .as_ref()
        .map(|r| r.start().div_euclid(MICROS_PER_DAY)..=r.end().div_euclid(MICROS_PER_DAY));
    let mut funnel = Funnel::default();
    for manifest in table.manifests(snapshot)? {
        funnel.manifests += 1;
        let bound = |b: &Option<Vec<u8>>| b.as_deref().and_then(int_bound);
        let day = manifest.partitions.first();
        // 1. The manifest list: skip a manifest without opening it.
        if let (Some(want), Some(s)) = (&days, day)
            && !overlaps(want, bound(&s.lower), bound(&s.upper))
        {
            continue;
        }
        funnel.opened += 1;
        for entry in table.entries(&manifest)?.iter().filter(|e| e.status != 2) {
            funnel.entries += 1;
            // 2. The partition value of one file.
            let value = entry.partition["ts_day"].as_i64();
            if days
                .as_ref()
                .is_some_and(|want| !overlaps(want, value, value))
            {
                continue;
            }
            funnel.by_partition += 1;
            // 3. The column bounds of one file.
            let column = |id: i64, want: &Option<RangeInclusive<i64>>| {
                let get = |m: &std::collections::BTreeMap<i64, Vec<u8>>| {
                    m.get(&id).and_then(|b| int_bound(b))
                };
                want.as_ref()
                    .is_none_or(|w| overlaps(w, get(&entry.lower), get(&entry.upper)))
            };
            if column(TS, &filter.ts) && column(AMOUNT, &filter.amount) {
                funnel.by_bounds += 1;
            }
        }
    }
    Ok(funnel)
}

/// Hours [from, to) of one day in March 2026.
fn hours(day: i64, from: i64, to: i64) -> Option<RangeInclusive<i64>> {
    let midnight = (MARCH_1 + day - 1) * MICROS_PER_DAY;
    let hour = MICROS_PER_DAY / 24;
    Some(midnight + from * hour..=midnight + to * hour - 1)
}

fn cases() -> Vec<(&'static str, Filter)> {
    let from_150 = Some(150..=i64::MAX);
    vec![
        (
            "One day",
            Filter {
                ts: hours(5, 0, 24),
                amount: None,
            },
        ),
        (
            "Day and amount",
            Filter {
                ts: hours(5, 0, 24),
                amount: from_150.clone(),
            },
        ),
        (
            "Afternoon",
            Filter {
                ts: hours(5, 18, 24),
                amount: None,
            },
        ),
        (
            "Amount only",
            Filter {
                ts: None,
                amount: from_150,
            },
        ),
        (
            "Next month",
            Filter {
                ts: Some((MARCH_1 + 31) * MICROS_PER_DAY..=i64::MAX),
                amount: None,
            },
        ),
    ]
}

fn main() -> Result<()> {
    let table = Table::open(fixture("by_day"), "current.metadata.json")?;
    for (name, filter) in cases() {
        println!("{name}: {:?}", plan(&table, &filter)?);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same counts that PyIceberg 0.12.0 produced in recordings/prune.txt.
    #[test]
    fn funnel_matches_pyiceberg() {
        let table = Table::open(fixture("by_day"), "current.metadata.json").unwrap();
        let want = [
            (2, 6, 2, 2),
            (2, 6, 2, 1),
            (2, 6, 2, 0),
            (8, 24, 24, 12),
            (0, 0, 0, 0),
        ];
        for ((name, filter), (opened, entries, by_partition, by_bounds)) in
            cases().into_iter().zip(want)
        {
            let got = plan(&table, &filter).unwrap();
            let want = Funnel {
                manifests: 8,
                opened,
                entries,
                by_partition,
                by_bounds,
            };
            assert_eq!(got, want, "{name}");
        }
    }

    #[test]
    fn missing_bounds_keep_the_file() {
        assert!(overlaps(&(5..=9), None, None));
        assert!(overlaps(&(5..=9), None, Some(5)));
        assert!(!overlaps(&(5..=9), None, Some(4)));
    }
}
