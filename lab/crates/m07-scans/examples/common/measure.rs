//! Article: Branchless filter evaluation. Measure both kernels in isolation.
//! Run from lab/: python3 crates/m07-scans/python/branches.py
mod compact;
use compact::{CASES, conditional, pattern, predicated};
use std::hint::black_box;
use std::time::Instant;

fn main() {
    for label in CASES {
        let mask = pattern(label, 1 << 22);
        let mut out = vec![0; mask.len()];
        let used = conditional(&mask, &mut out);
        let expected = out[..used].to_vec();
        out.fill(u32::MAX);
        let kept = predicated(&mask, &mut out);
        assert_eq!(expected, out[..kept]);
        println!("=== {label}");
        println!("{} flags, {kept} matches", mask.len());
        let mut times = [Vec::new(), Vec::new()];
        for trial in 0..31 {
            for k in [trial % 2, 1 - trial % 2] {
                let kernel = [conditional, predicated][k];
                let start = Instant::now();
                let n = kernel(black_box(&mask), black_box(&mut out));
                black_box(&out[..n]);
                let elapsed = start.elapsed().as_nanos();
                assert_eq!(n, kept);
                times[k].push(elapsed);
            }
        }
        for (name, mut samples) in ["Conditional", "Predicated"].into_iter().zip(times) {
            println!("{name} ns: {samples:?}");
            samples.sort_unstable();
            println!("{name} median: {} ns", samples[15]);
        }
    }
}
