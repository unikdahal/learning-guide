//! Deterministic teaching model, not a Parquet reader or XXH64 implementation.
const PRICE: [i32; 12] = [10, 12, 15, 18, 20, 23, 27, 29, 35, 39, 42, 49];
const PRICE_PAGES: [(usize, usize); 3] = [(0, 4), (4, 8), (8, 12)];
const PAYLOAD_PAGES: [(usize, usize); 4] = [(0, 3), (3, 6), (6, 9), (9, 12)];

fn overlaps(a: usize, b: usize, c: usize, d: usize) -> bool {
    a < b && c < d && a < d && c < b
}

fn candidate_pages(lo: i32, hi: i32) -> Vec<usize> {
    PRICE_PAGES
        .iter()
        .enumerate()
        .filter_map(|(i, &(a, b))| {
            let page = &PRICE[a..b];
            let min = *page.iter().min().unwrap();
            let max = *page.iter().max().unwrap();
            (lo <= hi && min <= hi && lo <= max).then_some(i)
        })
        .collect()
}

fn projected_pages(candidates: &[usize]) -> Vec<usize> {
    PAYLOAD_PAGES
        .iter()
        .enumerate()
        .filter_map(|(i, &(c, d))| {
            candidates
                .iter()
                .any(|&p| {
                    let (a, b) = PRICE_PAGES[p];
                    overlaps(a, b, c, d)
                })
                .then_some(i)
        })
        .collect()
}

fn exact_rows(lo: i32, hi: i32, candidates: &[usize]) -> Vec<usize> {
    candidates
        .iter()
        .flat_map(|&p| {
            let (a, b) = PRICE_PAGES[p];
            a..b
        })
        .filter(|&r| lo <= PRICE[r] && PRICE[r] <= hi)
        .collect()
}

#[test]
fn worked_example_and_boundaries() {
    let candidates = candidate_pages(23, 27);
    assert_eq!(candidates, vec![1]);
    assert_eq!(projected_pages(&candidates), vec![1, 2]);
    assert_eq!(exact_rows(23, 27, &candidates), vec![5, 6]);
    assert!(!overlaps(0, 4, 4, 8));
    assert!(!overlaps(2, 2, 0, 4));
    assert!(overlaps(4, 8, 3, 6));
    assert!(overlaps(4, 8, 6, 9));
    assert_eq!(360 - (40 + 120), 200);
}

#[test]
fn pruning_preserves_exact_results() {
    for lo in 0..=51 {
        for hi in 0..=51 {
            let candidates = candidate_pages(lo, hi);
            let actual = exact_rows(lo, hi, &candidates);
            let expected: Vec<_> = (0..PRICE.len())
                .filter(|&r| lo <= PRICE[r] && PRICE[r] <= hi)
                .collect();
            assert_eq!(actual, expected);
            let projected = projected_pages(&candidates);
            for r in actual {
                assert!(projected.iter().any(|&p| {
                    let (a, b) = PAYLOAD_PAGES[p];
                    a <= r && r < b
                }));
            }
        }
    }
}

// Parquet split-block mask for one 256-bit block. Inputs are synthetic hash halves.
const SALTS: [u32; 8] = [
    0x47b6137b, 0x44974d91, 0x8824ad5b, 0xa2b7289d, 0x705495c7, 0x2df1424b, 0x9efc4947, 0x5c6bfb31,
];

fn mask(low: u32) -> [u32; 8] {
    SALTS.map(|salt| 1u32 << (low.wrapping_mul(salt) >> 27))
}

fn insert(block: &mut [u32; 8], low: u32) {
    for (word, bit) in block.iter_mut().zip(mask(low)) {
        *word |= bit;
    }
}

fn possibly_present(block: &[u32; 8], low: u32) -> bool {
    block
        .iter()
        .zip(mask(low))
        .all(|(&word, bit)| word & bit != 0)
}

#[test]
fn bloom_masks_and_collision() {
    let mut block = [0; 8];
    assert!(!possibly_present(&block, 0));
    insert(&mut block, 0);
    assert_eq!(block, [1; 8]);
    assert_eq!(
        mask(1).map(u32::trailing_zeros),
        [8, 8, 17, 20, 14, 5, 19, 11]
    );
    assert!(!possibly_present(&block, 1));
    assert!(possibly_present(&block, 0));
    // Distinct full hashes with identical lower halves collide in a one-block filter.
    let inserted = 0u64;
    let other = 1u64 << 32;
    assert_ne!(inserted, other);
    assert!(possibly_present(&block, other as u32));
    for low in 1..100 {
        insert(&mut block, low);
    }
    for low in 0..100 {
        assert!(possibly_present(&block, low));
    }
}
