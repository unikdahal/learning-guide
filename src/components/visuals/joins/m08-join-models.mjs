// Pure simulation models for Module 08 (4 foundational join articles).

export function joinTypesDemo(kind = 'inner') {
  // L = [(1,'A'), (2,'B'), (3,'C')], R = [(2,'X'), (2,'Y'), (4,'Z')]
  const map = {
    inner: { rows: ['(2, B, X)', '(2, B, Y)'], desc: 'Emits only matching pairs; duplicates multiply (1×2 = 2 rows).' },
    left: { rows: ['(1, A, NULL)', '(2, B, X)', '(2, B, Y)', '(3, C, NULL)'], desc: 'Preserves all left rows; non-matches pad right columns with NULL.' },
    full: { rows: ['(1, A, NULL)', '(2, B, X)', '(2, B, Y)', '(3, C, NULL)', '(4, NULL, Z)'], desc: 'Preserves unmatched rows from BOTH sides.' },
    semi: { rows: ['(2, B)'], desc: 'Left columns only, emitted AT MOST ONCE even when R has 2 matches!' },
    anti: { rows: ['(1, A)', '(3, C)'], desc: 'Left rows with ZERO matches in R (watch NULLs for NOT IN vs NOT EXISTS!).' },
    mark: { rows: ['(1, A, FALSE)', '(2, B, TRUE)', '(3, C, FALSE)'], desc: 'Preserves every left row and appends a 3-valued boolean mark column.' },
  };
  return map[kind] || map.inner;
}

export function sortMergeJoinCost({ leftRows = 100_000, rightRows = 100_000, preSorted = false } = {}) {
  const sortWork = preSorted
    ? 0
    : Math.round(leftRows * Math.log2(leftRows) + rightRows * Math.log2(rightRows));
  const mergeWork = leftRows + rightRows;
  return {
    sortWork,
    mergeWork,
    totalWork: sortWork + mergeWork,
    note: preSorted
      ? 'Pre-sorted inputs skip sorting completely — pure O(N + M) streaming merge!'
      : 'Unsorted inputs pay O(N log N + M log M) sorting before merging.',
  };
}

export function hashJoinBuildProbe({ leftRows = 5_000, rightRows = 500_000 } = {}) {
  const buildSide = leftRows <= rightRows ? 'Left' : 'Right';
  const buildRows = Math.min(leftRows, rightRows);
  const probeRows = Math.max(leftRows, rightRows);
  const hashTableKB = Math.round((buildRows * 32) / 1024);
  return {
    buildSide,
    buildRows,
    probeRows,
    hashTableKB,
    fitsL3: hashTableKB <= 16384,
  };
}

export function hashTableCompare({ loadFactor = 0.7, strategy = 'open_linear' } = {}) {
  const lf = Math.min(0.95, Math.max(0.1, loadFactor));
  if (strategy === 'chaining') {
    const avgProbes = Number((1 + lf / 2).toFixed(2));
    return {
      strategy: 'Bucket Chaining (linked list / pointer array)',
      avgProbes,
      cacheMissNote: 'Each chain link is a pointer chase (extra L2/L3 cache miss on collision), but handles high load factors (>0.9) and duplicates naturally.',
    };
  }
  const avgProbes = Number((0.5 * (1 + 1 / (1 - lf))).toFixed(2));
  return {
    strategy: 'Open Addressing (Linear Probing)',
    avgProbes,
    cacheMissNote: lf > 0.75
      ? 'WARNING: Load factor > 0.75 causes primary clustering — probe chains explode!'
      : 'Contiguous array slots stay in the same 64-byte cache line — 1 cache miss per probe at ≤50–70% load.',
  };
}
