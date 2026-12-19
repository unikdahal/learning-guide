//! Shared scalar kernels for Branchless filter evaluation.
//! Run the release benchmark from lab/: python3 crates/m07-scans/python/branches.py
#[inline(never)]
pub fn conditional(mask: &[u8], output: &mut [u32]) -> usize {
    let mut used = 0;
    for (i, &keep) in mask.iter().enumerate() {
        if keep != 0 {
            output[used] = i as u32;
            used += 1;
        }
    }
    used
}

#[inline(never)]
pub fn predicated(mask: &[u8], output: &mut [u32]) -> usize {
    let mut used = 0;
    for (i, &keep) in mask.iter().enumerate() {
        output[used] = i as u32;
        used += usize::from(keep != 0);
    }
    used
}

pub fn pattern(label: &str, len: usize) -> Vec<u8> {
    let count = match label {
        "Sparse" => len / 64,
        "Dense" => len - len / 64,
        _ => len / 2,
    };
    let mut mask = (0..len).map(|i| u8::from(i < count)).collect::<Vec<_>>();
    match label {
        "Grouped" => {}
        "Alternating" => mask
            .iter_mut()
            .enumerate()
            .for_each(|(i, b)| *b = (i % 2) as u8),
        _ => {
            let mut state = 99u64;
            for i in (1..len).rev() {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                mask.swap(i, state as usize % (i + 1));
            }
        }
    }
    mask
}

pub const CASES: [&str; 5] = ["Grouped", "Alternating", "Shuffled", "Sparse", "Dense"];
