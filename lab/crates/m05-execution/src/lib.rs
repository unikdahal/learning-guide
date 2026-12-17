//! Module 05 executable models: Volcano iterator pipeline, batch-size cache budgeting,
//! vectorized selection-vector engine, and morsel work-stealing simulator.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    pub id: char,
    pub amount: Option<i64>,
}

pub trait Operator {
    fn open(&mut self);
    fn next(&mut self) -> Option<Row>;
    fn close(&mut self);
}

pub struct SliceScan<'a> {
    rows: &'a [Row],
    cursor: usize,
    pub calls: usize,
}

impl<'a> SliceScan<'a> {
    pub fn new(rows: &'a [Row]) -> Self {
        Self {
            rows,
            cursor: 0,
            calls: 0,
        }
    }
}

impl Operator for SliceScan<'_> {
    fn open(&mut self) {
        self.cursor = 0;
    }
    fn next(&mut self) -> Option<Row> {
        self.calls += 1;
        let row = self.rows.get(self.cursor).copied();
        if row.is_some() {
            self.cursor += 1;
        }
        row
    }
    fn close(&mut self) {}
}

pub struct FilterGreaterThan<C: Operator> {
    child: C,
    threshold: i64,
}

impl<C: Operator> FilterGreaterThan<C> {
    pub fn new(child: C, threshold: i64) -> Self {
        Self { child, threshold }
    }
    pub fn into_inner(self) -> C {
        self.child
    }
}

impl<C: Operator> Operator for FilterGreaterThan<C> {
    fn open(&mut self) {
        self.child.open();
    }
    fn next(&mut self) -> Option<Row> {
        while let Some(row) = self.child.next() {
            if row.amount.is_some_and(|v| v > self.threshold) {
                return Some(row);
            }
        }
        None
    }
    fn close(&mut self) {
        self.child.close();
    }
}

/// Computes live working-set bytes for a batch and whether it fits within `cache_kib`.
pub fn batch_fits_cache(batch_rows: usize, live_bytes_per_row: usize, cache_kib: usize) -> bool {
    let live_bytes = batch_rows.saturating_mul(live_bytes_per_row);
    live_bytes <= cache_kib.saturating_mul(1024)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnBatch {
    pub ids: Vec<u32>,
    pub amounts: Vec<i64>,
}

/// Vectorized filter returning a selection vector without copying payload columns.
pub fn vec_filter_gt(batch: &ColumnBatch, threshold: i64) -> Vec<usize> {
    let mut sel = Vec::new();
    for (idx, &amt) in batch.amounts.iter().enumerate() {
        if amt > threshold {
            sel.push(idx);
        }
    }
    sel
}

/// Vectorized late-materializing projection + LIMIT over a selection vector.
pub fn vec_project_double_limit(
    batch: &ColumnBatch,
    sel: &[usize],
    limit: usize,
) -> Vec<(u32, i64)> {
    sel.iter()
        .take(limit)
        .map(|&idx| (batch.ids[idx], batch.amounts[idx] * 2))
        .collect()
}

/// Greedy morsel work-stealing makespan over `threads` workers.
pub fn morsel_makespan(morsel_costs: &[u64], threads: usize) -> u64 {
    assert!(threads > 0);
    let mut loads = vec![0_u64; threads];
    for &cost in morsel_costs {
        let min_idx = loads
            .iter()
            .enumerate()
            .min_by_key(|&(_, v)| *v)
            .map(|(i, _)| i)
            .unwrap();
        loads[min_idx] += cost;
    }
    loads.into_iter().max().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: [Row; 4] = [
        Row {
            id: 'A',
            amount: Some(20),
        },
        Row {
            id: 'B',
            amount: Some(80),
        },
        Row {
            id: 'C',
            amount: None,
        },
        Row {
            id: 'D',
            amount: Some(80),
        },
    ];

    #[test]
    fn volcano_full_and_early_stop_pull_exact_counts() {
        let mut full = FilterGreaterThan::new(SliceScan::new(&FIXTURE), 50);
        full.open();
        let mut out = Vec::new();
        while let Some(r) = full.next() {
            out.push(r.id);
        }
        full.close();
        assert_eq!(out, vec!['B', 'D']);
        assert_eq!(full.into_inner().calls, 5);

        let mut early = FilterGreaterThan::new(SliceScan::new(&FIXTURE), 50);
        early.open();
        let first = early.next();
        early.close();
        assert_eq!(first.map(|r| r.id), Some('B'));
        assert_eq!(early.into_inner().calls, 2);
    }

    #[test]
    fn batch_size_cache_boundary_check() {
        assert!(batch_fits_cache(2048, 64, 128));
        assert!(!batch_fits_cache(4096, 64, 128));
    }

    #[test]
    fn vectorized_engine_matches_expected_selection_and_limit() {
        let batch = ColumnBatch {
            ids: vec![1, 2, 3, 4, 5, 6],
            amounts: vec![20, 80, 45, 120, 95, 15],
        };
        let sel = vec_filter_gt(&batch, 50);
        assert_eq!(sel, vec![1, 3, 4]);
        let out = vec_project_double_limit(&batch, &sel, 2);
        assert_eq!(out, vec![(2, 160), (4, 240)]);
    }

    #[test]
    fn morsel_work_stealing_beats_static_skew() {
        let mut morsels = vec![1_u64; 16];
        morsels[0] = 6; // heavy skewed morsel
        assert_eq!(morsel_makespan(&morsels, 4), 6); // static would be 9
    }
}
