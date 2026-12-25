//! Article: Sorting, clustering and Z-order. Count the files that min/max bounds cannot rule out.
//! Run from lab/: cargo run -p m18-table-formats --example layout
//!
//! 65,536 rows sit on a 256 by 256 grid, one per (x, y) pair, and are cut into 64 files of 1,024.

const SIDE: u32 = 256;
const PER_FILE: usize = 1024;

/// Interleave the bits of x and y: x7 y7 x6 y6 ... x0 y0.
fn z_order(x: u32, y: u32) -> u32 {
    (0..8).fold(0, |key, bit| {
        key | ((x >> bit) & 1) << (2 * bit + 1) | ((y >> bit) & 1) << (2 * bit)
    })
}

/// Position along a Hilbert curve, which never jumps between distant cells.
fn hilbert(mut x: u32, mut y: u32) -> u32 {
    let (mut key, mut s) = (0, SIDE / 2);
    while s > 0 {
        let (rx, ry) = (u32::from(x & s > 0), u32::from(y & s > 0));
        key += s * s * ((3 * rx) ^ ry);
        if ry == 0 {
            if rx == 1 {
                (x, y) = (SIDE - 1 - x, SIDE - 1 - y);
            }
            (x, y) = (y, x);
        }
        s /= 2;
    }
    key
}

/// A fixed scramble stands in for rows arriving in no useful order.
fn arrival(x: u32, y: u32) -> u32 {
    (x * SIDE + y)
        .wrapping_mul(0x9e37_79b1)
        .rotate_left(13)
        .wrapping_mul(0x85eb_ca6b)
}

/// Bounds of one file: x low, x high, y low, y high.
type Bounds = [u32; 4];

fn files(key: impl Fn(u32, u32) -> u32) -> Vec<Bounds> {
    let mut rows: Vec<(u32, u32)> = (0..SIDE)
        .flat_map(|x| (0..SIDE).map(move |y| (x, y)))
        .collect();
    rows.sort_by_key(|&(x, y)| key(x, y));
    rows.chunks(PER_FILE)
        .map(|file| {
            file.iter().fold([u32::MAX, 0, u32::MAX, 0], |b, &(x, y)| {
                [b[0].min(x), b[1].max(x), b[2].min(y), b[3].max(y)]
            })
        })
        .collect()
}

/// Average files kept over every possible value of the filtered columns.
fn kept(files: &[Bounds], on_x: bool, on_y: bool) -> f64 {
    let mut total = 0;
    for x in 0..SIDE {
        for y in 0..SIDE {
            total += files
                .iter()
                .filter(|b| {
                    (!on_x || (b[0]..=b[1]).contains(&x)) && (!on_y || (b[2]..=b[3]).contains(&y))
                })
                .count();
        }
    }
    total as f64 / f64::from(SIDE * SIDE)
}

type Layout = (&'static str, fn(u32, u32) -> u32);

const LAYOUTS: [Layout; 5] = [
    ("Arrival order", arrival),
    ("Sorted by x", |x, y| x * SIDE + (arrival(x, y) % SIDE)),
    ("Sorted by x, y", |x, y| x * SIDE + y),
    ("Z-order", z_order),
    ("Hilbert", hilbert),
];

fn main() {
    println!(
        "{:<16}{:>8}{:>8}{:>12}",
        "layout", "x = ?", "y = ?", "x and y = ?"
    );
    for (name, key) in LAYOUTS {
        let f = files(key);
        println!(
            "{name:<16}{:>8.1}{:>8.1}{:>12.1}",
            kept(&f, true, false),
            kept(&f, false, true),
            kept(&f, true, true)
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_visit_every_cell_once() {
        for key in [z_order, hilbert] {
            let mut seen: Vec<u32> = (0..SIDE)
                .flat_map(|x| (0..SIDE).map(move |y| key(x, y)))
                .collect();
            seen.sort_unstable();
            assert!(seen.into_iter().eq(0..SIDE * SIDE));
        }
    }

    #[test]
    fn hilbert_neighbours_touch() {
        let mut at = vec![(0, 0); (SIDE * SIDE) as usize];
        for x in 0..SIDE {
            for y in 0..SIDE {
                at[hilbert(x, y) as usize] = (x, y);
            }
        }
        assert!(
            at.windows(2)
                .all(|w| w[0].0.abs_diff(w[1].0) + w[0].1.abs_diff(w[1].1) == 1)
        );
    }

    #[test]
    fn sorting_helps_one_column_and_z_order_shares() {
        let sorted = files(LAYOUTS[2].1);
        assert_eq!(
            (kept(&sorted, true, false), kept(&sorted, false, true)),
            (1.0, 64.0)
        );
        let z = files(z_order);
        assert_eq!((kept(&z, true, false), kept(&z, false, true)), (8.0, 8.0));
    }
}
