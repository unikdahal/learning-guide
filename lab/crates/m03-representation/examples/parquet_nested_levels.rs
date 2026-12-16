//! Teaching model for a nullable LIST of nullable INT32, not a Parquet byte codec.
type Record = Option<Vec<Option<i32>>>;

#[derive(Debug, PartialEq, Eq)]
struct Levels {
    r: Vec<u8>,
    d: Vec<u8>,
    values: Vec<i32>,
}

fn shred(records: &[Record]) -> Levels {
    let mut out = Levels {
        r: vec![],
        d: vec![],
        values: vec![],
    };
    for record in records {
        match record {
            None => {
                out.r.push(0);
                out.d.push(0);
            }
            Some(items) if items.is_empty() => {
                out.r.push(0);
                out.d.push(1);
            }
            Some(items) => {
                for (i, item) in items.iter().enumerate() {
                    out.r.push(u8::from(i != 0));
                    out.d.push(if item.is_some() { 3 } else { 2 });
                    if let Some(value) = item {
                        out.values.push(*value);
                    }
                }
            }
        }
    }
    out
}

// Decoder for the teaching model; rejects malformed streams.
fn assemble(levels: &Levels) -> Result<Vec<Record>, &'static str> {
    if levels.r.len() != levels.d.len() {
        return Err("unequal level lengths");
    }
    let mut records = Vec::new();
    let mut values = levels.values.iter().copied();
    for (&r, &d) in levels.r.iter().zip(&levels.d) {
        if r > 1 || d > 3 {
            return Err("level out of range");
        }
        if r == 0 {
            records.push(match d {
                0 => None,
                _ => Some(Vec::new()),
            });
        } else if d < 2 {
            return Err("continuation without element");
        }
        if d >= 2 {
            let items = records
                .last_mut()
                .and_then(Option::as_mut)
                .ok_or("missing list")?;
            if r == 1 && items.is_empty() {
                return Err("continuation of empty list");
            }
            items.push(if d == 3 {
                Some(values.next().ok_or("missing value")?)
            } else {
                None
            });
        }
    }
    if values.next().is_some() {
        return Err("extra physical value");
    }
    Ok(records)
}

fn main() {
    let records = vec![
        None,
        Some(vec![]),
        Some(vec![None, Some(7), Some(9)]),
        Some(vec![Some(4)]),
    ];
    let levels = shred(&records);
    assert_eq!(levels.r, [0, 0, 0, 1, 1, 0]);
    assert_eq!(levels.d, [0, 1, 2, 3, 3, 3]);
    assert_eq!(levels.values, [7, 9, 4]);
    assert_eq!(assemble(&levels), Ok(records));
    println!("{levels:?}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_fixture() {
        main();
    }

    #[test]
    fn exhaustive_small_round_trips() {
        let rows = [
            None,
            Some(vec![]),
            Some(vec![None]),
            Some(vec![Some(0)]),
            Some(vec![None, None]),
            Some(vec![Some(-7), None]),
            Some(vec![None, Some(9)]),
            Some(vec![Some(1), Some(1)]),
        ];
        assert_eq!(assemble(&shred(&[])), Ok(vec![]));
        for a in &rows {
            for b in &rows {
                for c in &rows {
                    let input = vec![a.clone(), b.clone(), c.clone()];
                    assert_eq!(assemble(&shred(&input)), Ok(input));
                }
            }
        }
    }

    #[test]
    fn malformed_streams() {
        for (r, d, values) in [
            (vec![1], vec![3], vec![1]),
            (vec![0, 1], vec![1, 3], vec![1]),
            (vec![0], vec![3], vec![]),
            (vec![0], vec![2], vec![1]),
            (vec![0], vec![], vec![]),
            (vec![0], vec![4], vec![]),
            (vec![2], vec![3], vec![1]),
        ] {
            assert!(assemble(&Levels { r, d, values }).is_err());
        }
    }
}
