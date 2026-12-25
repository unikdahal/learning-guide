//! Article: Apache Hudi. Merge a base file with its logs by record key and ordering field.
//! Run from lab/: cargo run -p m18-table-formats --example hudi_merge
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Order {
    id: u32,
    amount: i64,
    /// The ordering field: which version of a key is newest, whatever order they arrive in.
    ts: u32,
}

const fn order(id: u32, amount: i64, ts: u32) -> Order {
    Order { id, amount, ts }
}

struct FileSlice<'a> {
    base: &'a [Order],
    logs: Vec<&'a [Order]>,
}

impl FileSlice<'_> {
    fn read(&self) -> Vec<Order> {
        let mut rows: BTreeMap<u32, Order> = self.base.iter().map(|o| (o.id, *o)).collect();
        for new in self.logs.iter().copied().flatten() {
            let kept = rows.entry(new.id).or_insert(*new);
            // On a tie the later commit wins.
            if new.ts >= kept.ts {
                *kept = *new;
            }
        }
        rows.into_values().collect()
    }
}

const BASE: [Order; 4] = [
    order(1, 101, 1),
    order(2, 102, 1),
    order(3, 103, 1),
    order(4, 104, 1),
];
const UPSERT: [Order; 1] = [order(2, 202, 2)];
const LATE: [Order; 1] = [order(2, 52, 1)];

fn main() {
    let slice = FileSlice {
        base: &BASE,
        logs: vec![&UPSERT, &LATE],
    };
    println!(
        "before compaction: {:?}",
        slice
            .read()
            .iter()
            .map(|o| (o.id, o.amount))
            .collect::<Vec<_>>()
    );
    let base = slice.read();
    let compacted = FileSlice {
        base: &base,
        logs: vec![],
    };
    assert_eq!(slice.read(), compacted.read());
    println!("after compaction:  1 base file, 0 logs, same rows");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The amounts hudi-rs 0.7.0 returned for file group 1 in recordings/hudi_table.txt.
    #[test]
    fn a_late_event_does_not_win() {
        let slice = FileSlice {
            base: &BASE,
            logs: vec![&UPSERT, &LATE],
        };
        let amounts: Vec<_> = slice.read().iter().map(|o| o.amount).collect();
        assert_eq!(amounts, [101, 202, 103, 104]);
    }

    #[test]
    fn log_order_matters_only_for_ties() {
        let logs = |logs| FileSlice { base: &BASE, logs }.read();
        assert_eq!(logs(vec![&UPSERT, &LATE]), logs(vec![&LATE, &UPSERT]));
        let tie = [order(2, 303, 2)];
        assert_ne!(logs(vec![&UPSERT, &tie]), logs(vec![&tie, &UPSERT]));
    }
}
