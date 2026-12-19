//! Article: "Hash tables for joins: chaining vs open addressing" (programs from its "Worked example" and
//! "Costs" sections).
//! 1. Six build rows inserted into three 8-slot tables, with the toy hash key mod 8: a chained table, a
//!    linear-probing table with one slot per row, and a linear-chained table (one slot per distinct key, a chain
//!    of the rows with that key). Four lookups traced in each.
//! 2. Load factor: 2^21 slots filled to 25%..95% with unique keys, then 4,194,304 lookups that all hit (finding
//!    every match, as a join must, and stopping at the first match) and 4,194,304 that all miss, in each layout, counting slots or chain entries inspected and timing them; plus
//!    hashbrown (SwissTable, the table under DataFusion's join hash map) at its own load factor for reference.
//!
//! Run: cargo run --release -p m08-joins --example hash_tables
use std::collections::HashMap;
use std::hint::black_box;
use std::time::{Duration, Instant};

use labkit::timing::Summary;

/// splitmix64 of (i, k): a well-mixed 64-bit value for row i of stream k.
fn rand(i: u64, k: u64) -> u64 {
    let mut z = i
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(k.wrapping_mul(0xD1B5_4A32_D192_ED03));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn time<F: FnMut()>(runs: usize, mut f: F) -> Duration {
    let v: Vec<Duration> = (0..runs)
        .map(|_| {
            let t = Instant::now();
            f();
            t.elapsed()
        })
        .collect();
    Summary::of(&v).median
}

// ---------------------------------------------------------------- 1. the trace

const ROWS: [(&str, u64); 6] = [
    ("r1", 10),
    ("r2", 18),
    ("r3", 3),
    ("r4", 26),
    ("r5", 10),
    ("r6", 11),
];
const LOOKUPS: [u64; 4] = [10, 26, 34, 5];
const SLOTS: usize = 8;

fn trace() {
    let h = |k: u64| (k % SLOTS as u64) as usize;
    // Chained: heads per bucket, next per row (positions + 1; 0 = none).
    let mut heads = [0usize; SLOTS];
    let mut next = [0usize; ROWS.len()];
    for (i, (_, k)) in ROWS.iter().enumerate() {
        next[i] = heads[h(*k)];
        heads[h(*k)] = i + 1;
    }
    for (b, &head) in heads.iter().enumerate() {
        let mut chain = Vec::new();
        let mut c = head;
        while c != 0 {
            chain.push(format!("{}:{}", ROWS[c - 1].0, ROWS[c - 1].1));
            c = next[c - 1];
        }
        println!("TABLE chained | slot {b} | {}", chain.join(" "));
    }
    // Linear probing: one slot per row; a row goes to the first free slot at or after its home slot.
    let mut lp: [Option<usize>; SLOTS] = [None; SLOTS];
    for (i, (id, k)) in ROWS.iter().enumerate() {
        let mut s = h(*k);
        let mut path = vec![s];
        while lp[s].is_some() {
            s = (s + 1) % SLOTS;
            path.push(s);
        }
        lp[s] = Some(i);
        println!(
            "INSERT linear | {id} {k} | {}",
            path.iter()
                .map(|x| x.to_string())
                .collect::<Vec<_>>()
                .join(" ")
        );
    }
    for (s, e) in lp.iter().enumerate() {
        println!(
            "TABLE linear | slot {s} | {}",
            e.map(|i| format!("{}:{}", ROWS[i].0, ROWS[i].1))
                .unwrap_or_default()
        );
    }
    // Linear-chained: one slot per distinct key, found by linear probing; equal keys chained in that slot.
    let mut lc: [Option<(u64, Vec<usize>)>; SLOTS] = Default::default();
    for (i, (id, k)) in ROWS.iter().enumerate() {
        let mut s = h(*k);
        let mut path = vec![s];
        loop {
            match &mut lc[s] {
                Some((key, rows)) if *key == *k => {
                    rows.insert(0, i);
                    break;
                }
                Some(_) => {
                    s = (s + 1) % SLOTS;
                    path.push(s);
                }
                None => {
                    lc[s] = Some((*k, vec![i]));
                    break;
                }
            }
        }
        println!(
            "INSERT linchain | {id} {k} | {}",
            path.iter()
                .map(|x| x.to_string())
                .collect::<Vec<_>>()
                .join(" ")
        );
    }
    for (s, e) in lc.iter().enumerate() {
        let text = match e {
            Some((_, rows)) => rows
                .iter()
                .map(|&i| format!("{}:{}", ROWS[i].0, ROWS[i].1))
                .collect::<Vec<_>>()
                .join(" "),
            None => String::new(),
        };
        println!("TABLE linchain | slot {s} | {text}");
    }
    // Lookups: which slots or chain entries each layout inspects, and what it finds.
    for k in LOOKUPS {
        // chained: walk the bucket's chain, comparing every entry
        let mut seen = Vec::new();
        let mut found = Vec::new();
        let mut c = heads[h(k)];
        while c != 0 {
            seen.push(ROWS[c - 1].0);
            if ROWS[c - 1].1 == k {
                found.push(ROWS[c - 1].0);
            }
            c = next[c - 1];
        }
        println!(
            "LOOKUP chained | {k} | slot {} | inspects {} | finds {}",
            h(k),
            seen.join(" "),
            found.join(" ")
        );
        // linear probing: from the home slot until an empty slot, comparing every occupied slot
        let (mut s, mut seen, mut found, mut slots) = (h(k), Vec::new(), Vec::new(), Vec::new());
        while let Some(i) = lp[s] {
            slots.push(s.to_string());
            seen.push(ROWS[i].0);
            if ROWS[i].1 == k {
                found.push(ROWS[i].0);
            }
            s = (s + 1) % SLOTS;
        }
        slots.push(format!("{s}(empty)"));
        println!(
            "LOOKUP linear | {k} | slots {} | inspects {} | finds {}",
            slots.join(" "),
            seen.join(" "),
            found.join(" ")
        );
        // linear-chained: probe slots until the key's slot or an empty one; then the whole chain matches
        let (mut s, mut slots, mut found) = (h(k), Vec::new(), Vec::new());
        loop {
            match &lc[s] {
                Some((key, rows)) if *key == k => {
                    slots.push(s.to_string());
                    found = rows.iter().map(|&i| ROWS[i].0).collect();
                    break;
                }
                Some(_) => {
                    slots.push(s.to_string());
                    s = (s + 1) % SLOTS;
                }
                None => {
                    slots.push(format!("{s}(empty)"));
                    break;
                }
            }
        }
        println!(
            "LOOKUP linchain | {k} | slots {} | finds {}",
            slots.join(" "),
            found.join(" ")
        );
    }
}

// ---------------------------------------------------------------- 2. load factor

const CAP_BITS: u32 = 21;
const CAP: usize = 1 << CAP_BITS;
const LOOKUPS_N: usize = 4 * 1024 * 1024;

fn home(k: u64) -> usize {
    (k.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> (64 - CAP_BITS)) as usize
}

struct Chained {
    heads: Vec<u32>,
    next: Vec<u32>,
    keys: Vec<u64>,
}

impl Chained {
    fn build(keys: &[u64]) -> Self {
        let mut t = Chained {
            heads: vec![0; CAP],
            next: vec![0; keys.len()],
            keys: keys.to_vec(),
        };
        for (i, &k) in keys.iter().enumerate() {
            let b = home(k);
            t.next[i] = t.heads[b];
            t.heads[b] = i as u32 + 1;
        }
        t
    }
    /// (matches, entries inspected). With `all`, a lookup walks the whole chain, as a join must when the build
    /// side may hold the key more than once; without it, it stops at the first match.
    #[inline(never)]
    fn probe(&self, keys: &[u64], all: bool) -> (u64, u64) {
        let (mut hits, mut seen) = (0, 0);
        for &k in keys {
            let mut c = self.heads[home(k)];
            while c != 0 {
                let i = c as usize - 1;
                seen += 1;
                if self.keys[i] == k {
                    hits += 1;
                    if !all {
                        break;
                    }
                }
                c = self.next[i];
            }
        }
        (hits, seen)
    }
}

/// Linear probing: slot holds (key, row + 1); row 0 means empty.
struct Linear {
    slots: Vec<(u64, u32)>,
}

impl Linear {
    fn build(keys: &[u64]) -> Self {
        let mut t = Linear {
            slots: vec![(0, 0); CAP],
        };
        for (i, &k) in keys.iter().enumerate() {
            let mut s = home(k);
            while t.slots[s].1 != 0 {
                s = (s + 1) & (CAP - 1);
            }
            t.slots[s] = (k, i as u32 + 1);
        }
        t
    }
    /// (matches, occupied slots inspected). With `all`, a lookup continues to the next empty slot even after a
    /// match, as a join must when the build side may hold the key more than once; without it, it stops at the
    /// first match, which is only correct when build keys are known to be unique.
    #[inline(never)]
    fn probe(&self, keys: &[u64], all: bool) -> (u64, u64) {
        let (mut hits, mut seen) = (0, 0);
        for &k in keys {
            let mut s = home(k);
            loop {
                let (key, row) = self.slots[s];
                if row == 0 {
                    break;
                }
                seen += 1;
                if key == k {
                    hits += 1;
                    if !all {
                        break;
                    }
                }
                s = (s + 1) & (CAP - 1);
            }
        }
        (hits, seen)
    }
}

type FastMap<K, V> = HashMap<K, V, foldhash::fast::RandomState>;

fn load_factor(runs: usize) {
    println!(
        "\n== {CAP} slots, unique random keys, {LOOKUPS_N} lookups that all hit and {LOOKUPS_N} that all miss"
    );
    for pct in [25usize, 50, 75, 90, 95] {
        let n = CAP * pct / 100;
        let keys: Vec<u64> = (0..n as u64).map(|i| rand(i, 1)).collect();
        let hits: Vec<u64> = (0..LOOKUPS_N as u64)
            .map(|i| keys[(rand(i, 2) % n as u64) as usize])
            .collect();
        let misses: Vec<u64> = (0..LOOKUPS_N as u64).map(|i| rand(i, 3)).collect();
        let mut build_c = Vec::new();
        let mut build_l = Vec::new();
        let (mut c, mut l) = (None, None);
        for _ in 0..runs {
            let t = Instant::now();
            c = Some(black_box(Chained::build(&keys)));
            build_c.push(t.elapsed());
            let t = Instant::now();
            l = Some(black_box(Linear::build(&keys)));
            build_l.push(t.elapsed());
        }
        let (c, l) = (c.expect("built"), l.expect("built"));
        for (layout, build) in [("chained", &build_c), ("linear", &build_l)] {
            let probe = |keys: &[u64], all: bool| {
                if layout == "chained" {
                    c.probe(keys, all)
                } else {
                    l.probe(keys, all)
                }
            };
            let mut r_hit = (0, 0);
            let mut r_first = (0, 0);
            let mut r_miss = (0, 0);
            let t_hit = time(runs, || r_hit = black_box(probe(&hits, true)));
            let t_first = time(runs, || r_first = black_box(probe(&hits, false)));
            let t_miss = time(runs, || r_miss = black_box(probe(&misses, true)));
            assert_eq!(r_hit.0, LOOKUPS_N as u64, "every hit lookup finds its key");
            assert_eq!(r_first.0, LOOKUPS_N as u64);
            assert_eq!(r_miss.0, 0, "no miss lookup finds a key");
            let bytes = if layout == "chained" {
                CAP * 4 + n * 4 + n * 8
            } else {
                CAP * 16
            };
            let ns = |d: Duration| d.as_secs_f64() * 1e9 / LOOKUPS_N as f64;
            let avg = |x: u64| x as f64 / LOOKUPS_N as f64;
            println!(
                "LOAD {pct}% | {layout} | n {n} | build {:.2} ms | hit {:.2} ns, {:.3} inspected | hit, first match only {:.2} ns, {:.3} inspected | miss {:.2} ns, {:.3} inspected | {} bytes",
                Summary::of(build).median.as_secs_f64() * 1e3,
                ns(t_hit),
                avg(r_hit.1),
                ns(t_first),
                avg(r_first.1),
                ns(t_miss),
                avg(r_miss.1),
                bytes
            );
        }
        if pct == 50 {
            // hashbrown (std's HashMap) at its own load factor, for reference: it grows to stay under 87.5%.
            let mut build = Vec::new();
            let mut m = None;
            for _ in 0..runs {
                let t = Instant::now();
                let mut map: FastMap<u64, u32> =
                    FastMap::with_capacity_and_hasher(n, Default::default());
                for (i, &k) in keys.iter().enumerate() {
                    map.insert(k, i as u32);
                }
                build.push(t.elapsed());
                m = Some(black_box(map));
            }
            let m = m.expect("built");
            let mut h = 0;
            let t_hit = time(runs, || {
                h = black_box(hits.iter().filter(|k| m.contains_key(k)).count())
            });
            let mut x = 0;
            let t_miss = time(runs, || {
                x = black_box(misses.iter().filter(|k| m.contains_key(k)).count())
            });
            assert_eq!((h, x), (LOOKUPS_N, 0));
            println!(
                "LOAD hashbrown | n {n} | capacity {} | build {:.2} ms | hit {:.2} ns | miss {:.2} ns",
                m.capacity(),
                Summary::of(&build).median.as_secs_f64() * 1e3,
                t_hit.as_secs_f64() * 1e9 / LOOKUPS_N as f64,
                t_miss.as_secs_f64() * 1e9 / LOOKUPS_N as f64
            );
        }
    }
}

fn main() {
    trace();
    load_factor(5);
}
